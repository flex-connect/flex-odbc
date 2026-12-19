//! Inject trust roots into a driver DLL through the ADR 0008 decision 11 seam.
//!
//! The production driver trusts the Windows system store only, so a TLS
//! conformance run needs a DLL built with the `test-trust-roots` feature. This
//! guard loads the DLL, calls its two non-ODBC test exports, and clears the
//! roots on drop. It never falls back to the system store: a DLL without the
//! seam is an explicit `test trust seam absent` error.

use std::path::Path;

use libloading::{Library, Symbol};

type SetTrustRoots = unsafe extern "system" fn(*const u8, usize) -> i32;
type ClearTrustRoots = unsafe extern "system" fn();

/// The environment variable the gate and CI pin to the test DLL.
pub(crate) const DLL_ENV: &str = "FLEX_ODBC_DLL";

/// Trust roots injected into one loaded driver DLL, cleared on drop.
pub struct DllTrustRootsGuard {
    clear: ClearTrustRoots,
    // Declared last so the exports stay mapped until after `clear` runs.
    _library: Library,
}

impl DllTrustRootsGuard {
    /// Inject `pem` into the DLL named by [`DLL_ENV`].
    pub fn for_environment(pem: &[u8]) -> Result<Self, String> {
        let path = std::env::var_os(DLL_ENV)
            .filter(|path| !path.is_empty())
            .ok_or_else(|| format!("{DLL_ENV} names no driver DLL"))?;
        Self::install_for(Path::new(&path), pem)
    }

    /// Inject `pem` into the DLL at `path`.
    ///
    /// A DLL built without the feature does not export the seam; that is
    /// reported as `test trust seam absent` rather than silently trusting the
    /// system store.
    pub fn install_for(path: &Path, pem: &[u8]) -> Result<Self, String> {
        // SAFETY: loading the driver DLL is inherently unsafe; its symbols are
        // resolved with the seam signatures below.
        let library = unsafe { Library::new(path) }
            .map_err(|error| format!("could not load {}: {error}", path.display()))?;
        // SAFETY: the seam exports use the C ABI named here. Both symbols are
        // resolved before any state is changed.
        let set: Symbol<SetTrustRoots> = unsafe { library.get(b"FlexOdbcTestSetTrustRoots\0") }
            .map_err(|error| format!("test trust seam absent from {}: {error}", path.display()))?;
        // SAFETY: as above.
        let clear: Symbol<ClearTrustRoots> = unsafe {
            library.get(b"FlexOdbcTestClearTrustRoots\0")
        }
        .map_err(|error| format!("test trust seam absent from {}: {error}", path.display()))?;
        // SAFETY: `pem` is readable for its length and the export validates the
        // pointer and length before copying.
        let status = unsafe { set(pem.as_ptr(), pem.len()) };
        if status != 0 {
            return Err(format!(
                "test trust roots were rejected by {}",
                path.display()
            ));
        }
        Ok(Self {
            clear: *clear,
            _library: library,
        })
    }
}

impl Drop for DllTrustRootsGuard {
    fn drop(&mut self) {
        // SAFETY: the symbol came from the library kept alive by `_library`.
        unsafe { (self.clear)() };
    }
}
