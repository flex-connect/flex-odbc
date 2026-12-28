//! gRPC transport configuration: the endpoint grammar, host classification,
//! and the resolved client plan.
//!
//! The `TransportEndpoint` and the mandatory-TLS credential rule are validated
//! when the driver key is loaded. Reading TLS material and the bearer token
//! happens at `SQLAllocHandle(ENV)` (ADR 0008 §10).

use std::fmt;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustls_pki_types::CertificateDer;
use sha2::{Digest, Sha256};

use crate::error::ConfigError;

/// A per-child server-certificate pin: SHA-256 of the leaf SPKI, plus the
/// verifier's mismatch record. `Clone` shares the record.
///
/// The launch TLS plan accepts a handshake only when the presented leaf's SPKI
/// hash equals the pin (ADR 0021 decision 9). A different leaf records a
/// mismatch on every clone, so the launcher can treat it as a failed attempt.
#[derive(Clone, Debug)]
pub(crate) struct LaunchPin {
    spki_sha256: [u8; 32],
    mismatch: Arc<AtomicBool>,
}

impl LaunchPin {
    pub(crate) fn new(spki_sha256: [u8; 32]) -> Self {
        Self {
            spki_sha256,
            mismatch: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn spki_sha256(&self) -> [u8; 32] {
        self.spki_sha256
    }

    /// Whether the presented leaf's SPKI SHA-256 equals the pin. A different
    /// leaf records a mismatch.
    pub(crate) fn accepts_leaf(&self, leaf: &CertificateDer<'_>) -> bool {
        let matches = leaf_spki_sha256(leaf) == Some(self.spki_sha256());
        if !matches {
            self.mismatch.store(true, Ordering::SeqCst);
        }
        matches
    }

    /// Whether any presented leaf has failed the pin since the mint.
    pub(crate) fn recorded_mismatch(&self) -> bool {
        self.mismatch.load(Ordering::SeqCst)
    }
}

impl PartialEq for LaunchPin {
    fn eq(&self, other: &Self) -> bool {
        self.spki_sha256 == other.spki_sha256
    }
}

impl Eq for LaunchPin {}

/// SHA-256 over a certificate's DER SubjectPublicKeyInfo.
fn leaf_spki_sha256(leaf: &CertificateDer<'_>) -> Option<[u8; 32]> {
    let parsed = rustls::server::ParsedCertificate::try_from(leaf).ok()?;
    let digest = Sha256::digest(parsed.subject_public_key_info());
    let mut pin = [0_u8; 32];
    pin.copy_from_slice(&digest);
    Some(pin)
}

/// A parsed `transport.endpoint`: `https://host[:port]` with a mandatory
/// scheme, no userinfo, path, query, or fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportEndpoint {
    /// Always `https`; the scheme is matched case-insensitively.
    pub scheme: String,
    pub host: EndpointHost,
    /// The explicit port, or 443 when omitted.
    pub port: u16,
}

/// The host half of a `transport.endpoint`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointHost {
    /// An IPv4 or bracketed IPv6 literal.
    Ip(IpAddr),
    /// A DNS name, including `localhost`.
    Name(String),
}

impl TransportEndpoint {
    /// Parse and validate `scheme://host[:port]`.
    ///
    /// The grammar is validated without I/O: an invalid endpoint is `IM001`
    /// before any resolution or channel construction.
    pub fn parse(value: &str) -> Result<Self, ConfigError> {
        let invalid = |reason: &'static str| ConfigError::InvalidEndpoint {
            value: value.to_owned(),
            reason,
        };

        let (scheme, rest) = value
            .split_once("://")
            .ok_or_else(|| invalid("expected the form https://host[:port]"))?;
        if !scheme.eq_ignore_ascii_case("https") {
            return Err(invalid("only the https scheme is accepted"));
        }
        if rest.contains('@') {
            return Err(invalid("userinfo is not accepted"));
        }
        if rest.contains('?') || rest.contains('#') {
            return Err(invalid("a query or fragment is not accepted"));
        }

        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, path),
            None => (rest, ""),
        };
        if !path.is_empty() {
            return Err(invalid("a path is not accepted"));
        }
        if authority.is_empty() {
            return Err(invalid("the host is empty"));
        }

        let (host, port) =
            parse_authority(authority).map_err(|reason| ConfigError::InvalidEndpoint {
                value: value.to_owned(),
                reason,
            })?;

        Ok(Self {
            scheme: "https".to_owned(),
            host,
            port,
        })
    }
}

/// Split `host[:port]` and classify the host.
fn parse_authority(authority: &str) -> Result<(EndpointHost, u16), &'static str> {
    let (raw_host, raw_port, bracketed) = if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest
            .split_once(']')
            .ok_or("an IPv6 literal must be bracketed")?;
        let port = match after {
            "" => None,
            _ => Some(
                after
                    .strip_prefix(':')
                    .ok_or("unexpected characters after the bracketed host")?,
            ),
        };
        (inside, port, true)
    } else if authority.matches(':').count() > 1 {
        return Err("an IPv6 literal must be bracketed");
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port), false),
            None => (authority, None, false),
        }
    };

    if raw_host.is_empty() {
        return Err("the host is empty");
    }

    let host = match raw_host.parse::<IpAddr>() {
        Ok(IpAddr::V6(ip)) => {
            reject_unspecified_or_multicast(IpAddr::V6(ip))?;
            EndpointHost::Ip(IpAddr::V6(ip))
        }
        Ok(_) if bracketed => return Err("a bracketed host must be an IPv6 literal"),
        Ok(ip) => {
            reject_unspecified_or_multicast(ip)?;
            EndpointHost::Ip(ip)
        }
        Err(_) => {
            if bracketed {
                return Err("a bracketed host must be an IPv6 literal");
            }
            if raw_host
                .chars()
                .any(|ch| ch.is_ascii_whitespace() || ch.is_ascii_control())
            {
                return Err("the host contains invalid characters");
            }
            EndpointHost::Name(raw_host.to_owned())
        }
    };

    let port = match raw_port {
        None => 443,
        Some(port) => {
            let port = port
                .parse::<u16>()
                .map_err(|_| "the port must be 1..=65535")?;
            if port == 0 {
                return Err("the port must be 1..=65535");
            }
            port
        }
    };

    Ok((host, port))
}

