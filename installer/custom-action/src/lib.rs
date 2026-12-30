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
const KEY_QUERY_VALUE: u32 = 0x0001;
const KEY_WOW64_64KEY: u32 = 0x0100;
const REG_SZ: u32 = 1;
const INSTALLER_STATE_KEY: &str = "SOFTWARE\\flex-odbc\\Installer";
const INSTALLER_STATE_VALUE: &str = "DriverName";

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
    fn RegQueryValueExW(
        key: *mut c_void,
        value_name: *const u16,
        reserved: *mut u32,
        value_type: *mut u32,
        data: *mut u8,
        data_size: *mut u32,
    ) -> i32;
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
        // SAFETY: `h_install` is the MSI install handle supplied by the
        // running installer; `name_wide` is NUL-terminated and lives for the
        // call; `buffer` and `size` are valid for the declared `capacity`.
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
    // SAFETY: `h_install` is the MSI install handle supplied by the running
    // installer; both wide strings are NUL-terminated and live for the call.
    unsafe {
        MsiSetPropertyW(h_install, name_wide.as_ptr(), value_wide.as_ptr());
    }
}

fn report_error(h_install: MsiHandle, message: &str) {
    // SAFETY: `MsiCreateRecord` takes no pointers and returns a new MSI record
    // handle (0 on failure), which is checked below.
    let record = unsafe { MsiCreateRecord(0) };
    if record == 0 {
        return;
    }
    let message_wide = to_wide(message);
    // SAFETY: `h_install` is the MSI install handle supplied by the running
    // installer; `record` is a live handle from `MsiCreateRecord`;
    // `message_wide` is NUL-terminated and lives for the calls; the record is
    // closed once before returning.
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
        reject_unspecified_or_multicast(address)?;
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

/// Reject addresses that cannot name a server, mirroring
/// `reject_unspecified_or_multicast` in `sdk/src/transport.rs`.
fn reject_unspecified_or_multicast(address: IpAddr) -> Result<(), String> {
    match address {
        IpAddr::V4(ip) if ip.is_unspecified() => {
            Err("the unspecified address is not accepted".to_string())
        }
        IpAddr::V4(ip) if ip.is_multicast() => {
            Err("a multicast address is not accepted".to_string())
        }
        IpAddr::V6(ip) if ip.is_unspecified() => {
            Err("the unspecified address is not accepted".to_string())
        }
        IpAddr::V6(ip) if ip.is_multicast() => {
            Err("a multicast address is not accepted".to_string())
        }
        _ => Ok(()),
    }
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

/// Validate the optional launch arguments, mirroring `validate_launch_args` in
/// `sdk/src/config.rs`: the host owns the loopback bind address and the
/// per-spawn port, so the configured arguments must not name either.
fn validate_launch_args(args: &str) -> Result<(), String> {
    if args.trim().is_empty() {
        return Ok(());
    }
    if args.contains("{port}") {
        return Err(
            "SIDECARLAUNCHARGS must not contain the {port} placeholder; the host supplies the port."
                .to_string(),
        );
    }
    for token in args.split_ascii_whitespace() {
        if token == "--bind"
            || token == "-bind"
            || token.starts_with("--bind=")
            || token.starts_with("-bind=")
        {
            return Err(
                "SIDECARLAUNCHARGS must not set --bind; the host supplies --bind 127.0.0.1:<port>."
                    .to_string(),
            );
        }
    }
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

fn validate_install_dir(h_install: MsiHandle) -> Result<(), String> {
    let install_dir = get_property(h_install, "INSTALLDIR");
    if install_dir.is_empty() {
        return Err("INSTALLDIR must not be empty.".to_string());
    }
    // CostFinalize has already resolved the directory table, so trimming here
    // would desync the file directory from the registry path. Reject padding
    // instead of normalizing it.
    if install_dir != install_dir.trim() {
        return Err("INSTALLDIR must not have leading or trailing whitespace.".to_string());
    }
    Ok(())
}

fn validate(h_install: MsiHandle) -> Result<(), String> {
    let driver_name = get_property(h_install, "DRIVERNAME");
    validate_driver_name(&driver_name)?;

    validate_install_dir(h_install)?;
    let install_dir = get_property(h_install, "INSTALLDIR");
    // The registry values concatenate `[INSTALLDIR]` with a file name, so the
    // property must end with a separator.
    let install_dir = if install_dir.ends_with('\\') || install_dir.ends_with('/') {
        install_dir
    } else {
        format!("{install_dir}\\")
    };
    if install_dir != get_property(h_install, "INSTALLDIR") {
        set_property(h_install, "INSTALLDIR", &install_dir);
    }

    let sidecar_launch = get_property(h_install, "SIDECARLAUNCEXECUTABLE");
    let transport_endpoint = get_property(h_install, "TRANSPORTENDPOINT");
    let token_file = get_property(h_install, "TRANSPORTTOKENFILE");
    let tls_cert = get_property(h_install, "TRANSPORTTLSCERT");
    let tls_key = get_property(h_install, "TRANSPORTTLSKEY");

    for (name, value) in [
        ("SIDECARLAUNCEXECUTABLE", sidecar_launch.as_str()),
        ("TRANSPORTTOKENFILE", token_file.as_str()),
        ("TRANSPORTTLSCERT", tls_cert.as_str()),
        ("TRANSPORTTLSKEY", tls_key.as_str()),
    ] {
        if !value.is_empty() && value != value.trim() {
            return Err(format!(
                "{name} must not have leading or trailing whitespace."
            ));
        }
    }
    if !transport_endpoint.is_empty() && transport_endpoint != transport_endpoint.trim() {
        return Err("TRANSPORTENDPOINT must not have leading or trailing whitespace.".to_string());
    }

    let launch_mode = !sidecar_launch.is_empty();
    let remote_mode = !transport_endpoint.is_empty();
    if launch_mode && remote_mode {
        return Err(
            "SIDECARLAUNCEXECUTABLE and TRANSPORTENDPOINT are mutually exclusive; set exactly one mode."
                .to_string(),
        );
    }
    if !launch_mode && !remote_mode {
        return Err(
            "Either SIDECARLAUNCEXECUTABLE (launch mode) or TRANSPORTENDPOINT (remote mode) is required."
                .to_string(),
        );
    }

    if remote_mode {
        validate_endpoint(&transport_endpoint)
            .map_err(|reason| format!("TRANSPORTENDPOINT is invalid: {reason}."))?;

        let has_token = !token_file.is_empty();
        let has_cert = !tls_cert.is_empty();
        let has_key = !tls_key.is_empty();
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

        validate_timeout(
            "TRANSPORTMAXCALLMS",
            &get_property(h_install, "TRANSPORTMAXCALLMS"),
        )?;
    } else {
        let launch_args = get_property(h_install, "SIDECARLAUNCHARGS");
        validate_launch_args(&launch_args)?;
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
        ("SIDECARLAUNCEXECUTABLE", sidecar_launch.as_str()),
        ("TRANSPORTTOKENFILE", token_file.as_str()),
        ("TRANSPORTTLSCERT", tls_cert.as_str()),
        ("TRANSPORTTLSKEY", tls_key.as_str()),
    ] {
        if value.is_empty() {
            continue;
        }
        let path = resolve_path(&install_dir, value);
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

/// Reads the driver name persisted by the install so uninstall and maintenance
/// target the same driver key even when `DRIVERNAME` was not passed again.
fn read_persisted_driver_name() -> Option<String> {
    let key_path = to_wide(INSTALLER_STATE_KEY);
    let value_name = to_wide(INSTALLER_STATE_VALUE);
    let mut key: *mut c_void = std::ptr::null_mut();
    // SAFETY: `key_path` is NUL-terminated and lives for the call;
    // `HKEY_LOCAL_MACHINE` is a valid predefined registry key; `&mut key` is a
    // valid out-pointer that receives the opened key handle.
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE as *mut c_void,
            key_path.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if opened != 0 || key.is_null() {
        return None;
    }

    let mut capacity: u32 = 256;
    let result = loop {
        let mut buffer = vec![0u16; capacity as usize];
        let mut size = capacity * 2;
        let mut value_type: u32 = 0;
        // SAFETY: `key` is an open registry key checked non-null above;
        // `value_name` is NUL-terminated; `buffer` and `size` describe a valid
        // byte buffer of `capacity * 2` bytes; `value_type` is a valid
        // out-pointer.
        let status = unsafe {
            RegQueryValueExW(
                key,
                value_name.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                buffer.as_mut_ptr().cast::<u8>(),
                &mut size,
            )
        };
        if status == ERROR_MORE_DATA as i32 {
            capacity = (size / 2).saturating_add(1);
            if capacity > 1_048_576 {
                break None;
            }
            continue;
        }
        if status != 0 || value_type != REG_SZ {
            break None;
        }
        let units = (size as usize / 2).min(buffer.len());
        let slice = &buffer[..units];
        let end = slice
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(slice.len());
        break Some(String::from_utf16_lossy(&slice[..end]));
    };
    // SAFETY: `key` is the non-null registry key handle opened above and is
    // closed exactly once here.
    unsafe {
        RegCloseKey(key);
    }
    result
}

#[unsafe(no_mangle)]
pub extern "system" fn CustomAction(h_install: MsiHandle) -> u32 {
    match std::panic::catch_unwind(|| validate(h_install)) {
        Ok(Ok(())) => ERROR_SUCCESS,
        Ok(Err(message)) => {
            report_error(h_install, &format!("flex-odbc installer: {message}"));
            ERROR_INSTALL_FAILURE
        }
        Err(_) => {
            report_error(h_install, "flex-odbc installer: internal validation error.");
            ERROR_INSTALL_FAILURE
        }
    }
}

/// UI validator for the configuration page. It clears the inactive mode's
/// properties, runs the same validation as the install-time action, and sets
/// `CONFIGVALID` to `1` on success. A failure is reported to the user and
/// leaves `CONFIGVALID` empty so the Next button's `NewDialog` event does not
/// fire; the action itself returns success so the dialog stays open.
#[unsafe(no_mangle)]
pub extern "system" fn ValidateConfigUI(h_install: MsiHandle) -> u32 {
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        let launch_mode = !get_property(h_install, "LAUNCHMODE").is_empty();
        if launch_mode {
            for name in [
                "TRANSPORTENDPOINT",
                "TRANSPORTTOKENFILE",
                "TRANSPORTTLSCERT",
                "TRANSPORTTLSKEY",
                "TRANSPORTMAXCALLMS",
            ] {
                set_property(h_install, name, "");
            }
        } else {
            for name in [
                "SIDECARLAUNCEXECUTABLE",
                "SIDECARLAUNCHARGS",
                "SIDECARLAUNCHTIMEOUTMS",
                "SIDECARIDLETIMEOUTMS",
            ] {
                set_property(h_install, name, "");
            }
        }
        // Trim accidental leading/trailing whitespace from the UI fields so a
        // pasted path or argument string does not fail validation. INSTALLDIR
        // is not trimmed here: the directory table is already resolved.
        for name in [
            "SIDECARLAUNCEXECUTABLE",
            "SIDECARLAUNCHARGS",
            "SIDECARLAUNCHTIMEOUTMS",
            "SIDECARIDLETIMEOUTMS",
            "TRANSPORTENDPOINT",
            "TRANSPORTTOKENFILE",
            "TRANSPORTTLSCERT",
            "TRANSPORTTLSKEY",
            "TRANSPORTMAXCALLMS",
        ] {
            let value = get_property(h_install, name);
            let trimmed = value.trim();
            if trimmed != value {
                set_property(h_install, name, trimmed);
            }
        }
        validate(h_install)
    });
    match result {
        Ok(Ok(())) => {
            set_property(h_install, "UIERROR", "");
            set_property(h_install, "CONFIGVALID", "1");
            ERROR_SUCCESS
        }
        Ok(Err(message)) => {
            let message = format!("flex-odbc installer: {message}");
            set_property(h_install, "UIERROR", &message);
            set_property(h_install, "CONFIGVALID", "");
            report_error(h_install, &message);
            ERROR_SUCCESS
        }
        Err(_) => {
            let message = "flex-odbc installer: internal validation error.";
            set_property(h_install, "UIERROR", message);
            set_property(h_install, "CONFIGVALID", "");
            report_error(h_install, message);
            ERROR_SUCCESS
        }
    }
}

/// UI validator for the destination folder page. It rejects an empty or
/// whitespace-padded `INSTALLDIR` and sets `INSTALLDIRVALID` to `1` on success.
#[unsafe(no_mangle)]
pub extern "system" fn ValidateInstallDirUI(h_install: MsiHandle) -> u32 {
    let result = std::panic::catch_unwind(|| validate_install_dir(h_install));
    match result {
        Ok(Ok(())) => {
            set_property(h_install, "UIERROR", "");
            set_property(h_install, "INSTALLDIRVALID", "1");
            ERROR_SUCCESS
        }
        Ok(Err(message)) => {
            let message = format!("flex-odbc installer: {message}");
            set_property(h_install, "UIERROR", &message);
            set_property(h_install, "INSTALLDIRVALID", "");
            report_error(h_install, &message);
            ERROR_SUCCESS
        }
        Err(_) => {
            let message = "flex-odbc installer: internal validation error.";
            set_property(h_install, "UIERROR", message);
            set_property(h_install, "INSTALLDIRVALID", "");
            report_error(h_install, message);
            ERROR_SUCCESS
        }
    }
}

/// Restores `DRIVERNAME` from the persisted installer state on uninstall and
/// maintenance, before the registry components are processed. An invalid
/// persisted value fails the action rather than falling back to the default
/// `flex-odbc`, because the default could target an unrelated driver key.
#[unsafe(no_mangle)]
pub extern "system" fn RestoreDriverName(h_install: MsiHandle) -> u32 {
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        if let Some(driver_name) = read_persisted_driver_name() {
            validate_driver_name(&driver_name)
                .map_err(|reason| format!("the persisted driver name is invalid: {reason}"))?;
            set_property(h_install, "DRIVERNAME", &driver_name);
        }
        Ok(())
    });
    match result {
        Ok(Ok(())) => ERROR_SUCCESS,
        Ok(Err(message)) => {
            report_error(h_install, &format!("flex-odbc installer: {message}"));
            ERROR_INSTALL_FAILURE
        }
        Err(_) => {
            report_error(
                h_install,
                "flex-odbc installer: internal error restoring the driver name.",
            );
            ERROR_INSTALL_FAILURE
        }
    }
}
