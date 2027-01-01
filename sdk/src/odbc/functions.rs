//! The driver's supported-function surface (`SQLGetFunctions`).
//!
//! The table below is the single source of truth for which `SQL_API_*`
//! identifiers the ODBC SDK defines and which of them this driver supports.
//! The FFI adapter only marshals the answer into the shape the caller selected;
//! it owns no policy (ADR 0003 decision 4).
//!
//! The supported column is the driver's real surface: every exported
//! entrypoint (including `SQLGetFunctions`) plus the two always-supported
//! Driver Manager functions `SQLDataSources` and `SQLDrivers`. A defined
//! function that is not exported is reported `SQL_FALSE`; only an undefined
//! identifier is `HY095` (a Driver Manager answer the host enforces for
//! direct-FFI callers too).
//!
//! A sidecar-backed function the connected sidecar advertised in
//! `HelloResponse.unimplemented_functions` is reported `SQL_FALSE` too. The
//! override intersects the sidecar's advertisement with the host's
//! sidecar-backed set, so a host-local function stays `SQL_TRUE` even if the
//! sidecar lists it. `SQLBrowseConnect` has no host-local fallback, so it is
//! also reported `SQL_FALSE` unless the sidecar advertises
//! `HelloResponse.supports_browse_connect`.

use crate::odbc::*;
use crate::sidecar::SidecarCapabilities;

/// `SQL_API_ALL_FUNCTIONS`: the ODBC 2.x selector. `SupportedPtr` points at a
/// 100-element `SQLUSMALLINT` array indexed directly by the function id.
pub const SQL_API_ALL_FUNCTIONS: SQLUSMALLINT = 0;

/// The number of words in the `SQL_API_ALL_FUNCTIONS` array.
pub const SQL_API_ALL_FUNCTIONS_SIZE: usize = 100;

/// `SQL_API_ODBC3_ALL_FUNCTIONS`: the ODBC 3.x selector. `SupportedPtr` points
/// at a `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE`-word, 4,000-bit bitmap read with
/// [`sql_func_exists`].
pub const SQL_API_ODBC3_ALL_FUNCTIONS: SQLUSMALLINT = 999;

/// The number of `SQLUSMALLINT` words in the ODBC3 bitmap.
pub const SQL_API_ODBC3_ALL_FUNCTIONS_SIZE: usize = 250;

/// The `SQLGetFunctions` answer for a supported function.
pub const SQL_TRUE: SQLUSMALLINT = 1;

/// The `SQLGetFunctions` answer for a defined but unsupported function.
pub const SQL_FALSE: SQLUSMALLINT = 0;

/// One `SQL_API_*` function identifier and whether this driver supports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    /// The `SQL_API_*` value, as defined by `um/sql.h` and `um/sqlext.h`.
    pub id: SQLUSMALLINT,
    /// The ODBC symbol for the identifier.
    pub name: &'static str,
    /// Whether the driver exports (or the Driver Manager always implements)
    /// the function.
    pub supported: bool,
}

/// Generate the `SQL_API_*` identifier constants and the one function table
/// from a single list, so the ids, symbols, and supported flags cannot drift
/// apart.
macro_rules! function_table {
    ($( $constant:ident = $id:literal, $name:literal, $supported:literal; )*) => {
        $(
            #[doc = concat!("`", $name, "`.")]
            pub const $constant: SQLUSMALLINT = $id;
        )*

        /// Every function identifier defined by the ODBC SDK headers, in id
        /// order.
        ///
        /// Excludes the two array selectors (0 and 999) and
        /// `SQL_API_LOADBYORDINAL` (199), which is a loader ordinal rather than
        /// a function id.
        const FUNCTIONS: &[Function] = &[
            $(
                Function {
                    id: $constant,
                    name: $name,
                    supported: $supported,
                },
            )*
        ];
    };
}

