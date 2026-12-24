use crate::*;

pub(crate) fn is_auth_mode(mode: &str) -> bool {
    mode.starts_with("auth-")
}

/// Whether the mode advertises and answers mid-session `refresh_auth`.
pub(crate) fn is_refresh_mode(mode: &str) -> bool {
    mode.starts_with("auth-refresh")
}

/// The hello capability bits each auth mode advertises (README auth modes).
pub(crate) fn auth_bits(mode: &str) -> (bool, bool) {
    match mode {
        "auth-none" => (false, false),
        "auth-material-only" => (true, false),
        "auth-config-only" => (false, true),
        "auth-both"
        | "auth-config-empty"
        | "auth-config-fail"
        | "auth-config-malformed"
        | "auth-config-hang"
        | "auth-reject"
        | "auth-record"
        | "auth-reject-no-refresh" => (true, true),
        mode if is_refresh_mode(mode) => (true, true),
        mode if is_auth_mode(mode) => (true, true),
        // Every non-auth mode advertises material only; `auth-none` above is
        // the no-bits mode. Certificate and integrated bits still require an
        // `auth-*` mode in the hello handler.
        _ => (true, false),
    }
}

/// The scripted integrated connect outcome.
pub(crate) fn integrated_outcome() -> String {
    env_var("MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME")
        .unwrap_or_else(|| "ok".to_owned())
        .trim()
        .to_ascii_lowercase()
}

/// The scripted certificate connect outcome.
pub(crate) fn certificate_outcome() -> String {
    env_var("MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME")
        .unwrap_or_else(|| "ok".to_owned())
        .trim()
        .to_ascii_lowercase()
}

/// The `IM001` outcomes the mock scripts for certificate loading (ADR 0011 §6).
pub(crate) fn certificate_load_failure(outcome: &str) -> bool {
    matches!(
        outcome,
        "store_missing"
            | "store_ambiguous"
            | "store_no_key"
            | "file_unreadable"
            | "file_malformed"
            | "file_missing_key"
            | "file_key_mismatch"
            | "file_bad_password"
            | "file_insecure_dacl"
    )
}

/// A Windows absolute path: drive-letter, UNC, or rooted (CLAUDE.md).
pub(crate) fn wire_path_is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    drive || path.starts_with("\\\\") || path.starts_with('\\') || path.starts_with('/')
}

pub(crate) fn is_thumbprint_wire_value(value: &str) -> bool {
    let compact: String = value.chars().filter(|ch| *ch != ' ').collect();
    compact.len() == 40 && compact.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Validate the certificate wire shape: exactly one source, a 40-hex
/// thumbprint or an absolute sidecar-local path (ADR 0011 §3, §8).
pub(crate) fn validate_certificate(
    certificate: &flex_odbc_proto::CertificateAuth,
) -> Result<(), String> {
    match &certificate.source {
        None => Err("CertificateAuth carries no source".to_owned()),
        Some(certificate_auth::Source::Store(store)) => {
            if !is_thumbprint_wire_value(&store.thumbprint) {
                return Err("StoreCertificate.thumbprint is not 40 hex digits".to_owned());
            }
            if !matches!(
                CertificateStore::try_from(store.store),
                Ok(CertificateStore::Unspecified
                    | CertificateStore::CurrentUser
                    | CertificateStore::LocalMachine)
            ) {
                return Err("StoreCertificate.store is not a known value".to_owned());
            }
            Ok(())
        }
        Some(certificate_auth::Source::File(file)) => {
            if !wire_path_is_absolute(&file.certificate_file) {
                return Err("FileCertificate.certificate_file is not absolute".to_owned());
            }
            if !file.key_file.is_empty() && !wire_path_is_absolute(&file.key_file) {
                return Err("FileCertificate.key_file is not absolute".to_owned());
            }
            Ok(())
        }
    }
}

/// The state and message a rejected post-connect data operation reports.
pub(crate) fn late_rejection() -> (String, String) {
    let state =
        env_var("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE").unwrap_or_else(|| "28000".to_owned());
    let message = env_var("MOCK_SIDECAR_MESSAGE")
        .unwrap_or_else(|| "the data source rejected the token".to_owned());
    (state, message)
}

pub(crate) fn auth_config_reply(mode: &str) -> AuthConfigResponse {
    if mode == "auth-config-fail" {
        return AuthConfigResponse {
            success: false,
            sql_state: env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "28000".to_owned()),
            error_message: env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock auth config failure".to_owned()),
            ..Default::default()
        };
    }
    if mode == "auth-config-empty" {
        return AuthConfigResponse {
            success: true,
            ..Default::default()
        };
    }
    if matches!(
        mode,
        "auth-both" | "auth-reject" | "auth-record" | "auth-reject-no-refresh"
    ) || is_refresh_mode(mode)
    {
        return AuthConfigResponse {
            success: true,
            methods: auth_methods_from_env(),
            required: auth_required_from_env(),
            oauth2: auth_provider_from_env(),
            ..Default::default()
        };
    }
    AuthConfigResponse {
        success: true,
        ..Default::default()
    }
}

