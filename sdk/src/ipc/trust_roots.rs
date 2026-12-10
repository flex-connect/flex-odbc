//! The test-only process-global trust-root seam (ADR 0008 decision 11).
//!
//! The production client trusts the Windows system store and only that store
//! (ADR 0008 decision 2). The conformance tiers need a hermetic TLS server whose
//! certificate is not issued by a publicly trusted CA, so this module lets a
//! test inject one PEM bundle in-process. The injected bundle replaces only the
//! root set: hostname verification, the TLS 1.2 floor, the client identity, and
//! the token path are unchanged.
//!
//! The module is compiled for the host crate's own unit tests (`cfg(test)`) and
//! for the `test-trust-roots` feature. It is unreachable from a driver key, DSN,
//! connection string, or environment variable.

use std::sync::{Mutex, MutexGuard};

use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;

/// Upper bound on an injected bundle. The seam is a test aid, not a path for
/// large input; a value above this (including a wildly wrong C length) is
/// rejected before it is read.
pub const MAX_ROOT_BUNDLE: usize = 1024 * 1024;

/// Why an injected root bundle was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustRootsError {
    /// The pointer was null.
    NullPointer,
    /// The length was zero.
    Empty,
    /// The length exceeded [`MAX_ROOT_BUNDLE`].
    TooLarge,
    /// The bytes were not a well-formed PEM stream.
    InvalidPem,
    /// The PEM stream held no certificate.
    NoCertificates,
}

impl std::fmt::Display for TrustRootsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NullPointer => "the trust-root pointer was null",
            Self::Empty => "the trust-root bundle was empty",
            Self::TooLarge => "the trust-root bundle is too large",
            Self::InvalidPem => "the trust-root bundle is not valid PEM",
            Self::NoCertificates => "the trust-root bundle holds no certificate",
        })
    }
}

impl std::error::Error for TrustRootsError {}

static ROOTS: Mutex<Option<Vec<u8>>> = Mutex::new(None);

fn roots() -> MutexGuard<'static, Option<Vec<u8>>> {
    // A test that panics while holding the lock must not poison the seam for
    // the rest of the serialized tier.
    ROOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Install a PEM root bundle as the process-wide trust source.
///
/// The bundle must parse to at least one certificate. The certificate bytes are
/// retained until [`clear`] or the guard returned by [`TrustRootsGuard::install`]
/// is dropped.
pub fn set(pem: &[u8]) -> Result<(), TrustRootsError> {
    validate(pem)?;
    *roots() = Some(pem.to_vec());
    Ok(())
}

/// Remove an injected bundle, restoring the native system-store behavior.
pub fn clear() {
    *roots() = None;
}

/// The currently injected bundle, if any. `tls_config` consults this first.
pub fn current() -> Option<Vec<u8>> {
    roots().clone()
}

/// Validate and install a bundle passed across the C ABI.
///
/// # Safety
///
/// When non-null and non-zero, `pem` must point to `length` readable bytes. The
/// length is checked against [`MAX_ROOT_BUNDLE`] before the bytes are read.
pub(crate) unsafe fn set_from_raw(pem: *const u8, length: usize) -> Result<(), TrustRootsError> {
    if pem.is_null() {
        return Err(TrustRootsError::NullPointer);
    }
    if length == 0 {
        return Err(TrustRootsError::Empty);
    }
    if length > MAX_ROOT_BUNDLE {
        return Err(TrustRootsError::TooLarge);
    }
    // SAFETY: the caller guarantees `length` readable bytes and the checks
    // above bound the length.
    let bytes = unsafe { std::slice::from_raw_parts(pem, length) };
    set(bytes)
}

fn validate(pem: &[u8]) -> Result<(), TrustRootsError> {
    if pem.is_empty() {
        return Err(TrustRootsError::Empty);
    }
    if pem.len() > MAX_ROOT_BUNDLE {
        return Err(TrustRootsError::TooLarge);
    }
    let mut certificates = 0;
    for certificate in CertificateDer::pem_slice_iter(pem) {
        let certificate = certificate.map_err(|_| TrustRootsError::InvalidPem)?;
        if !certificate.is_empty() {
            certificates += 1;
        }
    }
    if certificates == 0 {
        return Err(TrustRootsError::NoCertificates);
    }
    Ok(())
}

/// Installs a root bundle and clears it on drop, for a test's duration.
#[derive(Debug)]
#[must_use = "the roots are cleared as soon as the guard is dropped"]
pub struct TrustRootsGuard {
    _private: (),
}

impl TrustRootsGuard {
    /// Install `pem` and return a guard that clears it on drop.
    pub fn install(pem: &[u8]) -> Result<Self, TrustRootsError> {
        set(pem)?;
        Ok(Self { _private: () })
    }
}

impl Drop for TrustRootsGuard {
    fn drop(&mut self) {
        clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());

    fn serial() -> MutexGuard<'static, ()> {
        SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn certificate_pem() -> Vec<u8> {
        let rcgen::CertifiedKey { cert, .. } =
            rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
                .expect("mint a test certificate");
        cert.pem().into_bytes()
    }

    #[test]
    fn injected_roots_are_used_and_cleared() {
        let _serial = serial();
        clear();
        let pem = certificate_pem();
        let guard = TrustRootsGuard::install(&pem).expect("a certificate PEM is accepted");
        assert_eq!(current().as_deref(), Some(pem.as_slice()));
        drop(guard);
        assert_eq!(current(), None, "drop restores the native store");
    }

    #[test]
    fn a_bad_pem_is_rejected_and_leaves_the_seam_clear() {
        let _serial = serial();
        clear();
        assert_eq!(set(b"not a pem file"), Err(TrustRootsError::NoCertificates));
        assert_eq!(
            set(b"-----BEGIN CERTIFICATE-----\n!!!!\n-----END CERTIFICATE-----\n"),
            Err(TrustRootsError::InvalidPem)
        );
        assert_eq!(set(b""), Err(TrustRootsError::Empty));
        assert_eq!(current(), None);
    }

    #[test]
    fn the_raw_entrypoint_rejects_a_null_pointer() {
        let _serial = serial();
        // SAFETY: a null pointer is never dereferenced; it is rejected first.
        assert_eq!(
            unsafe { set_from_raw(std::ptr::null(), 16) },
            Err(TrustRootsError::NullPointer)
        );
        // SAFETY: a zero length is never dereferenced; it is rejected first.
        assert_eq!(
            unsafe { set_from_raw(certificate_pem().as_ptr(), 0) },
            Err(TrustRootsError::Empty)
        );
    }
}