function_table! {
    SQL_API_SQLALLOCCONNECT = 1, "SQL_API_SQLALLOCCONNECT", true;
    SQL_API_SQLALLOCENV = 2, "SQL_API_SQLALLOCENV", true;
    SQL_API_SQLALLOCSTMT = 3, "SQL_API_SQLALLOCSTMT", false;
    SQL_API_SQLBINDCOL = 4, "SQL_API_SQLBINDCOL", true;
    SQL_API_SQLCANCEL = 5, "SQL_API_SQLCANCEL", true;
    SQL_API_SQLCOLATTRIBUTE = 6, "SQL_API_SQLCOLATTRIBUTE", true;
    SQL_API_SQLCONNECT = 7, "SQL_API_SQLCONNECT", true;
    SQL_API_SQLDESCRIBECOL = 8, "SQL_API_SQLDESCRIBECOL", true;
    SQL_API_SQLDISCONNECT = 9, "SQL_API_SQLDISCONNECT", true;
    SQL_API_SQLERROR = 10, "SQL_API_SQLERROR", false;
    SQL_API_SQLEXECDIRECT = 11, "SQL_API_SQLEXECDIRECT", true;
    SQL_API_SQLEXECUTE = 12, "SQL_API_SQLEXECUTE", true;
    SQL_API_SQLFETCH = 13, "SQL_API_SQLFETCH", true;
    SQL_API_SQLFREECONNECT = 14, "SQL_API_SQLFREECONNECT", true;
    SQL_API_SQLFREEENV = 15, "SQL_API_SQLFREEENV", true;
    SQL_API_SQLFREESTMT = 16, "SQL_API_SQLFREESTMT", true;
    SQL_API_SQLGETCURSORNAME = 17, "SQL_API_SQLGETCURSORNAME", true;
    SQL_API_SQLNUMRESULTCOLS = 18, "SQL_API_SQLNUMRESULTCOLS", true;
    SQL_API_SQLPREPARE = 19, "SQL_API_SQLPREPARE", true;
    SQL_API_SQLROWCOUNT = 20, "SQL_API_SQLROWCOUNT", true;
    SQL_API_SQLSETCURSORNAME = 21, "SQL_API_SQLSETCURSORNAME", true;
    SQL_API_SQLSETPARAM = 22, "SQL_API_SQLSETPARAM", false;
    SQL_API_SQLTRANSACT = 23, "SQL_API_SQLTRANSACT", false;
    SQL_API_SQLBULKOPERATIONS = 24, "SQL_API_SQLBULKOPERATIONS", true;
    SQL_API_SQLCOLUMNS = 40, "SQL_API_SQLCOLUMNS", true;
    SQL_API_SQLDRIVERCONNECT = 41, "SQL_API_SQLDRIVERCONNECT", true;
    SQL_API_SQLGETCONNECTOPTION = 42, "SQL_API_SQLGETCONNECTOPTION", false;
    SQL_API_SQLGETDATA = 43, "SQL_API_SQLGETDATA", true;
    SQL_API_SQLGETFUNCTIONS = 44, "SQL_API_SQLGETFUNCTIONS", true;
    SQL_API_SQLGETINFO = 45, "SQL_API_SQLGETINFO", true;
    SQL_API_SQLGETSTMTOPTION = 46, "SQL_API_SQLGETSTMTOPTION", false;
    SQL_API_SQLGETTYPEINFO = 47, "SQL_API_SQLGETTYPEINFO", true;
    SQL_API_SQLPARAMDATA = 48, "SQL_API_SQLPARAMDATA", true;
    SQL_API_SQLPUTDATA = 49, "SQL_API_SQLPUTDATA", true;
    SQL_API_SQLSETCONNECTOPTION = 50, "SQL_API_SQLSETCONNECTOPTION", false;
    SQL_API_SQLSETSTMTOPTION = 51, "SQL_API_SQLSETSTMTOPTION", false;
    SQL_API_SQLSPECIALCOLUMNS = 52, "SQL_API_SQLSPECIALCOLUMNS", true;
    SQL_API_SQLSTATISTICS = 53, "SQL_API_SQLSTATISTICS", true;
    SQL_API_SQLTABLES = 54, "SQL_API_SQLTABLES", true;
    SQL_API_SQLBROWSECONNECT = 55, "SQL_API_SQLBROWSECONNECT", true;
    SQL_API_SQLCOLUMNPRIVILEGES = 56, "SQL_API_SQLCOLUMNPRIVILEGES", true;
    // The Driver Manager implements SQLDataSources and SQLDrivers, so the
    // reference requires reporting them as supported even though they are not
    // exported by the driver DLL.
    SQL_API_SQLDATASOURCES = 57, "SQL_API_SQLDATASOURCES", true;
    SQL_API_SQLDESCRIBEPARAM = 58, "SQL_API_SQLDESCRIBEPARAM", true;
    SQL_API_SQLEXTENDEDFETCH = 59, "SQL_API_SQLEXTENDEDFETCH", true;
    SQL_API_SQLFOREIGNKEYS = 60, "SQL_API_SQLFOREIGNKEYS", true;
    SQL_API_SQLMORERESULTS = 61, "SQL_API_SQLMORERESULTS", true;
    SQL_API_SQLNATIVESQL = 62, "SQL_API_SQLNATIVESQL", true;
    SQL_API_SQLNUMPARAMS = 63, "SQL_API_SQLNUMPARAMS", true;
    SQL_API_SQLPARAMOPTIONS = 64, "SQL_API_SQLPARAMOPTIONS", false;
    SQL_API_SQLPRIMARYKEYS = 65, "SQL_API_SQLPRIMARYKEYS", true;
    SQL_API_SQLPROCEDURECOLUMNS = 66, "SQL_API_SQLPROCEDURECOLUMNS", true;
    SQL_API_SQLPROCEDURES = 67, "SQL_API_SQLPROCEDURES", true;
    SQL_API_SQLSETPOS = 68, "SQL_API_SQLSETPOS", true;
    SQL_API_SQLSETSCROLLOPTIONS = 69, "SQL_API_SQLSETSCROLLOPTIONS", false;
    SQL_API_SQLTABLEPRIVILEGES = 70, "SQL_API_SQLTABLEPRIVILEGES", true;
    SQL_API_SQLDRIVERS = 71, "SQL_API_SQLDRIVERS", true;
    SQL_API_SQLBINDPARAMETER = 72, "SQL_API_SQLBINDPARAMETER", true;
    SQL_API_SQLALLOCHANDLESTD = 73, "SQL_API_SQLALLOCHANDLESTD", false;
    SQL_API_SQLPRIVATEDRIVERS = 79, "SQL_API_SQLPRIVATEDRIVERS", false;
    SQL_API_SQLALLOCHANDLE = 1001, "SQL_API_SQLALLOCHANDLE", true;
    SQL_API_SQLBINDPARAM = 1002, "SQL_API_SQLBINDPARAM", false;
    SQL_API_SQLCLOSECURSOR = 1003, "SQL_API_SQLCLOSECURSOR", true;
    SQL_API_SQLCOPYDESC = 1004, "SQL_API_SQLCOPYDESC", true;
    SQL_API_SQLENDTRAN = 1005, "SQL_API_SQLENDTRAN", true;
    SQL_API_SQLFREEHANDLE = 1006, "SQL_API_SQLFREEHANDLE", true;
    SQL_API_SQLGETCONNECTATTR = 1007, "SQL_API_SQLGETCONNECTATTR", true;
    SQL_API_SQLGETDESCFIELD = 1008, "SQL_API_SQLGETDESCFIELD", true;
    SQL_API_SQLGETDESCREC = 1009, "SQL_API_SQLGETDESCREC", true;
    SQL_API_SQLGETDIAGFIELD = 1010, "SQL_API_SQLGETDIAGFIELD", true;
    SQL_API_SQLGETDIAGREC = 1011, "SQL_API_SQLGETDIAGREC", true;
    SQL_API_SQLGETENVATTR = 1012, "SQL_API_SQLGETENVATTR", true;
    SQL_API_SQLGETSTMTATTR = 1014, "SQL_API_SQLGETSTMTATTR", true;
    SQL_API_SQLSETCONNECTATTR = 1016, "SQL_API_SQLSETCONNECTATTR", true;
    SQL_API_SQLSETDESCFIELD = 1017, "SQL_API_SQLSETDESCFIELD", true;
    SQL_API_SQLSETDESCREC = 1018, "SQL_API_SQLSETDESCREC", true;
    SQL_API_SQLSETENVATTR = 1019, "SQL_API_SQLSETENVATTR", true;
    SQL_API_SQLSETSTMTATTR = 1020, "SQL_API_SQLSETSTMTATTR", true;
    SQL_API_SQLFETCHSCROLL = 1021, "SQL_API_SQLFETCHSCROLL", true;
    SQL_API_SQLCANCELHANDLE = 1550, "SQL_API_SQLCANCELHANDLE", true;
    SQL_API_SQLCOMPLETEASYNC = 1551, "SQL_API_SQLCOMPLETEASYNC", true;
}

