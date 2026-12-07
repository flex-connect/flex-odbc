//! gRPC transport configuration: the endpoint grammar, host classification,
//! and the resolved client plan.
//!
//! Parsing is feature-neutral: a `grpc` configuration's `transport.endpoint`
//! is validated when the property file is parsed, in every build. Reading TLS
//! material and resolving the bearer token happens at `SQLAllocHandle(ENV)`
//! and only in the `grpc` feature build (ADR 0008 §10).

use std::fmt;
use std::net::{IpAddr, Ipv6Addr};

use crate::error::ConfigError;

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

#[cfg(feature = "grpc")]
pub use plan::{GrpcClientPlan, build_grpc_client_plan};

#[cfg(feature = "grpc")]
mod plan {
    use std::io::BufReader;
    use std::net::ToSocketAddrs;
    use std::path::{Path, PathBuf};

    use crate::config::{
        DriverConfig, PROPERTY_TRANSPORT_TOKEN, PROPERTY_TRANSPORT_TOKEN_ENV,
        PROPERTY_TRANSPORT_TOKEN_FILE,
    };
    use crate::error::ConfigError;
    use crate::secret::Secret;

    use super::{EndpointHost, TransportEndpoint, classify};

    /// The resolved client material for one gRPC environment.
    ///
    /// It contains no tonic types: the transport turns it into a TLS config and
    /// a channel. Every byte of trust material and the token are [`Secret`].
    #[derive(Debug)]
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
        pub(crate) ca_pem: Option<Secret<Vec<u8>>>,
        pub(crate) cert_pem: Option<Secret<Vec<u8>>>,
        pub(crate) key_pem: Option<Secret<Vec<u8>>>,
        pub(crate) token: Option<Secret<String>>,
        /// The key or source that selected `token`, for a diagnostic that must
        /// not echo the value.
        pub(crate) token_property: Option<&'static str>,
    }

    /// Resolve the endpoint classification, credentials, and material.
    pub fn build_grpc_client_plan(
        config: &DriverConfig,
        base: &Path,
    ) -> Result<GrpcClientPlan, ConfigError> {
        let endpoint = config
            .transport_endpoint
            .as_ref()
            .ok_or(ConfigError::MissingProperty("transport.endpoint"))?;
        let auth = &config.grpc_auth;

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

        let has_mtls = auth.cert.is_some() && auth.key.is_some();
        if auth.cert.is_some() != auth.key.is_some() {
            return Err(ConfigError::IncompleteTlsIdentity);
        }

        if classification.loopback {
            // Applicability is checked per key, before precedence selection: a
            // loopback endpoint may not read a token from the general
            // environment block or a literal property value.
            if auth.token_env.is_some() {
                return Err(ConfigError::InapplicableLoopbackTokenSource {
                    property: PROPERTY_TRANSPORT_TOKEN_ENV,
                });
            }
            if auth.token.is_some() {
                return Err(ConfigError::InapplicableLoopbackTokenSource {
                    property: PROPERTY_TRANSPORT_TOKEN,
                });
            }
            if !has_mtls && auth.token_file.is_none() {
                return Err(ConfigError::LoopbackCredentialRequired {
                    endpoint: endpoint.to_string(),
                });
            }
        } else if !has_mtls {
            return Err(ConfigError::RemoteMutualTlsRequired {
                endpoint: endpoint.to_string(),
            });
        }

        let ca_pem = match &auth.ca {
            Some(path) => Some(read_pem_certs(&resolve_path(base, path))?),
            None => None,
        };
        let cert_pem = match &auth.cert {
            Some(path) => Some(read_pem_certs(&resolve_path(base, path))?),
            None => None,
        };
        let key_pem = match &auth.key {
            Some(path) => Some(read_pem_key(&resolve_path(base, path))?),
            None => None,
        };
        let token_source = auth.token_source();
        let token = match token_source {
            Some(crate::config::TokenSource::File) => Some(read_token_file(&resolve_path(
                base,
                auth.token_file.as_ref().expect("selected"),
            ))?),
            Some(crate::config::TokenSource::Env) => Some(read_token_env(
                auth.token_env.as_deref().expect("selected"),
            )?),
            Some(crate::config::TokenSource::Literal) => {
                let token = auth.token.as_ref().expect("selected").expose().clone();
                validate_token(&token, PROPERTY_TRANSPORT_TOKEN)?;
                Some(Secret::new(token))
            }
            None => None,
        };
        let token_property = token_source.map(|source| match source {
            crate::config::TokenSource::File => PROPERTY_TRANSPORT_TOKEN_FILE,
            crate::config::TokenSource::Env => PROPERTY_TRANSPORT_TOKEN_ENV,
            crate::config::TokenSource::Literal => PROPERTY_TRANSPORT_TOKEN,
        });

        Ok(GrpcClientPlan {
            uri_host,
            port: endpoint.port,
            server_name,
            loopback: classification.loopback,
            ca_pem,
            cert_pem,
            key_pem,
            token,
            token_property,
        })
    }

    /// Resolve the endpoint and return its classification plus the default
    /// verification name.
    fn classify_endpoint(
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

    fn read_material(path: &Path) -> Result<Vec<u8>, ConfigError> {
        std::fs::read(path).map_err(|source| ConfigError::UnreadableMaterial {
            path: path.to_owned(),
            source,
        })
    }

    fn read_pem_certs(path: &Path) -> Result<Secret<Vec<u8>>, ConfigError> {
        let bytes = read_material(path)?;
        if bytes.is_empty() {
            return Err(ConfigError::EmptyMaterialFile {
                path: path.to_owned(),
            });
        }
        let mut reader = BufReader::new(bytes.as_slice());
        let mut found = false;
        for certificate in rustls_pemfile::certs(&mut reader) {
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
        Ok(Secret::new(bytes))
    }

    fn read_pem_key(path: &Path) -> Result<Secret<Vec<u8>>, ConfigError> {
        let bytes = read_material(path)?;
        if bytes.is_empty() {
            return Err(ConfigError::EmptyMaterialFile {
                path: path.to_owned(),
            });
        }
        let mut reader = BufReader::new(bytes.as_slice());
        match rustls_pemfile::private_key(&mut reader) {
            Ok(Some(_)) => Ok(Secret::new(bytes)),
            _ => Err(ConfigError::InvalidTlsMaterial {
                path: path.to_owned(),
            }),
        }
    }

    fn read_token_file(path: &Path) -> Result<Secret<String>, ConfigError> {
        let bytes = read_material(path)?;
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

    fn read_token_env(name: &str) -> Result<Secret<String>, ConfigError> {
        match std::env::var(name) {
            Ok(value) if !value.is_empty() => {
                validate_token(&value, PROPERTY_TRANSPORT_TOKEN_ENV)?;
                Ok(Secret::new(value))
            }
            _ => Err(ConfigError::UnsetTokenEnvironment {
                name: name.to_owned(),
            }),
        }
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
    fn validate_server_name(value: &str) -> Result<(), ConfigError> {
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

    #[cfg(feature = "grpc")]
    mod material {
        use super::*;
        use std::path::{Path, PathBuf};

        use crate::config::DriverConfig;
        use crate::test_certs::TlsIdentity;

        fn config(text: &str) -> DriverConfig {
            DriverConfig::parse(text).unwrap_or_else(|error| panic!("parse: {error}"))
        }

        fn grpc_config(endpoint: &str, extra: &str) -> DriverConfig {
            config(&format!(
                "transport.type=grpc\ntransport.endpoint={endpoint}\nprotocol.type=protobuf\n{extra}"
            ))
        }

        fn write(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
            let path = dir.join(name);
            std::fs::write(&path, contents).expect("write material");
            path
        }

        fn write_identity(dir: &Path, identity: &TlsIdentity) {
            write(dir, "ca.pem", identity.ca_cert.as_bytes());
            write(dir, "client.pem", identity.client_cert.as_bytes());
            write(dir, "client.key", identity.client_key.as_bytes());
        }

        fn assert_im001(error: ConfigError) {
            assert_eq!(error.sql_state(), "IM001", "{error}");
        }

        #[test]
        fn loopback_requires_a_credential() {
            let temp = tempfile::tempdir().expect("tempdir");
            let config = grpc_config("https://127.0.0.1:9", "");
            let error = config
                .grpc_client_plan(temp.path())
                .expect_err("anonymous loopback");
            assert!(matches!(
                error,
                ConfigError::LoopbackCredentialRequired { .. }
            ));
            assert_im001(error);
        }

        #[test]
        fn loopback_rejects_env_and_literal_tokens() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token = write(temp.path(), "token", b"loopback-token\n");

            let env_config = grpc_config(
                "https://127.0.0.1:9",
                &format!(
                    "transport.token.file={}\ntransport.token.env=UNUSED_TOKEN_VAR\n",
                    token.display()
                ),
            );
            assert!(matches!(
                env_config.grpc_client_plan(temp.path()),
                Err(ConfigError::InapplicableLoopbackTokenSource {
                    property: "transport.token.env"
                })
            ));

            let literal_config = grpc_config(
                "https://127.0.0.1:9",
                &format!(
                    "transport.token.file={}\ntransport.token=literal\n",
                    token.display()
                ),
            );
            assert!(matches!(
                literal_config.grpc_client_plan(temp.path()),
                Err(ConfigError::InapplicableLoopbackTokenSource {
                    property: "transport.token"
                })
            ));

            let file_config = grpc_config(
                "https://127.0.0.1:9",
                &format!("transport.token.file={}\n", token.display()),
            );
            let plan = file_config
                .grpc_client_plan(temp.path())
                .expect("the file source is accepted");
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "loopback-token"
            );
        }

        #[test]
        fn remote_requires_mutual_tls() {
            let temp = tempfile::tempdir().expect("tempdir");
            let error = grpc_config("https://example.com", "")
                .grpc_client_plan(temp.path())
                .expect_err("remote without mTLS");
            assert!(matches!(error, ConfigError::RemoteMutualTlsRequired { .. }));
            assert_im001(error);

            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let token = write(temp.path(), "token", b"remote-token\n");
            let env_config = grpc_config(
                "https://example.com",
                &format!(
                    "transport.tls.cert={}\ntransport.tls.key={}\ntransport.token.file={}\n\
                     transport.token.env=PATH_TOKEN_VAR\n",
                    temp.path().join("client.pem").display(),
                    temp.path().join("client.key").display(),
                    token.display()
                ),
            );
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var("PATH_TOKEN_VAR", "env-token") };
            let plan = env_config
                .grpc_client_plan(temp.path())
                .expect("remote with mTLS");
            // The file outranks the environment.
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "remote-token"
            );
            // SAFETY: as above.
            unsafe { std::env::remove_var("PATH_TOKEN_VAR") };

            let literal_config = grpc_config(
                "https://example.com",
                &format!(
                    "transport.tls.cert={}\ntransport.tls.key={}\ntransport.token=literal\n",
                    temp.path().join("client.pem").display(),
                    temp.path().join("client.key").display()
                ),
            );
            let plan = literal_config
                .grpc_client_plan(temp.path())
                .expect("remote with a literal token");
            assert_eq!(
                plan.token.as_ref().expect("token").expose().as_str(),
                "literal"
            );
        }

        #[test]
        fn token_file_first_line_is_ascii_trimmed() {
            let temp = tempfile::tempdir().expect("tempdir");
            let token = write(temp.path(), "token", b" \t token-123 \r\nsecond line\n");
            let config = grpc_config(
                "https://127.0.0.1:9",
                &format!("transport.token.file={}\n", token.display()),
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
        fn selected_token_source_does_not_fall_through() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let base = format!(
                "transport.tls.cert={}\ntransport.tls.key={}\n",
                temp.path().join("client.pem").display(),
                temp.path().join("client.key").display()
            );

            let missing = temp.path().join("missing-token");
            let config = grpc_config(
                "https://example.com",
                &format!(
                    "{base}transport.token.file={}\ntransport.token.env=TOKEN_FALLTHROUGH\n\
                     transport.token=literal\n",
                    missing.display()
                ),
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::UnreadableMaterial { .. })
            ));

            let empty = write(temp.path(), "empty-token", b"\n");
            let config = grpc_config(
                "https://example.com",
                &format!(
                    "{base}transport.token.file={}\ntransport.token.env=TOKEN_FALLTHROUGH\n\
                     transport.token=literal\n",
                    empty.display()
                ),
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::EmptyTokenFile { .. })
            ));

            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::remove_var("TOKEN_FALLTHROUGH") };
            let config = grpc_config(
                "https://example.com",
                &format!("{base}transport.token.env=TOKEN_FALLTHROUGH\ntransport.token=literal\n"),
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::UnsetTokenEnvironment { .. })
            ));

            // SAFETY: as above.
            unsafe { std::env::set_var("TOKEN_FALLTHROUGH", "") };
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::UnsetTokenEnvironment { .. })
            ));
            // SAFETY: as above.
            unsafe { std::env::remove_var("TOKEN_FALLTHROUGH") };
        }

        #[test]
        fn relative_material_paths_resolve_against_the_config_directory() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let _ = write(temp.path(), "token", b"relative-token\n");

            let config = grpc_config(
                "https://example.com",
                "transport.tls.cert=client.pem\ntransport.tls.key=client.key\n\
                 transport.token.file=token\n",
            );
            let plan = config
                .grpc_client_plan(temp.path())
                .expect("relative paths resolve against the config directory");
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
                &format!(
                    "transport.tls.cert={}\ntransport.tls.key={}\n",
                    bad.display(),
                    temp.path().join("client.key").display()
                ),
            );
            let error = config
                .grpc_client_plan(temp.path())
                .expect_err("malformed certificate");
            assert!(matches!(error, ConfigError::InvalidTlsMaterial { .. }));
            let message = error.to_string();
            assert!(message.contains("bad.pem"), "{message}");
            assert!(!message.contains("not a pem file"), "{message}");
            assert_im001(error);
        }

        #[test]
        fn empty_material_file_is_im001() {
            let temp = tempfile::tempdir().expect("tempdir");
            let identity = TlsIdentity::generate();
            write_identity(temp.path(), &identity);
            let empty = write(temp.path(), "empty.pem", b"");

            let config = grpc_config(
                "https://example.com",
                &format!(
                    "transport.tls.cert={}\ntransport.tls.key={}\n",
                    empty.display(),
                    temp.path().join("client.key").display()
                ),
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::EmptyMaterialFile { .. })
            ));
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
                &format!(
                    "transport.tls.cert={}\ntransport.tls.key={}\n",
                    temp.path().join("client.pem").display(),
                    bad.display()
                ),
            );
            assert!(matches!(
                config.grpc_client_plan(temp.path()),
                Err(ConfigError::InvalidTlsMaterial { .. })
            ));
        }
    }
}
