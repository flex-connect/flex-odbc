//! MSI immediate custom action that validates the installer's public
//! properties before any registry write. It mirrors the host's configuration
//! rules and `scripts/build-sdk.ps1` validation so a silent install fails with
//! a message naming the offending property.

use std::ffi::c_void;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

type MsiHandle = u32;

const ERROR_SUCCESS: u32 = 0;
const ERROR_MORE_DATA: u32 = 234;
const ERROR_INSTALL_FAILURE: u32 = 1603;
const INSTALLMESSAGE_ERROR: u32 = 0x0100_0000;
const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_WOW64_64KEY: u32 = 0x0100;

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiGetPropertyW(
        h_install: MsiHandle,
        name: *const u16,
        value: *mut u16,
        size: *mut u32,
    ) -> u32;
    fn MsiSetPropertyW(h_install: MsiHandle, name: *const u16, value: *const u16) -> u32;
    fn MsiProcessMessage(h_install: MsiHandle, message_type: u32, record: MsiHandle) -> i32;
    fn MsiCreateRecord(params: u32) -> MsiHandle;
    fn MsiRecordSetStringW(record: MsiHandle, field: u32, value: *const u16) -> u32;
    fn MsiCloseHandle(handle: MsiHandle) -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(
        key: *mut c_void,
        sub_key: *const u16,
        options: u32,
        desired_access: u32,
        result: *mut *mut c_void,
    ) -> i32;
    fn RegDeleteValueW(key: *mut c_void, value_name: *const u16) -> i32;
    fn RegCloseKey(key: *mut c_void) -> i32;
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_property(h_install: MsiHandle, name: &str) -> String {
    let name_wide = to_wide(name);
    let mut capacity: u32 = 256;
    loop {
        let mut buffer = vec![0u16; capacity as usize];
        let mut size = capacity;
        let result = unsafe {
            MsiGetPropertyW(
                h_install,
                name_wide.as_ptr(),
                buffer.as_mut_ptr(),
                &mut size,
            )
        };
        if result == ERROR_MORE_DATA {
            capacity = size.saturating_add(1);
            if capacity > 1_048_576 {
                return String::new();
            }
            continue;
        }
        if result != ERROR_SUCCESS {
            return String::new();
        }
        let length = (size as usize).min(buffer.len());
        return String::from_utf16_lossy(&buffer[..length]);
    }
}

fn set_property(h_install: MsiHandle, name: &str, value: &str) {
    let name_wide = to_wide(name);
    let value_wide = to_wide(value);
    unsafe {
        MsiSetPropertyW(h_install, name_wide.as_ptr(), value_wide.as_ptr());
    }
}

fn report_error(h_install: MsiHandle, message: &str) {
    let record = unsafe { MsiCreateRecord(0) };
    if record == 0 {
        return;
    }
    let message_wide = to_wide(message);
    unsafe {
        MsiRecordSetStringW(record, 0, message_wide.as_ptr());
        MsiProcessMessage(h_install, INSTALLMESSAGE_ERROR, record);
        MsiCloseHandle(record);
    }
}

fn validate_driver_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("DRIVERNAME must not be empty.".to_string());
    }
    for character in name.chars() {
        if matches!(
            character,
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
        ) || character.is_control()
        {
            return Err(format!(
                "DRIVERNAME contains an invalid character: {character:?}."
            ));
        }
    }
    Ok(())
}

