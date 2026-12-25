//! The machine tag that decides whether a baseline is comparable.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cli::{Target, TransportChoice};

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
    pub iterations: usize,
    pub warmup: usize,
    pub scan_rows: usize,
    pub environments: usize,
    pub mock_mode: String,
    pub commit: String,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dll_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jar_sha256: Option<String>,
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
pub(crate) fn detect(
    iterations: usize,
    warmup: usize,
    scan_rows: usize,
    environments: usize,
    mock_mode: &str,
) -> MachineTag {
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
        iterations,
        warmup,
        scan_rows,
        environments,
        mock_mode: mock_mode.to_owned(),
        commit: current_commit(),
        dm_version: None,
        driver_registered: None,
        target: None,
        transport: None,
        sidecar: None,
        dll_sha256: None,
        jar_sha256: None,
    }
}

/// The effective mock-server mode recorded in the report: `"none"` for
/// `--local` and `--target sidecar`, and the `MOCK_SIDECAR_MODE` mapping for
/// `--target mock`.
pub(crate) fn mock_mode_for(target: Target, env: Option<&str>) -> String {
    match target {
        Target::Mock => normalize_mock_mode(env).to_owned(),
        Target::Local | Target::Sidecar => "none".to_owned(),
    }
}

/// Map a raw `MOCK_SIDECAR_MODE` value to the recorded mode. Only `"bench"`
/// and `"bench-floor"` are distinct; unset, empty, and any other value map to
/// `"ok"`.
pub(crate) fn normalize_mock_mode(value: Option<&str>) -> &'static str {
    match value {
        Some("bench") => "bench",
        Some("bench-floor") => "bench-floor",
        _ => "ok",
    }
}

/// Resolve the recorded commit: a non-empty `FLEX_ODBC_PERF_COMMIT` override,
/// otherwise the trimmed git HEAD, otherwise `"unknown"`.
fn current_commit() -> String {
    let override_value =
        std::env::var_os("FLEX_ODBC_PERF_COMMIT").and_then(|value| value.into_string().ok());
    resolve_commit(override_value.as_deref(), git_head)
}

fn resolve_commit(override_value: Option<&str>, git: impl FnOnce() -> Option<String>) -> String {
    if let Some(value) = override_value {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    git()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn git_head() -> Option<String> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// The lowercase hex SHA-256 of a byte slice.
pub(crate) fn sha256_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push(HEX[usize::from(byte >> 4)] as char);
        hex.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    hex
}

/// The lowercase hex SHA-256 of a file.
pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("failed to read {} for hashing: {error}", path.display()))?;
    Ok(sha256_bytes(&bytes))
}

/// The lowercase hex SHA-256 of the first whitespace-separated `.jar` token in
/// a sidecar command that resolves to an existing file.
pub(crate) fn jar_sha256_for_command(command: &str) -> Result<Option<String>, String> {
    for token in command.split_whitespace() {
        if token.ends_with(".jar") {
            let path = Path::new(token);
            if path.is_file() {
                return sha256_file(path).map(Some);
            }
        }
    }
    Ok(None)
}

/// The artifact digest for a transport: the `--dll` path, or `FLEX_ODBC_DLL`
/// for `--dm`; absent for `--library` and `--local`.
fn dll_sha256(
    transport: &TransportChoice,
    dm_env: Option<&Path>,
) -> Result<Option<String>, String> {
    match transport {
        TransportChoice::Library => Ok(None),
        TransportChoice::Dll(path) => sha256_file(path).map(Some),
        TransportChoice::Dm => match dm_env {
            Some(path) => sha256_file(path).map(Some),
            None => Ok(None),
        },
    }
}

