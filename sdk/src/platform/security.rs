//! Launch-path DACL verification.
//!
//! The host launches a sidecar only when the executable and its containing
//! directories cannot be rewritten or renamed by another principal between
//! configuration discovery and the spawn. The executable is opened with
//! read-only sharing and `FILE_FLAG_OPEN_REPARSE_POINT`; the check refuses a
//! reparse point, a final path that differs from the configured path, and any
//! write-granting access-allowed ACE for an unaccepted principal on the file,
//! its immediate parent, or an ancestor up to the volume root (ADR 0042 decision 2). The
//! accepted principals are the current user, Administrators, Local System, and
//! TrustedInstaller, plus OWNER RIGHTS when the owner is one of those.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, Prefix};
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, LocalFree};
use windows_sys::Win32::Globalization::CompareStringOrdinal;
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, EqualSid, GetLengthSid, GetTokenInformation,
    MapGenericMask, OWNER_SECURITY_INFORMATION, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_EXECUTE,
    FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ, GetDriveTypeW,
    GetFileInformationByHandle, GetFinalPathNameByHandleW, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// `DELETE` standard access right.
const DELETE: u32 = 0x0001_0000;
/// `WRITE_DAC` standard access right.
const WRITE_DAC: u32 = 0x0004_0000;
/// `WRITE_OWNER` standard access right.
const WRITE_OWNER: u32 = 0x0008_0000;
/// `READ_CONTROL` standard access right.
const READ_CONTROL: u32 = 0x0002_0000;
/// `FILE_READ_ATTRIBUTES` access right.
const FILE_READ_ATTRIBUTES: u32 = 0x0000_0080;
/// `FILE_WRITE_DATA` file access right.
const FILE_WRITE_DATA: u32 = 0x0000_0002;
/// `FILE_APPEND_DATA` file access right.
const FILE_APPEND_DATA: u32 = 0x0000_0004;
/// `FILE_WRITE_EA` file access right.
const FILE_WRITE_EA: u32 = 0x0000_0010;
/// `FILE_WRITE_ATTRIBUTES` file access right.
const FILE_WRITE_ATTRIBUTES: u32 = 0x0000_0100;
/// `FILE_ADD_FILE` directory access right (same bit as `FILE_WRITE_DATA`).
const FILE_ADD_FILE: u32 = 0x0000_0002;
/// `FILE_ADD_SUBDIRECTORY` directory access right (same bit as
/// `FILE_APPEND_DATA`).
const FILE_ADD_SUBDIRECTORY: u32 = 0x0000_0004;
/// `FILE_DELETE_CHILD` directory access right.
const FILE_DELETE_CHILD: u32 = 0x0000_0040;
/// `DRIVE_FIXED` from `GetDriveTypeW`.
const DRIVE_FIXED: u32 = 3;
/// `INHERIT_ONLY_ACE`: the ACE applies only to children, not the object.
const INHERIT_ONLY_ACE: u8 = 0x08;

/// The write-specific rights; `READ_CONTROL` and `SYNCHRONIZE`, which
/// `FILE_GENERIC_WRITE` also carries, are not write rights.
const WRITE_MASK: u32 = FILE_WRITE_DATA
    | FILE_APPEND_DATA
    | FILE_WRITE_EA
    | FILE_WRITE_ATTRIBUTES
    | DELETE
    | WRITE_DAC
    | WRITE_OWNER;

/// The immediate parent's directory write mask (ADR 0042 decision 3).
pub(crate) const PARENT_WRITE_MASK: u32 =
    FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;

/// The ancestor directories' write mask: only deleting or renaming a child
/// directory, or rewriting its DACL or owner, affects the executable.
pub(crate) const ANCESTOR_WRITE_MASK: u32 = DELETE | FILE_DELETE_CHILD | WRITE_DAC | WRITE_OWNER;

/// `ACCESS_ALLOWED_ACE_TYPE`.
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0x0;
/// `ACCESS_DENIED_ACE_TYPE`.
const ACCESS_DENIED_ACE_TYPE: u8 = 0x1;
/// `SYSTEM_AUDIT_ACE_TYPE`.
const SYSTEM_AUDIT_ACE_TYPE: u8 = 0x2;
/// `SYSTEM_ALARM_ACE_TYPE`.
const SYSTEM_ALARM_ACE_TYPE: u8 = 0x3;
/// `ACCESS_ALLOWED_OBJECT_ACE_TYPE`.
const ACCESS_ALLOWED_OBJECT_ACE_TYPE: u8 = 0x5;
/// `ACCESS_DENIED_OBJECT_ACE_TYPE`.
const ACCESS_DENIED_OBJECT_ACE_TYPE: u8 = 0x6;
/// `SYSTEM_AUDIT_OBJECT_ACE_TYPE`.
const SYSTEM_AUDIT_OBJECT_ACE_TYPE: u8 = 0x7;
/// `SYSTEM_ALARM_OBJECT_ACE_TYPE`.
const SYSTEM_ALARM_OBJECT_ACE_TYPE: u8 = 0x8;
/// `ACCESS_ALLOWED_CALLBACK_ACE_TYPE`.
const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 0x9;
/// `ACCESS_DENIED_CALLBACK_ACE_TYPE`.
const ACCESS_DENIED_CALLBACK_ACE_TYPE: u8 = 0xA;
/// `ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE`.
const ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE: u8 = 0xB;
/// `ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE`.
const ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE: u8 = 0xC;
/// `SYSTEM_AUDIT_CALLBACK_ACE_TYPE`.
const SYSTEM_AUDIT_CALLBACK_ACE_TYPE: u8 = 0xD;
/// `SYSTEM_ALARM_CALLBACK_ACE_TYPE`.
const SYSTEM_ALARM_CALLBACK_ACE_TYPE: u8 = 0xE;
/// `SYSTEM_AUDIT_CALLBACK_OBJECT_ACE_TYPE`.
const SYSTEM_AUDIT_CALLBACK_OBJECT_ACE_TYPE: u8 = 0xF;
/// `SYSTEM_ALARM_CALLBACK_OBJECT_ACE_TYPE`.
const SYSTEM_ALARM_CALLBACK_OBJECT_ACE_TYPE: u8 = 0x10;
/// `ACE_OBJECT_TYPE_PRESENT` object-ACE flag.
const ACE_OBJECT_TYPE_PRESENT: u32 = 0x1;
/// `ACE_INHERITED_OBJECT_TYPE_PRESENT` object-ACE flag.
const ACE_INHERITED_OBJECT_TYPE_PRESENT: u32 = 0x2;

/// The fixed diagnostic for a file ACL that cannot be fully interpreted.
const UNVERIFIABLE: &str = "the file's access control could not be verified";
/// The fixed diagnostic for a directory ACL that cannot be fully interpreted.
const DIRECTORY_UNVERIFIABLE: &str = "the directory's access control could not be verified";
/// The fixed diagnostic for a directory that cannot be opened with read sharing.
const DIRECTORY_OPEN: &str = "the directory could not be opened for a write-sharing check";
/// The fixed diagnostic for a directory that grants write to another principal.
const DIRECTORY_GRANTS: &str = "the directory grants write access to another principal";
/// The fixed diagnostic for a file that grants write to another principal.
const FILE_GRANTS: &str = "the file grants write access to another principal";

/// The longest DACL walk accepted before the DACL is treated as unreadable.
const MAX_ACES: u32 = 4096;

/// The size of the `ACL` header; ACEs start immediately after it.
const ACL_HEADER_SIZE: usize = 8;

/// The size of an `ACE_HEADER`.
const ACE_HEADER_SIZE: usize = std::mem::size_of::<ACE_HEADER>();

/// The largest token-information buffer accepted for the current user SID.
const MAX_TOKEN_INFO: u32 = 4096;

/// Which object kind a DACL walk is checking; selects the fixed fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DaclSubject {
    /// The launch executable.
    File,
    /// The executable's immediate parent or an ancestor directory.
    Directory,
}

