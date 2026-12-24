//! The in-process Driver Manager transport: `odbc32.dll` loaded with
//! `libloading`, resolving the same ODBC entrypoint subset the workload
//! drives. The Driver Manager then loads the registered flex-odbc driver
//! module and forwards each call with the same C ABI.

use std::path::Path;

use flex_odbc::odbc::{
    SQLCHAR, SQLHANDLE, SQLHDBC, SQLHENV, SQLHSTMT, SQLINTEGER, SQLLEN, SQLPOINTER, SQLRETURN,
    SQLSMALLINT, SQLULEN, SQLUSMALLINT, SQLWCHAR,
};

use crate::mock::client::{Dll, Transport};

/// The system Driver Manager, loaded for one benchmark run.
pub(crate) struct Dm {
    inner: Dll,
}

impl Dm {
    /// Load `odbc32.dll` and resolve every export the workload drives. Loading
    /// needs no driver registration or DSN; the Driver Manager resolves those
    /// when the workload connects.
    pub(crate) fn load() -> Result<Self, String> {
        Ok(Self {
            inner: Dll::load(Path::new("odbc32.dll"))?,
        })
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl Transport for Dm {
    fn alloc_handle(
        &self,
        handle_type: SQLSMALLINT,
        input_handle: SQLHANDLE,
        output_handle: *mut SQLHANDLE,
    ) -> SQLRETURN {
        self.inner
            .alloc_handle(handle_type, input_handle, output_handle)
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        self.inner.free_handle(handle_type, handle)
    }

    fn set_env_attr(
        &self,
        env: SQLHENV,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        self.inner
            .set_env_attr(env, attribute, value, string_length)
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        text: *mut SQLCHAR,
        length: SQLSMALLINT,
        completion: SQLUSMALLINT,
    ) -> SQLRETURN {
        self.inner.driver_connect(dbc, text, length, completion)
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        self.inner.disconnect(dbc)
    }

    fn prepare(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        self.inner.prepare(stmt, text, length)
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        self.inner.execute(stmt)
    }

    fn exec_direct(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        self.inner.exec_direct(stmt, text, length)
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: *mut SQLWCHAR, length: SQLINTEGER) -> SQLRETURN {
        self.inner.exec_direct_w(stmt, text, length)
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        self.inner.fetch(stmt)
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> SQLRETURN {
        self.inner
            .fetch_scroll(stmt, fetch_orientation, fetch_offset)
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        self.inner
            .set_stmt_attr(stmt, attribute, value, string_length)
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        parameter_value: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        self.inner.bind_parameter(
            stmt,
            parameter_number,
            input_output_type,
            value_type,
            parameter_type,
            column_size,
            decimal_digits,
            parameter_value,
            buffer_length,
            indicator,
        )
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        self.inner
            .get_data(stmt, column, target_type, target, buffer_length, indicator)
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        self.inner
            .bind_col(stmt, column, target_type, target, buffer_length, indicator)
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: *mut SQLCHAR,
        length1: SQLSMALLINT,
        schema: *mut SQLCHAR,
        length2: SQLSMALLINT,
        table: *mut SQLCHAR,
        length3: SQLSMALLINT,
        table_type: *mut SQLCHAR,
        length4: SQLSMALLINT,
    ) -> SQLRETURN {
        self.inner.tables(
            stmt, catalog, length1, schema, length2, table, length3, table_type, length4,
        )
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        self.inner
            .get_info(dbc, info_type, value, buffer_length, string_length)
    }

    fn get_info_w(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        self.inner
            .get_info_w(dbc, info_type, value, buffer_length, string_length)
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        self.inner.free_stmt(stmt, option)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::TransportChoice;

    #[test]
    fn dm_transport_loads_odbc32() {
        // Loading only resolves the entrypoints; it needs no registration or DSN.
        let driver_manager = Dm::load().expect("odbc32.dll loads");
        drop(driver_manager);
        assert_eq!(TransportChoice::Dm.name(), "dm");
    }
}
