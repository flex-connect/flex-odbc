// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]

//! Parser tests for launch material delivered over stdin.
//!
//! The payload is three length-prefixed blocks: certificate chain PEM (leaf
//! first), unencrypted private-key PEM (PKCS#8, PKCS#1, or SEC1), and bearer
//! token. All material is minted here; no key is checked in.

use std::io::Cursor;

use flex_odbc_server::{AuthToken, LaunchMaterial};
use rand::rng;
use rsa::PrivateKey;
use rsa::pkcs1::{EncodeRsaPrivateKey, LineEnding};
use rsa::pkcs8::EncodePrivateKey;

const TOKEN: &str = "launch-material-token";

struct Material {
    cert_pem: String,
    key_pem: String,
}

/// A self-signed certificate and its PKCS#8 key. rcgen's default key is
/// ECDSA P-256 under the workspace's ring backend.
fn mint() -> Material {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint a certificate");
    Material {
        cert_pem: cert.pem(),
        key_pem: signing_key.serialize_pem(),
    }
}

/// A self-signed RSA certificate with its PKCS#8 and PKCS#1 key PEMs.
fn mint_rsa() -> (Material, String) {
    let key = PrivateKey::new(&mut rng(), 2048).expect("generate an RSA key");
    let pkcs8 = key.to_pkcs8_pem(LineEnding::LF).expect("serialize PKCS#8");
    let pkcs1 = key.to_pkcs1_pem(LineEnding::LF).expect("serialize PKCS#1");
    let key_pair = rcgen::KeyPair::from_pem(&pkcs8).expect("load the RSA key");
    let params = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
        .expect("certificate parameters");
    let cert = params.self_signed(&key_pair).expect("self-sign");
    (
        Material {
            cert_pem: cert.pem(),
            key_pem: pkcs8.as_str().to_owned(),
        },
        pkcs1.to_string(),
    )
}

/// The inner private-key DER carried by a PKCS#8 `PrivateKeyInfo`.
fn pkcs8_inner_octets(pkcs8: &[u8]) -> Vec<u8> {
    let (tag, body, _) = der_element(pkcs8, 0).expect("outer sequence");
    assert_eq!(tag, 0x30);
    let (tag, _, after_version) = der_element(body, 0).expect("version");
    assert_eq!(tag, 0x02);
    let (tag, _, after_algorithm) = der_element(body, after_version).expect("algorithm");
    assert_eq!(tag, 0x30);
    let (tag, octets, _) = der_element(body, after_algorithm).expect("private key");
    assert_eq!(tag, 0x04);
    octets.to_vec()
}

/// One DER element: its tag, its content, and the offset after it.
fn der_element(input: &[u8], offset: usize) -> Option<(u8, &[u8], usize)> {
    let tag = *input.get(offset)?;
    let first = *input.get(offset + 1)?;
    let (length, header) = if first & 0x80 == 0 {
        (first as usize, 2)
    } else {
        let count = (first & 0x7f) as usize;
        if count == 0 || count > 3 {
            return None;
        }
        let mut length = 0usize;
        for index in 0..count {
            length = (length << 8) | *input.get(offset + 2 + index)? as usize;
        }
        (length, 2 + count)
    };
    let start = offset + header;
    let end = start.checked_add(length)?;
    if end > input.len() {
        return None;
    }
    Some((tag, &input[start..end], end))
}

fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        out.push(ALPHABET[(triple >> 18) as usize & 0x3f] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 0x3f] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(triple >> 6) as usize & 0x3f] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[triple as usize & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

fn pem(label: &str, der: &[u8]) -> String {
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        base64(der)
    )
}

fn payload(blocks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for block in blocks {
        out.extend_from_slice(&(block.len() as u32).to_le_bytes());
        out.extend_from_slice(block);
    }
    out
}

fn block_offsets(blocks: &[&[u8]]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(blocks.len());
    let mut offset = 0;
    for block in blocks {
        offsets.push(offset);
        offset += 4 + block.len();
    }
    offsets
}

fn parse_error(payload: &[u8]) -> String {
    LaunchMaterial::parse(payload)
        .expect_err("the payload is rejected")
        .to_string()
}

fn assert_no_secret(message: &str, token: &str, key_pem: &str) {
    assert!(message.contains("launch material"));
    assert!(
        !message.contains(token),
        "the error message must not echo the token"
    );
    let body = key_pem.lines().nth(1).unwrap_or("");
    let fragment = &body[..body.len().min(24)];
    assert!(!fragment.is_empty());
    assert!(
        !message.contains(fragment),
        "the error message must not echo key bytes"
    );
}