/// An out-of-enum auth method value, so the host rejects the reply with HY000.
pub(crate) const UNKNOWN_AUTH_METHOD: i32 = 99;

pub(crate) fn auth_methods_from_env() -> Vec<i32> {
    let Some(list) = env_var("MOCK_SIDECAR_AUTH_METHODS") else {
        return [
            AuthMethod::Anonymous,
            AuthMethod::Basic,
            AuthMethod::UidOnly,
            AuthMethod::Bearer,
            AuthMethod::ApiKey,
            AuthMethod::Oauth2,
        ]
        .into_iter()
        .map(|method| method as i32)
        .collect();
    };
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| match parse_auth_method(name) {
            Some(method) => method as i32,
            None => UNKNOWN_AUTH_METHOD,
        })
        .collect()
}

pub(crate) fn parse_auth_method(name: &str) -> Option<AuthMethod> {
    match name.to_ascii_lowercase().as_str() {
        "" => None,
        "anonymous" => Some(AuthMethod::Anonymous),
        "basic" => Some(AuthMethod::Basic),
        "uid_only" | "uid-only" => Some(AuthMethod::UidOnly),
        "bearer" => Some(AuthMethod::Bearer),
        "api_key" | "api-key" => Some(AuthMethod::ApiKey),
        "oauth2" => Some(AuthMethod::Oauth2),
        "integrated" => Some(AuthMethod::Integrated),
        "certificate" => Some(AuthMethod::Certificate),
        _ => None,
    }
}

pub(crate) fn auth_required_from_env() -> i32 {
    match env_var("MOCK_SIDECAR_AUTH_REQUIRED") {
        None => AuthMethod::Unspecified as i32,
        Some(name) => match parse_auth_method(name.trim()) {
            Some(method) => method as i32,
            None => UNKNOWN_AUTH_METHOD,
        },
    }
}

/// An out-of-enum OAuth2 flow value, so the host rejects the provider with IM001.
pub(crate) const UNKNOWN_FLOW: i32 = 99;
/// An out-of-enum OAuth2 client-auth value, so the host rejects the provider
/// with IM001.
pub(crate) const UNKNOWN_CLIENT_AUTH: i32 = 99;

pub(crate) fn auth_provider_from_env() -> Option<OAuth2Provider> {
    // The provider message is present iff at least one `MOCK_SIDECAR_AUTH_OAUTH2_*`
    // variable is set; an empty value counts as unset.
    let present = std::env::vars()
        .any(|(name, value)| name.starts_with("MOCK_SIDECAR_AUTH_OAUTH2_") && !value.is_empty());
    if !present {
        return None;
    }
    let issuer = env_var("MOCK_SIDECAR_AUTH_OAUTH2_ISSUER").unwrap_or_default();
    let authorization_endpoint =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_AUTHORIZATION_ENDPOINT").unwrap_or_default();
    let token_endpoint = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT").unwrap_or_default();
    let default_scope = env_var("MOCK_SIDECAR_AUTH_OAUTH2_SCOPE").unwrap_or_default();
    let default_client_id = env_var("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_ID").unwrap_or_default();
    let discovery_url = env_var("MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL").unwrap_or_default();
    let device_authorization_endpoint =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_DEVICE_AUTHORIZATION_ENDPOINT").unwrap_or_default();
    let token_response_fields = token_response_fields_from_env();
    let default_flow = match env_var("MOCK_SIDECAR_AUTH_OAUTH2_FLOW").as_deref() {
        None | Some("authorization_code") => OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
        Some("client_credentials") => OAuth2Flow::Oauth2FlowClientCredentials as i32,
        Some("device_code") => OAuth2Flow::Oauth2FlowDeviceCode as i32,
        Some("unspecified") => OAuth2Flow::Oauth2FlowUnspecified as i32,
        Some(_) => UNKNOWN_FLOW,
    };
    let flows = env_var("MOCK_SIDECAR_AUTH_OAUTH2_FLOWS")
        .map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| match name {
                    "authorization_code" => OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
                    "client_credentials" => OAuth2Flow::Oauth2FlowClientCredentials as i32,
                    "device_code" => OAuth2Flow::Oauth2FlowDeviceCode as i32,
                    // `unspecified` and any unrecognized token are emitted
                    // out-of-enum so the host rejects the list with IM001.
                    _ => UNKNOWN_FLOW,
                })
                .collect()
        })
        .unwrap_or_default();
    let client_auth = match env_var("MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH").as_deref() {
        None | Some("basic") => OAuth2ClientAuth::Oauth2ClientAuthBasic as i32,
        Some("post") => OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
        Some("unspecified") => OAuth2ClientAuth::Oauth2ClientAuthUnspecified as i32,
        Some(_) => UNKNOWN_CLIENT_AUTH,
    };
    let redirect_uri = env_var("MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI").unwrap_or_default();
    let http_timeout_ms = env_var("MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let interactive_timeout_ms = env_var("MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    Some(OAuth2Provider {
        issuer,
        authorization_endpoint,
        token_endpoint,
        default_scope,
        default_client_id,
        flows,
        discovery_url,
        device_authorization_endpoint,
        token_response_fields,
        default_flow,
        client_auth,
        redirect_uri,
        http_timeout_ms,
        interactive_timeout_ms,
    })
}

