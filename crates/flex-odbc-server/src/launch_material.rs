//! Launch material delivered over an inherited stdin channel.
//!
//! The payload is exactly three 4-byte little-endian length-prefixed blocks:
//! the server certificate chain PEM (leaf first), the unencrypted private-key
//! PEM (PKCS#8, PKCS#1, or SEC1), and the bearer token. The material is held
//! in memory only; nothing is written to disk.

use std::io::Read;

use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use zeroize::Zeroizing;

use crate::config::{AuthToken, ServerError, TlsIdentity, validate_cert_pem, validate_key_pem};

/// The three parsed blocks of launch material.
#[derive(Debug)]
pub struct LaunchMaterial {
    /// The certificate chain and private key, with no client CA.
    pub tls: TlsIdentity,
    /// The bearer token the listener requires.
    pub token: AuthToken,
}

impl LaunchMaterial {
    /// The whole payload cap: 1 MiB.
    pub const MAX_BYTES: usize = 1024 * 1024;

    /// Parse the three-block payload, validate the PEM material, check that
    /// the key matches the leaf certificate, and validate the token.
    pub fn parse(bytes: &[u8]) -> Result<Self, ServerError> {
        if bytes.len() > Self::MAX_BYTES {
            return Err(config_error("the payload exceeds the 1048576-byte cap"));
        }
        let (cert_pem, offset) = next_block(bytes, 0)?;
        let (key_pem, offset) = next_block(bytes, offset)?;
        let (token_block, offset) = next_block(bytes, offset)?;
        if offset != bytes.len() {
            return Err(config_error(
                "there are trailing bytes after the token block",
            ));
        }

        validate_cert_pem(cert_pem)
            .map_err(|_| config_error("the certificate PEM could not be parsed"))?;
        validate_key_pem(key_pem)
            .map_err(|_| config_error("the private-key PEM could not be parsed"))?;
        validate_leaf_key_match(cert_pem, key_pem)?;

        Ok(Self {
            tls: TlsIdentity {
                cert_pem: cert_pem.to_vec(),
                key_pem: key_pem.to_vec(),
                client_ca_pem: None,
            },
            token: AuthToken::from_block(token_block)?,
        })
    }

    /// Read the reader to EOF within the cap and parse the payload.
    pub fn read(reader: &mut impl Read) -> Result<Self, ServerError> {
        let mut payload = Zeroizing::new(Vec::new());
        let mut limited = reader.take((Self::MAX_BYTES + 1) as u64);
        limited.read_to_end(&mut payload)?;
        if payload.len() > Self::MAX_BYTES {
            return Err(config_error("the payload exceeds the 1048576-byte cap"));
        }
        Self::parse(&payload)
    }

    /// Read the process standard input to EOF within the cap and parse it.
    pub fn read_stdin() -> Result<Self, ServerError> {
        let mut stdin = std::io::stdin();
        Self::read(&mut stdin)
    }
}

/// One length-prefixed block and the offset after it.
fn next_block(payload: &[u8], offset: usize) -> Result<(&[u8], usize), ServerError> {
    let prefix = payload
        .get(offset..offset + 4)
        .ok_or_else(|| config_error("the payload ended inside a length prefix"))?;
    let length = u32::from_le_bytes(prefix.try_into().expect("a four-byte prefix")) as usize;
    let start = offset + 4;
    if length > LaunchMaterial::MAX_BYTES {
        return Err(config_error("a block length exceeds the 1048576-byte cap"));
    }
    let remaining = payload.len() - start;
    if length > remaining {
        return Err(config_error("a block length exceeds the bytes remaining"));
    }
    if length == 0 {
        return Err(config_error("a block is empty"));
    }
    Ok((&payload[start..start + length], start + length))
}

/// Check that the private key matches the leaf (first) certificate by
/// SubjectPublicKeyInfo, using the ring provider the listener uses.
fn validate_leaf_key_match(cert_pem: &[u8], key_pem: &[u8]) -> Result<(), ServerError> {
    let leaf = CertificateDer::pem_slice_iter(cert_pem)
        .next()
        .and_then(Result::ok)
        .ok_or_else(|| config_error("the certificate PEM contained no certificate"))?;
    let leaf = rustls::server::ParsedCertificate::try_from(&leaf)
        .map_err(|_| config_error("the certificate PEM could not be parsed"))?;
    let key = PrivateKeyDer::from_pem_slice(key_pem)
        .map_err(|_| config_error("the private-key PEM could not be parsed"))?;
    let signing = rustls::crypto::ring::sign::any_supported_type(&key)
        .map_err(|_| config_error("the private-key PEM could not be parsed"))?;
    let public = signing
        .public_key()
        .ok_or_else(|| config_error("the private key exposes no public key"))?;
    if leaf.subject_public_key_info().as_ref() != public.as_ref() {
        return Err(config_error(
            "the private key does not match the leaf certificate",
        ));
    }
    Ok(())
}

fn config_error(message: &str) -> ServerError {
    ServerError::Config(format!("launch material: {message}"))
}