/// The table entry for an individual function id.
pub fn entry(function_id: SQLUSMALLINT) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|entry| entry.id == function_id)
}

/// The id for an ODBC `SQL_API_*` symbol.
pub fn id(name: &str) -> Option<SQLUSMALLINT> {
    FUNCTIONS
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.id)
}

/// The ODBC symbol for an individual function id.
pub fn name(function_id: SQLUSMALLINT) -> Option<&'static str> {
    entry(function_id).map(|entry| entry.name)
}

/// Whether `function_id` names a defined ODBC function.
///
/// The array selectors are not individual ids and are handled separately.
pub fn is_defined(function_id: SQLUSMALLINT) -> bool {
    entry(function_id).is_some()
}

/// Whether the driver supports a defined function.
pub fn is_supported(function_id: SQLUSMALLINT) -> bool {
    entry(function_id).is_some_and(|entry| entry.supported)
}

/// The sidecar-backed function ids: the host forwards these to the sidecar, so
/// the sidecar's `unimplemented_functions` advertisement can turn them off.
///
/// `SQLGetTypeInfo` (47) is sidecar-backed only when the sidecar advertises
/// `supports_type_info`; otherwise the host-local fallback implements it and it
/// stays `SQL_TRUE`. `SQLBrowseConnect` (55) is always sidecar-backed, but is
/// reported `SQL_FALSE` whenever the sidecar does not advertise
/// `supports_browse_connect` (see [`is_overridden`]).
const SIDECAR_BACKED: &[SQLUSMALLINT] = &[
    SQL_API_SQLPREPARE,
    SQL_API_SQLCOLUMNS,
    SQL_API_SQLSPECIALCOLUMNS,
    SQL_API_SQLSTATISTICS,
    SQL_API_SQLTABLES,
    SQL_API_SQLCOLUMNPRIVILEGES,
    SQL_API_SQLDESCRIBEPARAM,
    SQL_API_SQLFOREIGNKEYS,
    SQL_API_SQLPRIMARYKEYS,
    SQL_API_SQLPROCEDURECOLUMNS,
    SQL_API_SQLPROCEDURES,
    SQL_API_SQLSETPOS,
    SQL_API_SQLBULKOPERATIONS,
    SQL_API_SQLTABLEPRIVILEGES,
    SQL_API_SQLBROWSECONNECT,
    SQL_API_SQLGETCONNECTATTR,
    SQL_API_SQLGETSTMTATTR,
    SQL_API_SQLSETCONNECTATTR,
    SQL_API_SQLSETSTMTATTR,
];