/// Record the artifact digests a mock or sidecar run used.
pub(crate) fn apply_artifact_identity(
    tag: &mut MachineTag,
    transport: &TransportChoice,
    sidecar: Option<&str>,
    dm_env: Option<&Path>,
) -> Result<(), String> {
    tag.dll_sha256 = dll_sha256(transport, dm_env)?;
    tag.jar_sha256 = match sidecar {
        Some(command) => jar_sha256_for_command(command)?,
        None => None,
    };
    Ok(())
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
    use crate::cli::Target;
    use serde_json::Value;

    #[test]
    fn machine_tag_fields_present() {
        let tag = detect(3, 1, 250, 2, "bench");
        assert_eq!(tag.os, "windows");
        for field in [&tag.os, &tag.os_build, &tag.arch, &tag.cpu, &tag.rustc] {
            assert!(!field.is_empty());
        }
        assert!(!tag.commit.is_empty());
        assert!(tag.logical_cores >= 1);
        assert!(tag.ram_bytes > 0);
        assert_eq!(tag.cargo_profile, cargo_profile());
        assert_eq!(tag.iterations, 3);
        assert_eq!(tag.warmup, 1);
        assert_eq!(tag.scan_rows, 250);
        assert_eq!(tag.environments, 2);
        assert_eq!(tag.mock_mode, "bench");
        assert_eq!(tag.dm_version, None);
        assert_eq!(tag.driver_registered, None);
        assert_eq!(tag.target, None);
        assert_eq!(tag.transport, None);
        assert_eq!(tag.sidecar, None);
        assert_eq!(tag.dll_sha256, None);
        assert_eq!(tag.jar_sha256, None);

        // A plain `--library` run carries no digest even when a sidecar
        // command names a missing JAR.
        let mut library_tag = detect(3, 1, 250, 2, "bench");
        apply_artifact_identity(
            &mut library_tag,
            &TransportChoice::Library,
            Some("java -jar missing.jar"),
            None,
        )
        .expect("the library identity");
        assert_eq!(library_tag.dll_sha256, None);
        assert_eq!(library_tag.jar_sha256, None);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn artifact_digest_missing_file_errors() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let missing = directory.path().join("does-not-exist.dll");
        assert!(!missing.exists());

        let mut dll_tag = detect(30, 5, 1_000_000, 4, "none");
        let dll_error = apply_artifact_identity(
            &mut dll_tag,
            &TransportChoice::Dll(missing.clone()),
            None,
            None,
        )
        .expect_err("a missing DLL path is an error");
        assert!(dll_error.contains(&missing.display().to_string()));
        assert!(dll_error.contains("failed to read"));
        assert!(dll_error.contains("for hashing"));

        let mut dm_tag = detect(30, 5, 1_000_000, 4, "none");
        let dm_error = apply_artifact_identity(
            &mut dm_tag,
            &TransportChoice::Dm,
            None,
            Some(missing.as_path()),
        )
        .expect_err("a missing DM path is an error");
        assert!(dm_error.contains(&missing.display().to_string()));
        assert!(dm_error.contains("failed to read"));
        assert!(dm_error.contains("for hashing"));

        let mut library_tag = detect(30, 5, 1_000_000, 4, "none");
        apply_artifact_identity(&mut library_tag, &TransportChoice::Library, None, None)
            .expect("the library identity succeeds");
        assert_eq!(library_tag.dll_sha256, None);
        assert_eq!(library_tag.jar_sha256, None);
    }

    #[test]
    fn commit_resolution() {
        assert_eq!(
            resolve_commit(Some("abc123"), || Some("def456".to_owned())),
            "abc123"
        );
        assert_eq!(
            resolve_commit(Some(""), || Some("  def456\n".to_owned())),
            "def456"
        );
        assert_eq!(
            resolve_commit(Some("   "), || Some("def456".to_owned())),
            "def456"
        );
        assert_eq!(
            resolve_commit(None, || Some("  def456\n".to_owned())),
            "def456"
        );
        assert_eq!(resolve_commit(None, || None), "unknown");
        assert_eq!(resolve_commit(None, || Some(String::new())), "unknown");
        assert_eq!(resolve_commit(None, || Some("  \n".to_owned())), "unknown");
    }

    #[test]
    fn mock_mode_mapping() {
        assert_eq!(normalize_mock_mode(None), "ok");
        assert_eq!(normalize_mock_mode(Some("")), "ok");
        assert_eq!(normalize_mock_mode(Some("ok")), "ok");
        assert_eq!(normalize_mock_mode(Some("other")), "ok");
        assert_eq!(normalize_mock_mode(Some("bench")), "bench");
        assert_eq!(normalize_mock_mode(Some("bench-floor")), "bench-floor");

        assert_eq!(mock_mode_for(Target::Mock, None), "ok");
        assert_eq!(mock_mode_for(Target::Mock, Some("")), "ok");
        assert_eq!(mock_mode_for(Target::Mock, Some("bench")), "bench");
        assert_eq!(
            mock_mode_for(Target::Mock, Some("bench-floor")),
            "bench-floor"
        );
        assert_eq!(mock_mode_for(Target::Local, Some("bench")), "none");
        assert_eq!(mock_mode_for(Target::Sidecar, Some("bench")), "none");
    }

    #[test]
    #[allow(clippy::expect_used, clippy::too_many_lines)]
    fn artifact_digest_presence_and_comparison() {
        use crate::report::{Baseline, BaselinePhase, PhaseReport, compare};

        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_bytes(b"abc"), expected);

        let directory = tempfile::tempdir().expect("a temp directory");
        let dll_path = directory.path().join("flex_odbc.dll");
        std::fs::write(&dll_path, b"abc").expect("the DLL fixture");
        assert_eq!(sha256_file(&dll_path).expect("the file hashes"), expected);

        // `--dll PATH` hashes the path; `--dm` hashes FLEX_ODBC_DLL; `--library`
        // has none.
        let mut tag = detect(30, 5, 1_000_000, 4, "none");
        apply_artifact_identity(
            &mut tag,
            &TransportChoice::Dll(dll_path.clone()),
            None,
            None,
        )
        .expect("the dll identity");
        assert_eq!(tag.dll_sha256.as_deref(), Some(expected));
        assert_eq!(tag.jar_sha256, None);

        let mut dm_tag = detect(30, 5, 1_000_000, 4, "none");
        apply_artifact_identity(
            &mut dm_tag,
            &TransportChoice::Dm,
            None,
            Some(dll_path.as_path()),
        )
        .expect("the dm identity");
        assert_eq!(dm_tag.dll_sha256.as_deref(), Some(expected));

        let mut library_tag = detect(30, 5, 1_000_000, 4, "none");
        apply_artifact_identity(&mut library_tag, &TransportChoice::Library, None, None)
            .expect("the library identity");
        assert_eq!(library_tag.dll_sha256, None);

        // The JAR digest uses the first whitespace-separated `.jar` token that
        // resolves to an existing file.
        let first_jar = directory.path().join("first.jar");
        let second_jar = directory.path().join("second.jar");
        std::fs::write(&first_jar, b"abc").expect("the first jar");
        std::fs::write(&second_jar, b"other").expect("the second jar");
        let command = format!(
            "java -cp missing.jar {} {}",
            first_jar.display(),
            second_jar.display()
        );
        assert_eq!(
            jar_sha256_for_command(&command)
                .expect("the command hashes")
                .as_deref(),
            Some(expected)
        );
        assert_eq!(
            jar_sha256_for_command("java -jar missing.jar").expect("a missing jar is absent"),
            None
        );

        let mut sidecar_tag = detect(30, 5, 1_000_000, 4, "none");
        apply_artifact_identity(
            &mut sidecar_tag,
            &TransportChoice::Library,
            Some(&command),
            None,
        )
        .expect("the sidecar identity");
        assert_eq!(sidecar_tag.dll_sha256, None);
        assert_eq!(sidecar_tag.jar_sha256.as_deref(), Some(expected));

        // `commit`, `cpu`, `dll_sha256`, and `jar_sha256` are provenance only:
        // a changed, missing, or baseline-absent identity key still matches in
        // an absolute comparison.
        let phases = vec![PhaseReport {
            name: "phase.a".to_owned(),
            samples: 1,
            p50_ns: 100_000.0,
            p95_ns: 100_000.0,
            p99_ns: 100_000.0,
            throughput_per_sec: 0.0,
        }];
        let baseline_for = |tag: &MachineTag| Baseline {
            tolerance_percent: 200.0,
            machine_tag: match serde_json::to_value(tag).expect("the tag serializes") {
                Value::Object(map) => map,
                other => panic!("the tag is not an object: {other}"),
            },
            phases: vec![BaselinePhase {
                name: "phase.a".to_owned(),
                p95_ns: 100_000.0,
                tolerance_percent: None,
            }],
        };
        let mut full = tag;
        full.jar_sha256 = Some(expected.to_owned());
        assert!(
            compare(&full, &phases, &baseline_for(&full), &[])
                .expect("compared")
                .matched
        );
        let mut changed_commit = full.clone();
        changed_commit.commit = "another commit".to_owned();
        assert!(
            compare(&changed_commit, &phases, &baseline_for(&full), &[])
                .expect("compared")
                .matched,
            "a changed commit still matches"
        );
        let mut changed_cpu = full.clone();
        changed_cpu.cpu = "another cpu".to_owned();
        assert!(
            compare(&changed_cpu, &phases, &baseline_for(&full), &[])
                .expect("compared")
                .matched,
            "a changed cpu still matches"
        );
        type TagEdit = (&'static str, fn(&mut MachineTag));
        let changes: [TagEdit; 2] = [
            ("dll_sha256", |tag| tag.dll_sha256 = Some("00".repeat(32))),
            ("jar_sha256", |tag| tag.jar_sha256 = Some("11".repeat(32))),
        ];
        for (key, change) in changes {
            let mut changed = full.clone();
            change(&mut changed);
            let comparison =
                compare(&changed, &phases, &baseline_for(&full), &[]).expect("a comparison");
            assert!(comparison.matched, "a changed {key} still matches");
        }
        let absences: [TagEdit; 2] = [
            ("dll_sha256", |tag| tag.dll_sha256 = None),
            ("jar_sha256", |tag| tag.jar_sha256 = None),
        ];
        for (key, clear) in absences {
            let mut absent = full.clone();
            clear(&mut absent);
            assert!(
                compare(&absent, &phases, &baseline_for(&full), &[])
                    .expect("compared")
                    .matched,
                "an absent {key} still matches"
            );
            let mut baseline_absent = baseline_for(&full);
            baseline_absent.machine_tag.remove(key);
            assert!(
                compare(&full, &phases, &baseline_absent, &[])
                    .expect("compared")
                    .matched,
                "a baseline-absent {key} still matches"
            );
        }
        // A changed non-provenance key still mismatches in an absolute comparison.
        let mut changed_rustc = full.clone();
        changed_rustc.rustc = "rustc other".to_owned();
        let comparison =
            compare(&changed_rustc, &phases, &baseline_for(&full), &[]).expect("compared");
        assert!(
            !comparison.matched,
            "a changed non-provenance key still mismatches"
        );
    }
}
