//! Secret material whose debug and display are redacted.
//!
//! Configuration holds bearer tokens and TLS key material behind [`Secret`] so
//! a derived `Debug`, an error message, or a log line cannot print them. The
//! value is zeroized on drop for the concrete types the configuration uses
//! (ADR 0008 decision 7).

use std::fmt;

use zeroize::Zeroize;

/// A value that must never be printed or copied into a diagnostic.
///
/// `Debug` prints `Secret(***)`; there is no `Display`. `Clone` is allowed so
/// a caller can own a copy, and every copy zeroizes on drop.
pub struct Secret<T: Zeroize> {
    value: T,
}

impl<T: Zeroize> Secret<T> {
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// The wrapped value. Callers use it only to build the wire metadata or
    /// hand the material to the TLS stack, never to print it.
    pub fn expose(&self) -> &T {
        &self.value
    }

    /// Overwrite the value in place. Owners call this before dropping a
    /// composite that holds several secrets.
    pub(crate) fn zeroize(&mut self) {
        self.value.zeroize();
    }
}

impl<T: Zeroize> Drop for Secret<T> {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

impl<T: Zeroize + Clone> Clone for Secret<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
        }
    }
}

impl<T: Zeroize> fmt::Debug for Secret<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(***)")
    }
}

impl<T: Zeroize + PartialEq> PartialEq for Secret<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Zeroize + Eq> Eq for Secret<T> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_redacted() {
        let secret = Secret::new("top-secret-token".to_owned());
        let rendered = format!("{secret:?}");
        assert_eq!(rendered, "Secret(***)");
        assert!(!rendered.contains("top-secret-token"));
    }

    #[test]
    fn clone_keeps_the_value_but_not_the_debug() {
        let secret = Secret::new(vec![1_u8, 2, 3]);
        let copy = secret.clone();
        assert_eq!(secret.expose(), &[1, 2, 3]);
        assert_eq!(copy.expose(), &[1, 2, 3]);
        assert_eq!(format!("{copy:?}"), "Secret(***)");
    }
}