/// An out-of-enum expiry mode value, so the host rejects the map with `IM001`.
pub(crate) const UNKNOWN_EXPIRY_MODE: i32 = 99;

pub(crate) fn token_response_fields_from_env() -> Option<OAuth2TokenResponseFields> {
    let access_token =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN").unwrap_or_default();
    let token_type =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_TOKEN_TYPE").unwrap_or_default();
    let expires_in =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRES_IN").unwrap_or_default();
    let refresh_token =
        env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_REFRESH_TOKEN").unwrap_or_default();
    let scope = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_SCOPE").unwrap_or_default();
    let expiry_mode = env_var("MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_EXPIRY_MODE");
    if access_token.is_empty()
        && token_type.is_empty()
        && expires_in.is_empty()
        && refresh_token.is_empty()
        && scope.is_empty()
        && expiry_mode.is_none()
    {
        return None;
    }
    let expiry_mode = match expiry_mode.as_deref() {
        None => OAuth2ExpiryMode::Oauth2ExpiryModeUnspecified as i32,
        Some("relative_seconds") => OAuth2ExpiryMode::Oauth2ExpiryModeRelativeSeconds as i32,
        Some("absolute_unix_seconds") => {
            OAuth2ExpiryMode::Oauth2ExpiryModeAbsoluteUnixSeconds as i32
        }
        // Any other value is emitted outside the enum so the host rejects it.
        Some(_) => UNKNOWN_EXPIRY_MODE,
    };
    Some(OAuth2TokenResponseFields {
        access_token,
        token_type,
        expires_in,
        refresh_token,
        scope,
        expiry_mode,
    })
}

/// Validate a received material exactly as the spec's wire-shape rules do.
pub(crate) fn validate_auth(material: &AuthMaterial) -> Result<&'static str, String> {
    let Some(kind) = &material.kind else {
        return Err("auth material carries no kind".to_owned());
    };
    match kind {
        auth_material::Kind::Anonymous(_) => Ok("anonymous"),
        auth_material::Kind::Basic(basic) if !basic.user.is_empty() => Ok("basic"),
        auth_material::Kind::Basic(_) => Err("Basic.user is empty".to_owned()),
        auth_material::Kind::UidOnly(uid_only) if !uid_only.user.is_empty() => Ok("uid_only"),
        auth_material::Kind::UidOnly(_) => Err("UidOnly.user is empty".to_owned()),
        auth_material::Kind::Bearer(bearer) if !bearer.token.is_empty() => Ok("bearer"),
        auth_material::Kind::Bearer(_) => Err("Bearer.token is empty".to_owned()),
        auth_material::Kind::ApiKey(api_key) => {
            if api_key.value.is_empty() {
                return Err("ApiKey.value is empty".to_owned());
            }
            Ok("api_key")
        }
        auth_material::Kind::Oauth2(oauth2) => {
            if oauth2.access_token.is_empty() {
                return Err("OAuth2.access_token is empty".to_owned());
            }
            if oauth2.token_type.is_empty() {
                return Err("OAuth2.token_type is empty".to_owned());
            }
            if !oauth2.token_type.eq_ignore_ascii_case("Bearer") {
                return Err("OAuth2.token_type is not Bearer".to_owned());
            }
            Ok("oauth2")
        }
        auth_material::Kind::Integrated(_) => Ok("integrated"),
        auth_material::Kind::Certificate(certificate) => {
            validate_certificate(certificate)?;
            Ok("certificate")
        }
    }
}

