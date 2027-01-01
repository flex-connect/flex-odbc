//! Poison state and propagation for handles (FFI009-assert-unwind-safe-poison-locks).
//!
//! A caught panic or a recovered lock poison marks the handle unusable. The
//! poison propagates down the parent chain: environment to connections,
//! connection to statements, statement to its four implicit descriptors, and
//! an explicit descriptor to its connection.

use std::sync::Arc;

use super::connection::Connection;
use super::descriptor::Descriptor;
use super::env::Environment;
use super::ids::DescriptorParent;
use super::lock;
use super::statement::Statement;
use crate::sync::MutexExt;

impl Environment {
    /// Mark this environment and every live connection under it unusable after
    /// a caught panic or recovered lock poison.
    pub(crate) fn poison(&self) {
        self.poison_flag().poison();
        let connections: Vec<Arc<Connection>> = lock(self.connections())
            .values()
            .filter_map(|weak| weak.upgrade())
            .collect();
        for connection in connections {
            connection.poison();
        }
    }

    /// Whether this environment was poisoned.
    pub(crate) fn is_poisoned(&self) -> bool {
        self.poison_flag().is_poisoned()
    }
}

impl Connection {
    /// Mark this connection and every live statement under it unusable after a
    /// caught panic or recovered lock poison.
    ///
    /// Poisoning each statement clears an active `SQL_NEED_DATA` sequence so
    /// the statement, connection, and environment can still be freed.
    pub(crate) fn poison(&self) {
        self.poison_flag().poison();
        let statements: Vec<Arc<Statement>> = self
            .statements()
            .lock_recover()
            .values()
            .filter_map(|weak| weak.upgrade())
            .collect();
        for statement in statements {
            statement.poison();
        }
    }

    /// Whether this connection or its environment was poisoned.
    pub(crate) fn is_poisoned(&self) -> bool {
        self.poison_flag().is_poisoned() || self.env().is_poisoned()
    }
}

impl Statement {
    /// Mark this statement and its four implicit descriptors unusable after a
    /// caught panic or recovered lock poison.
    ///
    /// An active `SQL_NEED_DATA` sequence is cleared so the poisoned statement
    /// can still be freed and the connection and environment need-data gates
    /// do not stay blocked by it.
    pub(crate) fn poison(&self) {
        self.poison_flag().poison();
        self.ard().poison_own();
        self.apd().poison_own();
        self.ird().poison_own();
        self.ipd().poison_own();
        self.clear_data_at_execution();
        self.discard_streamed();
    }

    /// Whether this statement or any of its implicit descriptors was poisoned.
    pub(crate) fn is_poisoned(&self) -> bool {
        self.own_or_connection_poisoned()
            || self.ard().is_poisoned()
            || self.apd().is_poisoned()
            || self.ird().is_poisoned()
            || self.ipd().is_poisoned()
    }

    /// Whether the statement itself or its parent connection was poisoned,
    /// without consulting the implicit descriptors (which check their parent
    /// statement, so this breaks the recursion).
    pub(crate) fn own_or_connection_poisoned(&self) -> bool {
        self.poison_flag().is_poisoned() || self.connection().is_poisoned()
    }
}

impl Descriptor {
    /// Mark this descriptor alone unusable after a caught panic or recovered
    /// lock poison.
    ///
    /// An implicit descriptor is poisoned together with its parent statement
    /// through `HandleObject::poison`, which also clears the statement's
    /// need-data and streamed-output state; this method never reaches the
    /// parent, so `Statement::poison` can call it without recursing.
    pub(crate) fn poison_own(&self) {
        self.poison_flag().poison();
    }

    /// Whether this descriptor was poisoned directly or through its parent
    /// connection (explicit) or statement (implicit).
    pub(crate) fn is_poisoned(&self) -> bool {
        if self.poison_flag().is_poisoned() {
            return true;
        }
        match self.parent() {
            DescriptorParent::Connection(dbc) => dbc.is_poisoned(),
            // An implicit descriptor is poisoned together with its parent
            // statement (and the statement with its connection), so the
            // descriptor's own flag is the whole answer here.
            DescriptorParent::Statement(_) => false,
        }
    }
}