impl DaclSubject {
    /// The fragment for an ACL that cannot be fully interpreted.
    fn unverifiable(self) -> &'static str {
        match self {
            Self::File => UNVERIFIABLE,
            Self::Directory => DIRECTORY_UNVERIFIABLE,
        }
    }

    /// The fragment for a write grant to an unaccepted principal.
    fn grants(self) -> &'static str {
        match self {
            Self::File => FILE_GRANTS,
            Self::Directory => DIRECTORY_GRANTS,
        }
    }
}

/// Check that `path` grants write access only to accepted principals.
///
/// The returned reason is a fixed diagnostic fragment; it never contains a
/// SID, ACE, or path text.
#[allow(dead_code)] // kept for callers that only need the check; used by tests.
pub(crate) fn check_launch_path_dacl(path: &Path) -> Result<(), &'static str> {
    drop(check_launch_path_dacl_guard(path)?);
    Ok(())
}

/// A checked executable file and its immediate-parent directory held open with
/// read-only sharing, denying write, delete, and rename while the guard is
/// alive (ADR 0042 decision 4).
pub(crate) struct LaunchPathGuard {
    file: FileHandle,
    _parent: FileHandle,
}

impl LaunchPathGuard {
    /// The SHA-256 of the held executable handle.
    pub(crate) fn sha256(&self) -> std::io::Result<[u8; 32]> {
        crate::platform::handle_sha256(self.file.raw())
    }
}

/// The volume root plus each directory down to the immediate parent.
struct NormalizedLaunchPath {
    /// The normalized configured path (`C:\...\sidecar.exe`, no `\\?\`).
    full: Vec<u16>,
    /// Directory prefixes top-down, from the volume root to the immediate
    /// parent inclusive.
    directories: Vec<Vec<u16>>,
}

/// Check that `path` and its containing directories grant write access only to
/// accepted principals, returning a guard that keeps the checked executable and
/// immediate-parent directory open until dropped.
pub(crate) fn check_launch_path_dacl_guard(path: &Path) -> Result<LaunchPathGuard, &'static str> {
    let normalized = normalize_launch_path(path).ok_or(UNVERIFIABLE)?;
    let file =
        open_for_check(path).ok_or("the file could not be opened for a write-sharing check")?;
    let current_user = current_user_sid().ok_or(UNVERIFIABLE)?;
    check_launch_file_handle(file.raw(), &current_user, &normalized)?;
    let parent = walk_launch_directories(&normalized.directories, &current_user)?;
    // Re-verify the held executable after the immediate-parent handle is
    // held, so a parent swapped between the first check and the directory
    // walk is refused (ADR 0042 decision 2).
    check_launch_file_handle(file.raw(), &current_user, &normalized)?;
    Ok(LaunchPathGuard {
        file,
        _parent: parent,
    })
}

/// Check the executable handle's reparse state, final path, and DACL.
fn check_launch_file_handle(
    handle: HANDLE,
    current_user: &[u8],
    normalized: &NormalizedLaunchPath,
) -> Result<(), &'static str> {
    let info = file_information(handle).ok_or(UNVERIFIABLE)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(UNVERIFIABLE);
    }
    let final_path = final_path(handle).ok_or(UNVERIFIABLE)?;
    if !wide_eq_ignore_case(strip_verbatim_prefix(&final_path), &normalized.full) {
        return Err(UNVERIFIABLE);
    }
    let descriptor = SecurityDescriptor::read(handle).ok_or(UNVERIFIABLE)?;
    if descriptor.dacl.is_null() {
        return Err(UNVERIFIABLE);
    }
    walk_dacl(
        descriptor.dacl,
        current_user,
        descriptor.owner,
        WRITE_MASK,
        DaclSubject::File,
    )
}

/// Walk the volume root down to the immediate parent, holding every directory
/// handle until the walk completes, then drop the ancestors and keep the
/// immediate-parent handle.
fn walk_launch_directories(
    directories: &[Vec<u16>],
    current_user: &[u8],
) -> Result<FileHandle, &'static str> {
    let mut held = Vec::with_capacity(directories.len());
    let last = directories.len().saturating_sub(1);
    for (index, directory) in directories.iter().enumerate() {
        let handle = open_directory_wide(directory).ok_or(DIRECTORY_OPEN)?;
        let mask = if index == last {
            PARENT_WRITE_MASK
        } else {
            ANCESTOR_WRITE_MASK
        };
        check_directory_handle(handle.raw(), current_user, mask)?;
        held.push(handle);
    }
    // The immediate parent is the last handle; the ancestors drop here.
    held.pop().ok_or(UNVERIFIABLE)
}

/// Check one directory handle's reparse state and DACL.
fn check_directory_handle(
    handle: HANDLE,
    current_user: &[u8],
    mask: u32,
) -> Result<(), &'static str> {
    let info = file_information(handle).ok_or(DIRECTORY_UNVERIFIABLE)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(DIRECTORY_UNVERIFIABLE);
    }
    let descriptor = SecurityDescriptor::read(handle).ok_or(DIRECTORY_UNVERIFIABLE)?;
    if descriptor.dacl.is_null() {
        return Err(DIRECTORY_UNVERIFIABLE);
    }
    walk_dacl(
        descriptor.dacl,
        current_user,
        descriptor.owner,
        mask,
        DaclSubject::Directory,
    )
}

/// Open one directory with `FILE_FLAG_BACKUP_SEMANTICS |
/// FILE_FLAG_OPEN_REPARSE_POINT`, refuse a reparse point, and walk its DACL
/// with `mask` (ADR 0042 decision 2).
#[allow(dead_code)] // directory check entrypoint; used by tests.
pub(crate) fn check_launch_directory_dacl(path: &Path, mask: u32) -> Result<(), &'static str> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let handle = open_directory_wide(&wide).ok_or(DIRECTORY_OPEN)?;
    let current_user = current_user_sid().ok_or(DIRECTORY_UNVERIFIABLE)?;
    check_directory_handle(handle.raw(), &current_user, mask)
}

/// Check that the held executable handle hashes to `expected`.
///
/// Returns a fixed diagnostic fragment on a mismatch or an unreadable file;
/// the fragment never contains a path or digest.
pub(crate) fn check_launch_path_sha256(
    guard: &LaunchPathGuard,
    expected: [u8; 32],
) -> Result<(), &'static str> {
    let digest = guard
        .sha256()
        .map_err(|_| "the file could not be read for the SHA-256 check")?;
    if digest == expected {
        Ok(())
    } else {
        Err("the file's SHA-256 does not match SidecarLaunchSha256")
    }
}

