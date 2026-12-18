//! Launch-path DACL verification.
//!
//! The host launches a sidecar only when the executable cannot be rewritten by
//! another principal between configuration discovery and the spawn. The check
//! opens the file with read-only sharing, reads its DACL and owner, and accepts
//! a write-granting access-allowed ACE only for the current user, OWNER RIGHTS
//! with the current user as owner, Administrators, or SYSTEM.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetLengthSid,
    GetTokenInformation, MapGenericMask, OWNER_SECURITY_INFORMATION, PSID, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// `DELETE` standard access right.
const DELETE: u32 = 0x0001_0000;
/// `WRITE_DAC` standard access right.
const WRITE_DAC: u32 = 0x0004_0000;
/// `WRITE_OWNER` standard access right.
const WRITE_OWNER: u32 = 0x0008_0000;
/// `ACCESS_ALLOWED_ACE_TYPE`.
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

/// The longest DACL walk accepted before the DACL is treated as unreadable.
const MAX_ACES: u32 = 4096;

/// The largest token-information buffer accepted for the current user SID.
const MAX_TOKEN_INFO: u32 = 4096;

/// Check that `path` grants write access only to accepted principals.
///
/// The returned reason is a fixed diagnostic fragment; it never contains a
/// SID, ACE, or path text.
pub(crate) fn check_launch_path_dacl(path: &Path) -> Result<(), &'static str> {
    let handle =
        open_for_check(path).ok_or("the file could not be opened for a write-sharing check")?;
    let descriptor = SecurityDescriptor::read(handle.raw())
        .ok_or("the file's access control could not be verified")?;
    let dacl = descriptor.dacl;
    if dacl.is_null() {
        return Err("the file's access control could not be verified");
    }
    let current_user =
        current_user_sid().ok_or("the file's access control could not be verified")?;
    let owner = descriptor.owner;

    let mut index = 0_u32;
    while index < MAX_ACES {
        let mut ace: *mut c_void = ptr::null_mut();
        // SAFETY: `dacl` is live and belongs to the descriptor; `ace` is
        // written only on success.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            break;
        }
        index += 1;
        if ace.is_null() {
            break;
        }
        // SAFETY: GetAce returned a pointer to an ACE header within the DACL.
        let ace_type = unsafe { (*(ace as *const ACE_HEADER)).AceType };
        if ace_type != ACCESS_ALLOWED_ACE_TYPE {
            continue;
        }
        // SAFETY: an access-allowed ACE starts with the header followed by the
        // mask and the SID.
        let allowed = ace as *const ACCESS_ALLOWED_ACE;
        // SAFETY: the ACE is an ACCESS_ALLOWED_ACE, so `Mask` is in bounds.
        let mut mask = unsafe { (*allowed).Mask };
        let mapping = file_generic_mapping();
        // SAFETY: `mask` and `mapping` are valid for the call.
        unsafe { MapGenericMask(&mut mask, &mapping) };
        let write_mask = FILE_GENERIC_WRITE | DELETE | WRITE_DAC | WRITE_OWNER;
        if mask & write_mask == 0 {
            continue;
        }
        // SAFETY: the SID begins at `SidStart` within the ACE.
        let sid = unsafe { &(*allowed).SidStart as *const u32 as PSID };
        if !is_accepted_principal(sid, &current_user, owner) {
            return Err("the file grants write access to another principal");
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
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if raw.is_null() || raw == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return None;
    }
    Some(FileHandle(raw))
}

/// The security descriptor returned by GetSecurityInfo, freed on drop.
struct SecurityDescriptor {
    raw: *mut c_void,
    owner: PSID,
    dacl: *mut ACL,
}

impl SecurityDescriptor {
    fn read(handle: HANDLE) -> Option<Self> {
        let mut owner: PSID = ptr::null_mut();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut raw: *mut c_void = ptr::null_mut();
        // SAFETY: `handle` is live; the out-pointers receive the descriptor
        // and its owner/DACL pointers, all freed together below.
        let status = unsafe {
            GetSecurityInfo(
                handle,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                &mut dacl,
                ptr::null_mut(),
                &mut raw,
            )
        };
        if status != 0 || raw.is_null() {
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

/// A small SID buffer aligned for the 32-bit sub-authority fields.
#[repr(C, align(4))]
struct SidBuffer([u8; 16]);

fn build_sid(authority: u8, subauthorities: &[u32]) -> SidBuffer {
    let mut bytes = [0_u8; 16];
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

fn is_accepted_principal(sid: PSID, current_user: &[u8], owner: PSID) -> bool {
    let current = current_user.as_ptr() as PSID;
    // SAFETY: both pointers reference valid SIDs.
    if unsafe { EqualSid(sid, current) != 0 } {
        return true;
    }
    let owner_rights = build_sid(3, &[4]);
    if sid_equals(sid, &owner_rights) {
        // SAFETY: `owner` is null or a valid SID from GetSecurityInfo.
        return !owner.is_null() && unsafe { EqualSid(owner, current) != 0 };
    }
    let administrators = build_sid(5, &[32, 544]);
    if sid_equals(sid, &administrators) {
        return true;
    }
    let system = build_sid(5, &[18]);
    sid_equals(sid, &system)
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