/// The mock's configured default API-key name when the material supplies none.
pub(crate) const DEFAULT_API_KEY_NAME: &str = "X-Api-Key";

/// Record the non-secret material fields the report exposes.
pub(crate) fn record_auth(material: &AuthMaterial) {
    let Some(report) = env_var("MOCK_SIDECAR_REPORT") else {
        return;
    };
    let mut lines: Vec<String> = Vec::new();
    match material.kind.as_ref() {
        Some(auth_material::Kind::Anonymous(_)) => lines.push("auth anonymous".to_owned()),
        Some(auth_material::Kind::Basic(_)) => lines.push("auth basic".to_owned()),
        Some(auth_material::Kind::UidOnly(_)) => lines.push("auth uid_only".to_owned()),
        Some(auth_material::Kind::Bearer(_)) => lines.push("auth bearer".to_owned()),
        Some(auth_material::Kind::Oauth2(oauth2)) => {
            lines.push("auth oauth2".to_owned());
            // Non-secret material fields the report exposes for the
            // sidecar-authoritative provider tests.
            lines.push(format!("oauth2 scope={}", oauth2.scope));
            lines.push(format!("oauth2 issuer={}", oauth2.issuer));
            lines.push(format!("oauth2 token_type={}", oauth2.token_type));
            lines.push(format!(
                "oauth2 expires_at={}",
                oauth2.expires_at_unix_seconds
            ));
        }
        Some(auth_material::Kind::Integrated(integrated)) => {
            lines.push(format!("auth integrated allow_ui={}", integrated.allow_ui))
        }
        Some(auth_material::Kind::ApiKey(api_key)) => {
            let name = if api_key.name.is_empty() {
                DEFAULT_API_KEY_NAME
            } else {
                api_key.name.as_str()
            };
            lines.push(format!("auth api_key {name}"));
        }
        Some(auth_material::Kind::Certificate(certificate)) => {
            // Only the source kind, the enum value, and presence booleans:
            // never a path, a thumbprint value, a password, or key material.
            match certificate.source.as_ref() {
                Some(certificate_auth::Source::Store(store)) => {
                    lines.push("auth certificate source=store".to_owned());
                    let store_name = match CertificateStore::try_from(store.store) {
                        Ok(CertificateStore::CurrentUser) => "current_user",
                        Ok(CertificateStore::LocalMachine) => "local_machine",
                        _ => "unspecified",
                    };
                    lines.push(format!("auth certificate store={store_name}"));
                    lines.push(format!(
                        "auth certificate thumbprint={}",
                        if store.thumbprint.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                }
                Some(certificate_auth::Source::File(file)) => {
                    lines.push("auth certificate source=file".to_owned());
                    lines.push(format!(
                        "auth certificate key_file={}",
                        if file.key_file.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                    lines.push(format!(
                        "auth certificate password={}",
                        if file.password.is_empty() {
                            "absent"
                        } else {
                            "present"
                        }
                    ));
                }
                None => return,
            }
        }
        None => return,
    }
    drop(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(report)
            .and_then(|mut file| {
                for line in &lines {
                    writeln!(file, "{line}")?;
                }
                Ok::<(), std::io::Error>(())
            }),
    );
}

/// Validate a received `RefreshAuthRequest` exactly as the spec's wire-shape
/// rules do.
pub(crate) fn validate_refresh_auth(request: &RefreshAuthRequest) -> Result<(), String> {
    let Some(auth) = &request.auth else {
        return Err("refresh_auth carries no OAuth2 material".to_owned());
    };
    if auth.access_token.is_empty() {
        return Err("OAuth2.access_token is empty".to_owned());
    }
    if !auth.token_type.eq_ignore_ascii_case("Bearer") {
        return Err("OAuth2.token_type is not Bearer".to_owned());
    }
    Ok(())
}

pub(crate) fn refresh_failure(sql_state: &str, message: &str) -> RefreshAuthResponse {
    RefreshAuthResponse {
        success: false,
        sql_state: sql_state.to_owned(),
        error_message: message.to_owned(),
        diagnostics: Vec::new(),
    }
}

/// Answer one `refresh_auth` frame according to the mode.
pub(crate) fn refresh_reply(
    mode: &str,
    request: &RefreshAuthRequest,
    session: &Session,
    hang: HangMode,
) -> RefreshAuthResponse {
    if !is_refresh_mode(mode) {
        // A peer that did not negotiate the capability must not send this.
        return refresh_failure("HY000", "refresh_auth is not supported");
    }
    if let Err(message) = validate_refresh_auth(request) {
        return refresh_failure("HY000", &message);
    }
    if mode == "auth-refresh-closed"
        || session.connections.get(&request.connection_id) != Some(&true)
    {
        return refresh_failure("08003", "connection not open");
    }
    match mode {
        "auth-refresh-reject" => {
            refresh_failure("28000", "the sidecar rejected the refreshed access token")
        }
        "auth-refresh-hang" => {
            hold(hang);
            refresh_failure("08003", "the refresh was abandoned")
        }
        "auth-refresh-cancel" => {
            hold(HangMode::Cancel);
            refresh_failure("08003", "the refresh was canceled")
        }
        _ => {
            report_line("refresh_auth replaced");
            RefreshAuthResponse {
                success: true,
                ..Default::default()
            }
        }
    }
}

/// The legacy connection-string path (no structured material).
pub(crate) fn legacy_connect(
    request_id: u64,
    connect: &ConnectRequest,
    mode: &str,
    session: &mut Session,
) -> Response {
    if mode == "connect-fail-once" && !session.connect_fail_once_used {
        session.connect_fail_once_used = true;
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "28000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock connection failure".to_owned());
        return operation(
            request_id,
            false,
            &state,
            &message,
            connect.connection_id,
            None,
        );
    }
    let should_fail = mode == "fail" || connect.connection_string.contains("FAIL");
    if should_fail {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock connection failure".to_owned());
        return operation(
            request_id,
            false,
            &state,
            &message,
            connect.connection_id,
            None,
        );
    }
    if mode == "connect-success-with-info" {
        // A warning connect still opened the data source; the host must report
        // SQL_SUCCESS_WITH_INFO and still echo the connection string.
        return match session.connections.get_mut(&connect.connection_id) {
            Some(connected) => {
                *connected = true;
                operation_with_status(
                    request_id,
                    OperationStatus::SuccessWithInfo,
                    "01000",
                    "mock connection warning",
                    connect.connection_id,
                    None,
                    None,
                )
            }
            None => operation(
                request_id,
                false,
                "HY000",
                "unknown connection id",
                connect.connection_id,
                None,
            ),
        };
    }
    match session.connections.get_mut(&connect.connection_id) {
        Some(connected) => {
            *connected = true;
            operation(request_id, true, "", "", connect.connection_id, None)
        }
        None => operation(
            request_id,
            false,
            "HY000",
            "unknown connection id",
            connect.connection_id,
            None,
        ),
    }
}

/// Redact the literal secret values of a connection string before it reaches
/// the report. Paths and environment-variable names are not secrets.
pub(crate) fn redact_connection_string(text: &str) -> String {
    let mut out = String::new();
    let mut segment = String::new();
    let mut in_braces = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' if !in_braces => {
                // The host grammar starts a braced value at `{`; a `{` inside
                // braces is a literal character.
                in_braces = true;
                segment.push(character);
            }
            '}' if in_braces && characters.peek() == Some(&'}') => {
                // `}}` inside braces is an escaped literal `}` and does not
                // close the braced value.
                segment.push('}');
                segment.push('}');
                characters.next();
            }
            '}' if in_braces => {
                in_braces = false;
                segment.push(character);
            }
            ';' if !in_braces => {
                out.push_str(&redact_segment(&segment));
                out.push(';');
                segment.clear();
            }
            _ => segment.push(character),
        }
    }
    out.push_str(&redact_segment(&segment));
    out
}

pub(crate) fn redact_segment(segment: &str) -> String {
    let Some((key, _)) = segment.split_once('=') else {
        return segment.to_owned();
    };
    let key = key.trim();
    const SECRET_KEYS: [&str; 7] = [
        "PWD",
        "OAuth2ClientSecret",
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "AccessToken",
        "ApiKey",
        "CertificatePassword",
    ];
    if SECRET_KEYS
        .iter()
        .any(|secret| key.eq_ignore_ascii_case(secret))
    {
        format!("{key}=***")
    } else {
        segment.to_owned()
    }
}