#[test]
fn valid_payload_round_trips_three_blocks() {
    let material = mint();
    let blocks = [
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ];
    let parsed = LaunchMaterial::parse(&payload(&blocks)).expect("the payload parses");
    assert_eq!(parsed.tls.cert_pem, blocks[0]);
    assert_eq!(parsed.tls.key_pem, blocks[1]);
    assert!(parsed.tls.client_ca_pem.is_none());
    assert_eq!(parsed.token.expose(), TOKEN);
}

#[test]
fn payload_ceiling_is_one_mebibyte() {
    assert_eq!(LaunchMaterial::MAX_BYTES, 1_048_576);
}

#[test]
fn empty_input_is_rejected() {
    assert!(LaunchMaterial::parse(&[]).is_err());
}

#[test]
fn truncated_length_prefix_is_rejected_for_each_block() {
    let material = mint();
    let blocks = [
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ];
    let bytes = payload(&blocks);
    let offsets = block_offsets(&blocks);
    for (index, offset) in offsets.iter().enumerate() {
        for prefix_bytes in 0..4 {
            let cut = *offset + prefix_bytes;
            assert!(
                LaunchMaterial::parse(&bytes[..cut]).is_err(),
                "block {index} with {prefix_bytes} prefix bytes"
            );
        }
    }
}

#[test]
fn truncated_body_is_rejected_for_each_block() {
    let material = mint();
    let blocks = [
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ];
    let bytes = payload(&blocks);
    let offsets = block_offsets(&blocks);
    for (index, offset) in offsets.iter().enumerate() {
        let cut = *offset + 4 + blocks[index].len() - 1;
        assert!(
            LaunchMaterial::parse(&bytes[..cut]).is_err(),
            "block {index} body truncated"
        );
    }
}

#[test]
fn trailing_bytes_after_the_third_block_are_rejected() {
    let material = mint();
    let mut bytes = payload(&[
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ]);
    bytes.push(b'x');
    assert!(LaunchMaterial::parse(&bytes).is_err());
}

#[test]
fn zero_length_block_is_rejected_for_each_block() {
    let material = mint();
    let blocks: [&[u8]; 3] = [
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ];
    for index in 0..blocks.len() {
        let mut blocks = blocks;
        blocks[index] = &[];
        assert!(
            LaunchMaterial::parse(&payload(&blocks)).is_err(),
            "block {index} is empty"
        );
    }
}

#[test]
fn oversized_length_prefix_is_rejected() {
    for length in [u32::MAX, LaunchMaterial::MAX_BYTES as u32 + 1] {
        assert!(
            LaunchMaterial::parse(&length.to_le_bytes()).is_err(),
            "prefix {length} is rejected"
        );
    }
}

#[test]
fn length_exceeding_the_remaining_bytes_is_rejected() {
    let bytes = (LaunchMaterial::MAX_BYTES as u32).to_le_bytes();
    assert!(LaunchMaterial::parse(&bytes).is_err());
}

#[test]
fn malformed_certificate_pem_is_rejected() {
    let material = mint();
    assert!(
        LaunchMaterial::parse(&payload(&[
            b"not a certificate",
            material.key_pem.as_bytes(),
            TOKEN.as_bytes(),
        ]))
        .is_err()
    );
}

#[test]
fn malformed_key_pem_is_rejected() {
    let material = mint();
    assert!(
        LaunchMaterial::parse(&payload(&[
            material.cert_pem.as_bytes(),
            b"not a key",
            TOKEN.as_bytes(),
        ]))
        .is_err()
    );
}

#[test]
fn encrypted_private_key_is_rejected() {
    let material = mint();
    let encrypted = material
        .key_pem
        .replace("BEGIN PRIVATE KEY", "BEGIN ENCRYPTED PRIVATE KEY")
        .replace("END PRIVATE KEY", "END ENCRYPTED PRIVATE KEY");
    assert!(
        LaunchMaterial::parse(&payload(&[
            material.cert_pem.as_bytes(),
            encrypted.as_bytes(),
            TOKEN.as_bytes(),
        ]))
        .is_err()
    );
}

#[test]
fn mismatched_key_is_rejected() {
    let certificate = mint();
    let other = mint();
    assert!(
        LaunchMaterial::parse(&payload(&[
            certificate.cert_pem.as_bytes(),
            other.key_pem.as_bytes(),
            TOKEN.as_bytes(),
        ]))
        .is_err()
    );
}