/// Whether `function_id` is in the host's sidecar-backed set under
/// `capabilities`.
fn is_sidecar_backed(function_id: SQLUSMALLINT, capabilities: &SidecarCapabilities) -> bool {
    if function_id == SQL_API_SQLGETTYPEINFO {
        return capabilities.supports_type_info;
    }
    SIDECAR_BACKED.contains(&function_id)
}

/// Whether the sidecar's capability or `unimplemented_functions` advertisement
/// overrides the host's supported answer for `function_id`.
///
/// Only sidecar-backed ids are overridden; a host-local function stays
/// `SQL_TRUE` even if the sidecar lists it. `SQLBrowseConnect` has no
/// host-local fallback, so it is also overridden whenever the sidecar does not
/// advertise `supports_browse_connect`.
fn is_overridden(function_id: SQLUSMALLINT, capabilities: &SidecarCapabilities) -> bool {
    if function_id == SQL_API_SQLBROWSECONNECT && !capabilities.supports_browse_connect {
        return true;
    }
    is_sidecar_backed(function_id, capabilities) && capabilities.unimplemented.contains(function_id)
}

/// The individual-selector answer for a defined function id under
/// `capabilities`.
pub fn individual(function_id: SQLUSMALLINT, capabilities: &SidecarCapabilities) -> SQLUSMALLINT {
    if is_supported(function_id) && !is_overridden(function_id, capabilities) {
        SQL_TRUE
    } else {
        SQL_FALSE
    }
}

