//! Typed handle and wire identifiers.
//!
//! Handle tokens are non-zero registry tokens; wire identifiers are the
//! sidecar-assigned connection and statement ids carried in protocol requests.
//! Keeping them as distinct newtypes prevents a token from one domain being
//! passed where another is expected.

use std::num::NonZeroUsize;

/// A statement handle token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StmtId(NonZeroUsize);

impl StmtId {
    /// Build a statement id from a non-zero token.
    pub fn new(value: usize) -> Option<Self> {
        NonZeroUsize::new(value).map(Self)
    }

    /// The raw registry token.
    pub fn get(self) -> usize {
        self.0.get()
    }
}

/// Build a statement id from a raw token.
///
/// # Panics
///
/// Panics when `value` is zero; handle tokens are non-zero.
impl From<usize> for StmtId {
    fn from(value: usize) -> Self {
        Self(NonZeroUsize::new(value).unwrap_or_else(|| unreachable!("handle token is non-zero")))
    }
}

/// A connection handle token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DbcId(NonZeroUsize);

impl DbcId {
    /// Build a connection id from a non-zero token.
    pub fn new(value: usize) -> Option<Self> {
        NonZeroUsize::new(value).map(Self)
    }

    /// The raw registry token.
    pub fn get(self) -> usize {
        self.0.get()
    }
}

/// Build a connection id from a raw token.
///
/// # Panics
///
/// Panics when `value` is zero; handle tokens are non-zero.
impl From<usize> for DbcId {
    fn from(value: usize) -> Self {
        Self(NonZeroUsize::new(value).unwrap_or_else(|| unreachable!("handle token is non-zero")))
    }
}

/// An environment handle token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnvId(NonZeroUsize);

impl EnvId {
    /// Build an environment id from a non-zero token.
    pub fn new(value: usize) -> Option<Self> {
        NonZeroUsize::new(value).map(Self)
    }

    /// The raw registry token.
    pub fn get(self) -> usize {
        self.0.get()
    }
}

/// Build an environment id from a raw token.
///
/// # Panics
///
/// Panics when `value` is zero; handle tokens are non-zero.
impl From<usize> for EnvId {
    fn from(value: usize) -> Self {
        Self(NonZeroUsize::new(value).unwrap_or_else(|| unreachable!("handle token is non-zero")))
    }
}

/// A descriptor handle token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescId(NonZeroUsize);

impl DescId {
    /// Build a descriptor id from a non-zero token.
    pub fn new(value: usize) -> Option<Self> {
        NonZeroUsize::new(value).map(Self)
    }

    /// The raw registry token.
    pub fn get(self) -> usize {
        self.0.get()
    }
}

/// Build a descriptor id from a raw token.
///
/// # Panics
///
/// Panics when `value` is zero; handle tokens are non-zero.
impl From<usize> for DescId {
    fn from(value: usize) -> Self {
        Self(NonZeroUsize::new(value).unwrap_or_else(|| unreachable!("handle token is non-zero")))
    }
}

/// The sidecar-assigned connection identifier carried on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct WireConnId(u64);

impl WireConnId {
    /// Build a wire connection id.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The raw wire value.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl From<u64> for WireConnId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<WireConnId> for u64 {
    fn from(value: WireConnId) -> Self {
        value.0
    }
}

/// The statement identifier carried on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct WireStmtId(u64);

impl WireStmtId {
    /// Build a wire statement id.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The raw wire value.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl From<StmtId> for WireStmtId {
    fn from(id: StmtId) -> Self {
        Self(id.0.get() as u64)
    }
}

impl From<usize> for WireStmtId {
    fn from(value: usize) -> Self {
        Self(value as u64)
    }
}

impl From<u64> for WireStmtId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<WireStmtId> for u64 {
    fn from(value: WireStmtId) -> Self {
        value.0
    }
}

/// The parent of a descriptor: a statement for an implicit descriptor, a
/// connection for an explicit one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DescriptorParent {
    /// An implicit statement descriptor.
    Statement(StmtId),
    /// An explicit connection descriptor.
    Connection(DbcId),
}

impl DescriptorParent {
    /// The statement parent, if this is an implicit descriptor.
    pub fn statement(self) -> Option<StmtId> {
        match self {
            Self::Statement(id) => Some(id),
            Self::Connection(_) => None,
        }
    }

    /// The connection parent, if this is an explicit descriptor.
    pub fn connection(self) -> Option<DbcId> {
        match self {
            Self::Connection(id) => Some(id),
            Self::Statement(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_ids_reject_zero() {
        assert!(StmtId::new(0).is_none());
        assert!(DbcId::new(0).is_none());
        assert!(EnvId::new(0).is_none());
        assert!(DescId::new(0).is_none());
        assert_eq!(StmtId::new(1).expect("non-zero").get(), 1);
        assert_eq!(DbcId::new(2).expect("non-zero").get(), 2);
        assert_eq!(EnvId::new(3).expect("non-zero").get(), 3);
        assert_eq!(DescId::new(4).expect("non-zero").get(), 4);
    }

    #[test]
    #[should_panic(expected = "handle token is non-zero")]
    fn from_zero_token_panics() {
        let _id = StmtId::from(0);
    }

    #[test]
    fn wire_ids_convert_from_handle_and_raw_values() {
        let stmt = StmtId::new(7).expect("non-zero");
        assert_eq!(WireStmtId::from(stmt).get(), 7);
        assert_eq!(u64::from(WireStmtId::from(stmt)), 7);
        assert_eq!(WireConnId::new(42).get(), 42);
        assert_eq!(u64::from(WireConnId::new(42)), 42);
    }
}
