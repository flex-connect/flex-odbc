//! The test-only trust-root injection exports (ADR 0008 decision 11).
//!
//! These are non-ODBC C entrypoints compiled only with the `test-trust-roots`
//! feature, so a test DLL can inject a root bundle. They are absent from the
//! release DLL and from `sdk/abi-tests/exported-symbols.txt`; the ODBC export
//! table is unchanged.

use crate::ipc::trust_roots;

use super::common::{guard_unit, guard_value};

/// Install a PEM server-trust bundle in the loaded driver.
///
/// Returns `0` on success and a non-zero value when the pointer or length is
/// invalid or the bundle does not parse to at least one certificate.
///
/// # Safety
///
/// When `roots` is non-null and `length` is non-zero, it must point to `length`
/// readable bytes.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn FlexOdbcTestSetTrustRoots(roots: *const u8, length: usize) -> i32 {
    guard_value(1, || {
        // SAFETY: forwarded from the caller; the seam validates the pointer and
        // bounds the length before reading.
        match unsafe { trust_roots::set_from_raw(roots, length) } {
            Ok(()) => 0,
            Err(error) => {
                crate::trace::warn(format_args!(
                    "flex-odbc: test trust roots rejected: {error}"
                ));
                1
            }
        }
    })
}

/// Remove a previously injected PEM server-trust bundle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn FlexOdbcTestClearTrustRoots() {
    guard_unit(trust_roots::clear);
}

/// Wait until every queued call-trace line has been written.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn FlexOdbcTestFlushTrace() {
    guard_unit(crate::trace::flush_writer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_rejects_a_null_pointer() {
        // SAFETY: a null pointer is rejected before it is dereferenced.
        assert_ne!(
            unsafe { FlexOdbcTestSetTrustRoots(std::ptr::null(), 16) },
            0
        );
    }

    #[test]
    fn set_rejects_a_bad_bundle_and_clear_succeeds() {
        let bytes = b"not a pem file";
        // SAFETY: `bytes` is readable for its length.
        assert_ne!(
            unsafe { FlexOdbcTestSetTrustRoots(bytes.as_ptr(), bytes.len()) },
            0
        );
        // SAFETY: the export has no pointer arguments.
        unsafe { FlexOdbcTestClearTrustRoots() };
        assert_eq!(trust_roots::current(), None);
    }
}
