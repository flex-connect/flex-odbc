//! `DriverConfigFixture` behavior.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use flex_odbc_test_support::{
    DRIVER_NAME, DriverConfigFixture, ODBCINST_ROOT_ENV, registry_value_name,
};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from `RegOpenKeyExW` and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn open_key(path: &str) -> Result<Key, WIN32_ERROR> {
    let path = wide(path);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated and `key` is writable.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(Key(key))
    } else {
        Err(status)
    }
}

fn read_string(fixture: &DriverConfigFixture, name: &str) -> Option<String> {
    let key = open_key(&format!(r"{}\{}", fixture.base(), DRIVER_NAME)).expect("driver key");
    let name = wide(name);
    let mut kind = 0u32;
    let mut size = 0u32;
    // SAFETY: a null data pointer asks for the type and length.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut bytes = vec![0u8; size as usize];
    // SAFETY: `bytes` is writable for `size` bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

fn read_u32(fixture: &DriverConfigFixture, name: &str) -> Option<u32> {
    let key = open_key(&format!(r"{}\{}", fixture.base(), DRIVER_NAME)).expect("driver key");
    let name = wide(name);
    let mut kind = 0u32;
    let mut size = 0u32;
    // SAFETY: a null data pointer asks for the type and length.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size < 4 {
        return None;
    }
    let mut bytes = [0u8; 4];
    // SAFETY: `bytes` is writable for 4 bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then(|| u32::from_le_bytes(bytes))
}

#[test]
fn fixture_creates_a_unique_base_and_sets_the_root_env() {
    let first = {
        let fixture = DriverConfigFixture::new();
        fixture.base().to_owned()
    };
    let second = DriverConfigFixture::new();
    assert_ne!(first, second.base());
    assert_eq!(
        std::env::var_os(ODBCINST_ROOT_ENV).as_deref(),
        Some(OsStr::new(second.base()))
    );
}

#[test]
fn fixture_writes_reg_sz_values_under_flex_odbc() {
    let fixture = DriverConfigFixture::new();
    fixture.set("SidecarCommand", "sidecar.exe");
    fixture.set("ProtocolType", "protobuf");
    assert_eq!(
        read_string(&fixture, "SidecarCommand").as_deref(),
        Some("sidecar.exe")
    );
    assert_eq!(
        read_string(&fixture, "ProtocolType").as_deref(),
        Some("protobuf")
    );
}

#[test]
fn fixture_maps_former_dotted_property_keys() {
    for (property, expected) in [
        ("implementation.cmd", "SidecarCommand"),
        ("protocol.type", "ProtocolType"),
        ("transport.type", "TransportType"),
        ("transport.endpoint", "TransportEndpoint"),
        ("transport.tls.ca", "TransportTlsCa"),
        ("transport.tls.cert", "TransportTlsCert"),
        ("transport.tls.key", "TransportTlsKey"),
        ("transport.tls.server_name", "TransportTlsServerName"),
        ("transport.token.file", "TransportTokenFile"),
        ("ipc.timeout.ms", "IpcTimeoutMs"),
        ("setup.schema", "SetupSchema"),
        ("setup.provider", "SetupProvider"),
    ] {
        assert_eq!(registry_value_name(property), Some(expected));
    }

    let fixture = DriverConfigFixture::new();
    fixture.set_property("transport.tls.ca", "ca.pem");
    assert_eq!(
        read_string(&fixture, "TransportTlsCa").as_deref(),
        Some("ca.pem")
    );
}

#[test]
fn fixture_set_u32_writes_a_dword() {
    let fixture = DriverConfigFixture::new();
    fixture.set_u32("SidecarCommand", 7);
    assert_eq!(read_u32(&fixture, "SidecarCommand"), Some(7));
}

#[test]
fn fixture_empty_has_no_driver_key() {
    let fixture = DriverConfigFixture::empty();
    assert!(
        open_key(&format!(r"{}\{}", fixture.base(), DRIVER_NAME)).is_err(),
        "the empty fixture has no driver subkey"
    );
}

#[test]
fn fixture_drop_restores_the_previous_root_and_deletes_the_tree() {
    let previous = std::env::var_os(ODBCINST_ROOT_ENV);
    let base = {
        let fixture = DriverConfigFixture::new();
        fixture.base().to_owned()
    };
    assert!(open_key(&base).is_err(), "the base tree is deleted");
    assert_eq!(std::env::var_os(ODBCINST_ROOT_ENV), previous);
}