fn validate_endpoint(endpoint: &str) -> Result<(), String> {
    if endpoint.is_empty() {
        return Err("the endpoint is empty".to_string());
    }
    let separator = endpoint
        .find("://")
        .ok_or_else(|| "expected the form https://host[:port]".to_string())?;
    let scheme = &endpoint[..separator];
    let rest = &endpoint[separator + 3..];
    if !scheme.eq_ignore_ascii_case("https") {
        return Err("only the https scheme is accepted".to_string());
    }
    if rest.contains('@') {
        return Err("userinfo is not accepted".to_string());
    }
    if rest.contains('?') || rest.contains('#') {
        return Err("a query or fragment is not accepted".to_string());
    }
    let rest = if let Some(slash) = rest.find('/') {
        if !rest[slash + 1..].is_empty() {
            return Err("a path is not accepted".to_string());
        }
        &rest[..slash]
    } else {
        rest
    };
    if rest.is_empty() {
        return Err("the host is empty".to_string());
    }

    let bracketed = rest.starts_with('[');
    let (raw_host, raw_port) = if bracketed {
        let close = rest
            .find(']')
            .ok_or_else(|| "an IPv6 literal must be bracketed".to_string())?;
        let host = &rest[1..close];
        let after = &rest[close + 1..];
        let port = if after.is_empty() {
            None
        } else if let Some(port) = after.strip_prefix(':') {
            Some(port)
        } else {
            return Err("unexpected characters after the bracketed host".to_string());
        };
        (host, port)
    } else {
        let parts: Vec<&str> = rest.split(':').collect();
        if parts.len() > 2 {
            return Err("an IPv6 literal must be bracketed".to_string());
        }
        (
            parts[0],
            if parts.len() == 2 {
                Some(parts[1])
            } else {
                None
            },
        )
    };
    if raw_host.is_empty() {
        return Err("the host is empty".to_string());
    }

    if let Ok(address) = raw_host.parse::<IpAddr>() {
        let is_v6 = address.is_ipv6();
        if bracketed && !is_v6 {
            return Err("a bracketed host must be an IPv6 literal".to_string());
        }
        if !bracketed && is_v6 {
            return Err("an IPv6 literal must be bracketed".to_string());
        }
    } else {
        if bracketed {
            return Err("a bracketed host must be an IPv6 literal".to_string());
        }
        if raw_host
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err("the host contains invalid characters".to_string());
        }
    }

    if let Some(port) = raw_port {
        if port.is_empty() || !port.chars().all(|character| character.is_ascii_digit()) {
            return Err("the port must be 1..=65535".to_string());
        }
        let parsed: u32 = port
            .parse()
            .map_err(|_| "the port must be 1..=65535".to_string())?;
        if !(1..=65535).contains(&parsed) {
            return Err("the port must be 1..=65535".to_string());
        }
    }
    Ok(())
}

fn validate_timeout(name: &str, value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if !trimmed.chars().all(|character| character.is_ascii_digit()) {
        return Err(format!("{name} must be a decimal millisecond count."));
    }
    trimmed
        .parse::<u64>()
        .map_err(|_| format!("{name} is out of range."))?;
    Ok(())
}

fn resolve_path(install_dir: &str, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() || path.has_root() {
        path.to_path_buf()
    } else {
        Path::new(install_dir).join(path)
    }
}

