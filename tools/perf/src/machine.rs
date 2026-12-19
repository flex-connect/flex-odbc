//! The machine tag that decides whether a baseline is comparable.

use std::process::Command;

use serde::{Deserialize, Serialize};

/// The fields recorded for every run. `target` and `transport` are present only
/// for a mock or sidecar run, and `sidecar` only for a sidecar run. A
/// Driver Manager (`--dm`) run adds `dm_version`, the loaded `odbc32.dll` file
/// version, and `driver_registered`, whether the real ODBC keys resolve the
/// DSN's driver to an existing DLL; both stay absent for every other transport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineTag {
    pub os: String,
    pub os_build: String,
    pub arch: String,
    pub cpu: String,
    pub logical_cores: usize,
    pub ram_bytes: u64,
    pub rustc: String,
    pub cargo_profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_registered: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidecar: Option<String>,
}

/// `"debug"` for a `cfg!(debug_assertions)` build, otherwise `"release"`.
pub(crate) fn cargo_profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

/// Assemble the tag once, before any timed phase.
pub(crate) fn detect() -> MachineTag {
    MachineTag {
        os: std::env::consts::OS.to_owned(),
        os_build: os_build(),
        arch: std::env::consts::ARCH.to_owned(),
        cpu: cpu_identifier(),
        logical_cores: std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1)
            .max(1),
        ram_bytes: ram_bytes(),
        rustc: rustc_version(),
        cargo_profile: cargo_profile().to_owned(),
        dm_version: None,
        driver_registered: None,
        target: None,
        transport: None,
        sidecar: None,
    }
}

fn cpu_identifier() -> String {
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unknown".to_owned())
}

fn rustc_version() -> String {
    match Command::new("rustc").arg("-vV").output() {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            match text.lines().next() {
                Some(line) if !line.trim().is_empty() => line.trim().to_owned(),
                _ => "unknown".to_owned(),
            }
        }
        _ => "unknown".to_owned(),
    }
}

#[cfg(windows)]
fn os_build() -> String {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    type RtlGetVersion = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;

    // `GetVersionExW` reports the compatibility-shimmed 6.2 build for an
    // application without a manifest, so read the real build through `ntdll`'s
    // `RtlGetVersion`, the API the reference names first.
    let module_name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: the module name is NUL-terminated UTF-16 and lives through the
    // call.
    let module = unsafe { GetModuleHandleW(module_name.as_ptr()) };
    if module.is_null() {
        return "unknown".to_owned();
    }
    // SAFETY: the exported name is a NUL-terminated ASCII string that lives
    // through the call.
    let address = unsafe { GetProcAddress(module, c"RtlGetVersion".as_ptr().cast()) };
    let Some(address) = address else {
        return "unknown".to_owned();
    };
    // SAFETY: `RtlGetVersion` is a documented ntdll export with this signature.
    let rtl_get_version: RtlGetVersion = unsafe { std::mem::transmute(address) };

    // SAFETY: `OSVERSIONINFOW` is a plain C struct for which all-zero is a
    // valid starting value, and the function fills the buffer we point it at.
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: `info` is a live, writable `OSVERSIONINFOW`.
    let status = unsafe { rtl_get_version(&mut info) };
    if status >= 0 {
        info.dwBuildNumber.to_string()
    } else {
        "unknown".to_owned()
    }
}

#[cfg(not(windows))]
fn os_build() -> String {
    "unknown".to_owned()
}

#[cfg(windows)]
fn ram_bytes() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    // SAFETY: `MEMORYSTATUSEX` is a plain C struct for which all-zero is a
    // valid starting value, and the API fills the buffer we point it at.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `status` is a live, writable `MEMORYSTATUSEX` with `dwLength`
    // set as the API requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        status.ullTotalPhys
    } else {
        0
    }
}

#[cfg(not(windows))]
fn ram_bytes() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_tag_fields_present() {
        let tag = detect();
        assert_eq!(tag.os, "windows");
        for field in [&tag.os, &tag.os_build, &tag.arch, &tag.cpu, &tag.rustc] {
            assert!(!field.is_empty());
        }
        assert!(tag.logical_cores >= 1);
        assert!(tag.ram_bytes > 0);
        assert_eq!(tag.cargo_profile, cargo_profile());
        assert_eq!(tag.dm_version, None);
        assert_eq!(tag.driver_registered, None);
        assert_eq!(tag.target, None);
        assert_eq!(tag.transport, None);
        assert_eq!(tag.sidecar, None);
    }
}