/// The `SQL_API_ALL_FUNCTIONS` entry at `function_id` under `capabilities`.
///
/// The ODBC 2.x array is indexed directly by the id, so ids at or above its
/// length cannot be represented and are always `SQL_FALSE`.
pub fn all_functions_entry(
    function_id: SQLUSMALLINT,
    capabilities: &SidecarCapabilities,
) -> SQLUSMALLINT {
    if usize::from(function_id) < SQL_API_ALL_FUNCTIONS_SIZE
        && is_supported(function_id)
        && !is_overridden(function_id, capabilities)
    {
        SQL_TRUE
    } else {
        SQL_FALSE
    }
}

/// Build one word of the `SQL_API_ODBC3_ALL_FUNCTIONS` bitmap under
/// `capabilities`.
pub fn odbc3_all_functions_word(word: usize, capabilities: &SidecarCapabilities) -> SQLUSMALLINT {
    let mut value = 0;
    for entry in FUNCTIONS {
        if entry.supported
            && !is_overridden(entry.id, capabilities)
            && usize::from(entry.id >> 4) == word
        {
            value |= 1 << (entry.id & 0x000F);
        }
    }
    value
}

/// The `SQL_FUNC_EXISTS` macro over a 250-word ODBC3 bitmap.
pub fn sql_func_exists(bitmap: &[SQLUSMALLINT], function_id: SQLUSMALLINT) -> bool {
    let word = usize::from(function_id >> 4);
    bitmap
        .get(word)
        .is_some_and(|value| value & (1 << (function_id & 0x000F)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidecar::FunctionBitmap;

    fn capabilities_with(names: &[&str], supports_type_info: bool) -> SidecarCapabilities {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        SidecarCapabilities {
            supports_type_info,
            unimplemented: FunctionBitmap::from_names(&names),
            ..SidecarCapabilities::default()
        }
    }

    fn capabilities_with_browse_connect(
        names: &[&str],
        supports_browse_connect: bool,
    ) -> SidecarCapabilities {
        SidecarCapabilities {
            supports_browse_connect,
            ..capabilities_with(names, true)
        }
    }

    fn bitmap(capabilities: &SidecarCapabilities) -> Vec<SQLUSMALLINT> {
        (0..SQL_API_ODBC3_ALL_FUNCTIONS_SIZE)
            .map(|word| odbc3_all_functions_word(word, capabilities))
            .collect()
    }

    #[test]
    fn function_ids_are_sorted_and_unique() {
        for pair in FUNCTIONS.windows(2) {
            assert!(
                pair[0].id < pair[1].id,
                "function table is not sorted: {} then {}",
                pair[0].id,
                pair[1].id
            );
        }
    }

    #[test]
    fn selectors_and_loader_ordinal_are_not_individual_ids() {
        assert!(!is_defined(SQL_API_ALL_FUNCTIONS));
        assert!(!is_defined(SQL_API_ODBC3_ALL_FUNCTIONS));
        assert!(!is_defined(199));
        assert!(!is_defined(9999));
    }

    #[test]
    fn exported_entrypoints_are_supported() {
        for name in [
            "SQL_API_SQLALLOCCONNECT",
            "SQL_API_SQLALLOCENV",
            "SQL_API_SQLBINDCOL",
            "SQL_API_SQLBINDPARAMETER",
            "SQL_API_SQLCANCEL",
            "SQL_API_SQLCANCELHANDLE",
            "SQL_API_SQLCOLATTRIBUTE",
            "SQL_API_SQLBROWSECONNECT",
            "SQL_API_SQLCONNECT",
            "SQL_API_SQLDESCRIBECOL",
            "SQL_API_SQLDISCONNECT",
            "SQL_API_SQLDRIVERCONNECT",
            "SQL_API_SQLENDTRAN",
            "SQL_API_SQLEXECDIRECT",
            "SQL_API_SQLEXECUTE",
            "SQL_API_SQLFETCH",
            "SQL_API_SQLFETCHSCROLL",
            "SQL_API_SQLEXTENDEDFETCH",
            "SQL_API_SQLFREECONNECT",
            "SQL_API_SQLFREEENV",
            "SQL_API_SQLFREESTMT",
            "SQL_API_SQLGETDATA",
            "SQL_API_SQLGETFUNCTIONS",
            "SQL_API_SQLGETINFO",
            "SQL_API_SQLGETTYPEINFO",
            "SQL_API_SQLCOLUMNS",
            "SQL_API_SQLCOLUMNPRIVILEGES",
            "SQL_API_SQLTABLES",
            "SQL_API_SQLPRIMARYKEYS",
            "SQL_API_SQLFOREIGNKEYS",
            "SQL_API_SQLSTATISTICS",
            "SQL_API_SQLPROCEDURES",
            "SQL_API_SQLPROCEDURECOLUMNS",
            "SQL_API_SQLTABLEPRIVILEGES",
            "SQL_API_SQLNUMRESULTCOLS",
            "SQL_API_SQLNUMPARAMS",
            "SQL_API_SQLDESCRIBEPARAM",
            "SQL_API_SQLPARAMDATA",
            "SQL_API_SQLPUTDATA",
            "SQL_API_SQLPREPARE",
            "SQL_API_SQLROWCOUNT",
            "SQL_API_SQLALLOCHANDLE",
            "SQL_API_SQLCLOSECURSOR",
            "SQL_API_SQLFREEHANDLE",
            "SQL_API_SQLGETDESCFIELD",
            "SQL_API_SQLSETDESCFIELD",
            "SQL_API_SQLGETDESCREC",
            "SQL_API_SQLGETDIAGFIELD",
            "SQL_API_SQLGETDIAGREC",
            "SQL_API_SQLSETENVATTR",
            "SQL_API_SQLGETENVATTR",
            "SQL_API_SQLGETCONNECTATTR",
            "SQL_API_SQLSETCONNECTATTR",
            "SQL_API_SQLGETSTMTATTR",
            "SQL_API_SQLSETSTMTATTR",
            "SQL_API_SQLSETCURSORNAME",
            "SQL_API_SQLGETCURSORNAME",
            "SQL_API_SQLNATIVESQL",
            "SQL_API_SQLMORERESULTS",
            "SQL_API_SQLCOMPLETEASYNC",
        ] {
            let id = id(name).unwrap_or_else(|| panic!("{name} is not in the table"));
            assert!(is_supported(id), "{name} must be supported");
        }
    }

    #[test]
    fn sql_browse_connect_is_supported_in_all_selectors() {
        let browse = id("SQL_API_SQLBROWSECONNECT").unwrap();
        assert_eq!(browse, 55);
        assert!(is_defined(browse));
        assert!(is_supported(browse));

        let advertised = capabilities_with_browse_connect(&[], true);
        assert_eq!(individual(browse, &advertised), SQL_TRUE);
        assert_eq!(all_functions_entry(browse, &advertised), SQL_TRUE);
        assert!(sql_func_exists(&bitmap(&advertised), browse));

        let withheld = capabilities_with_browse_connect(&[], false);
        assert_eq!(individual(browse, &withheld), SQL_FALSE);
        assert_eq!(all_functions_entry(browse, &withheld), SQL_FALSE);
        assert!(!sql_func_exists(&bitmap(&withheld), browse));
    }

    #[test]
    fn sql_browse_connect_unimplemented_override_is_gated_on_supports_browse_connect() {
        let browse = id("SQL_API_SQLBROWSECONNECT").unwrap();

        let overridden = capabilities_with_browse_connect(&["SQLBrowseConnect"], true);
        assert_eq!(individual(browse, &overridden), SQL_FALSE);
        assert_eq!(all_functions_entry(browse, &overridden), SQL_FALSE);
        assert!(!sql_func_exists(&bitmap(&overridden), browse));

        let withheld = capabilities_with_browse_connect(&["SQLBrowseConnect"], false);
        assert_eq!(individual(browse, &withheld), SQL_FALSE);
        assert_eq!(all_functions_entry(browse, &withheld), SQL_FALSE);
        assert!(!sql_func_exists(&bitmap(&withheld), browse));
    }

    #[test]
    fn driver_manager_functions_are_supported() {
        for name in [
            "SQL_API_SQLGETFUNCTIONS",
            "SQL_API_SQLDATASOURCES",
            "SQL_API_SQLDRIVERS",
        ] {
            let id = id(name).unwrap();
            assert!(is_supported(id), "{name} is always supported");
        }
    }

    #[test]
    fn defined_but_unimplemented_functions_are_not_supported() {
        for name in ["SQL_API_SQLALLOCHANDLESTD", "SQL_API_SQLPRIVATEDRIVERS"] {
            let id = id(name).unwrap();
            assert!(is_defined(id), "{name} is a defined id");
            assert!(!is_supported(id), "{name} must be reported unsupported");
        }
    }

    #[test]
    fn individual_answers_distinguish_defined_and_supported() {
        let capabilities = SidecarCapabilities::default();
        assert_eq!(
            individual(id("SQL_API_SQLFETCH").unwrap(), &capabilities),
            SQL_TRUE
        );
        assert_eq!(
            individual(id("SQL_API_SQLCANCELHANDLE").unwrap(), &capabilities),
            SQL_TRUE
        );
        assert_eq!(
            individual(id("SQL_API_SQLMORERESULTS").unwrap(), &capabilities),
            SQL_TRUE
        );
    }

    #[test]
    fn odbc2_array_is_indexed_by_id() {
        let capabilities = SidecarCapabilities::default();
        assert_eq!(
            all_functions_entry(id("SQL_API_SQLFETCH").unwrap(), &capabilities),
            SQL_TRUE
        );
        assert_eq!(
            all_functions_entry(id("SQL_API_SQLGETFUNCTIONS").unwrap(), &capabilities),
            SQL_TRUE
        );
        assert_eq!(
            all_functions_entry(id("SQL_API_SQLPRIVATEDRIVERS").unwrap(), &capabilities),
            SQL_FALSE
        );
        assert_eq!(
            all_functions_entry(id("SQL_API_SQLCANCEL").unwrap(), &capabilities),
            SQL_TRUE
        );
        // SQL_API_SQLCANCELHANDLE is 1550, beyond the 100-element array.
        assert_eq!(
            all_functions_entry(id("SQL_API_SQLCANCELHANDLE").unwrap(), &capabilities),
            SQL_FALSE
        );
    }

    #[test]
    fn odbc3_bitmap_sets_the_documented_bits() {
        let capabilities = SidecarCapabilities::default();
        let words = bitmap(&capabilities);

        for supported in [
            "SQL_API_SQLFETCH",
            "SQL_API_SQLGETFUNCTIONS",
            "SQL_API_SQLDATASOURCES",
            "SQL_API_SQLDRIVERS",
            "SQL_API_SQLALLOCHANDLE",
            "SQL_API_SQLSETENVATTR",
            "SQL_API_SQLCANCEL",
            "SQL_API_SQLCANCELHANDLE",
            "SQL_API_SQLCOMPLETEASYNC",
        ] {
            assert!(
                sql_func_exists(&words, id(supported).unwrap()),
                "{supported} bit must be set"
            );
        }
        assert!(sql_func_exists(
            &words,
            id("SQL_API_SQLMORERESULTS").unwrap()
        ));

        // SQL_API_SQLFETCH is 13: word 0, bit 13.
        assert_eq!(words[0] & (1 << 13), 1 << 13);
        // SQL_API_SQLCANCELHANDLE is 1550: word 96, bit 14, which is set.
        assert_eq!(words[96] & (1 << 14), 1 << 14);
        // SQL_API_SQLCOMPLETEASYNC is 1551: word 96, bit 15, also set.
        assert_eq!(words[96] & (1 << 15), 1 << 15);
    }

    #[test]
    fn sidecar_unimplemented_overrides_sidecar_backed_ids_in_all_selectors() {
        let capabilities = capabilities_with(
            &["SQLColumns", "SQL_API_SQLTABLES", "SQLGetConnectAttr"],
            true,
        );

        for function_id in [
            id("SQL_API_SQLCOLUMNS").unwrap(),
            id("SQL_API_SQLTABLES").unwrap(),
        ] {
            assert_eq!(individual(function_id, &capabilities), SQL_FALSE);
            assert_eq!(all_functions_entry(function_id, &capabilities), SQL_FALSE);
            assert!(!sql_func_exists(&bitmap(&capabilities), function_id));
        }

        // SQLGetConnectAttr (1007) is beyond the 100-element ODBC2 array.
        let get_connect_attr = id("SQL_API_SQLGETCONNECTATTR").unwrap();
        assert_eq!(individual(get_connect_attr, &capabilities), SQL_FALSE);
        assert!(!sql_func_exists(&bitmap(&capabilities), get_connect_attr));
        assert_eq!(
            all_functions_entry(get_connect_attr, &capabilities),
            SQL_FALSE
        );
    }

    #[test]
    fn sidecar_unimplemented_does_not_override_host_local_ids() {
        let capabilities = capabilities_with(
            &[
                "SQLFetch",
                "SQLGetFunctions",
                "SQLGetInfo",
                "SQLGetData",
                "SQLCancelHandle",
            ],
            true,
        );

        for function_id in [
            id("SQL_API_SQLFETCH").unwrap(),
            id("SQL_API_SQLGETFUNCTIONS").unwrap(),
            id("SQL_API_SQLGETINFO").unwrap(),
            id("SQL_API_SQLGETDATA").unwrap(),
        ] {
            assert_eq!(individual(function_id, &capabilities), SQL_TRUE);
            assert_eq!(all_functions_entry(function_id, &capabilities), SQL_TRUE);
            assert!(sql_func_exists(&bitmap(&capabilities), function_id));
        }

        let cancel_handle = id("SQL_API_SQLCANCELHANDLE").unwrap();
        assert_eq!(individual(cancel_handle, &capabilities), SQL_TRUE);
        assert!(sql_func_exists(&bitmap(&capabilities), cancel_handle));
    }

    #[test]
    fn unknown_unimplemented_names_change_nothing() {
        let capabilities = capabilities_with(&["SQLNotAFunction", "SQL_API_SQLBOGUS"], true);
        let baseline = capabilities_with(&[], true);

        for entry in FUNCTIONS {
            assert_eq!(
                individual(entry.id, &capabilities),
                individual(entry.id, &baseline)
            );
        }
        for function_id in 0..SQL_API_ALL_FUNCTIONS_SIZE as SQLUSMALLINT {
            assert_eq!(
                all_functions_entry(function_id, &capabilities),
                all_functions_entry(function_id, &baseline)
            );
        }
        assert_eq!(bitmap(&capabilities), bitmap(&baseline));
    }

    #[test]
    fn empty_unimplemented_bitmap_leaves_the_surface_unchanged() {
        let capabilities = capabilities_with(&[], true);
        let baseline = SidecarCapabilities::default();

        for entry in FUNCTIONS {
            assert_eq!(
                individual(entry.id, &capabilities),
                individual(entry.id, &baseline)
            );
        }
        for function_id in 0..SQL_API_ALL_FUNCTIONS_SIZE as SQLUSMALLINT {
            assert_eq!(
                all_functions_entry(function_id, &capabilities),
                all_functions_entry(function_id, &baseline)
            );
        }
        assert_eq!(bitmap(&capabilities), bitmap(&baseline));
    }

    #[test]
    fn get_type_info_override_is_gated_on_supports_type_info() {
        let type_info = id("SQL_API_SQLGETTYPEINFO").unwrap();

        let advertised = capabilities_with(&["SQLGetTypeInfo"], true);
        assert_eq!(individual(type_info, &advertised), SQL_FALSE);
        assert_eq!(all_functions_entry(type_info, &advertised), SQL_FALSE);
        assert!(!sql_func_exists(&bitmap(&advertised), type_info));

        let withheld = capabilities_with(&["SQLGetTypeInfo"], false);
        assert_eq!(individual(type_info, &withheld), SQL_TRUE);
        assert_eq!(all_functions_entry(type_info, &withheld), SQL_TRUE);
        assert!(sql_func_exists(&bitmap(&withheld), type_info));
    }
}