fn validate(h_install: MsiHandle) -> Result<(), String> {
    let driver_name = get_property(h_install, "DRIVERNAME");
    validate_driver_name(&driver_name)?;

    let install_dir = get_property(h_install, "INSTALLDIR");
    if install_dir.trim().is_empty() {
        return Err("INSTALLDIR must not be empty.".to_string());
    }

    let sidecar_launch = get_property(h_install, "SIDECARLAUNCH");
    let transport_endpoint = get_property(h_install, "TRANSPORTENDPOINT");
    let token_file = get_property(h_install, "TRANSPORTTOKENFILE");
    let tls_cert = get_property(h_install, "TRANSPORTTLSCERT");
    let tls_key = get_property(h_install, "TRANSPORTTLSKEY");

    let launch_mode = !sidecar_launch.trim().is_empty();
    let remote_mode = !transport_endpoint.trim().is_empty();
    if launch_mode && remote_mode {
        return Err(
            "SIDECARLAUNCH and TRANSPORTENDPOINT are mutually exclusive; set exactly one mode."
                .to_string(),
        );
    }
    if !launch_mode && !remote_mode {
        return Err(
            "Either SIDECARLAUNCH (launch mode) or TRANSPORTENDPOINT (remote mode) is required."
                .to_string(),
        );
    }

    if remote_mode {
        let endpoint = transport_endpoint.trim();
        validate_endpoint(endpoint)
            .map_err(|reason| format!("TRANSPORTENDPOINT is invalid: {reason}."))?;

        let has_token = !token_file.trim().is_empty();
        let has_cert = !tls_cert.trim().is_empty();
        let has_key = !tls_key.trim().is_empty();
        if has_cert && !has_key {
            return Err(
                "TRANSPORTTLSKEY is required when TRANSPORTTLSCERT is supplied.".to_string(),
            );
        }
        if has_key && !has_cert {
            return Err(
                "TRANSPORTTLSCERT is required when TRANSPORTTLSKEY is supplied.".to_string(),
            );
        }
        if !has_token && !(has_cert && has_key) {
            return Err(
                "Remote mode requires a credential: TRANSPORTTOKENFILE, or both TRANSPORTTLSCERT and TRANSPORTTLSKEY."
                    .to_string(),
            );
        }

        let server_name = get_property(h_install, "TRANSPORTTLSSERVERNAME");
        if server_name.trim().is_empty() {
            set_property(h_install, "TRANSPORTTLSSERVERNAME", "localhost");
        }
        validate_timeout(
            "TRANSPORTIDLETIMEOUTMS",
            &get_property(h_install, "TRANSPORTIDLETIMEOUTMS"),
        )?;
        validate_timeout(
            "TRANSPORTMAXCALLMS",
            &get_property(h_install, "TRANSPORTMAXCALLMS"),
        )?;
    } else {
        let launch_args = get_property(h_install, "SIDECARLAUNCHARGS");
        if launch_args.trim().is_empty() {
            return Err("SIDECARLAUNCHARGS is required in launch mode.".to_string());
        }
        if !launch_args.contains("{port}") {
            return Err("SIDECARLAUNCHARGS must contain the literal {port} token.".to_string());
        }
        validate_timeout(
            "SIDECARLAUNCHTIMEOUTMS",
            &get_property(h_install, "SIDECARLAUNCHTIMEOUTMS"),
        )?;
        validate_timeout(
            "SIDECARIDLETIMEOUTMS",
            &get_property(h_install, "SIDECARIDLETIMEOUTMS"),
        )?;
    }

    for (name, value) in [
        ("SIDECARLAUNCH", sidecar_launch.as_str()),
        ("TRANSPORTTOKENFILE", token_file.as_str()),
        ("TRANSPORTTLSCERT", tls_cert.as_str()),
        ("TRANSPORTTLSKEY", tls_key.as_str()),
    ] {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = resolve_path(&install_dir, trimmed);
        match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => {
                return Err(format!(
                    "{name} must name a file, not a directory: {}",
                    path.display()
                ));
            }
            Err(_) => {
                return Err(format!(
                    "{name} names a file that does not exist: {}",
                    path.display()
                ));
            }
        }
    }

    Ok(())
}

/// Removes the stale pre-gRPC values and the other mode's values before the
/// MSI writes the new driver key. Mirrors `Get-DriverValueRemovals` in
/// `scripts/build-sdk.ps1`.
fn remove_stale_values(driver_name: &str, launch_mode: bool) {
    let key_path = format!("SOFTWARE\\ODBC\\ODBCINST.INI\\{driver_name}");
    let key_wide = to_wide(&key_path);
    let mut key: *mut c_void = std::ptr::null_mut();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE as *mut c_void,
            key_wide.as_ptr(),
            0,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if opened != 0 || key.is_null() {
        return;
    }

    let mut names = vec![
        "SidecarCommand",
        "TransportType",
        "IpcTimeoutMs",
        "TransportTlsCa",
    ];
    if launch_mode {
        names.extend_from_slice(&[
            "TransportEndpoint",
            "TransportTlsServerName",
            "TransportTokenFile",
        ]);
    } else {
        names.extend_from_slice(&[
            "SidecarLaunch",
            "SidecarLaunchArgs",
            "SidecarLaunchTimeoutMs",
            "SidecarIdleTimeoutMs",
        ]);
    }
    for name in names {
        let name_wide = to_wide(name);
        unsafe {
            RegDeleteValueW(key, name_wide.as_ptr());
        }
    }
    unsafe {
        RegCloseKey(key);
    }
}

#[no_mangle]
pub extern "system" fn CustomAction(h_install: MsiHandle) -> u32 {
    match validate(h_install) {
        Ok(()) => {
            let driver_name = get_property(h_install, "DRIVERNAME");
            let launch_mode = !get_property(h_install, "SIDECARLAUNCH").trim().is_empty();
            remove_stale_values(&driver_name, launch_mode);
            ERROR_SUCCESS
        }
        Err(message) => {
            report_error(h_install, &format!("flex-odbc installer: {message}"));
            ERROR_INSTALL_FAILURE
        }
    }
}