/// Reject addresses that cannot name a server.
fn reject_unspecified_or_multicast(ip: IpAddr) -> Result<(), &'static str> {
    match ip {
        IpAddr::V4(ip) if ip.is_unspecified() => Err("the unspecified address is not accepted"),
        IpAddr::V4(ip) if ip.is_multicast() => Err("a multicast address is not accepted"),
        IpAddr::V6(ip) if ip.is_unspecified() => Err("the unspecified address is not accepted"),
        IpAddr::V6(ip) if ip.is_multicast() => Err("a multicast address is not accepted"),
        _ => Ok(()),
    }
}

impl fmt::Display for TransportEndpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "https://{}", self.host)?;
        if self.port != 443 {
            write!(formatter, ":{}", self.port)?;
        }
        Ok(())
    }
}

impl fmt::Display for EndpointHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ip(IpAddr::V6(ip)) => write!(formatter, "[{ip}]"),
            Self::Ip(ip) => write!(formatter, "{ip}"),
            Self::Name(name) => write!(formatter, "{name}"),
        }
    }
}

/// The address rule applied to an endpoint host at allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    /// Whether the endpoint selects the loopback credential rule.
    pub loopback: bool,
    /// The exact address to connect to, when the host was pinned by
    /// resolution.
    pub pinned: Option<IpAddr>,
}

/// Whether `ip` is a loopback address: IPv4 `127.0.0.0/8` or IPv6 `::1`.
pub fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback(),
        IpAddr::V6(ip) => ip == Ipv6Addr::LOCALHOST,
    }
}

/// Classify a host against its resolved address set.
///
/// An IP literal is loopback when it is `127.0.0.0/8` or `::1`. `localhost` is
/// loopback only when it resolves to at least one address and every address is
/// loopback; one non-loopback address makes it remote. Any other name is
/// remote. A loopback `localhost` is pinned to its first resolved address so a
/// later DNS change cannot move the channel.
pub fn classify(host: &EndpointHost, resolved: &[IpAddr]) -> Classification {
    match host {
        EndpointHost::Ip(ip) => Classification {
            loopback: is_loopback(*ip),
            pinned: Some(*ip),
        },
        EndpointHost::Name(name) if name.eq_ignore_ascii_case("localhost") => {
            if resolved.is_empty() {
                return Classification {
                    loopback: false,
                    pinned: None,
                };
            }
            if resolved.iter().all(|ip| is_loopback(*ip)) {
                Classification {
                    loopback: true,
                    pinned: resolved.first().copied(),
                }
            } else {
                Classification {
                    loopback: false,
                    pinned: None,
                }
            }
        }
        EndpointHost::Name(_) => Classification {
            loopback: false,
            pinned: None,
        },
    }
}

pub(crate) use plan::LaunchPlan;
pub use plan::{GrpcClientPlan, build_grpc_client_plan};

/// Validate the mandatory-TLS credential rule without reading any material.
///
/// Every endpoint, remote or loopback, accepts a client certificate pair, a
/// bearer token, or both, and requires at least one. A half identity and a bad
/// server name are defects too. `configured` is the endpoint text as the
/// application wrote it, so the diagnostic echoes it unchanged.
/// `SQLAllocHandle(ENV)` repeats the checks while resolving the material.
pub(crate) fn validate_credentials(
    endpoint: &TransportEndpoint,
    configured: &str,
    auth: &crate::config::GrpcAuthKeys,
) -> Result<(), ConfigError> {
    if auth.cert.is_some() != auth.key.is_some() {
        return Err(ConfigError::IncompleteTlsIdentity);
    }
    if let Some(name) = auth.server_name.as_deref() {
        plan::validate_server_name(name)?;
    }
    plan::classify_endpoint(endpoint)?;
    let has_mtls = auth.cert.is_some() && auth.key.is_some();
    if !has_mtls && auth.token_file.is_none() {
        return Err(ConfigError::CredentialRequired {
            endpoint: configured.to_owned(),
        });
    }
    Ok(())
}

mod plan {
    use std::net::ToSocketAddrs;
    use std::path::{Path, PathBuf};