#[test]
fn leaf_first_chain_accepts_the_leaf_key() {
    let leaf = mint();
    let extra = mint();
    let chain = format!("{}{}", leaf.cert_pem, extra.cert_pem);
    let parsed = LaunchMaterial::parse(&payload(&[
        chain.as_bytes(),
        leaf.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ]))
    .expect("the leaf key matches the first certificate");
    assert_eq!(parsed.tls.cert_pem, chain.as_bytes());
}

#[test]
fn key_matching_a_non_leaf_certificate_is_rejected() {
    let leaf = mint();
    let second = mint();
    let chain = format!("{}{}", leaf.cert_pem, second.cert_pem);
    assert!(
        LaunchMaterial::parse(&payload(&[
            chain.as_bytes(),
            second.key_pem.as_bytes(),
            TOKEN.as_bytes(),
        ]))
        .is_err()
    );
}

#[test]
fn pkcs1_key_is_accepted() {
    let (material, pkcs1) = mint_rsa();
    let parsed = LaunchMaterial::parse(&payload(&[
        material.cert_pem.as_bytes(),
        pkcs1.as_bytes(),
        TOKEN.as_bytes(),
    ]))
    .expect("a PKCS#1 key is accepted");
    assert_eq!(parsed.tls.key_pem, pkcs1.as_bytes());
}

#[test]
fn sec1_key_is_accepted() {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
            .expect("mint a certificate");
    let inner = pkcs8_inner_octets(&signing_key.serialize_der());
    let sec1 = pem("EC PRIVATE KEY", &inner);
    let parsed = LaunchMaterial::parse(&payload(&[
        cert.pem().as_bytes(),
        sec1.as_bytes(),
        TOKEN.as_bytes(),
    ]))
    .expect("a SEC1 key is accepted");
    assert_eq!(parsed.tls.key_pem, sec1.as_bytes());
}

#[test]
fn token_block_trims_ascii_whitespace() {
    let material = mint();
    let parsed = LaunchMaterial::parse(&payload(&[
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        b"  launch-material-token\r\n",
    ]))
    .expect("the payload parses");
    assert_eq!(parsed.token.expose(), TOKEN);
    assert_eq!(
        AuthToken::from_block(b"  launch-material-token\r\n")
            .expect("the token parses")
            .expose(),
        TOKEN
    );
}

#[test]
fn token_block_with_an_interior_space_is_accepted() {
    let material = mint();
    let parsed = LaunchMaterial::parse(&payload(&[
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        b"two words",
    ]))
    .expect("an interior space is printable ASCII");
    assert_eq!(parsed.token.expose(), "two words");
}

#[test]
fn illegal_token_is_rejected() {
    let material = mint();
    let tokens: [&[u8]; 5] = [
        &[b'a', 0x80][..],
        &b"a\rb"[..],
        &b"a\0b"[..],
        &b""[..],
        &b"   "[..],
    ];
    for token in tokens {
        assert!(
            LaunchMaterial::parse(&payload(&[
                material.cert_pem.as_bytes(),
                material.key_pem.as_bytes(),
                token,
            ]))
            .is_err(),
            "an illegal token is rejected"
        );
    }
    assert!(AuthToken::from_block(&[b'a', 0x80]).is_err());
}

#[test]
fn parse_error_messages_contain_no_payload_bytes() {
    let certificate = mint();
    let other = mint();
    let token = "s3cret-token-sentinel";
    let message = parse_error(&payload(&[
        certificate.cert_pem.as_bytes(),
        other.key_pem.as_bytes(),
        token.as_bytes(),
    ]));
    assert_no_secret(&message, token, &other.key_pem);

    let message = parse_error(&payload(&[
        certificate.cert_pem.as_bytes(),
        certificate.key_pem.as_bytes(),
        b"s3cret-token-sentinel\rrest",
    ]));
    assert_no_secret(&message, token, &certificate.key_pem);
}

#[test]
fn read_reads_a_stream_to_eof() {
    let material = mint();
    let bytes = payload(&[
        material.cert_pem.as_bytes(),
        material.key_pem.as_bytes(),
        TOKEN.as_bytes(),
    ]);
    let parsed = LaunchMaterial::read(&mut Cursor::new(bytes)).expect("the stream parses");
    assert_eq!(parsed.token.expose(), TOKEN);
}

#[test]
fn read_rejects_a_stream_over_the_cap() {
    let bytes = vec![0u8; LaunchMaterial::MAX_BYTES + 1];
    assert!(LaunchMaterial::read(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn parse_rejects_a_payload_over_the_cap() {
    let bytes = vec![0u8; LaunchMaterial::MAX_BYTES + 1];
    assert!(LaunchMaterial::parse(&bytes).is_err());
}
