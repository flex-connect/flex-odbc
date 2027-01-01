# Launch material over an inherited stdin channel (Phase 7)

An additive sidecar contract: every server SDK and sample can read the TLS
certificate chain, private key, and bearer token from an inherited stdin pipe
instead of from files. The host does not use it yet; the launch flip is
`7-launch-owned-material`. Operator-started deployments, the driver, the wire,
the proto, and ODBC behavior are unchanged. The mock sidecar does not gain the
flag.

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS` change, and
no replay. The normative sources are:

- The task contract (quoted below).
- ADR 0021 decision 5 (`docs/adr/0021-sidecar-launch.md`): no secret on the
  command line. The follow-on task `7-launch-owned-material` amends the ADR;
  this spec does not.
- ADR 0008 §7 (secret redaction, zeroization) and ADR 0007 decision 6 (gRPC is
  the only transport; loopback endpoints are still authenticated).
- The existing behavior of `crates/flex-odbc-server/src/config.rs`
  (`TlsIdentity`, `AuthToken`, `ServerConfig::validate`).

## Reference digest

### Task contract (verbatim)

> New flag `--launch-material-stdin` on the Rust server SDK
> (`crates/flex-odbc-server`), the Rust sample, the C# sample, and the Java
> sample.
>
> - The flag is **bare**: it takes no value, unlike every existing flag. The
>   argument parsers currently consume flag+value pairs; the bare flag consumes
>   one argv slot.
> - When present, the sidecar reads **stdin to EOF before it binds** and parses
>   exactly three length-prefixed blocks in order: (1) server certificate chain
>   PEM, leaf first; (2) unencrypted private key PEM (PKCS#8, PKCS#1, or SEC1);
>   (3) bearer token. Each block is a 4-byte little-endian unsigned length
>   followed by exactly that many bytes. All three must be non-empty.
> - Startup errors (a stderr message with no secret in it, non-zero exit,
>   **no listener opened**): trailing bytes after the third block, a truncated
>   block or prefix, malformed PEM, a key that does not match the leaf
>   certificate, a token that is not legal gRPC metadata, a length prefix that
>   exceeds the cap.
> - Cap: `MAX_BYTES = 1 MiB` (1_048_576) for the whole payload; a block length
>   that exceeds it or exceeds the bytes remaining is rejected before
>   allocating.
> - Token legality: ASCII-trim whitespace from both ends; the remainder must be
>   non-empty and every byte in `0x20..=0x7E` (printable ASCII, so no CR/LF/NUL/
>   non-ASCII). The token is the raw value the client sends after `Bearer `.
> - Mutual exclusion: `--launch-material-stdin` with any of `--tls-cert`,
>   `--tls-key`, `--token-file`, `--client-ca` is a usage error. With the flag,
>   `--tls-cert`/`--tls-key` are not required, and mTLS is not available (no
>   client CA).
> - With the flag the TLS listener and the token check are built from memory
>   only: no material file is opened and nothing is written to disk. The
>   private key and token buffers are zeroized on drop where the language
>   allows it.
> - Without the flag, behavior is exactly today's (file flags, at least one
>   credential). Do not move the new key-match check onto the file-flag path.
> - No host, config, wire, proto, or ODBC change. No new SQLSTATE. Do not add
>   the flag to the mock sidecar.
> - The key-match check must be real (cryptographic or public-key comparison),
>   not a heuristic.

### ADR 0021 decision 5, no-secret bullet (verbatim)

> - No secret is placed on the command line: `TransportTokenFile` and the TLS
>   material remain files read by the child, with the restricted ACL of ADR 0008
>   decision 10. `SidecarLaunchArgs` is configuration, not a credential
>   channel.

The stdin channel is the host-owned replacement for those files in launch mode;
it keeps the secret out of argv, the environment, and disk.

### ADR 0008 §7 (verbatim)

> ### 7. Secret handling and redaction
>
> - The token and any private-key material are held behind a secret type whose
>   `Debug`, `Display`, and serialization are redacted. `DriverConfig` must not
>   expose them through a derived `Debug` or an error message.
> - The token buffer is best-effort zeroized on drop.
> - Paths may appear in configuration errors (they are not secrets); file
>   contents, PEM bytes, the `Authorization` header value, and the token never
>   do.
> - No secret is written to stdout, and the sidecar keeps its logs on stderr
>   (ADR 0007 decision 4).
> - The gRPC client's tracing and logging redact or omit the `Authorization`
>   metadata and key bytes. No trace level, including a verbose transport trace,
>   may emit raw request metadata, PEM contents, or the token.
> - A malformed value is reported as malformed, never echoed.

### ADR 0007 decision 6 (excerpt, verbatim)

> ### 6. gRPC is the only transport
>
> ...
> - There is no local-process production mode. Loopback endpoints are still
>   authenticated (decision 4).

### Existing `crates/flex-odbc-server/src/config.rs` behavior

The new parser reuses this material and must not change it for the file path.

- `pub struct TlsIdentity { pub cert_pem: Vec<u8>, pub key_pem: Vec<u8>,
  pub client_ca_pem: Option<Vec<u8>> }`; `Debug` prints the certificate and CA
  as `<n bytes>` and the key as `***`; `Drop` zeroizes `key_pem`.
- `pub struct AuthToken(String)`; `new`, `expose` (the raw token), and
  `from_first_line` (first line, ASCII-trimmed, empty is an error);
  `authorizes` strips the literal `Bearer ` prefix and compares in constant
  time; `Debug` and `Display` print `AuthToken(***)`; `Drop` zeroizes the
  string.
- `ServerConfig::validate` runs `validate_cert_pem`, `validate_key_pem`, the
  optional client-CA check, then rejects a configuration with neither a token
  nor a client CA: "a bearer token or a client CA is required; there is no
  anonymous mode".
- `validate_cert_pem` iterates `CertificateDer::pem_slice_iter` and requires at
  least one certificate; `validate_key_pem` uses
  `PrivateKeyDer::from_pem_slice`, which accepts PKCS#8, PKCS#1, and SEC1.

## Behavior rule

### The flag

`--launch-material-stdin` is a bare flag in all four surfaces: the Rust server
SDK's sample-side argument parser (`samples/rust-sample/src/grpc.rs`), the C#
`GrpcOptions.Parse`, and the Java `GrpcOptions.parse`. It consumes one argv
slot; every other flag still consumes a following value. A token that follows
the bare flag is therefore parsed as the next flag and is an unknown flag
(usage error), never a value.

With the flag:

- `--tls-cert` and `--tls-key` are not required.
- `--client-ca` is unavailable, so the listener has no client CA and no mTLS.
- `--bind`, `--idle-timeout-ms`, and `--principal` keep their meaning.
- At least one credential is satisfied by the payload token; the file-flag
  "at least one of `--client-ca` or `--token-file`" check is skipped.

Without the flag, the required flags and the credential check are exactly
today's behavior.

### Mutual exclusion

`--launch-material-stdin` combined with any of `--tls-cert`, `--tls-key`,
`--token-file`, or `--client-ca` is a usage error, decided in argument parsing
before stdin is read. The error message names `--launch-material-stdin`, names
the offending flag, and contains the phrase `cannot be combined`. The process
prints the message and the usage text on stderr and exits non-zero.

### Payload grammar

The payload is exactly three blocks, in this order:

1. server certificate chain, PEM, leaf first;
2. unencrypted private key, PEM, one of PKCS#8 (`PRIVATE KEY`), PKCS#1
   (`RSA PRIVATE KEY`), or SEC1 (`EC PRIVATE KEY`);
3. bearer token, raw bytes.

Each block is a 4-byte little-endian unsigned length followed by exactly that
many bytes:

```text
+----------------+----------------+----------------+----------------+
| len(cert) u32le| cert PEM bytes | len(key) u32le | key PEM bytes  | ...
+----------------+----------------+----------------+----------------+
... | len(token) u32le | token bytes |
```

Rules:

- `MAX_BYTES = 1_048_576` bounds the whole payload. `parse` rejects a payload
  longer than `MAX_BYTES`; `read` reads at most `MAX_BYTES + 1` bytes and
  rejects a stream longer than `MAX_BYTES`. A block length above `MAX_BYTES`,
  or above the bytes remaining, is rejected before allocating that block.
- Exactly three blocks: fewer is a truncated prefix or body, more is trailing
  bytes.
- No block may be empty. An empty certificate, key, or token block is an error
  even though the framing is complete.
- No trailing bytes after the third block.
- A truncated length prefix (0-3 bytes where a prefix is due) and a truncated
  body (a length that claims more bytes than remain) are errors.
- The certificate block must contain at least one parseable certificate.
- The key block must parse as one of the three unencrypted PEM forms; any other
  label, including `ENCRYPTED PRIVATE KEY`, is malformed.
- The key must match the **leaf** (first) certificate of the chain by public
  key. A key that matches a later certificate in the chain is a mismatch. The
  check is cryptographic or a SubjectPublicKeyInfo/public-key comparison, never
  a heuristic. The host's reference implementation is
  `sdk/src/transport.rs::validate_identity_pair`.
- The token block is trimmed and validated as below.

All of these are startup errors: a message on stderr, a non-zero exit, and no
listener. Parse errors carry the phrase `launch material` and never echo a
payload byte (no PEM contents, no key bytes, no token).

### Token legality

- ASCII-trim the ends. The trim set is the existing helpers' set: space (0x20),
  tab (0x09), LF (0x0A), FF (0x0C), CR (0x0D). Vertical tab (0x0B) is not
  trimmed.
- The remainder must be non-empty and every byte in `0x20..=0x7E` (printable
  ASCII). An interior space is legal; an interior CR, LF, NUL, DEL, or any byte
  at or above 0x80 is not.
- The stored token is the trimmed value, exactly the bytes the client sends
  after `Bearer `.

### Memory only

With the flag, the listener and the token check are built from the parsed
in-memory material: no material file is opened, nothing is written to disk, and
nothing is placed in the environment or argv. The private key and token buffers
are zeroized on drop/close where the language allows it:

- Rust: `TlsIdentity::drop` and `AuthToken::drop` already zeroize; the sample
  wraps the raw stdin buffer in `zeroize::Zeroizing` and drops it after parsing.
- C#: `LaunchMaterial.Dispose` zeroizes `KeyPem` and the token in place.
- Java: `LaunchMaterial.close` zeroizes `keyPem` and the token in place.

The C#/Java sample keeps the `LaunchMaterial` alive for the life of the server,
because `TlsIdentity`/`GrpcServerConfig` hold the same arrays; disposing both is
idempotent.

## API contract

### Rust, `flex_odbc_server` (new `launch_material` module, re-exported from `lib.rs`)

```rust
pub struct LaunchMaterial { pub tls: TlsIdentity, pub token: AuthToken }
impl LaunchMaterial {
    pub const MAX_BYTES: usize = 1024 * 1024;
    pub fn parse(bytes: &[u8]) -> Result<Self, ServerError>;
    pub fn read(reader: &mut impl std::io::Read) -> Result<Self, ServerError>;
    pub fn read_stdin() -> Result<Self, ServerError>;
}
impl AuthToken { pub fn from_block(bytes: &[u8]) -> Result<Self, ServerError>; }
```

`parse` performs framing, PEM validation, the leaf key match, and token
validation. `read` reads the reader to EOF within the cap and calls `parse`; an
I/O failure is `ServerError::Io`. `read_stdin` reads `std::io::stdin()`.
`client_ca_pem` is `None`.

### C# (`FlexOdbc.Sidecar.CSharp.Server`, internal; visible to `Sidecar.Tests`)

```csharp
internal sealed class LaunchMaterial : IDisposable {
    public const int MaxBytes = 1024 * 1024;
    public byte[] CertPem { get; }
    public byte[] KeyPem { get; }
    public AuthToken Token { get; }
    public static LaunchMaterial Parse(byte[] payload);   // throws GrpcConfigException
    public static LaunchMaterial Read(Stream input);      // reads to EOF, cap MaxBytes
}
internal sealed class AuthToken { public static AuthToken FromBlock(byte[] bytes); }
```

### Java (`dev.flexconnect.odbc.server`)

```java
public final class LaunchMaterial implements AutoCloseable {
    public static final int MAX_BYTES = 1024 * 1024;
    public byte[] certPem();
    public byte[] keyPem();
    public GrpcConfig.AuthToken token();
    public static LaunchMaterial parse(byte[] payload);        // throws GrpcConfigException
    public static LaunchMaterial read(java.io.InputStream input);
}
// AuthToken.fromBlock(byte[]) added beside fromFirstLine.
```

The Java key-match check must be real. BouncyCastle is test-scope today; the
coder may promote it to a runtime dependency (and say so in the report) or
implement a JDK-only parse of PKCS#8/PKCS#1/SEC1 plus a signature or public-key
comparison. The tests require only that matching PKCS#8/PKCS#1/SEC1 keys are
accepted and a mismatched key is rejected.

### Argument-parser shape

The tests below call these; freeze them.

- Rust `Options` gains `pub(crate) launch_material_stdin: bool`, and `tls_cert`
  and `tls_key` become `Option<PathBuf>`. Without the flag the same required
  checks apply; with it they are `None`.
- C# `GrpcOptions` gains `public bool LaunchMaterialStdin { get; init; }`, and
  `TlsCertPath`/`TlsKeyPath` become `string?`.
- Java `GrpcOptions.Options` gains a final `boolean launchMaterialStdin`
  component; `tlsCert`/`tlsKey` are `null` with the flag.

### Sample startup

`run`/`Run`/`run` reads the material before binding when the flag is present:
Rust `LaunchMaterial::read_stdin()`, C# `LaunchMaterial.Read(Console.OpenStandardInput())`,
Java `LaunchMaterial.read(System.in)`. A parser error maps to the existing
startup-error path (`ServerError` / `GrpcConfigException`), so the process
prints the message on stderr, opens no listener, and exits non-zero. On success
the sample builds the same `ServerConfig`/`GrpcServerConfig` from
`material.tls`/`material.token` with `client_ca_pem = None`.

## Test plan

Every wait is bounded and every spawned child is killed and reaped in a drop
guard. Tests assert no secret with static messages only; a token or key is
never interpolated into an assert or panic message.

### Rust SDK parser tests: `crates/flex-odbc-server/tests/launch_material.rs`

Integration tests against the public API. All material is minted at test time
with `rcgen`; no key is checked in. The PKCS#1 case mints an RSA key with the
test-only `rsa` crate (see "Test prerequisites"), self-signs it with `rcgen`,
and sends the PKCS#1 PEM. A small test helper extracts the inner private-key
OCTET STRING from a PKCS#8 DER and re-encodes it under the `EC PRIVATE KEY`
label for the SEC1 case.

- `valid_payload_round_trips_three_blocks` - cert, key, and trimmed token round
  trip; `client_ca_pem` is `None`; `token.expose()` is the token.
- `payload_ceiling_is_one_mebibyte` - `LaunchMaterial::MAX_BYTES == 1_048_576`.
- `empty_input_is_rejected` - zero bytes.
- `truncated_length_prefix_is_rejected_for_each_block` - for each block, the
  payload ends 0-3 bytes into its length prefix.
- `truncated_body_is_rejected_for_each_block` - for each block, the payload
  ends one byte short of its declared body.
- `trailing_bytes_after_the_third_block_are_rejected` - a valid payload plus one
  byte.
- `zero_length_block_is_rejected_for_each_block` - each block replaced by an
  empty one, later blocks kept aligned.
- `oversized_length_prefix_is_rejected` - `0xFFFF_FFFF` and `MAX_BYTES + 1`
  with no body; both return promptly (no huge allocation).
- `length_exceeding_the_remaining_bytes_is_rejected` - a prefix of
  `MAX_BYTES` with no body.
- `malformed_certificate_pem_is_rejected` - the cert block is not PEM.
- `malformed_key_pem_is_rejected` - the key block is not PEM.
- `encrypted_private_key_is_rejected` - a valid PKCS#8 body under an
  `ENCRYPTED PRIVATE KEY` label.
- `mismatched_key_is_rejected` - the cert of one pair and the key of another.
- `leaf_first_chain_accepts_the_leaf_key` - cert = leaf A + leaf B, key = key A
  parses; the cert bytes are kept unchanged.
- `key_matching_a_non_leaf_certificate_is_rejected` - cert = leaf A + leaf B,
  key = key B.
- `pkcs1_key_is_accepted` - an RSA certificate and its `RSA PRIVATE KEY`.
- `sec1_key_is_accepted` - an EC certificate and its re-encoded
  `EC PRIVATE KEY`.
- `token_block_trims_ascii_whitespace` - `  token\r\n` stores `token`;
  `AuthToken::from_block` behaves the same.
- `token_block_with_an_interior_space_is_accepted` - `a b` is legal.
- `illegal_token_is_rejected` - a 0x80 byte, an interior CR, an interior NUL,
  an empty block, and a whitespace-only block.
- `parse_error_messages_contain_no_payload_bytes` - for a mismatched key and an
  illegal token, `to_string()` contains `launch material` and neither the token
  nor a key-body fragment.
- `read_reads_a_stream_to_eof` - a `Cursor` over a valid payload parses.
- `read_rejects_a_stream_over_the_cap` - a stream of `MAX_BYTES + 1` bytes.
- `parse_rejects_a_payload_over_the_cap` - a slice of `MAX_BYTES + 1` bytes.

### Rust sample end-to-end: `samples/rust-sample/tests/launch_material_channel.rs`

Spawns `env!("CARGO_BIN_EXE_rust-sidecar")` with
`FLEX_ODBC_SAMPLE_DATA` set to the repository `test-data` directory (the sample
loads the fixture per channel).

- `stdin_material_serves_a_token_authenticated_hello` - args
  `--launch-material-stdin --bind 127.0.0.1:0`; write the payload to the child's
  stdin, close it, read the `rust-sidecar: grpc listening on <addr>` stderr line
  within 5 s, connect over TLS with the payload's certificate as the trust root
  and `domain_name("localhost")`, send `hello` with
  `authorization: Bearer <token>`, and assert the reply's implementation is
  `rust-sidecar`; a second call with `Bearer wrong` is `Unauthenticated`.
- `bad_stdin_material_exits_nonzero_without_a_listener` - a mismatched-key
  payload; the child exits non-zero within 10 s, stderr contains
  `launch material`, contains neither the token nor a key-body fragment, and
  contains no listening line.
- `stdin_material_rejects_file_flags` - `--launch-material-stdin` plus
  `--tls-cert`, `--tls-key`, and `--token-file`; stdin is closed immediately;
  the child exits non-zero within 10 s and stderr contains the usage text and
  `cannot be combined`; no listening line.

### C#: `samples/csharp-sample/test/Server/LaunchMaterialTests.cs`

xunit; internals are visible to `Sidecar.Tests`; reuses `GrpcTestSupport` and
`TestPki`/`TestChainPki`.

- `ParseValidPayloadRoundTrips`, `ParseRejectsEmptyInput`,
  `ParseRejectsTruncatedLengthPrefixForEachBlock`,
  `ParseRejectsTruncatedBodyForEachBlock`, `ParseRejectsTrailingBytes`,
  `ParseRejectsZeroLengthBlockForEachBlock`,
  `ParseRejectsOversizedLengthPrefix` (`0xFFFF_FFFF`, `MaxBytes + 1`),
  `ParseRejectsLengthExceedingRemainingBytes`, `ParseRejectsMalformedPem`,
  `ParseRejectsEncryptedKey`, `ParseRejectsMismatchedKey`,
  `ParseAcceptsLeafFirstChain` (`TestChainPki.ServerChainPem` with its key),
  `ParseRejectsIllegalTokens` (0x80, CR, NUL, empty, whitespace-only),
  `ParseErrorsContainNoSecret`, `ParseTrimsTheToken`.
- `ParseAcceptsPkcs1AndSec1Keys` - `RSA.ExportRSAPrivateKeyPem` for a minted
  RSA certificate, and an ECDsa certificate with `ExportECPrivateKeyPem`.
- `ReadEnforcesTheCapAndReadsToEnd` - `MemoryStream` over a valid payload
  parses; `MaxBytes + 1` bytes throws.
- `DisposeZeroizesTheKeyBuffer` - the `KeyPem` array is all zero after
  `Dispose`.
- `OptionsAcceptTheBareFlagAndRejectFileFlags` - `GrpcOptions.Parse` with the
  flag succeeds with `LaunchMaterialStdin`, null cert/key/CA/token paths, and
  the default bind; each of the four file flags throws `GrpcUsageException`
  whose message names `--launch-material-stdin` and `cannot be combined`; a
  value after the bare flag is an unknown flag; `--bind` still parses.
- `ServerStartsFromStreamMaterialAndAcceptsOneTokenAuthenticatedHello` -
  `LaunchMaterial.Read(MemoryStream)` over the `TestPki` server cert/key and a
  launch token, `GrpcBoundServer.Bind` with a `TestSessionFactory`, one
  token-authenticated TLS `hello` succeeds, and an unauthenticated call is
  rejected.

### Java: `samples/java-sample/src/test/java/dev/flexconnect/odbc/server/LaunchMaterialTest.java`

JUnit 5; reuses `GrpcTestSupport`. Same cases and names in camelCase:
`parseValidPayloadRoundTrips`, `parseRejectsEmptyInput`,
`parseRejectsTruncatedLengthPrefixForEachBlock`,
`parseRejectsTruncatedBodyForEachBlock`, `parseRejectsTrailingBytes`,
`parseRejectsZeroLengthBlockForEachBlock`, `parseRejectsOversizedLengthPrefix`,
`parseRejectsLengthExceedingRemainingBytes`, `parseRejectsMalformedPem`,
`parseRejectsEncryptedKey`, `parseRejectsMismatchedKey`,
`parseAcceptsLeafFirstChain`,
`parseAcceptsPkcs1AndSec1Keys` (BouncyCastle `PrivateKeyInfo.parsePrivateKey()`
plus a small PEM writer for the inner DER), `parseTrimsTheToken`,
`parseRejectsIllegalTokens`, `parseErrorsContainNoSecret`,
`readEnforcesTheCapAndReadsToEnd`,
`closeZeroizesTheKeyBuffer`, `optionsAcceptTheBareFlagAndRejectFileFlags`, and
`serverStartsFromStreamMaterialAndAcceptsOneTokenAuthenticatedHello` over a
`ByteArrayInputStream`, one token-authenticated TLS `hello`, and an
unauthenticated rejection.

### Test prerequisites and commands

- `crates/flex-odbc-server/Cargo.toml` gains `rsa = "0.10"` and
  `rand = "0.10"` under `[dev-dependencies]` (test-only; `rcgen` under the
  workspace's ring backend cannot generate RSA keys, and the `rsa` 0.10 series
  is the line that resolves RUSTSEC-2023-0071). No production dependency is
  added for the parser beyond the key-match mechanism the coder chooses (the
  host's reference implementation uses `rustls`, a workspace dependency).
- `cargo test -q -p flex-odbc-server --test launch_material -- --test-threads=1`
- `cargo test -q -p flex-odbc-rust-sample --test launch_material_channel -- --test-threads=1`
- `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --filter FullyQualifiedName~LaunchMaterial`
- `mvn -f samples\java-sample\pom.xml test -Dtest=LaunchMaterialTest`
- The coder updates the existing in-source flag tests that the new `Options`
  shape breaks (`samples/rust-sample/src/grpc.rs`).

## Expected outcomes

| Case | Input | Result | Listener / process |
|---|---|---|---|
| Valid payload | cert, key, token | `Ok`; cert/key unchanged; token trimmed | none |
| Payload ceiling | `MAX_BYTES` const | `1_048_576` | none |
| Empty input | 0 bytes | error, `launch material`, no secret | none |
| Truncated prefix, each block | 0-3 prefix bytes | error | none |
| Truncated body, each block | body one byte short | error | none |
| Trailing bytes | valid + 1 byte | error | none |
| Zero-length block, each block | empty block | error | none |
| Oversized prefix | `0xFFFF_FFFF`, `MAX_BYTES + 1` | error, no huge allocation | none |
| Length over remaining | `MAX_BYTES` prefix, no body | error | none |
| Malformed cert/key PEM | not PEM | error | none |
| Encrypted key | `ENCRYPTED PRIVATE KEY` label | error | none |
| Mismatched key | cert A + key B | error | none |
| Leaf-first chain | leaf A + leaf B, key A | `Ok` | none |
| Key matches non-leaf | leaf A + leaf B, key B | error | none |
| PKCS#1 key | `RSA PRIVATE KEY` | `Ok` | none |
| SEC1 key | `EC PRIVATE KEY` | `Ok` | none |
| Token whitespace | `  token\r\n` | stores `token` | none |
| Interior space | `a b` | `Ok` | none |
| Illegal token | 0x80, CR, NUL, empty, spaces | error | none |
| Error redaction | mismatch, illegal token | message has no token/key bytes | none |
| `read` at EOF | valid stream | `Ok` | none |
| `read` over cap | `MAX_BYTES + 1` bytes | error | none |
| `parse` over cap | `MAX_BYTES + 1` bytes | error | none |
| Bare flag | `--launch-material-stdin` | parses; no cert/key/credential required | none |
| Bare flag + file flag | any of the four | usage error, `cannot be combined` | no listener |
| Bare flag + value | `--launch-material-stdin value` | unknown flag (usage) | none |
| Rust e2e valid | payload on stdin | `hello` succeeds; wrong token unauthenticated | listener on the printed port |
| Rust e2e bad | mismatched key | non-zero exit; no listening line; no secret | no listener |
| Rust e2e file flags | flag + file flags | non-zero exit; usage text | no listener |
| C#/Java parse cases | as above | same results, `GrpcConfigException` | none |
| C#/Java zeroize | `Dispose`/`close` | key buffer all zero | none |
| C#/Java server start | material over a memory stream | one token-authenticated `hello` succeeds | listener on port 0 |

## Docs the coder updates

- `samples/rust-sample/README.md`, `samples/csharp-sample/README.md`,
  `samples/java-sample/README.md`: the flag block and bullets in "Run the
  server" gain the bare `--launch-material-stdin`, the mutual exclusion, and
  the framed payload format (three blocks, 4-byte little-endian length, 1 MiB
  cap, token legality, stderr error with no listener).
- `docs/developer/sidecar-guide.md`: the server-command flag reference (the §11
  `--sidecar` bullets and the §13 "Honor the configured TLS listener" bullet)
  and the §10 launch example gain the same flag and payload summary, and state
  that the host still passes file flags until `7-launch-owned-material`.

## Conflicts / pending

- **Java key-match mechanism.** BouncyCastle is test-scope; the coder may
  promote it to a runtime dependency or implement a JDK-only parse. The
  behavior is frozen, not the mechanism.
- **Mutual-exclusion and parse-error message phrases** (`cannot be combined`,
  `launch material`) are frozen so the process-level tests can distinguish a
  usage error from a payload error and assert no secret without echoing one.
- **C#/Java server start** uses an in-memory stream; the OS-pipe path is
  covered by the Rust end-to-end process test. This is the contract's
  "MemoryStream or pipe" choice.
- **The Rust PKCS#1 fixture** needs a test-only RSA generator; `rcgen` under
  the workspace's ring backend cannot generate RSA keys. `rsa` is added as a
  dev-dependency only.
- No `docs/archive/deferred.md` entry: there is no reference or capture conflict, and
  no host behavior changes.