    use rustls_pki_types::pem::PemObject;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer};
    use zeroize::Zeroizing;

    use crate::config::{
        DriverConfig, GrpcAuthKeys, PROPERTY_TRANSPORT_ENDPOINT, PROPERTY_TRANSPORT_TOKEN_FILE,
    };
    use crate::error::ConfigError;
    use crate::launcher::LaunchKey;
    use crate::secret::Secret;
    use std::time::Duration;

    use super::{EndpointHost, LaunchPin, TransportEndpoint, classify};

    /// The resolved client material for one gRPC environment.
    ///
    /// It contains no tonic types: the transport turns it into a TLS config and
    /// a channel. Every byte of trust material and the token are [`Secret`].
    #[derive(Debug, Clone)]
    pub struct GrpcClientPlan {
        /// The host placed in the endpoint URI: an IP literal, or a DNS name the
        /// channel resolves.
        pub(crate) uri_host: String,
        pub(crate) port: u16,
        /// The name used for certificate verification and SNI.
        pub(crate) server_name: String,
        /// Which credential rule selected the material. Kept on the plan so
        /// the resolved classification and its material stay together.
        #[allow(dead_code)]
        pub(crate) loopback: bool,
        pub(crate) cert_pem: Option<Secret<Vec<u8>>>,
        pub(crate) key_pem: Option<Secret<Vec<u8>>>,
        pub(crate) token: Option<Secret<String>>,
        /// The key or source that selected `token`, for a diagnostic that must
        /// not echo the value.
        pub(crate) token_property: Option<&'static str>,
        /// The host idle close interval; `None` disables it.
        pub(crate) idle_timeout: Option<std::time::Duration>,
        /// The transport-liveness backstop for one call (`TransportMaxCallMs`).
        pub(crate) max_call: std::time::Duration,
        /// The launch child's server-certificate pin; `None` outside a launch
        /// dial.
        pub(crate) pin: Option<LaunchPin>,
        /// Host-launched process values; `None` is operator-started mode.
        pub(crate) launch: Option<LaunchPlan>,
    }

    impl GrpcClientPlan {
        /// The base launch plan carries the placeholder loopback address
        /// (`127.0.0.1:0`) and no dial credential; the launcher clones it per
        /// dial with the port it chose and the material minted for that child.
        pub(crate) fn for_launch_dial(
            &self,
            port: u16,
            token: Secret<String>,
            pin: LaunchPin,
        ) -> GrpcClientPlan {
            let mut plan = self.clone();
            plan.uri_host = "127.0.0.1".to_owned();
            plan.port = port;
            plan.token = Some(token);
            plan.pin = Some(pin);
            plan
        }
    }

    /// The process-lifecycle values of a host-launched sidecar (ADR 0021).
    #[derive(Debug, Clone)]
    pub(crate) struct LaunchPlan {
        /// The process-wide launcher key: the driver key only.
        pub key: LaunchKey,
        /// Absolute path of the sidecar executable.
        pub executable: PathBuf,
        /// Verbatim argument text appended after the executable.
        pub args: Option<String>,
        /// Readiness deadline; `None` (the value `0`) disables it.
        pub launch_timeout: Option<Duration>,
        /// Idle-stop grace; `None` (the value `0`) disables it.
        pub idle_timeout: Option<Duration>,
        /// Optional SHA-256 pin of the launch executable.
        pub sha256: Option<[u8; 32]>,
    }

    /// Resolve the endpoint classification, credentials, and material.
    ///
    /// Launch mode branches before the endpoint is classified: the host
    /// derives `127.0.0.1:<chosen port>` and mints its own material, so the
    /// configured transport values are never touched and no operator
    /// credential is validated.
    pub fn build_grpc_client_plan(
        config: &DriverConfig,
        base: &Path,
    ) -> Result<GrpcClientPlan, ConfigError> {
        let auth = &config.grpc_auth;

        if let Some(executable) = config.sidecar_launch_executable.as_ref() {
            return Ok(GrpcClientPlan {
                uri_host: "127.0.0.1".to_owned(),
                port: 0,
                server_name: "127.0.0.1".to_owned(),
                loopback: true,
                cert_pem: None,
                key_pem: None,
                token: None,
                token_property: None,
                idle_timeout: None,
                max_call: config.transport_max_call,
                pin: None,
                launch: Some(LaunchPlan {
                    key: LaunchKey {
                        driver: config.driver_key.clone(),
                    },
                    executable: executable.clone(),
                    args: config.sidecar_launch_args.clone(),
                    launch_timeout: config.sidecar_launch_timeout,
                    idle_timeout: config.sidecar_idle_timeout,
                    sha256: config.sidecar_launch_sha256,
                }),
            });
        }

        let endpoint =
            config
                .transport_endpoint
                .as_ref()
                .ok_or(ConfigError::MissingRegistryValue {
                    property: PROPERTY_TRANSPORT_ENDPOINT,
                    key: config.driver_key.clone(),
                })?;

        let (classification, default_server_name) = classify_endpoint(endpoint)?;
        let uri_host = classification
            .pinned
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| match &endpoint.host {
                EndpointHost::Ip(ip) => ip.to_string(),
                EndpointHost::Name(name) => name.clone(),
            });

        let server_name = match auth.server_name.as_deref() {
            Some(name) => {
                validate_server_name(name)?;
                name.to_owned()
            }
            None => default_server_name,
        };

        if auth.cert.is_some() != auth.key.is_some() {
            return Err(ConfigError::IncompleteTlsIdentity);
        }
        let has_mtls = auth.cert.is_some() && auth.key.is_some();
        // Every endpoint, remote or loopback, accepts a client certificate
        // pair, a bearer token, or both, and requires at least one.
        if !has_mtls && auth.token_file.is_none() {
            return Err(ConfigError::CredentialRequired {
                endpoint: endpoint.to_string(),
            });
        }

        let material = read_client_material(auth, base)?;
        Ok(GrpcClientPlan {
            uri_host,
            port: endpoint.port,
            server_name,
            loopback: classification.loopback,
            cert_pem: material.cert_pem,
            key_pem: material.key_pem,
            token: material.token,
            token_property: material.token_property,
            idle_timeout: config.transport_idle_timeout,
            max_call: config.transport_max_call,
            pin: None,
            launch: None,
        })
    }

    /// The client material read from the configured paths.
    struct ClientMaterial {
        cert_pem: Option<Secret<Vec<u8>>>,
        key_pem: Option<Secret<Vec<u8>>>,
        token: Option<Secret<String>>,
        token_property: Option<&'static str>,
    }

    /// Read the operator-started PEM/token material and validate a client
    /// certificate pair. Launch mode mints its own material and reads nothing
    /// here.
    fn read_client_material(
        auth: &GrpcAuthKeys,
        base: &Path,
    ) -> Result<ClientMaterial, ConfigError> {
        let cert_path = auth.cert.as_ref().map(|path| resolve_path(base, path));
        let key_path = auth.key.as_ref().map(|path| resolve_path(base, path));
        let cert_pem = match &cert_path {
            Some(path) => Some(read_pem_certs(path)?),
            None => None,
        };
        let key_pem = match &key_path {
            Some(path) => Some(read_pem_key(path)?),
            None => None,
        };
        if let (Some(cert_pem), Some(key_pem), Some(cert_path), Some(key_path)) =
            (&cert_pem, &key_pem, &cert_path, &key_path)
        {
            validate_identity_pair(cert_pem.expose(), key_pem.expose(), cert_path, key_path)?;
        }
        let token = match &auth.token_file {
            Some(path) => Some(read_token_file(&resolve_path(base, path))?),
            None => None,
        };
        let token_property = auth
            .token_file
            .as_ref()
            .map(|_| PROPERTY_TRANSPORT_TOKEN_FILE);
        Ok(ClientMaterial {
            cert_pem,
            key_pem,
            token,
            token_property,
        })
    }

    /// Resolve the endpoint and return its classification plus the default
    /// verification name.
    pub(super) fn classify_endpoint(
        endpoint: &TransportEndpoint,
    ) -> Result<(super::Classification, String), ConfigError> {
        match &endpoint.host {
            EndpointHost::Ip(ip) => Ok((
                super::Classification {
                    loopback: super::is_loopback(*ip),
                    pinned: Some(*ip),
                },
                ip.to_string(),
            )),
            EndpointHost::Name(name) if name.eq_ignore_ascii_case("localhost") => {
                let resolved = resolve_localhost(name, endpoint.port)?;
                let classification = classify(&endpoint.host, &resolved);
                if classification.loopback {
                    Ok((classification, "localhost".to_owned()))
                } else {
                    // A mixed answer selects the remote rule, and the channel
                    // connects by name as for any other remote endpoint.
                    Ok((
                        super::Classification {
                            loopback: false,
                            pinned: None,
                        },
                        name.clone(),
                    ))
                }
            }
            EndpointHost::Name(name) => Ok((
                super::Classification {
                    loopback: false,
                    pinned: None,
                },
                name.clone(),
            )),
        }
    }

    fn resolve_localhost(name: &str, port: u16) -> Result<Vec<std::net::IpAddr>, ConfigError> {
        let mut addresses =
            (name, port)
                .to_socket_addrs()
                .map_err(|_| ConfigError::EndpointResolution {
                    host: name.to_owned(),
                })?;
        let resolved: Vec<std::net::IpAddr> =
            addresses.by_ref().map(|address| address.ip()).collect();
        if resolved.is_empty() {
            return Err(ConfigError::EndpointResolution {
                host: name.to_owned(),
            });
        }
        Ok(resolved)
    }

    fn resolve_path(base: &Path, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_owned()
        } else {
            base.join(path)
        }
    }

    /// Maximum size of a bearer token file (`TransportTokenFile`).
    pub(super) const MAX_TOKEN_FILE_BYTES: u64 = 64 * 1024;
    /// Maximum size of a PEM certificate or private-key file.
    pub(super) const MAX_PEM_FILE_BYTES: u64 = 1024 * 1024;

    pub(super) fn read_material(path: &Path) -> Result<Zeroizing<Vec<u8>>, ConfigError> {
        read_material_capped(path, MAX_PEM_FILE_BYTES)
    }

    /// Read a material file only when its metadata length is at or below
    /// `max_bytes`. A file strictly over the cap is rejected before any read.
    pub(super) fn read_material_capped(
        path: &Path,
        max_bytes: u64,
    ) -> Result<Zeroizing<Vec<u8>>, ConfigError> {
        let unreadable = |source: std::io::Error| ConfigError::UnreadableMaterial {
            path: path.to_owned(),
            source,
        };
        let metadata = std::fs::metadata(path).map_err(&unreadable)?;
        if metadata.len() > max_bytes {
            return Err(unreadable(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "material file is {} bytes, exceeding the {} byte cap",
                    metadata.len(),
                    max_bytes
                ),
            )));
        }
        std::fs::read(path).map(Zeroizing::new).map_err(unreadable)
    }

    fn read_pem_certs(path: &Path) -> Result<Secret<Vec<u8>>, ConfigError> {
        let bytes = read_material(path)?;
        if bytes.is_empty() {
            return Err(ConfigError::EmptyMaterialFile {
                path: path.to_owned(),
            });
        }
        let mut found = false;
        for certificate in CertificateDer::pem_slice_iter(&bytes[..]) {
            certificate.map_err(|_| ConfigError::InvalidTlsMaterial {
                path: path.to_owned(),
            })?;
            found = true;
        }
        if !found {
            return Err(ConfigError::InvalidTlsMaterial {
                path: path.to_owned(),
            });
        }
        Ok(Secret::new(bytes.to_vec()))
    }

    fn read_pem_key(path: &Path) -> Result<Secret<Vec<u8>>, ConfigError> {
        let bytes = read_material(path)?;
        if bytes.is_empty() {
            return Err(ConfigError::EmptyMaterialFile {
                path: path.to_owned(),
            });
        }
        match PrivateKeyDer::from_pem_slice(&bytes[..]) {
            Ok(_) => Ok(Secret::new(bytes.to_vec())),
            _ => Err(ConfigError::InvalidTlsMaterial {
                path: path.to_owned(),
            }),
        }
    }

    /// Check that the leaf certificate and the private key form a pair.
    ///
    /// The leaf is the first certificate in the client chain, which is
    /// leaf-first. The key is loaded through the ring provider the transport
    /// uses, and the certificate's SubjectPublicKeyInfo is compared with the
    /// signing key's public key. Both sides of the comparison are held in
    /// memory and no network I/O is performed.
    fn validate_identity_pair(
        cert_pem: &[u8],
        key_pem: &[u8],
        cert_path: &Path,
        key_path: &Path,
    ) -> Result<(), ConfigError> {
        let invalid_cert = || ConfigError::InvalidTlsMaterial {
            path: cert_path.to_owned(),
        };
        let invalid_key = || ConfigError::InvalidTlsMaterial {
            path: key_path.to_owned(),
        };
        let leaf = match CertificateDer::pem_slice_iter(cert_pem).next() {
            Some(Ok(leaf)) => leaf,
            _ => return Err(invalid_cert()),
        };
        let leaf =
            rustls::server::ParsedCertificate::try_from(&leaf).map_err(|_| invalid_cert())?;

        let key = match PrivateKeyDer::from_pem_slice(key_pem) {
            Ok(key) => key,
            _ => return Err(invalid_key()),
        };
        let signing =
            rustls::crypto::ring::sign::any_supported_type(&key).map_err(|_| invalid_key())?;
        let public = signing.public_key().ok_or_else(invalid_key)?;

        if leaf.subject_public_key_info().as_ref() != public.as_ref() {
            return Err(ConfigError::TlsIdentityMismatch {
                cert: cert_path.to_owned(),
                key: key_path.to_owned(),
            });
        }
        Ok(())
    }

    fn read_token_file(path: &Path) -> Result<Secret<String>, ConfigError> {
        let bytes = read_material_capped(path, MAX_TOKEN_FILE_BYTES)?;
        let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
        let line = trim_ascii(line);
        if line.is_empty() {
            return Err(ConfigError::EmptyTokenFile {
                path: path.to_owned(),
            });
        }
        let token = std::str::from_utf8(line).map_err(|_| ConfigError::InvalidTokenValue {
            property: PROPERTY_TRANSPORT_TOKEN_FILE,
        })?;
        validate_token(token, PROPERTY_TRANSPORT_TOKEN_FILE)?;
        Ok(Secret::new(token.to_owned()))
    }

    fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
        while let Some((first, rest)) = bytes.split_first() {
            if !first.is_ascii_whitespace() {
                break;
            }
            bytes = rest;
        }
        while let Some((last, rest)) = bytes.split_last() {
            if !last.is_ascii_whitespace() {
                break;
            }
            bytes = rest;
        }
        bytes
    }

    /// A token is a legal gRPC metadata value: non-empty, visible ASCII, or
    /// horizontal tab.
    fn validate_token(value: &str, property: &'static str) -> Result<(), ConfigError> {
        if value.is_empty()
            || value
                .bytes()
                .any(|byte| byte != b'\t' && !(0x20..=0x7e).contains(&byte))
        {
            return Err(ConfigError::InvalidTokenValue { property });
        }
        Ok(())
    }

    /// A server-name override is an IP literal or a valid DNS name.
    pub(super) fn validate_server_name(value: &str) -> Result<(), ConfigError> {
        let invalid = || ConfigError::InvalidServerName {
            value: value.to_owned(),
        };
        if value.is_empty() {
            return Err(invalid());
        }
        if value.parse::<std::net::IpAddr>().is_ok() {
            return Ok(());
        }
        let name = value.strip_suffix('.').unwrap_or(value);
        if name.is_empty() || name.len() > 253 {
            return Err(invalid());
        }
        for label in name.split('.') {
            let bytes = label.as_bytes();
            if bytes.is_empty() || bytes.len() > 63 {
                return Err(invalid());
            }
            if !bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            {
                return Err(invalid());
            }
            if bytes.first() == Some(&b'-') || bytes.last() == Some(&b'-') {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn parse(value: &str) -> TransportEndpoint {
        TransportEndpoint::parse(value).unwrap_or_else(|error| panic!("parse {value}: {error}"))
    }

    #[test]
    fn grpc_endpoint_grammar_accepts_valid_forms() {
        let host = parse("https://host");
        assert_eq!(host.scheme, "https");
        assert_eq!(host.host, EndpointHost::Name("host".to_owned()));
        assert_eq!(host.port, 443);

        assert_eq!(parse("https://host:8443").port, 8443);
        assert_eq!(
            parse("https://127.0.0.1:1").host,
            EndpointHost::Ip(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)))
        );
        assert_eq!(
            parse("https://[::1]:443").host,
            EndpointHost::Ip(IpAddr::V6(Ipv6Addr::LOCALHOST))
        );

        let trailing = parse("https://host/");
        assert_eq!(trailing, parse("https://host"));
        assert_eq!(trailing.to_string(), "https://host");

        assert_eq!(parse("HTTPS://Host:9").scheme, "https");
        assert_eq!(parse("https://[::1]").port, 443);
    }

    #[test]
    fn grpc_endpoint_grammar_rejects_invalid_forms() {
        for value in [
            "grpc://host",
            "http://host",
            "host:443",
            "https://user@host",
            "https://host/path",
            "https://host?query",
            "https://host#fragment",
            "https://",
            "https://host:0",
            "https://host:65536",
            "https://host:not-a-port",
            "https://host:",
            "https://0.0.0.0",
            "https://[::]",
            "https://224.0.0.1",
            "https://[ff02::1]",
            "https://::1",
            "https://[127.0.0.1]",
        ] {
            let error = TransportEndpoint::parse(value).expect_err(value);
            assert_eq!(error.sql_state(), "IM001", "{value}: {error}");
        }
    }

    #[test]
    fn classify_localhost_requires_exclusively_loopback_addresses() {
        let localhost = EndpointHost::Name("localhost".to_owned());
        let v4 = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
        let public = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

        let classification = classify(&localhost, &[v4, v6]);
        assert!(classification.loopback);
        assert_eq!(classification.pinned, Some(v4));

        assert!(!classify(&localhost, &[v4, public]).loopback);
        assert!(!classify(&localhost, &[public]).loopback);
        assert!(!classify(&localhost, &[]).loopback);

        let loopback_v4 = EndpointHost::Ip(IpAddr::V4(Ipv4Addr::new(127, 4, 5, 6)));
        assert!(classify(&loopback_v4, &[]).loopback);
        let loopback_v6 = EndpointHost::Ip(v6);
        assert!(classify(&loopback_v6, &[]).loopback);
        let public_host = EndpointHost::Ip(public);
        assert!(!classify(&public_host, &[]).loopback);

        let other = EndpointHost::Name("example.com".to_owned());
        assert!(!classify(&other, &[v4]).loopback);
    }

    mod material {
        use super::*;
        use std::path::{Path, PathBuf};

        use crate::config::{DriverConfig, GrpcAuthKeys};
        use crate::test_certs::TlsIdentity;

        fn grpc_config(endpoint: &str, auth: GrpcAuthKeys) -> DriverConfig {
            DriverConfig::test_grpc(endpoint, auth)
        }

        fn write(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
            let path = dir.join(name);
            std::fs::write(&path, contents).expect("write material");
            path
        }

        fn write_identity(dir: &Path, identity: &TlsIdentity) {
            write(dir, "client.pem", identity.client_cert.as_bytes());
            write(dir, "client.key", identity.client_key.as_bytes());
        }

        fn assert_im001(error: &ConfigError) {
            assert_eq!(error.sql_state(), "IM001", "{error}");
        }

        #[test]
        fn read_material_returns_a_zeroizing_buffer() {
            let temp = tempfile::tempdir().expect("tempdir");
            let path = write(temp.path(), "material.pem", b"material-sentinel");
            let bytes: zeroize::Zeroizing<Vec<u8>> =
                super::super::plan::read_material(&path).expect("read material");
            assert_eq!(bytes.as_slice(), b"material-sentinel");
        }

        #[test]
        fn loopback_requires_a_credential() {
            let temp = tempfile::tempdir().expect("tempdir");
            let config = grpc_config("https://127.0.0.1:9", GrpcAuthKeys::default());
            let error = config
                .grpc_client_plan(temp.path())
                .expect_err("anonymous loopback");
            assert!(matches!(error, ConfigError::CredentialRequired { .. }));
            let message = error.to_string();
            assert!(
                message
                    .starts_with("the endpoint https://127.0.0.1:9 requires a client certificate"),
                "{message}"
            );
            assert!(message.contains("TransportTokenFile"), "{message}");
            assert_im001(&error);
        }

        #[test]
        fn remote_accepts_a_token_only() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token = write(temp.path(), "token", b"remote-token\n");
            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    token_file: Some(token),
                    ..GrpcAuthKeys::default()
                },
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("a remote token is one accepted credential");
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "remote-token"
            );
            assert!(plan.cert_pem.is_none());
            assert!(plan.key_pem.is_none());
            assert!(plan.pin.is_none());
        }

        #[test]
        fn remote_accepts_a_certificate_only() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let config = identity_config(
                temp.path().join("client.pem"),
                temp.path().join("client.key"),
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("a remote certificate pair is one accepted credential");
            assert!(plan.cert_pem.is_some());
            assert!(plan.key_pem.is_some());
            assert!(plan.token.is_none());
        }

        #[test]
        fn remote_requires_at_least_one_credential() {
            let temp = tempfile::tempdir().expect("tempdir");
            let error = grpc_config("https://example.com", GrpcAuthKeys::default())
                .grpc_client_plan(temp.path())
                .expect_err("remote without a credential");
            assert!(matches!(error, ConfigError::CredentialRequired { .. }));
            assert_im001(&error);
        }

        #[test]
        fn launch_plan_has_no_client_identity_or_transport_idle_timeout() {
            let temp = tempfile::tempdir().expect("tempdir");
            // Every value names a path that does not exist: launch mode never
            // reads them.
            let config = DriverConfig::test_launch(
                temp.path().join("sidecar.exe"),
                GrpcAuthKeys {
                    cert: Some(temp.path().join("missing.pem")),
                    key: Some(temp.path().join("missing.key")),
                    server_name: Some("not a valid name!".to_owned()),
                    token_file: Some(temp.path().join("missing-token")),
                },
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("the launch plan reads no transport material");
            assert!(plan.launch.is_some());
            assert!(plan.cert_pem.is_none());
            assert!(plan.key_pem.is_none());
            assert!(plan.token.is_none());
            assert!(plan.pin.is_none(), "the pin exists only on a dial");
            assert!(
                plan.idle_timeout.is_none(),
                "the transport idle close is unread in launch mode"
            );
            assert_eq!(plan.server_name, "127.0.0.1");
        }

        #[test]
        fn launch_dial_plan_carries_the_token_and_pin() {
            let temp = tempfile::tempdir().expect("tempdir");
            let config =
                DriverConfig::test_launch(temp.path().join("sidecar.exe"), GrpcAuthKeys::default());
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("the launch plan");
            let pin = LaunchPin::new([3_u8; 32]);
            let dial = plan.for_launch_dial(
                4321,
                crate::secret::Secret::new("dial-token".to_owned()),
                pin.clone(),
            );
            assert_eq!(dial.uri_host, "127.0.0.1");
            assert_eq!(dial.port, 4321);
            assert_eq!(
                dial.token.as_ref().expect("token").expose().as_str(),
                "dial-token"
            );
            assert_eq!(dial.pin, Some(pin));
            assert!(dial.cert_pem.is_none());
            assert!(dial.key_pem.is_none());
            assert!(dial.idle_timeout.is_none());
        }

        #[test]
        fn operator_plan_has_no_launch_pin() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token = write(temp.path(), "token", b"operator-token\n");
            let config = grpc_config(
                "https://127.0.0.1:9",
                GrpcAuthKeys {
                    token_file: Some(token),
                    ..GrpcAuthKeys::default()
                },
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("operator-started plan");
            assert!(plan.launch.is_none());
            assert!(plan.pin.is_none());
        }

        #[test]
        fn token_file_first_line_is_ascii_trimmed() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token = write(temp.path(), "token", b" \t token-123 \r\nsecond line\n");
            let config = grpc_config(
                "https://127.0.0.1:9",
                GrpcAuthKeys {
                    token_file: Some(token),
                    ..GrpcAuthKeys::default()
                },
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("token file plan");
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "token-123"
            );
        }

        #[test]
        fn relative_material_paths_resolve_against_the_base_directory() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let _ = write(temp.path(), "token", b"relative-token\n");

            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    cert: Some(PathBuf::from("client.pem")),
                    key: Some(PathBuf::from("client.key")),
                    token_file: Some(PathBuf::from("token")),
                    ..GrpcAuthKeys::default()
                },
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("relative paths resolve against the base directory");
            assert!(plan.cert_pem.is_some());
            assert!(plan.key_pem.is_some());
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "relative-token"
            );
        }

        #[test]
        fn malformed_pem_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let bad = write(temp.path(), "bad.pem", b"not a pem file");

            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    cert: Some(bad),
                    key: Some(temp.path().join("client.key")),
                    ..GrpcAuthKeys::default()
                },
            );
            let error = config
                .grpc_client_plan(temp.path())
                .expect_err("malformed certificate");
            assert!(matches!(error, ConfigError::InvalidTlsMaterial { .. }));
            let message = error.to_string();
            assert!(message.contains("bad.pem"), "{message}");
            assert!(!message.contains("not a pem file"), "{message}");
            assert_im001(&error);
        }

        #[test]
        fn empty_material_file_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let empty = write(temp.path(), "empty.pem", b"");

            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    cert: Some(empty),
                    key: Some(temp.path().join("client.key")),
                    ..GrpcAuthKeys::default()
                },
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::EmptyMaterialFile { .. })
            ));
        }

        fn identity_config(cert: PathBuf, key: PathBuf) -> DriverConfig {
            grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    cert: Some(cert),
                    key: Some(key),
                    ..GrpcAuthKeys::default()
                },
            )
        }

        #[test]
        fn mismatched_certificate_and_key_are_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let cert_identity = TlsIdentity::generate();
            let key_identity = TlsIdentity::generate();
            let cert = write(
                temp.path(),
                "client.pem",
                cert_identity.client_cert.as_bytes(),
            );
            let key = write(
                temp.path(),
                "client.key",
                key_identity.client_key.as_bytes(),
            );

            let error = identity_config(cert.clone(), key.clone())
                .grpc_client_plan(temp.path())
                .expect_err("mismatched pair");
            assert!(matches!(&error, ConfigError::TlsIdentityMismatch { .. }));
            let message = error.to_string();
            assert!(message.contains(&cert.display().to_string()), "{message}");
            assert!(message.contains(&key.display().to_string()), "{message}");
            assert!(!message.contains("BEGIN"), "{message}");
            assert!(
                !message.contains(cert_identity.client_cert.as_str()),
                "{message}"
            );
            assert!(
                !message.contains(key_identity.client_key.as_str()),
                "{message}"
            );
            assert_im001(&error);
        }

        #[test]
        fn matching_certificate_and_key_resolve_the_plan() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);

            let plan = identity_config(
                temp.path().join("client.pem"),
                temp.path().join("client.key"),
            )
            .grpc_client_plan(temp.path())
            .expect("matching pair");
            assert_eq!(
                plan.cert_pem
                    .as_ref()
                    .expect("certificate")
                    .expose()
                    .as_slice(),
                identity.client_cert.as_bytes()
            );
            assert_eq!(
                plan.key_pem.as_ref().expect("key").expose().as_slice(),
                identity.client_key.as_bytes()
            );
        }

        #[test]
        fn pair_check_uses_the_leaf_certificate() {
            let temp = tempfile::tempdir().expect("tempdir");
            let matching = TlsIdentity::generate();
            let unrelated = TlsIdentity::generate();
            let key = write(temp.path(), "client.key", matching.client_key.as_bytes());

            let leaf_first = write(
                temp.path(),
                "leaf-first.pem",
                format!("{}{}", matching.client_cert, unrelated.client_cert).as_bytes(),
            );
            identity_config(leaf_first, key.clone())
                .grpc_client_plan(temp.path())
                .expect("the leaf matches the key");

            let mismatched_first = write(
                temp.path(),
                "mismatched-first.pem",
                format!("{}{}", unrelated.client_cert, matching.client_cert).as_bytes(),
            );
            let error = identity_config(mismatched_first, key)
                .grpc_client_plan(temp.path())
                .expect_err("the leaf does not match the key");
            assert!(matches!(&error, ConfigError::TlsIdentityMismatch { .. }));
            assert_im001(&error);
        }

        #[test]
        fn material_is_reread_at_the_next_allocation() {
            let temp = tempfile::tempdir().expect("tempdir");
            let first = TlsIdentity::generate();
            let second = TlsIdentity::generate();
            write_identity(temp.path(), &first);

            let cert = temp.path().join("client.pem");
            let key = temp.path().join("client.key");
            let first_plan = identity_config(cert.clone(), key.clone())
                .grpc_client_plan(temp.path())
                .expect("first plan");
            assert_eq!(
                first_plan
                    .cert_pem
                    .as_ref()
                    .expect("certificate")
                    .expose()
                    .as_slice(),
                first.client_cert.as_bytes()
            );

            write_identity(temp.path(), &second);
            let second_plan = identity_config(cert, key)
                .grpc_client_plan(temp.path())
                .expect("second plan");
            assert_eq!(
                second_plan
                    .cert_pem
                    .as_ref()
                    .expect("certificate")
                    .expose()
                    .as_slice(),
                second.client_cert.as_bytes()
            );
            assert_eq!(
                second_plan
                    .key_pem
                    .as_ref()
                    .expect("key")
                    .expose()
                    .as_slice(),
                second.client_key.as_bytes()
            );
        }

        fn padded_to(prefix: &[u8], pad: u8, len: usize) -> Vec<u8> {
            assert!(prefix.len() <= len, "prefix fits within target length");
            let mut bytes = prefix.to_vec();
            bytes.resize(len, pad);
            bytes
        }

        fn assert_unreadable_material(error: &ConfigError, path: &Path, forbidden: Option<&str>) {
            match error {
                ConfigError::UnreadableMaterial { path: reported, .. } => {
                    assert_eq!(reported, path, "the error names the material path")
                }
                other => panic!(
                    "expected UnreadableMaterial for {}, got {other:?}",
                    path.display()
                ),
            }
            assert_im001(error);
            let message = error.to_string();
            assert!(
                message.contains(&path.display().to_string()),
                "the message names the path: {message}"
            );
            if let Some(forbidden) = forbidden {
                assert!(
                    !message.contains(forbidden),
                    "the message must not echo file contents: {message}"
                );
            }
        }

        #[test]
        fn oversized_token_file_is_rejected() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token_cap = super::super::plan::MAX_TOKEN_FILE_BYTES as usize;
            let content = padded_to(b"oversized-token-sentinel", b'a', token_cap + 1);
            let token = write(temp.path(), "token", &content);
            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    token_file: Some(token.clone()),
                    ..GrpcAuthKeys::default()
                },
            );
            let error = config
                .grpc_client_plan(temp.path())
                .expect_err("an over-cap token file is rejected");
            assert_unreadable_material(&error, &token, Some("oversized-token-sentinel"));
        }

        #[test]
        fn oversized_cert_file_is_rejected() {
            let temp = tempfile::tempdir().expect("tempdir");
            let pem_cap = super::super::plan::MAX_PEM_FILE_BYTES as usize;
            let identity = TlsIdentity::generate();
            let key = write(temp.path(), "client.key", identity.client_key.as_bytes());
            let mut content =
                format!("{}\n# oversized-cert-sentinel\n", identity.client_cert).into_bytes();
            content.resize(pem_cap + 1, b' ');
            let cert = write(temp.path(), "client.pem", &content);
            let error = identity_config(cert.clone(), key)
                .grpc_client_plan(temp.path())
                .expect_err("an over-cap certificate file is rejected");
            assert_unreadable_material(&error, &cert, Some("oversized-cert-sentinel"));
        }

        #[test]
        fn oversized_key_file_is_rejected() {
            let temp = tempfile::tempdir().expect("tempdir");
            let pem_cap = super::super::plan::MAX_PEM_FILE_BYTES as usize;
            let identity = TlsIdentity::generate();
            let cert = write(temp.path(), "client.pem", identity.client_cert.as_bytes());
            let mut content =
                format!("{}\n# oversized-key-sentinel\n", identity.client_key).into_bytes();
            content.resize(pem_cap + 1, b' ');
            let key = write(temp.path(), "client.key", &content);
            let error = identity_config(cert, key.clone())
                .grpc_client_plan(temp.path())
                .expect_err("an over-cap key file is rejected");
            assert_unreadable_material(&error, &key, Some("oversized-key-sentinel"));
        }

        #[test]
        fn token_file_at_cap_is_accepted() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token_cap = super::super::plan::MAX_TOKEN_FILE_BYTES as usize;
            let content = vec![b'a'; token_cap];
            let token = write(temp.path(), "token", &content);
            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    token_file: Some(token),
                    ..GrpcAuthKeys::default()
                },
            );
            config
                .grpc_client_plan(temp.path())
                .expect("a token file at the cap is accepted");
        }

        #[test]
        fn pem_material_at_cap_is_accepted() {
            let temp = tempfile::tempdir().expect("tempdir");
            let pem_cap = super::super::plan::MAX_PEM_FILE_BYTES as usize;
            let identity = TlsIdentity::generate();
            let cert_bytes = padded_to(identity.client_cert.as_bytes(), b' ', pem_cap);
            let key_bytes = padded_to(identity.client_key.as_bytes(), b' ', pem_cap);
            let cert = write(temp.path(), "client.pem", &cert_bytes);
            let key = write(temp.path(), "client.key", &key_bytes);
            identity_config(cert, key)
                .grpc_client_plan(temp.path())
                .expect("cert/key PEM files at the cap are accepted");
        }

        #[test]
        fn missing_material_maps_to_unreadable_material() {
            let temp = tempfile::tempdir().expect("tempdir");
            let missing_token = temp.path().join("missing-token");
            let token_config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    token_file: Some(missing_token.clone()),
                    ..GrpcAuthKeys::default()
                },
            );
            let error = token_config
                .grpc_client_plan(temp.path())
                .expect_err("a missing token file is unreadable");
            assert_unreadable_material(&error, &missing_token, None);

            let missing_cert = temp.path().join("missing-client.pem");
            let identity = TlsIdentity::generate();
            let key = write(temp.path(), "client.key", identity.client_key.as_bytes());
            let error = identity_config(missing_cert.clone(), key)
                .grpc_client_plan(temp.path())
                .expect_err("a missing certificate file is unreadable");
            assert_unreadable_material(&error, &missing_cert, None);
        }

        #[test]
        fn over_cap_check_precedes_read() {
            let temp = tempfile::tempdir().expect("tempdir");
            let content = b"cap-sentinel-content";
            let path = write(temp.path(), "material.pem", content);
            // The tight cap triggers the metadata-length branch. Its message
            // names the byte excess, proving the file was never read.
            let error = super::super::plan::read_material_capped(&path, 4)
                .expect_err("a file above the cap is rejected");
            assert_unreadable_material(&error, &path, Some("cap-sentinel-content"));
            let message = error.to_string();
            assert!(message.contains("exceeding the 4 byte cap"), "{message}");
            assert_eq!(
                std::fs::metadata(&path).expect("metadata").len(),
                content.len() as u64,
                "the material file is unchanged"
            );
        }

        #[test]
        fn malformed_key_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let bad = write(
                temp.path(),
                "bad.key",
                b"-----BEGIN PRIVATE KEY-----\nnot base64\n",
            );

            let config = grpc_config(
                "https://example.com",
                GrpcAuthKeys {
                    cert: Some(temp.path().join("client.pem")),
                    key: Some(bad),
                    ..GrpcAuthKeys::default()
                },
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::InvalidTlsMaterial { .. })
            ));
        }
    }
}