/// Validate and normalize a configured launch path (ADR 0042 decision 2).
///
/// Refuses `..`, `\\?\`/`\\.\` prefixes, UNC and device paths, a component
/// ending in a dot or space, non-fixed drives, trailing separators, and paths
/// without a plain drive letter.
fn normalize_launch_path(path: &Path) -> Option<NormalizedLaunchPath> {
    let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    let verbatim: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    let device: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'.' as u16, b'\\' as u16];
    if raw.get(..4) == Some(&verbatim) || raw.get(..4) == Some(&device) {
        return None;
    }
    let mut drive: Option<u16> = None;
    let mut has_root = false;
    let mut components: Vec<Vec<u16>> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) if drive.is_none() => drive = Some(letter as u16),
                _ => return None,
            },
            Component::RootDir => {
                if drive.is_none() || has_root {
                    return None;
                }
                has_root = true;
            }
            Component::CurDir | Component::ParentDir => return None,
            Component::Normal(name) => {
                if !has_root {
                    return None;
                }
                let wide: Vec<u16> = name.encode_wide().collect();
                let last = *wide.last()?;
                if last == u16::from(b'.') || last == u16::from(b' ') {
                    return None;
                }
                components.push(wide);
            }
        }
    }
    let drive = drive?;
    if !has_root || components.is_empty() {
        return None;
    }
    let root: [u16; 4] = [drive, u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` is a NUL-terminated wide string.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    let separator = u16::from(b'\\');
    let mut full = vec![drive, u16::from(b':'), separator];
    for (index, component) in components.iter().enumerate() {
        if index > 0 {
            full.push(separator);
        }
        full.extend_from_slice(component);
    }
    let mut directories = Vec::with_capacity(components.len());
    let mut current = vec![drive, u16::from(b':'), separator];
    directories.push(current.clone());
    for component in &components[..components.len() - 1] {
        current.push(separator);
        current.extend_from_slice(component);
        directories.push(current.clone());
    }
    Some(NormalizedLaunchPath { full, directories })
}

/// Strip the `\\?\` prefix `GetFinalPathNameByHandleW` adds.
fn strip_verbatim_prefix(path: &[u16]) -> &[u16] {
    const VERBATIM: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if path.get(..4) == Some(&VERBATIM) {
        &path[4..]
    } else {
        path
    }
}

/// Full case-insensitive comparison of two wide paths (`CompareStringOrdinal`
/// with `bIgnoreCase`).
fn wide_eq_ignore_case(left: &[u16], right: &[u16]) -> bool {
    const CSTR_EQUAL: i32 = 2;
    let Ok(left_len) = i32::try_from(left.len()) else {
        return false;
    };
    let Ok(right_len) = i32::try_from(right.len()) else {
        return false;
    };
    // SAFETY: both slices are valid for their stated lengths; `1` sets
    // `bIgnoreCase`.
    unsafe {
        CompareStringOrdinal(left.as_ptr(), left_len, right.as_ptr(), right_len, 1) == CSTR_EQUAL
    }
}

/// The SID location within an access-allowed ACE.
enum AllowedAce {
    /// A plain or callback access-allowed ACE: mask at 4, SID at 8.
    Plain,
    /// An object or callback-object access-allowed ACE: mask at 4, flags at
    /// 8, optional object GUIDs, then the SID.
    Object,
}

/// Walk every ACE of `dacl`, refusing grants of any right in `write_mask` to
/// unaccepted principals and failing closed on any ACL that cannot be fully
/// interpreted. Inherit-only ACEs and non-access system ACE types are skipped;
/// unknown ACE types fail closed.
fn walk_dacl(
    dacl: *const ACL,
    current_user: &[u8],
    owner: PSID,
    write_mask: u32,
    subject: DaclSubject,
) -> Result<(), &'static str> {
    // SAFETY: `dacl` is null or points at a live ACL header.
    let Some(dacl) = (unsafe { dacl.as_ref() }) else {
        return Err(subject.unverifiable());
    };
    let (ace_count, acl_size) = (dacl.AceCount as u32, dacl.AclSize as usize);
    if ace_count > MAX_ACES || acl_size < ACL_HEADER_SIZE {
        return Err(subject.unverifiable());
    }
    // SAFETY: `dacl` is a live reference to an ACL header followed by
    // `acl_size` bytes within the descriptor.
    let bytes = unsafe { std::slice::from_raw_parts(dacl as *const ACL as *const u8, acl_size) };
    let mut offset = ACL_HEADER_SIZE;
    for _ in 0..ace_count {
        if offset + ACE_HEADER_SIZE > bytes.len() {
            return Err(subject.unverifiable());
        }
        let header = &bytes[offset..offset + ACE_HEADER_SIZE];
        let kind_byte = header[0];
        let ace_flags = header[1];
        let size = u16::from_le_bytes([header[2], header[3]]) as usize;
        if size < ACE_HEADER_SIZE || offset + size > bytes.len() {
            return Err(subject.unverifiable());
        }
        let ace = &bytes[offset..offset + size];
        offset += size;
        let kind = match kind_byte {
            ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => AllowedAce::Plain,
            ACCESS_ALLOWED_OBJECT_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE => {
                AllowedAce::Object
            }
            // Deny, audit, and alarm ACEs never grant access.
            ACCESS_DENIED_ACE_TYPE
            | ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE
            | SYSTEM_AUDIT_ACE_TYPE
            | SYSTEM_ALARM_ACE_TYPE
            | SYSTEM_AUDIT_OBJECT_ACE_TYPE
            | SYSTEM_ALARM_OBJECT_ACE_TYPE
            | SYSTEM_AUDIT_CALLBACK_ACE_TYPE
            | SYSTEM_ALARM_CALLBACK_ACE_TYPE
            | SYSTEM_AUDIT_CALLBACK_OBJECT_ACE_TYPE
            | SYSTEM_ALARM_CALLBACK_OBJECT_ACE_TYPE => continue,
            // Non-access system ACE types: mandatory label, resource attribute,
            // scoped policy, process trust label, access filter.
            0x11..=0x15 => continue,
            // An unknown type might grant access; fail closed.
            _ => return Err(subject.unverifiable()),
        };
        // An inherit-only ACE applies only to children, not to this object.
        if ace_flags & INHERIT_ONLY_ACE != 0 {
            continue;
        }
        // Every access-allowed ACE type carries its mask at offset 4.
        if ace.len() < 8 {
            return Err(subject.unverifiable());
        }
        let mut mask = u32::from_le_bytes([ace[4], ace[5], ace[6], ace[7]]);
        let mapping = file_generic_mapping();
        // SAFETY: `mask` and `mapping` are valid for the call.
        unsafe { MapGenericMask(&mut mask, &mapping) };
        if mask & write_mask == 0 {
            continue;
        }
        let sid_offset = match kind {
            AllowedAce::Plain => 8,
            AllowedAce::Object => {
                if ace.len() < 12 {
                    return Err(subject.unverifiable());
                }
                let flags = u32::from_le_bytes([ace[8], ace[9], ace[10], ace[11]]);
                let mut offset = 12;
                if flags & ACE_OBJECT_TYPE_PRESENT != 0 {
                    offset += 16;
                }
                if flags & ACE_INHERITED_OBJECT_TYPE_PRESENT != 0 {
                    offset += 16;
                }
                offset
            }
        };
        // A SID is at least its 8-byte header.
        if ace.len() < sid_offset + 8 {
            return Err(subject.unverifiable());
        }
        let sid = ace[sid_offset..].as_ptr() as PSID;
        // SAFETY: `sid` points at the SID header within the ACE.
        let sid_length = unsafe { GetLengthSid(sid) } as usize;
        if sid_length < 8 || sid_offset + sid_length > ace.len() {
            return Err(subject.unverifiable());
        }
        if !is_accepted_principal(sid, current_user, owner) {
            return Err(subject.grants());
        }
    }
    Ok(())
}

/// A WinHTTP-style file handle closed on drop.
struct FileHandle(HANDLE);

impl FileHandle {
    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for FileHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by CreateFileW and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn open_for_check(path: &Path) -> Option<FileHandle> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated and the remaining arguments are
    // documented constants or null defaults.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    if raw.is_null() || raw == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return None;
    }
    Some(FileHandle(raw))
}

/// Open a directory with backup semantics and `FILE_FLAG_OPEN_REPARSE_POINT`,
/// sharing only for reading so the handle denies delete and rename.
fn open_directory_wide(wide: &[u16]) -> Option<FileHandle> {
    let mut wide = wide.to_vec();
    wide.push(0);
    // SAFETY: `wide` is NUL-terminated and the remaining arguments are
    // documented constants or null defaults.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            READ_CONTROL | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    if raw.is_null() || raw == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return None;
    }
    Some(FileHandle(raw))
}

/// Read a handle's file attributes and identity information.
fn file_information(handle: HANDLE) -> Option<BY_HANDLE_FILE_INFORMATION> {
    // SAFETY: a zeroed information structure is valid before the call.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `handle` is live and `info` is writable.
    let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
    (ok != 0).then_some(info)
}

/// Read the final path of `handle`, without the trailing NUL.
fn final_path(handle: HANDLE) -> Option<Vec<u16>> {
    let mut capacity: u32 = 260;
    loop {
        let mut buffer = vec![0_u16; capacity as usize];
        // SAFETY: `handle` is live and `buffer` is writable for `capacity`
        // UTF-16 units; flags 0 requests the normalized DOS path.
        let length = unsafe { GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), capacity, 0) };
        if length == 0 {
            return None;
        }
        if length < capacity {
            buffer.truncate(length as usize);
            return Some(buffer);
        }
        capacity = length.saturating_add(1);
        if capacity > 65_536 {
            return None;
        }
    }
}

/// The security descriptor returned by GetSecurityInfo, freed on drop.
struct SecurityDescriptor {
    raw: *mut c_void,
    owner: PSID,
    dacl: *mut ACL,
}

impl SecurityDescriptor {
    fn read(handle: HANDLE) -> Option<Self> {
        let mut owner = std::mem::MaybeUninit::<PSID>::uninit();
        let mut dacl = std::mem::MaybeUninit::<*mut ACL>::uninit();
        let mut raw = std::mem::MaybeUninit::<*mut c_void>::uninit();
        // SAFETY: `handle` is live; the out-pointers receive the descriptor
        // and its owner/DACL pointers, all freed together below.
        let status = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
                owner.as_mut_ptr(),
                ptr::null_mut(),
                dacl.as_mut_ptr(),
                ptr::null_mut(),
                raw.as_mut_ptr(),
            )
        };
        if status != 0 {
            return None;
        }
        // SAFETY: GetSecurityInfo succeeded and initialized all three
        // out-pointers.
        let (owner, dacl, raw) =
            unsafe { (owner.assume_init(), dacl.assume_init(), raw.assume_init()) };
        if raw.is_null() {
            return None;
        }
        Some(Self { raw, owner, dacl })
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: GetSecurityInfo allocated the descriptor with LocalAlloc.
        unsafe { LocalFree(self.raw) };
    }
}

fn file_generic_mapping() -> windows_sys::Win32::Security::GENERIC_MAPPING {
    windows_sys::Win32::Security::GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ,
        GenericWrite: FILE_GENERIC_WRITE,
        GenericExecute: FILE_GENERIC_EXECUTE,
        GenericAll: windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS,
    }
}

/// The current process user's SID as owned bytes.
fn current_user_sid() -> Option<Vec<u8>> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo handle; `token` receives a
    // real handle closed by the guard below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0
        || token.is_null()
    {
        return None;
    }
    let token = FileHandle(token);
    let mut needed: u32 = 0;
    // SAFETY: a null buffer with zero length asks for the required size.
    unsafe { GetTokenInformation(token.raw(), TokenUser, ptr::null_mut(), 0, &mut needed) };
    if needed == 0 || needed > MAX_TOKEN_INFO {
        return None;
    }
    let mut buffer = vec![0_u8; needed as usize];
    // SAFETY: `buffer` is writable for `needed` bytes and stays alive until
    // the SID is copied out.
    if unsafe {
        GetTokenInformation(
            token.raw(),
            TokenUser,
            buffer.as_mut_ptr() as *mut c_void,
            needed,
            &mut needed,
        )
    } == 0
    {
        return None;
    }
    // GetTokenInformation filled a TOKEN_USER at the buffer start.
    let user = buffer.as_ptr() as *const TOKEN_USER;
    // SAFETY: `user` points at the TOKEN_USER GetTokenInformation filled.
    let sid = unsafe { (*user).User.Sid };
    if sid.is_null() {
        return None;
    }
    // SAFETY: `sid` points into `buffer`.
    let length = unsafe { GetLengthSid(sid) } as usize;
    if length == 0 || length > buffer.len() {
        return None;
    }
    // SAFETY: the SID is `length` bytes within `buffer`.
    Some(unsafe { std::slice::from_raw_parts(sid as *const u8, length) }.to_vec())
}

/// A SID buffer aligned for the 32-bit sub-authority fields.
///
/// Holds up to six sub-authorities: the TrustedInstaller SID is 32 bytes.
#[repr(C, align(4))]
struct SidBuffer([u8; 32]);

fn build_sid(authority: u8, subauthorities: &[u32]) -> SidBuffer {
    let mut bytes = [0_u8; 32];
    bytes[0] = 1;
    bytes[1] = subauthorities.len() as u8;
    // The six-byte identifier authority is big-endian at offsets 2..8.
    bytes[7] = authority;
    for (index, subauthority) in subauthorities.iter().enumerate() {
        let offset = 8 + index * 4;
        bytes[offset..offset + 4].copy_from_slice(&subauthority.to_le_bytes());
    }
    SidBuffer(bytes)
}

fn sid_equals(sid: PSID, buffer: &SidBuffer) -> bool {
    // SAFETY: both pointers reference valid SIDs.
    unsafe { EqualSid(sid, buffer.0.as_ptr() as PSID) != 0 }
}

fn is_accepted_sid(sid: PSID, current_user: &[u8]) -> bool {
    let current = current_user.as_ptr() as PSID;
    // SAFETY: both pointers reference valid SIDs.
    if unsafe { EqualSid(sid, current) != 0 } {
        return true;
    }
    let administrators = build_sid(5, &[32, 544]);
    if sid_equals(sid, &administrators) {
        return true;
    }
    let system = build_sid(5, &[18]);
    if sid_equals(sid, &system) {
        return true;
    }
    let trusted_installer = build_sid(
        5,
        &[
            80,
            956_008_885,
            3_418_522_649,
            1_831_038_044,
            1_853_292_631,
            2_271_478_464,
        ],
    );
    sid_equals(sid, &trusted_installer)
}

fn is_accepted_principal(sid: PSID, current_user: &[u8], owner: PSID) -> bool {
    let owner_rights = build_sid(3, &[4]);
    if sid_equals(sid, &owner_rights) {
        // OWNER RIGHTS resolves to the object's owner; a null owner or an
        // owner that is itself OWNER RIGHTS is refused.
        if owner.is_null() || sid_equals(owner, &owner_rights) {
            return false;
        }
        return is_accepted_sid(owner, current_user);
    }
    is_accepted_sid(sid, current_user)
}

#[cfg(test)]
pub(crate) fn set_test_dacl(path: &Path, sddl: &str) -> bool {
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::GetSecurityDescriptorDacl;
    let sddl: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut descriptor: PSID = ptr::null_mut();
    // SAFETY: `sddl` is NUL-terminated and `descriptor` receives an allocated
    // security descriptor.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    } == 0
        || descriptor.is_null()
    {
        return false;
    }
    let mut present = 0;
    let mut dacl: *mut ACL = ptr::null_mut();
    let mut defaulted = 0;
    // SAFETY: `descriptor` is a valid security descriptor and the out-pointers
    // receive its DACL.
    let read =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) };
    let mut wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let applied = read != 0
        // SAFETY: `wide` is NUL-terminated and `dacl` is null or valid.
        && unsafe {
            SetNamedSecurityInfoW(
                wide.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                dacl,
                ptr::null_mut(),
            )
        } == 0;
    // SAFETY: the descriptor was allocated by ConvertStringSecurityDescriptor.
    unsafe { LocalFree(descriptor) };
    applied
}

/// Canonicalize a test temp path so it matches the long path that
/// `GetFinalPathNameByHandleW` returns (GitHub Actions `TEMP` is an 8.3 path).
#[cfg(test)]
pub(crate) fn long_temp_path(path: &Path) -> std::path::PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy().into_owned();
    let stripped = text.strip_prefix(r"\\?\").unwrap_or(&text);
    std::path::PathBuf::from(stripped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn current_user() -> Vec<u8> {
        current_user_sid().expect("the current user SID")
    }

    fn raw_acl(ace_count: u16, ace: &[u8]) -> Vec<u32> {
        let total = 8 + ace.len();
        let mut words = vec![0_u32; total.div_ceil(4)];
        // SAFETY: `words` is a zeroed buffer of at least `total` bytes.
        unsafe {
            let bytes = words.as_mut_ptr() as *mut u8;
            *bytes = 2;
            std::ptr::copy_nonoverlapping((total as u16).to_le_bytes().as_ptr(), bytes.add(2), 2);
            std::ptr::copy_nonoverlapping(ace_count.to_le_bytes().as_ptr(), bytes.add(4), 2);
            if !ace.is_empty() {
                std::ptr::copy_nonoverlapping(ace.as_ptr(), bytes.add(8), ace.len());
            }
        }
        words
    }

    fn allowed_ace(mask: u32, sid: &[u8]) -> Vec<u8> {
        let size = (8 + sid.len()) as u16;
        let mut ace = vec![0_u8; 8 + sid.len()];
        ace[0] = ACCESS_ALLOWED_ACE_TYPE;
        ace[2..4].copy_from_slice(&size.to_le_bytes());
        ace[4..8].copy_from_slice(&mask.to_le_bytes());
        ace[8..].copy_from_slice(sid);
        ace
    }

    /// An ACE with `kind`, its mask at 4, `extra` at 8, and `sid` after it.
    fn ace_with_sid(kind: u8, extra: &[u8], mask: u32, sid: &[u8]) -> Vec<u8> {
        let size = (8 + extra.len() + sid.len()) as u16;
        let mut ace = vec![0_u8; 8 + extra.len() + sid.len()];
        ace[0] = kind;
        ace[2..4].copy_from_slice(&size.to_le_bytes());
        ace[4..8].copy_from_slice(&mask.to_le_bytes());
        ace[8..8 + extra.len()].copy_from_slice(extra);
        ace[8 + extra.len()..].copy_from_slice(sid);
        ace
    }

    /// An object ACE with its flags and any present GUIDs before the SID.
    fn object_ace(kind: u8, flags: u32, mask: u32, sid: &[u8]) -> Vec<u8> {
        let mut extra = flags.to_le_bytes().to_vec();
        if flags & ACE_OBJECT_TYPE_PRESENT != 0 {
            extra.extend_from_slice(&[0xA5; 16]);
        }
        if flags & ACE_INHERITED_OBJECT_TYPE_PRESENT != 0 {
            extra.extend_from_slice(&[0x5A; 16]);
        }
        ace_with_sid(kind, &extra, mask, sid)
    }

    /// The directory diagnostic fragments, fixed and never containing a path,
    /// SID, or ACE text.
    const DIR_OPEN: &str = "the directory could not be opened for a write-sharing check";
    const DIR_UNVERIFIABLE: &str = "the directory's access control could not be verified";
    const DIR_GRANTS: &str = "the directory grants write access to another principal";
    /// The unchanged file diagnostic fragments.
    const FILE_UNVERIFIABLE: &str = "the file's access control could not be verified";
    const FILE_GRANTS: &str = "the file grants write access to another principal";
    const FILE_OPEN: &str = "the file could not be opened for a write-sharing check";

    /// `INHERIT_ONLY_ACE`: the ACE applies only to children, not the object.
    const INHERIT_ONLY_ACE: u8 = 0x08;
    /// `GENERIC_WRITE` and `GENERIC_ALL` access masks.
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const GENERIC_ALL: u32 = 0x1000_0000;
    /// `TrustedInstaller` SID: `S-1-5-80-956008885-3418522649-1831038044-
    /// 1853292631-2271478464` (32 bytes).
    const TRUSTED_INSTALLER: [u32; 6] = [
        80,
        956_008_885,
        3_418_522_649,
        1_831_038_044,
        1_853_292_631,
        2_271_478_464,
    ];

    fn walk(ace: &[u8], current: &[u8]) -> Result<(), &'static str> {
        walk_with(ace, current, ptr::null_mut(), WRITE_MASK, DaclSubject::File)
    }

    fn walk_with(
        ace: &[u8],
        current: &[u8],
        owner: PSID,
        mask: u32,
        subject: DaclSubject,
    ) -> Result<(), &'static str> {
        let acl = raw_acl(1, ace);
        // SAFETY: `acl` holds a complete ACL header and `ace` bytes.
        walk_dacl(acl.as_ptr() as *const ACL, current, owner, mask, subject)
    }

    fn sid_bytes(authority: u8, subauthorities: &[u32]) -> Vec<u8> {
        let buffer = build_sid(authority, subauthorities);
        buffer.0[..8 + subauthorities.len() * 4].to_vec()
    }

    fn allowed_ace_with_flags(flags: u8, mask: u32, sid: &[u8]) -> Vec<u8> {
        let mut ace = allowed_ace(mask, sid);
        ace[1] = flags;
        ace
    }

    #[test]
    fn dacl_walk_fails_closed_when_the_acl_cannot_be_enumerated() {
        let current = current_user();
        let over_cap = raw_acl(MAX_ACES as u16 + 1, &[]);
        // SAFETY: the buffer holds a complete ACL header.
        assert_eq!(
            walk_dacl(
                over_cap.as_ptr() as *const ACL,
                &current,
                ptr::null_mut(),
                WRITE_MASK,
                DaclSubject::File
            ),
            Err(UNVERIFIABLE)
        );

        // One valid ACE, but AceCount claims a second one: GetAce returns a
        // pointer at the end of the ACL, which the bounds check rejects.
        let ace = allowed_ace(0, &[1, 0, 0, 0, 0, 0, 0, 0]);
        let truncated = raw_acl(2, &ace);
        // SAFETY: the buffer holds a complete ACL header and one ACE.
        assert_eq!(
            walk_dacl(
                truncated.as_ptr() as *const ACL,
                &current,
                ptr::null_mut(),
                WRITE_MASK,
                DaclSubject::File
            ),
            Err(UNVERIFIABLE)
        );

        // The second ACE's declared AceSize runs past AclSize.
        let mut overrun = allowed_ace(0, &[1, 0, 0, 0, 0, 0, 0, 0]);
        let second = overrun.len();
        overrun.extend_from_slice(&[0u8; 4]);
        overrun[second] = ACCESS_ALLOWED_ACE_TYPE;
        overrun[second + 2..second + 4].copy_from_slice(&4096_u16.to_le_bytes());
        let acl = raw_acl(2, &overrun);
        // SAFETY: `acl` holds a complete ACL header and the two ACE headers.
        assert_eq!(
            walk_dacl(
                acl.as_ptr() as *const ACL,
                &current,
                ptr::null_mut(),
                WRITE_MASK,
                DaclSubject::File
            ),
            Err(UNVERIFIABLE)
        );

        // An ACE smaller than its own header is rejected.
        let mut tiny = allowed_ace(0, &[1, 0, 0, 0, 0, 0, 0, 0]);
        tiny[2..4].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(walk(&tiny, &current), Err(UNVERIFIABLE));

        // A zero AceSize is rejected.
        let mut zero = allowed_ace(0, &[1, 0, 0, 0, 0, 0, 0, 0]);
        zero[2..4].copy_from_slice(&0_u16.to_le_bytes());
        assert_eq!(walk(&zero, &current), Err(UNVERIFIABLE));

        // An AclSize smaller than the ACL header is rejected.
        let mut short = raw_acl(0, &[]);
        // SAFETY: `short` holds a complete ACL header.
        unsafe {
            let bytes = short.as_mut_ptr() as *mut u8;
            std::ptr::copy_nonoverlapping(4_u16.to_le_bytes().as_ptr(), bytes.add(2), 2);
        }
        // SAFETY: the buffer holds a complete ACL header.
        assert_eq!(
            walk_dacl(
                short.as_ptr() as *const ACL,
                &current,
                ptr::null_mut(),
                WRITE_MASK,
                DaclSubject::File
            ),
            Err(UNVERIFIABLE)
        );
    }

    #[test]
    fn object_ace_sid_offset_accounts_for_present_guids() {
        let current = current_user();
        let foreign = build_sid(1, &[0]);
        let foreign = &foreign.0[..12];
        for kind in [
            ACCESS_ALLOWED_OBJECT_ACE_TYPE,
            ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE,
        ] {
            for flags in [
                0,
                ACE_OBJECT_TYPE_PRESENT,
                ACE_INHERITED_OBJECT_TYPE_PRESENT,
                ACE_OBJECT_TYPE_PRESENT | ACE_INHERITED_OBJECT_TYPE_PRESENT,
            ] {
                let accepted = object_ace(kind, flags, WRITE_MASK, &current);
                assert_eq!(
                    walk(&accepted, &current),
                    Ok(()),
                    "kind {kind:#x} flags {flags}"
                );
                let refused = object_ace(kind, flags, WRITE_MASK, foreign);
                assert_eq!(
                    walk(&refused, &current),
                    Err("the file grants write access to another principal"),
                    "kind {kind:#x} flags {flags}"
                );
            }
        }
    }

    #[test]
    fn callback_allowed_aces_are_checked_at_their_sid_offset() {
        let current = current_user();
        let foreign = build_sid(1, &[0]);
        let foreign = &foreign.0[..12];
        let accepted = ace_with_sid(ACCESS_ALLOWED_CALLBACK_ACE_TYPE, &[], WRITE_MASK, &current);
        assert_eq!(walk(&accepted, &current), Ok(()));
        let refused = ace_with_sid(ACCESS_ALLOWED_CALLBACK_ACE_TYPE, &[], WRITE_MASK, foreign);
        assert_eq!(
            walk(&refused, &current),
            Err("the file grants write access to another principal")
        );
    }

    #[test]
    fn owner_rights_is_admitted_for_an_accepted_owner() {
        let current = current_user();
        let owner_rights = build_sid(3, &[4]);
        let sid = owner_rights.0.as_ptr() as PSID;
        // SAFETY: `current` holds a valid SID.
        assert!(is_accepted_principal(
            sid,
            &current,
            current.as_ptr() as PSID
        ));
        for owner in [
            build_sid(5, &[32, 544]),
            build_sid(5, &[18]),
            build_sid(5, &TRUSTED_INSTALLER),
        ] {
            // SAFETY: `owner` holds a valid SID.
            assert!(is_accepted_principal(
                sid,
                &current,
                owner.0.as_ptr() as PSID
            ));
        }
        let foreign = build_sid(1, &[0]);
        // SAFETY: `foreign` holds a valid SID.
        assert!(!is_accepted_principal(
            sid,
            &current,
            foreign.0.as_ptr() as PSID
        ));
        assert!(!is_accepted_principal(sid, &current, ptr::null_mut()));
        // An owner that is itself OWNER RIGHTS is refused.
        assert!(!is_accepted_principal(sid, &current, sid));
    }

    #[test]
    fn administrators_system_and_trusted_installer_are_accepted_principals() {
        let current = current_user();
        let trusted_installer = build_sid(5, &TRUSTED_INSTALLER);
        assert_eq!(
            trusted_installer.0.len(),
            32,
            "the TrustedInstaller SID has six sub-authorities and needs a 32-byte buffer"
        );
        for sid in [
            build_sid(5, &[32, 544]),
            build_sid(5, &[18]),
            trusted_installer,
        ] {
            // SAFETY: the SID buffer holds a valid SID.
            assert!(is_accepted_principal(
                sid.0.as_ptr() as PSID,
                &current,
                ptr::null_mut()
            ));
        }
        // SAFETY: `current` holds a valid SID.
        assert!(is_accepted_principal(
            current.as_ptr() as PSID,
            &current,
            ptr::null_mut()
        ));
    }

    #[test]
    fn open_for_check_failure_is_reported() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("sidecar.exe");
        std::fs::write(&path, b"").expect("write");
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&path)
            .expect("hold the file without sharing");
        assert_eq!(
            check_launch_path_dacl(&path),
            Err("the file could not be opened for a write-sharing check")
        );
    }

    fn abc_digest() -> [u8; 32] {
        [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ]
    }

    #[test]
    fn check_launch_path_sha256_accepts_the_matching_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let guard = check_launch_path_dacl_guard(&path).expect("accepted path");
        assert_eq!(check_launch_path_sha256(&guard, abc_digest()), Ok(()));
    }

    #[test]
    fn check_launch_path_sha256_rejects_another_digest() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let guard = check_launch_path_dacl_guard(&path).expect("accepted path");
        assert_eq!(
            check_launch_path_sha256(&guard, [0_u8; 32]),
            Err("the file's SHA-256 does not match SidecarLaunchSha256")
        );
    }

    #[test]
    fn guard_sha256_hashes_the_held_executable_handle_repeatedly() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let guard = check_launch_path_dacl_guard(&path).expect("accepted path");
        assert_eq!(guard.sha256().expect("hash the held handle"), abc_digest());
        assert_eq!(
            guard.sha256().expect("hash the held handle again"),
            abc_digest(),
            "each call seeks the held handle back to the start"
        );
    }

    #[test]
    fn guard_holds_the_file_open_against_writes_until_dropped() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("provider.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(set_test_dacl(&path, "D:P(A;;FA;;;OW)"));

        let guard = check_launch_path_dacl_guard(&path).expect("accepted DACL");
        assert!(
            std::fs::OpenOptions::new().write(true).open(&path).is_err(),
            "the held guard denies write access while it is alive"
        );
        drop(guard);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("writing is allowed once the guard is dropped");
    }

    #[test]
    fn guard_refuses_a_foreign_write_ace() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = long_temp_path(temp.path()).join("provider.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(set_test_dacl(&path, "D:P(A;;FA;;;OW)(A;;FA;;;WD)"));
        assert_eq!(check_launch_path_dacl_guard(&path).err(), Some(FILE_GRANTS));
    }

    #[test]
    fn check_launch_path_dacl_guard_reports_a_missing_or_unreadable_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.exe");
        assert_eq!(
            check_launch_path_dacl_guard(&missing).err(),
            Some(FILE_OPEN)
        );

        let path = temp.path().join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&path)
            .expect("hold the file without sharing");
        assert_eq!(check_launch_path_dacl_guard(&path).err(), Some(FILE_OPEN));
    }

    #[test]
    fn directory_write_masks_match_the_adr() {
        assert_eq!(
            PARENT_WRITE_MASK,
            0x0000_0002 | 0x0000_0004 | 0x0000_0040 | 0x0001_0000 | 0x0004_0000 | 0x0008_0000
        );
        assert_eq!(
            ANCESTOR_WRITE_MASK,
            0x0000_0040 | 0x0001_0000 | 0x0004_0000 | 0x0008_0000
        );
    }

    #[test]
    fn immediate_parent_mask_refuses_each_write_right_for_a_foreign_principal() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for right in [0x2_u32, 0x4, 0x40, 0x1_0000, 0x4_0000, 0x8_0000] {
            let refused = allowed_ace(right, &foreign);
            assert_eq!(
                walk_with(
                    &refused,
                    &current,
                    ptr::null_mut(),
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Err(DIR_GRANTS),
                "right {right:#x}"
            );
            let accepted = allowed_ace(right, &current);
            assert_eq!(
                walk_with(
                    &accepted,
                    &current,
                    ptr::null_mut(),
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Ok(()),
                "right {right:#x}"
            );
        }
    }

    #[test]
    fn ancestor_mask_ignores_create_child_rights() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for right in [0x2_u32, 0x4] {
            let ace = allowed_ace(right, &foreign);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    ANCESTOR_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Ok(()),
                "right {right:#x}"
            );
        }
    }

    #[test]
    fn ancestor_mask_refuses_delete_child_and_acl_rights() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for right in [0x40_u32, 0x1_0000, 0x4_0000, 0x8_0000] {
            let ace = allowed_ace(right, &foreign);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    ANCESTOR_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Err(DIR_GRANTS),
                "right {right:#x}"
            );
        }
    }

    #[test]
    fn generic_rights_map_onto_the_directory_masks() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        let generic_write = allowed_ace(GENERIC_WRITE, &foreign);
        assert_eq!(
            walk_with(
                &generic_write,
                &current,
                ptr::null_mut(),
                ANCESTOR_WRITE_MASK,
                DaclSubject::Directory
            ),
            Ok(()),
            "GENERIC_WRITE on an ancestor grants create-child rights only"
        );
        assert_eq!(
            walk_with(
                &generic_write,
                &current,
                ptr::null_mut(),
                PARENT_WRITE_MASK,
                DaclSubject::Directory
            ),
            Err(DIR_GRANTS)
        );
        for mask in [PARENT_WRITE_MASK, ANCESTOR_WRITE_MASK] {
            let generic_all = allowed_ace(GENERIC_ALL, &foreign);
            assert_eq!(
                walk_with(
                    &generic_all,
                    &current,
                    ptr::null_mut(),
                    mask,
                    DaclSubject::Directory
                ),
                Err(DIR_GRANTS),
                "GENERIC_ALL with mask {mask:#x}"
            );
        }
    }

    #[test]
    fn directory_ace_accepts_every_accepted_principal() {
        let current = current_user();
        let trusted_installer = sid_bytes(5, &TRUSTED_INSTALLER);
        assert_eq!(trusted_installer.len(), 32);
        let principals = [
            sid_bytes(5, &[32, 544]),
            sid_bytes(5, &[18]),
            trusted_installer,
        ];
        for sid in principals.iter().chain(std::iter::once(&current)) {
            let ace = allowed_ace(PARENT_WRITE_MASK, sid);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Ok(())
            );
        }
    }

    #[test]
    fn owner_rights_directory_ace_uses_the_accepted_owner() {
        let current = current_user();
        let owner_rights = sid_bytes(3, &[4]);
        let ace = allowed_ace(PARENT_WRITE_MASK, &owner_rights);
        for owner in [
            current.clone(),
            sid_bytes(5, &[32, 544]),
            sid_bytes(5, &[18]),
            sid_bytes(5, &TRUSTED_INSTALLER),
        ] {
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    owner.as_ptr() as PSID,
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Ok(())
            );
        }
        let foreign = sid_bytes(1, &[0]);
        assert_eq!(
            walk_with(
                &ace,
                &current,
                foreign.as_ptr() as PSID,
                PARENT_WRITE_MASK,
                DaclSubject::Directory
            ),
            Err(DIR_GRANTS)
        );
        assert_eq!(
            walk_with(
                &ace,
                &current,
                owner_rights.as_ptr() as PSID,
                PARENT_WRITE_MASK,
                DaclSubject::Directory
            ),
            Err(DIR_GRANTS),
            "an owner that is itself OWNER RIGHTS is refused"
        );
        assert_eq!(
            walk_with(
                &ace,
                &current,
                ptr::null_mut(),
                PARENT_WRITE_MASK,
                DaclSubject::Directory
            ),
            Err(DIR_GRANTS),
            "a null owner is refused"
        );
    }

    #[test]
    fn inherit_only_aces_are_skipped_for_directories() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for mask in [PARENT_WRITE_MASK, ANCESTOR_WRITE_MASK] {
            let ace = allowed_ace_with_flags(INHERIT_ONLY_ACE, mask, &foreign);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    mask,
                    DaclSubject::Directory
                ),
                Ok(()),
                "mask {mask:#x}"
            );
        }
    }

    #[test]
    fn non_access_system_ace_types_are_skipped() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for kind in 0x11_u8..=0x15 {
            let ace = ace_with_sid(kind, &[], WRITE_MASK, &foreign);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Ok(()),
                "kind {kind:#x}"
            );
        }
    }

    #[test]
    fn unknown_ace_types_fail_closed() {
        let current = current_user();
        let foreign = sid_bytes(1, &[0]);
        for kind in [0x16_u8, 0x99] {
            let ace = ace_with_sid(kind, &[], WRITE_MASK, &foreign);
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    PARENT_WRITE_MASK,
                    DaclSubject::Directory
                ),
                Err(DIR_UNVERIFIABLE),
                "kind {kind:#x}"
            );
            assert_eq!(
                walk_with(
                    &ace,
                    &current,
                    ptr::null_mut(),
                    WRITE_MASK,
                    DaclSubject::File
                ),
                Err(FILE_UNVERIFIABLE),
                "kind {kind:#x}"
            );
        }
    }

    #[test]
    fn system_directories_pass_the_directory_masks() {
        assert_eq!(
            check_launch_directory_dacl(Path::new(r"C:\"), ANCESTOR_WRITE_MASK),
            Ok(())
        );
        assert_eq!(
            check_launch_directory_dacl(Path::new(r"C:\Program Files"), ANCESTOR_WRITE_MASK),
            Ok(())
        );
        assert_eq!(
            check_launch_directory_dacl(Path::new(r"C:\Program Files"), PARENT_WRITE_MASK),
            Ok(())
        );
    }

    #[test]
    fn a_user_tempdir_passes_the_parent_mask() {
        let temp = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            check_launch_directory_dacl(temp.path(), PARENT_WRITE_MASK),
            Ok(())
        );
    }

    #[test]
    fn directory_open_failure_fragment_is_exact() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = long_temp_path(temp.path());
        let missing = root.join("missing-dir");
        assert_eq!(
            check_launch_directory_dacl(&missing, PARENT_WRITE_MASK),
            Err(DIR_OPEN)
        );

        // Deny READ_CONTROL to Everyone so the ADR 0042 decision 4 desired
        // access (`READ_CONTROL | FILE_READ_ATTRIBUTES`) is refused at open.
        // This does not depend on FILE_READ_DATA being requested or on a
        // share-0 handle. The OWNER RIGHTS full-control ACE keeps the
        // directory usable for cleanup.
        let dir = root.join("denied");
        std::fs::create_dir(&dir).expect("create the directory");
        let exe = dir.join("sidecar.exe");
        std::fs::write(&exe, b"").expect("write the executable");
        assert!(set_test_dacl(&exe, "D:P(A;;FA;;;OW)"));
        assert!(set_test_dacl(&dir, "D:P(D;;RC;;;WD)(A;;FA;;;OW)"));
        assert_eq!(
            check_launch_directory_dacl(&dir, PARENT_WRITE_MASK),
            Err(DIR_OPEN)
        );
        // The full launch-path check reports the same exact fragment when
        // the executable is acceptable but its parent cannot be opened.
        assert_eq!(check_launch_path_dacl_guard(&exe).err(), Some(DIR_OPEN));
    }

    #[test]
    fn directory_unverifiable_fragment_is_exact() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("no-access");
        std::fs::create_dir(&dir).expect("create the directory");
        assert!(set_test_dacl(&dir, "D:NO_ACCESS_CONTROL"));
        assert_eq!(
            check_launch_directory_dacl(&dir, PARENT_WRITE_MASK),
            Err(DIR_UNVERIFIABLE)
        );
    }

    #[test]
    fn directory_foreign_write_fragment_is_exact() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("writable");
        std::fs::create_dir(&dir).expect("create the directory");
        assert!(set_test_dacl(&dir, "D:P(A;;FA;;;OW)(A;;FA;;;WD)"));
        assert_eq!(
            check_launch_directory_dacl(&dir, PARENT_WRITE_MASK),
            Err(DIR_GRANTS)
        );
    }

    #[test]
    fn launch_path_refuses_a_foreign_write_ace_on_the_parent_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let parent = long_temp_path(temp.path()).join("parent");
        std::fs::create_dir(&parent).expect("create the parent");
        let path = parent.join("sidecar.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(set_test_dacl(&path, "D:P(A;;FA;;;OW)"));
        assert!(set_test_dacl(&parent, "D:P(A;;FA;;;OW)(A;;FA;;;WD)"));
        assert_eq!(check_launch_path_dacl_guard(&path).err(), Some(DIR_GRANTS));
        assert_eq!(check_launch_path_dacl(&path), Err(DIR_GRANTS));
    }

    #[test]
    fn launch_path_refuses_a_foreign_write_ace_on_an_ancestor_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let ancestor = long_temp_path(temp.path()).join("ancestor");
        let parent = ancestor.join("parent");
        std::fs::create_dir_all(&parent).expect("create the tree");
        let path = parent.join("sidecar.exe");
        std::fs::write(&path, b"").expect("write");
        assert!(set_test_dacl(&path, "D:P(A;;FA;;;OW)"));
        assert!(set_test_dacl(&ancestor, "D:P(A;;FA;;;OW)(A;;FA;;;WD)"));
        assert_eq!(check_launch_path_dacl_guard(&path).err(), Some(DIR_GRANTS));
    }

    #[test]
    fn a_path_swap_after_open_fails_reverification() {
        let temp = tempfile::tempdir().expect("tempdir");
        let parent = long_temp_path(temp.path()).join("a");
        std::fs::create_dir(&parent).expect("create the parent");
        let exe = parent.join("sidecar.exe");
        std::fs::write(&exe, b"").expect("write");
        assert!(set_test_dacl(&exe, "D:P(A;;FA;;;OW)"));
        assert!(set_test_dacl(&parent, "D:P(A;;FA;;;OW)"));
        let normalized = normalize_launch_path(&exe).expect("normalize the launch path");
        let user = current_user();
        // Windows refuses a parent-directory rename while any child handle is
        // open, even with delete sharing, so move the executable itself to
        // change the held handle's final path; the same final-path comparison
        // refuses a parent swapped after the first check.
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_WRITE};
        let handle = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&exe)
            .expect("open the executable for the check");
        let raw = handle.as_raw_handle();
        assert_eq!(
            check_launch_file_handle(raw, &user, &normalized),
            Ok(()),
            "the control check passes before the swap"
        );
        let moved = parent.join("moved.exe");
        std::fs::rename(&exe, &moved).expect("rename the executable");
        assert_eq!(
            check_launch_file_handle(raw, &user, &normalized),
            Err(UNVERIFIABLE),
            "re-verification refuses the handle after its path is swapped"
        );
    }

    #[test]
    fn launch_path_shape_refusals_are_unverifiable() {
        let temp = tempfile::tempdir().expect("tempdir");
        let real = temp.path().join("sidecar.exe");
        std::fs::write(&real, b"").expect("write");
        let display = real.display().to_string();
        let cases = [
            format!("{}\\..\\sidecar.exe", temp.path().display()),
            format!(r"\\?\{}", display),
            format!(r"\\.\{}", display),
            format!("{display}."),
            format!("{display} "),
            format!("{}\\trailing \\sidecar.exe", temp.path().display()),
            r"\\server\share\sidecar.exe".to_owned(),
            r"\\.\PhysicalDrive0".to_owned(),
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\sidecar.exe".to_owned(),
        ];
        for raw in cases {
            let path = Path::new(&raw);
            assert_eq!(
                check_launch_path_dacl_guard(path).err(),
                Some(FILE_UNVERIFIABLE),
                "guard: {raw}"
            );
            assert_eq!(
                check_launch_path_dacl(path),
                Err(FILE_UNVERIFIABLE),
                "dacl: {raw}"
            );
        }

        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_FIXED: u32 = 3;
        let root: Vec<u16> = r"A:\".encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `root` is NUL-terminated.
        if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
            let path = Path::new(r"A:\sidecar.exe");
            assert_eq!(
                check_launch_path_dacl_guard(path).err(),
                Some(FILE_UNVERIFIABLE),
                "non-fixed drive"
            );
            assert_eq!(
                check_launch_path_dacl(path),
                Err(FILE_UNVERIFIABLE),
                "non-fixed drive"
            );
        }
    }

    fn create_junction(link: &Path, target: &Path) -> bool {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .expect("run mklink");
        status.success() && link.exists()
    }

    #[test]
    fn a_directory_junction_is_refused() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = long_temp_path(temp.path());
        let target = root.join("real");
        std::fs::create_dir(&target).expect("create the real directory");
        let exe = target.join("sidecar.exe");
        std::fs::write(&exe, b"").expect("write");
        assert!(set_test_dacl(&exe, "D:P(A;;FA;;;OW)"));
        let link = root.join("junction");
        assert!(create_junction(&link, &target), "create the junction");
        assert_eq!(
            check_launch_directory_dacl(&link, PARENT_WRITE_MASK),
            Err(DIR_UNVERIFIABLE),
            "the directory check refuses a directory reparse point"
        );
        let through = link.join("sidecar.exe");
        assert_eq!(
            check_launch_path_dacl_guard(&through).err(),
            Some(FILE_UNVERIFIABLE),
            "a launch path through a junction resolves elsewhere"
        );
        assert_eq!(check_launch_path_dacl(&through), Err(FILE_UNVERIFIABLE));
        drop(std::fs::remove_dir(&link));
    }

    /// Create a file symbolic link, returning `GetLastError` on failure.
    fn create_file_symlink(link: &Path, target: &Path) -> Result<(), u32> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::Storage::FileSystem::{
            CreateSymbolicLinkW, SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE,
        };
        let wide = |path: &Path| -> Vec<u16> {
            path.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let (link_wide, target_wide) = (wide(link), wide(target));
        // SYMBOLIC_LINK_FLAG_FILE is 0x0 (not exported by windows-sys);
        // SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE is 0x2, so the flags
        // are file | allow-unprivileged-create.
        const FLAGS: u32 = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE;
        // SAFETY: both paths are NUL-terminated wide strings.
        if unsafe { CreateSymbolicLinkW(link_wide.as_ptr(), target_wide.as_ptr(), FLAGS) } {
            Ok(())
        } else {
            // SAFETY: no arguments; reads the calling thread's last error.
            Err(unsafe { GetLastError() })
        }
    }

    /// Mark `path` as a non-name-surrogate file reparse point. Unlike a
    /// symlink, `FSCTL_SET_REPARSE_POINT` with a non-name-surrogate tag needs
    /// only write access and works without `SeCreateSymbolicLinkPrivilege`.
    fn set_file_reparse_point(path: &Path) -> std::io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        // `IO_REPARSE_TAG_WCI`: a documented non-name-surrogate tag.
        const IO_REPARSE_TAG_WCI: u32 = 0x8000_0018;
        let handle = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        // A `REPARSE_DATA_BUFFER` header with zero payload bytes.
        let mut input = [0_u8; 8];
        input[0..4].copy_from_slice(&IO_REPARSE_TAG_WCI.to_le_bytes());
        let mut returned = 0_u32;
        // SAFETY: `input` is an 8-byte header and `handle` is live.
        let ok = unsafe {
            DeviceIoControl(
                handle.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                input.as_ptr() as *const c_void,
                input.len() as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    #[test]
    fn a_file_reparse_point_is_refused() {
        use windows_sys::Win32::Foundation::ERROR_PRIVILEGE_NOT_HELD;

        let temp = tempfile::tempdir().expect("tempdir");
        let root = long_temp_path(temp.path());
        let target = root.join("real.exe");
        std::fs::write(&target, b"").expect("write");
        assert!(set_test_dacl(&target, "D:P(A;;FA;;;OW)"));
        let link = root.join("link.exe");
        if let Err(error) = create_file_symlink(&link, &target) {
            assert_eq!(
                error, ERROR_PRIVILEGE_NOT_HELD,
                "symlink creation failed for a reason other than a missing privilege"
            );
            // No SeCreateSymbolicLinkPrivilege or Developer Mode here: still
            // exercise the file reparse-point refusal with a non-surrogate
            // reparse point, which needs only write access.
            std::fs::write(&link, b"").expect("write the reparse-point file");
            assert!(set_test_dacl(&link, "D:P(A;;FA;;;OW)"));
            set_file_reparse_point(&link).expect("set a non-surrogate file reparse point");
        }
        assert_eq!(
            check_launch_path_dacl_guard(&link).err(),
            Some(FILE_UNVERIFIABLE),
            "the guard refuses a file reparse point"
        );
        assert_eq!(check_launch_path_dacl(&link), Err(FILE_UNVERIFIABLE));
    }

    #[test]
    fn final_path_comparison_accepts_a_non_ascii_case_difference() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = long_temp_path(temp.path());
        let created = root.join("caf\u{e9}");
        std::fs::create_dir(&created).expect("create the non-ASCII directory");
        let same_case = created.join("sidecar.exe");
        std::fs::write(&same_case, b"").expect("write");
        assert!(set_test_dacl(&same_case, "D:P(A;;FA;;;OW)"));

        let differently_cased = root.join("CAF\u{c9}").join("sidecar.exe");
        assert_eq!(
            check_launch_path_dacl(&same_case),
            Ok(()),
            "control: the same casing passes"
        );
        assert_eq!(
            check_launch_path_dacl(&differently_cased),
            Ok(()),
            "the final path comparison accepts a non-ASCII case difference"
        );
    }
}
