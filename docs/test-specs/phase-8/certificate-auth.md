# Client-certificate data-source authentication (Phase 8)

Task: `8-certificate-auth-spec`. Branch: `feat/certificate-auth-spec`. Frozen
test contract for the coder; the architect owns this file. The implementation
is the follow-up `8-certificate-auth`.

Normative sources: ADR 0011 decisions 1, 2, 3, 4, 6, 7, 8, 9, and 10 (decision
6 is the core; decisions 1, 3, 4, 7, 8, and 9 constrain it); ADR 0005 for the
`OutConnectionString` echo; ADR 0007 for the login deadline; ADR 0008 §5 and
ADR 0009 decision 8 where ADR 0011 extends them; the Reference digest below;
and the shared `README.md` contract in this directory. There is **no ODBC
entrypoint and no SQL Server capture** for this task. The oracle is ADR 0011
plus the Microsoft ODBC reference. No `function-baselines.json` /
`query-baselines.json` change, no `REQUIRED_SCENARIOS` change, no baseline
scenario, no export-table change, and no `test-data/expected/*` edit.

**Scope is the certificate family only.** The integrated family
(`IntegratedAuth`, `AUTH_METHOD_INTEGRATED`, `supports_integrated_auth`) landed
in `8-oauth-integrated-auth` and is unchanged except for the peer-selector rule
in §1. This spec replaces the fail-closed certificate behavior frozen in
`integrated-auth.md` §4 with the target implementation contract.

## Reference

- `SQLDriverConnect`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- `SQLConnect`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- Appendix A, ODBC error codes:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `Returns`

`SQLDriverConnect`:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR,
> SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

`SQLConnect`:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or
> SQL_STILL_EXECUTING.

### Connection-string and argument rules

`SQLDriverConnect` connection-string attribute table:

> | **UID** | A user ID. |
> | **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |

`SQLConnect` arguments:

> *UserName* [Input] User identifier.
> *Authentication* [Input] Authentication string (typically the password).

### `SQLDriverConnect` diagnostics (in context)

> | 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
> | 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the ***szMessageText* buffer describes the error and its cause. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
> | HYC00 | Optional feature not implemented | The driver does not support the version of ODBC behavior that the application requested. |
> | HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT. |
> | IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |

### `SQLConnect` diagnostics (in context)

> | 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
> | 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLConnect** function was called, and before it completed execution, [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLConnect** function was called again on the *ConnectionHandle*. Or, the **SQLConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
> | HYT00 | Timeout expired | The query timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT. |
> | IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |

(`SQLConnect`'s diagnostics table has no `HYC00` row; the appendix's `HYC00`
row does not list `SQLConnect`. `HYC00` in this spec is the connection-handle
cancel-without-support result on `SQLDriverConnect`, ADR 0009 decision 11.)

### Appendix A error codes

> | 08001 | Client unable to establish connection | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
> | 28000 | Invalid authorization specification | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
> | HY000 | General error | All ODBC functions except:**SQLError** **SQLGetDiagField** **SQLGetDiagRec** |
> | HY008 | Operation canceled | All ODBC functions that can be processed asynchronously:**SQLBrowseConnect** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLDescribeCol** **SQLDescribeParam** **SQLDisconnect** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetData** **SQLGetTypeInfo** **SQLMoreResults** **SQLNumParams** **SQLNumResultCols** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLPutData** **SQLSetConnectAttr** **SQLSetPos** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | HYC00 | Optional feature not implemented | **SQLBindCol** **SQLBindParameter** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetEnvAttr** **SQLGetInfo** **SQLGetStmtAttr** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetConnectAttr** **SQLSetEnvAttr** **SQLSetPos** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | HYT00 | Timeout expired | **SQLBrowseConnect** **SQLBulkOperations** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLDriverConnect** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLForeignKeys** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetPos** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | IM001 | Driver does not support this function | All ODBC functions except:**SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |

### Reference-gap notes (not conflicts; ADR 0011 decides explicitly)

- The reference is **silent on client-certificate selection**: it defines no
  connection-string key and no wire form for a TLS client identity. The five
  `Certificate*` keys, the store/file split, the key grammar, and the
  store-only/file-only rules are ADR 0011 decision 6. The reference's
  `attribute-keyword ::= DSN | UID | PWD | driver-defined-attribute-keyword`
  grammar is what makes them legal driver-defined keys.
- The reference is **silent on the host/sidecar split, the capability gate,
  and the oneof wire shape**. ADR 0011 decisions 2 and 4 decide that the host
  validates and sends a reference while the sidecar resolves it and performs
  the TLS handshake, and that the host sends `CertificateAuth` only when the
  sidecar advertises `supports_certificate_auth` (meaningful only with
  `supports_auth_material`).
- The reference defines `IM001` as a Driver Manager state. ADR 0011 §8 reuses
  it for a host configuration defect and for a sidecar that cannot load the
  certificate material, the same repo convention as ADR 0008 §5 and ADR 0009
  §8. The spec follows ADR 0011.
- The reference defines `28000` as the data source rejecting the user
  identifier or authorization string. ADR 0011 §8 uses it for a rejected
  certificate principal and for a sidecar rejection of the material at connect.
  The reference's `08001` is the connection-establishment or TLS failure,
  including a client certificate the data source rejects during the handshake.
  The spec follows ADR 0011.
- The reference returns `SQL_NO_DATA` when the user cancels a driver-presented
  dialog. **v1 has no certificate prompt or certificate picker** (ADR 0011
  decisions 4 and 10; §6 of this spec freezes `required = CERTIFICATE` with no
  selector as `IM001`). The dialog-cancel rule therefore creates no
  certificate outcome: there is no certificate dialog whose cancellation
  could return `SQL_NO_DATA`. It remains the integrated SSPI prompt rule
  (`integrated-auth.md` §3).
- A certificate selector is one identity family on one wire: a data source
  that wants a client certificate **and** a separate user/password is not
  representable in v1 and is deferred (ADR 0011 decision 10). The reference
  does not describe such a combination for a driver-defined TLS identity.

## 1. Scope and family precedence (ADR 0011 §1)

There is no `Authentication`, `AuthType`, `AuthMethod`, or `AuthMode` selector.
The families are inferred from the completed connection string. The existing
six families are unchanged; this task activates the certificate family:

| Precedence | Family | Defining condition | Material |
|---|---|---|---|
| 1 | Integrated | `Trusted_Connection` or `Integrated Security` is truthy | `IntegratedAuth` |
| 2 | Certificate | any recognized `Certificate*` key | `CertificateAuth` |
| 3 | OAuth2 | any `OAuth2*` key | unchanged |
| 4 | API key | `ApiKey` or `ApiKeyName` | unchanged |
| 5 | Bearer | `AccessToken` | unchanged |
| 6 | Basic | `UID` and `PWD` both present | unchanged |
| 7 | UID-only | `UID` present and `PWD` absent | unchanged |
| 8 | Anonymous | no credential key | unchanged |

- The five recognized certificate keys are exactly `CertificateStore`,
  `CertificateThumbprint`, `CertificateFile`, `CertificateKeyFile`, and
  `CertificatePassword`. Matching is ASCII case-insensitive and by presence,
  including an empty value (ADR 0011 §1, §6). Any one of them selects the
  certificate family; an unrecognized `Certificate*`-prefixed key is an
  unknown, forwarded key and selects no family.
- **Integrated and certificate are peer identity selectors.** If a truthy
  integrated selector and any recognized certificate key are both present, the
  string is `IM001` (ADR 0011 §1). The host does not choose one identity over
  the other; the v1 wire carries exactly one family.
- A falsey integrated key is not a selector, so a falsey integrated key plus a
  certificate key is the certificate family (`IM001` only if the certificate
  selector itself is incomplete or contradictory).
- Once certificate is selected, every lower family is ignored, not an error:
  `OAuth2*`, `ApiKey`/`ApiKeyName`, `AccessToken`, `UID`/`PWD`, and vendor keys
  do not select and are not copied into `AuthMaterial`. The connection string
  is forwarded redacted by `wire_connection_string` (ADR 0009 decisions 3 and
  9): all seven secret keys, including a literal `PWD` and
  `CertificatePassword`, are dropped unconditionally, so the string is never
  logged and the ignored `PWD` is never sent or used.
- A selected certificate family with a missing or invalid required key is
  `IM001`; the host does not fall through to a lower family.
- `Trusted_Connection`/`Integrated Security` truthiness, falsey tokens, and
  the disagree-key rule are unchanged from `integrated-auth.md` §1.

## 2. Key grammar (ADR 0011 §6)

| Key | Required | Value grammar | Source |
|---|---|---|---|
| `CertificateStore` | no | `CurrentUser` (default) or `LocalMachine`, ASCII case-insensitive after trimming ASCII whitespace; the `My` store only | store |
| `CertificateThumbprint` | conditional | SHA-1 thumbprint: exactly 40 ASCII hex digits after removing every ASCII space, case-insensitive | store |
| `CertificateFile` | conditional | absolute sidecar-host path to a PKCS#12 (`.pfx`/`.p12`) container or a PEM certificate chain | file |
| `CertificateKeyFile` | conditional | absolute sidecar-host PEM private-key path; required when `CertificateFile` carries no private key | file |
| `CertificatePassword` | no | passphrase for an encrypted PKCS#12 container or encrypted PEM key; secret | file |

- Exactly one of `CertificateThumbprint` and `CertificateFile` is required.
- `CertificateStore` is allowed only with `CertificateThumbprint`;
  `CertificateKeyFile` and `CertificatePassword` are allowed only with
  `CertificateFile`.
- `CertificateStore` parsing: absent means `CurrentUser`; a present value is
  `CurrentUser` or `LocalMachine` case-insensitively; any other value,
  **including an empty value**, is `IM001`. There is no key to name a store
  other than `My`; the value chooses the location only.
- A thumbprint is valid when removing ASCII spaces leaves exactly 40
  characters, each `0-9`, `a-f`, or `A-F`. A shorter, longer, or non-hex value
  is `IM001`. The host sends exactly those 40 hex digits with every ASCII space
  removed; it preserves the original letter case (it does not lower-case the
  value), and the sidecar compares case-insensitively.
- A path is absolute when it has a Windows drive-letter prefix or a UNC/rooted
  prefix (the sidecar host is Windows, CLAUDE.md). A relative path is `IM001`.
  The path is resolved on the **sidecar host, never the host filesystem**.
- The host validates **grammar only** (§3). It does not open, read, stat, or
  parse the referenced store or file; it never checks the file extension or
  contents. The sidecar determines the format from the contents (§7). This is
  an explicit reading of ADR 0011 decision 6: "the host validates the grammar
  and sends the reference, and the sidecar resolves it on its own host."
- Empty values count as present, not absent: an empty `CertificateThumbprint`
  is a present but malformed thumbprint, an empty `CertificateFile`/
  `CertificateKeyFile` is a present but non-absolute (and thus invalid) path,
  an empty `CertificateStore` is an invalid store value, and an empty
  `CertificatePassword` is a present empty passphrase. Each is `IM001` in its
  corresponding rule below.

## 3. Store/file split and the incomplete/contradictory matrix (ADR 0011 §6)

Every row is a host configuration defect: `SQL_ERROR`/`IM001` before any
`connect` is sent. The diagnostic names the key(s) involved and never echoes a
path, thumbprint, or password.

| Selector state | Result |
|---|---|
| `CertificateStore` only (no thumbprint, no file) | `IM001` |
| Neither `CertificateThumbprint` nor `CertificateFile` (any other certificate key alone) | `IM001` |
| Both `CertificateThumbprint` and `CertificateFile` | `IM001` |
| `CertificateStore` with `CertificateFile` (no thumbprint) | `IM001` |
| `CertificateStore` with both sources | `IM001` |
| `CertificateKeyFile` with `CertificateThumbprint` (no file) | `IM001` |
| `CertificatePassword` with `CertificateThumbprint` (no file) | `IM001` |
| `CertificateKeyFile` or `CertificatePassword` alone | `IM001` |
| `CertificateThumbprint` not 40 hex digits after removing spaces, or empty | `IM001` |
| `CertificateStore` value other than `CurrentUser`/`LocalMachine`, including empty | `IM001` |
| Relative or empty `CertificateFile` | `IM001` |
| Relative or empty `CertificateKeyFile` | `IM001` |
| Truthy integrated selector plus any certificate key | `IM001` |
| `CertificateFile` alone (absolute, key-bearing) | valid file source |
| `CertificateFile` plus `CertificateKeyFile` and/or `CertificatePassword` (absolute) | valid file source |
| `CertificateThumbprint` alone (valid) | valid store source, `CurrentUser` |
| `CertificateThumbprint` plus `CertificateStore` (valid) | valid store source |

A valid source is sent only when the capability gate in §5 permits it; a valid
selector with no certificate bit is still `IM001` (for the capability reason,
not a grammar defect).

## 4. Wire additions (additive, protocol v1; ADR 0011 §3-§4)

```proto
message AuthMaterial {
    oneof kind {
        // existing arms 1-7
        CertificateAuth certificate = 8;   // new
    }
}

message CertificateAuth {
    oneof source {
        StoreCertificate store = 1;
        FileCertificate file = 2;
    }
}

message StoreCertificate {
    CertificateStore store = 1;   // UNSPECIFIED means CURRENT_USER
    string thumbprint = 2;        // 40 hex digits, SHA-1, spaces removed
}

message FileCertificate {
    string certificate_file = 1;  // absolute sidecar-local path
    string key_file = 2;          // optional absolute sidecar-local PEM key path
    string password = 3;          // optional; secret; never logged
}

enum CertificateStore {
    CERTIFICATE_STORE_UNSPECIFIED = 0;      // treated as CURRENT_USER
    CERTIFICATE_STORE_CURRENT_USER = 1;
    CERTIFICATE_STORE_LOCAL_MACHINE = 2;
}

enum AuthMethod {
    // existing values 0-7
    AUTH_METHOD_CERTIFICATE = 8;            // new
}

message HelloRequest {
    // existing fields 1-11 (10 supports_bookmarks, 11 supports_set_pos)
    bool supports_certificate_auth = 14;    // new: host can send CertificateAuth
}
message HelloResponse {
    // existing fields 1-11 (10 supports_bookmarks, 11 supports_set_pos);
    // 12 is reserved and 13 is unimplemented_functions
    bool supports_certificate_auth = 14;    // new: sidecar can load a certificate
}
```

- Field allocation note: ADR 0011 §"Wire impact" predates the bookmark and
  set-position hello bits. The current proto already uses field 10 for
  `supports_bookmarks` and field 11 for `supports_set_pos` in both directions;
  field 12 is reserved in `HelloResponse` (a removed capability) and field 13 is
  `unimplemented_functions`. `supports_certificate_auth` therefore takes the next
  free number, 14, in both hello messages.
- No `PROTOCOL_VERSION` bump: additive to protocol version 1.
- `CertificateAuth` must set exactly one `source`. The host rejects both or
  neither source with `IM001` before sending (§3). A sidecar that receives a
  malformed `CertificateAuth` (both or neither source, an unexpected oneof
  arm, or a relative path on the wire) is `SQL_ERROR`/`HY000` (ADR 0011 §3,
  §8).
- `StoreCertificate.store` is the enum, not a string. `UNSPECIFIED` (0) means
  `CURRENT_USER`. When `CertificateStore` is absent the host sends
  `CURRENT_USER` (or `UNSPECIFIED`; the sidecar treats both as the current
  user). An empty `CertificateStore` is `IM001` before the wire (§2).
- The private key never crosses the wire. The host sends a store thumbprint or
  a sidecar-local file path. The only new secret on the wire is
  `FileCertificate.password`.
- The connection string is forwarded redacted by `wire_connection_string`:
  the non-secret certificate keys stay, while `CertificatePassword`, `PWD`, and
  every other secret key are dropped unconditionally; the sidecar must not log
  it (ADR 0011 §3, §9).

## 5. Capability gate (ADR 0011 §4)

- `supports_certificate_auth` is meaningful only when
  `supports_auth_material` is set. A certificate bit without the material bit
  is ignored: the host sends no `CertificateAuth`, and an inferred certificate
  family is `IM001`.
- The host sends `CertificateAuth` only when the sidecar advertises
  `supports_certificate_auth` (and `supports_auth_material`). Otherwise the
  inferred certificate family is `IM001` and no `connect` is sent.
- If the sidecar sets `required = AUTH_METHOD_CERTIFICATE` but does not
  advertise the certificate bit, the host fails with `IM001` and sends no
  `connect` (ADR 0011 §7).
- The default `MOCK_SIDECAR_MODE=ok` is not an auth mode and advertises no
  certificate bit. Every `auth-*` mode that advertises
  `supports_auth_material` advertises `supports_certificate_auth` unless
  `MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT` is set; it is not conditioned
  on the family being named (§11). This mirrors the integrated bit.

## 6. Auth-config merge (ADR 0011 §7)

- `AuthConfigResponse.methods` may list `AUTH_METHOD_CERTIFICATE`; `required`
  may be `AUTH_METHOD_CERTIFICATE`. An empty `methods` list still means no auth
  configuration, and the host uses its own inference.
- `required = AUTH_METHOD_CERTIFICATE` with no application certificate
  selector is `IM001`, with a diagnostic naming **both** `CertificateThumbprint`
  and `CertificateFile`. v1 has no connect-time certificate picker or
  enumeration (ADR 0011 decisions 4, 10), so the host cannot acquire one.
- When an application selector is present, the host validates it (§2, §3) and
  sends it. `required = CERTIFICATE` does not override an invalid selector: an
  invalid selector is `IM001`.
- Explicit connection-string/DSN keys always win. If the application supplied
  a different family and the sidecar requires certificate (or the reverse),
  the host forwards the application's family and the sidecar rejects with
  `28000`; the host never switches families.
- A valid certificate selector is forwarded even when the sidecar's `methods`
  list does not name certificate: explicit keys win and the sidecar validates
  at `connect`.
- If the sidecar requires certificate but does not advertise the certificate
  bit, §5's `IM001` applies.

## 7. Store/file resolution outcomes at the sidecar (ADR 0011 §6)

- **Store source.** The sidecar looks up the thumbprint in `CurrentUser\My`
  or `LocalMachine\My`. No match, more than one match, or a match without a
  private key is `SQL_ERROR`/`IM001`. The key is used through CNG/
  `CryptAcquireCertificatePrivateKey` without exporting it; a non-exportable
  key is the preferred protection. The certificate chain is built from the
  store.
- **File source.** The sidecar reads the PKCS#12 container or PEM material. A
  PKCS#12 container and an encrypted PEM key require `CertificatePassword`.
  A wrong or missing passphrase, an unreadable or malformed file, a missing
  private key, or a certificate/key mismatch is `SQL_ERROR`/`IM001`.
- **Key-file DACL.** The DACL check applies to a key-bearing file: the PEM
  `CertificateKeyFile`, and a `CertificateFile` that is a PKCS#12 container
  **only when `CertificatePassword` is absent**. If the DACL on Windows
  exposes such a file to `Everyone`, `Users`, or `Authenticated Users`, the
  sidecar returns `SQL_ERROR`/`IM001`. It must be restricted to the sidecar's
  identity, `Administrators`, and `SYSTEM`. A passphrase-protected PKCS#12
  container is not subject to the DACL check (ADR 0011 decision 6: "the PEM
  key file, or a PKCS#12 container without a passphrase").
- The sidecar does not copy the key into a cache and drops the key material
  after the TLS handshake. There is no reload path: rotation or replacement
  requires a new connection (ADR 0011 decisions 6, 10).
- **Data-source outcomes.** The data source rejecting the client certificate
  during the TLS handshake is `SQL_ERROR`/`08001`. The data source rejecting
  the certificate principal after a completed handshake is
  `SQL_ERROR`/`28000`. The credential is rejected on a later operation
  (mid-session) with `SQL_ERROR`/`28000` on that call.
- Server trust is unchanged: the sidecar validates the data-source server
  certificate against the Windows system trust store; a custom data-source CA
  is deferred. Certificate authentication here is the client identity, not a
  replacement for server validation.
- A data source that requires a client certificate and a separate
  user/password is not representable in v1 and is deferred; the host never
  silently combines families. In inference, certificate wins and the Basic
  keys are ignored (§1).
- The connect is bounded by `SQL_ATTR_LOGIN_TIMEOUT`; expiry is
  `SQL_ERROR`/`HYT00`. A host `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during
  the connect is `SQL_ERROR`/`HY008` when the sidecar advertised
  `supports_cancel`, and `SQL_ERROR`/`HYC00` with no frame and the original
  deadline otherwise (ADR 0009 decision 11).

## 8. Fail-closed behavior and the transition (ADR 0011 §8)

Until this family is implemented, the host fails closed exactly as frozen in
`integrated-auth.md` §4: every recognized certificate key is `IM001` with a
"not implemented" diagnostic and no `CertificateAuth` is built. This spec is
the target contract that replaces it. The coder must make this transition
explicit and update these existing tests:

- Host unit `certificate_keys_without_integrated_are_im001`
  (`sdk/src/odbc/auth.rs`): replace the blanket "each key alone is `IM001`"
  with the grammar matrix in §3. A well-formed store selector
  (`CertificateThumbprint` alone, or with `CertificateStore`) and a well-formed
  file selector (`CertificateFile` alone, or with `CertificateKeyFile` and/or
  `CertificatePassword`) now select certificate and build material when §5
  permits. `CertificateStore`, `CertificateKeyFile`, or `CertificatePassword`
  alone, and every incomplete/contradictory combination, stay `IM001`.
- Host unit `certificate_rule_recognizes_exactly_the_five_adr_keys`: keep the
  five-key recognition; it is no longer a rejection test.
- Host unit `integrated_plus_a_certificate_key_is_im001`: **unchanged**; the
  peer-selector rule still fails closed.
- ABI `certificate_key_alone_reports_im001_via_diag_rec`: for a valid selector
  the default mock (no certificate bit) still reports `IM001`, but for the
  capability reason, not "not implemented". A test that asserts the message
  must change; a test that asserts only `SQLSTATE` may keep passing. Add the
  succeed-through-the-DLL cases only with a certificate-advertising mock mode.
- ABI `integrated_plus_certificate_key_reports_im001_via_diag_rec`:
  **unchanged**.
- No SDK-conformance test exists yet for certificate; `auth_certificate.rs` is
  new (§12).
- `certificate_password_stays_in_the_redaction_list`: **unchanged**; the key
  stays redacted in every phase.

The host's fail-closed rule after implementation is the capability gate in §5:
a valid selector without the sidecar's certificate bit is `IM001` and no
`connect` is sent. A malformed selector is `IM001` before the capability check.

## 9. Redaction, secrets, and the connection-string echo (ADR 0011 §9, ADR 0005)

- `CertificatePassword` joins the connection-string redaction list. The
  `SQLDriverConnect` `OutConnectionString` echo keeps ADR 0005's rule: the
  password is echoed only when the application supplied it, its value is
  replaced by `***`, and it is never logged. The key name and separators are
  unchanged; every other value, including the non-secret
  `CertificateThumbprint`, `CertificateStore`, `CertificateFile`, and
  `CertificateKeyFile` values, is echoed unchanged.
- The connection string is forwarded redacted by `wire_connection_string`
  (`CertificatePassword`, `PWD`, and every other secret key dropped) and never
  logged. The host and the sidecar never print it, and no wire trace prints it.
- The thumbprint and the path are not secrets (ADR 0011 §9), but diagnostics
  name the key and never echo the path, thumbprint, or password.
- `CertificatePassword` is held behind `Secret` in the host and zeroized;
  the sidecar zeroizes it after use. It is never placed in a diagnostic or a
  log.
- The private key is never exported by the host, never logged, and never
  appears in a wire trace. The sidecar does not log key bytes, PKCS#12 or PEM
  contents, or the TLS handshake's certificate material.
- A unique sentinel placed in `CertificatePassword` must not appear in the
  mock report, the mock's stderr, or any `SQLGetDiagRec` text. The same holds
  for a sentinel `PWD` that inference ignores because certificate won.

## 10. Scenario table and SQLSTATE matrix

Every row is a contract; §12 names a dedicated test where one exists (S30 is
contract-only, see the note below). "Host" means before any `connect`;
"sidecar" means the mock scripts the outcome.

| # | Scenario | Stage | Expected |
|---|---|---|---|
| S1 | `CertificateThumbprint` alone, valid | host → sidecar | store arm, `CurrentUser`; `SQL_SUCCESS` |
| S2 | Thumbprint + `CertificateStore=LocalMachine` | host → sidecar | store arm `LocalMachine`; `SQL_SUCCESS` |
| S3 | Absolute key-bearing `CertificateFile` alone | host → sidecar | file arm, no key file, no password; `SQL_SUCCESS` |
| S4 | File + key file + password | host → sidecar | file arm, presence booleans set; `SQL_SUCCESS` |
| S5 | Thumbprint + file | host | `IM001`, no `connect` |
| S6 | `CertificateStore` alone | host | `IM001`, no `connect` |
| S7 | `CertificateKeyFile` or `CertificatePassword` alone | host | `IM001`, no `connect` |
| S8 | Store + file (no thumbprint) | host | `IM001`, no `connect` |
| S9 | Key file/password + thumbprint | host | `IM001`, no `connect` |
| S10 | Relative `CertificateFile`/`CertificateKeyFile` | host | `IM001`, no `connect` |
| S11 | Malformed thumbprint (short, long, non-hex) | host | `IM001`, no `connect` |
| S12 | Empty `CertificateStore` value | host | `IM001`, no `connect` |
| S13 | Empty thumbprint / empty file path | host | `IM001`, no `connect` |
| S14 | Truthy integrated + any certificate key | host | `IM001`, no `connect` |
| S15 | Certificate + OAuth2/API key/bearer/Basic/UID-only | host | certificate; lower keys ignored, not copied |
| S16 | Inferred certificate with no certificate bit | host | `IM001`, no `connect` |
| S17 | Certificate bit without material bit (`MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL=1`) | host | `IM001`, no `connect` |
| S18 | `required = CERTIFICATE`, no selector | host | `IM001` naming both keys, no `connect` |
| S19 | Explicit Basic + `required = CERTIFICATE` | host → sidecar | Basic sent; sidecar `28000`, no switch |
| S20 | Store: no match / ambiguous / no private key | sidecar | `IM001` |
| S21 | File: unreadable / malformed / missing key / key mismatch | sidecar | `IM001` |
| S22 | File: wrong or missing passphrase | sidecar | `IM001` |
| S23 | File: insecure DACL on the PEM key file or an unpassphrased PKCS#12 | sidecar | `IM001` |
| S24 | Malformed wire (both/neither source, unexpected arm, relative path) | sidecar | `HY000` |
| S25 | Data source rejects the client certificate in the TLS handshake | sidecar | `08001` |
| S26 | Data source rejects the certificate principal after handshake | sidecar | `28000` |
| S27 | Certificate rejected on a later operation | sidecar | `28000` on that call |
| S28 | Login timeout | host | `HYT00` |
| S29 | `SQLCancelHandle(DBC)`, `supports_cancel` advertised | host | `HY008` |
| S30 | `SQLCancelHandle(DBC)`, no `supports_cancel` | host (contract) | `HYC00` classification, no cancel frame, no DBC diagnostic from the cancel; proven by `plan_cancel` and the generic integrated ABI case (note below) |
| S31 | Password echo/redaction | host | `***` only when supplied; never logged |
| S32 | Connection string forwarded redacted incl. ignored `PWD` sentinel | host → sidecar | non-secret certificate keys kept; `PWD` and `CertificatePassword` dropped; sentinel never on the wire or logged |

Replay plan: not applicable. This task adds no
`tools/sqlserver-baseline/Scenarios` entry, no `REQUIRED_SCENARIOS` row, and no
`test-data/expected/*` view, and there is no SQL Server capture or ODBC
entrypoint to replay. Every S-row is a host-configuration or hermetic mock test
that runs in the default gate; each is portable by construction (no
SQL Server-only SQL or dialect), is expected green, and has no `PENDING_REPLAY`
entry because there is no capture to diverge from the reference.

No-cancel `HYC00` note (S30): the S30 behavior is the ADR 0011 §8 / ADR 0009
decision 11 contract, but it is **not** a certificate ABI/SDK test. The shared
server SDK's public `ServerConfig.advertise_cancel` (default `true`) now drives
`HelloResponse.supports_cancel` after every hello handler, and the mock withholds
it with `MOCK_SIDECAR_WITHHOLD_CANCEL=1` (`integrated-auth.md` §7.3), so the
no-support path is reachable end-to-end. It is covered by the generic host unit
test `plan_cancel` in `sdk/src/session.rs` and by the family-agnostic integrated
ABI case `cancel_handle_without_supports_cancel_reports_hyc00`; the coder must
not add a certificate-specific ABI/SDK case for it. The supported path
(`cancel_handle_during_certificate_connect_reports_hy008`) is reachable because
cancel support is advertised by default.

Consolidated SQLSTATE matrix (ADR 0011 §8):

| Condition | SQLSTATE |
|---|---|
| Incomplete or contradictory certificate selector (no source, both sources, store with a file, key file or password without a file, relative path, malformed thumbprint, invalid store value) | `IM001` |
| Integrated and certificate both selected | `IM001` |
| Inferred certificate family with no `supports_certificate_auth` (or no `supports_auth_material`) | `IM001` |
| Sidecar `required = AUTH_METHOD_CERTIFICATE` with no selector, or without the advertised certificate bit | `IM001` |
| Sidecar cannot load the certificate material (missing/ambiguous thumbprint, no private key, unreadable/malformed file, certificate/key mismatch, wrong or missing passphrase, insecure DACL on the PEM key file or an unpassphrased PKCS#12) | `IM001` |
| Sidecar `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Data source rejects the certificate principal after a completed handshake | `28000` |
| Sidecar rejects the material at connect (explicit family the sidecar does not accept) | `28000` |
| Certificate rejected on a later operation (mid-session) | `28000` on that call |
| Data source rejects the client certificate during the TLS handshake, or the connection/TLS breaks | `08001` |
| Malformed `AuthMaterial` (both or neither certificate source, an unexpected oneof arm, a relative path on the wire) | `HY000` |
| Login timeout (`SQL_ATTR_LOGIN_TIMEOUT`) | `HYT00` |
| Host `SQLCancelHandle(SQL_HANDLE_DBC)` with `supports_cancel` | `HY008` |
| Host `SQLCancelHandle(SQL_HANDLE_DBC)` without `supports_cancel` (no frame, original deadline) | `HYC00` |

`08001` is connection establishment; `08S01` stays reserved for the transport
layer (ADR 0002). `IM001` is the repo's configuration-defect state. The
reference's `SQL_NO_DATA` dialog-cancel rule has no certificate row (§Reference
gaps).

## 11. Mock sidecar contract (frozen names)

Implemented by the coder in `test-harness/src/bin/mock_sidecar.rs`. The default
`MOCK_SIDECAR_MODE=ok` advertises no certificate bit, preserving every existing
test.

### 11.1 Environment names

| Name | Values | Meaning |
|---|---|---|
| `MOCK_SIDECAR_AUTH_METHODS` | comma list; `certificate` accepted only when named | `auth_config.methods`; the default list stays exactly the existing six (anonymous, basic, uid_only, bearer, api_key, oauth2); `integrated` and `certificate` are named-only |
| `MOCK_SIDECAR_AUTH_REQUIRED` | one family; add `certificate` | `auth_config.required` |
| `MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT` | `1` (truthy) | withhold `supports_certificate_auth` in auth modes for the `IM001` gate tests |
| `MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL` | `1` (truthy) | set `supports_certificate_auth` and clear `supports_auth_material`, for the ignored-bit case |
| `MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME` | `ok` (default), `store_missing`, `store_ambiguous`, `store_no_key`, `file_unreadable`, `file_malformed`, `file_missing_key`, `file_key_mismatch`, `file_bad_password`, `file_insecure_dacl`, `malformed`, `reject_28000`, `handshake_08001`, `hold` | script the certificate connect outcome |
| `MOCK_SIDECAR_AUTH_CERTIFICATE_CANCEL` | `1` (truthy) | compatibility remnant: cancel is advertised by default in every mode; set `MOCK_SIDECAR_WITHHOLD_CANCEL=1` to withhold `supports_cancel` |
| `MOCK_SIDECAR_AUTH_REJECT_FAMILY` | existing; add `certificate` | reject the connect with `28000` |

Outcome meanings: `ok` connects; `store_missing`, `store_ambiguous`,
`store_no_key`, `file_unreadable`, `file_malformed`, `file_missing_key`,
`file_key_mismatch`, `file_bad_password`, and `file_insecure_dacl` reply
success with `IM001`; `malformed` replies a malformed payload (host `HY000`);
`reject_28000` replies `28000`; `handshake_08001` replies `08001`; `hold` holds
the `connect` request without replying, for the login-timeout and cancel tests.
Existing `MOCK_SIDECAR_AUTH_REJECT_COUNT` / `MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE`
cover the mid-session `28000` case; no new variable is added.

Every auth mode that advertises `supports_auth_material` also advertises
`supports_certificate_auth`, unless
`MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT` is set (the same rule as the
integrated bit). It is not conditioned on the family being named, so a
certificate selector is forwarded even when `methods` does not list
`certificate` (§6). `MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL=1` sets
`supports_certificate_auth` and clears `supports_auth_material`, proving the
bit alone is ignored (§5).

### 11.2 Report lines

`MOCK_SIDECAR_REPORT` keeps every existing line and adds exactly:

- `auth certificate source=store`
- `auth certificate source=file`
- `auth certificate store=unspecified`
- `auth certificate store=current_user`
- `auth certificate store=local_machine`
- `auth certificate thumbprint=present` / `auth certificate thumbprint=absent`
- `auth certificate key_file=present` / `auth certificate key_file=absent`
- `auth certificate password=present` / `auth certificate password=absent`
- `certificate identity flex-test-certificate-identity`

The `auth certificate ...` lines record only the source kind, the enum store
value, and presence booleans. They never record a real path or a thumbprint
value. The pre-existing forwarded-connection-string line — the redacted
`ConnectRequest.connection_string` — may carry the non-secret certificate keys
unchanged (`CertificateStore`, `CertificateThumbprint`, `CertificateFile`,
`CertificateKeyFile`; §9) and drops `PWD` and `CertificatePassword` (and every
other secret key) under `wire_connection_string`; no password or token value
appears in any report line or on stderr, and no key material appears anywhere. The identity line is a fixed synthetic
fixture emitted only by the mock after its own scripted TLS exchange; the host
never sends it. Its presence proves the sidecar (not the host) owns the
certificate application.

### 11.3 Synthetic fixture constants (clearly not real material)

| Constant | Value | Used for |
|---|---|---|
| Certificate identity | `flex-test-certificate-identity` | mock report only |
| Certificate thumbprint | `0123456789abcdef0123456789abcdef01234567` | a valid 40-hex synthetic thumbprint in test connection strings |
| Certificate file path | `C:\flex-test\client.pfx` | a synthetic absolute sidecar-host path |
| Certificate key-file path | `C:\flex-test\client.key` | a synthetic absolute sidecar-host path |
| Password sentinel | `flex-test-certificate-password-sentinel` | a sentinel asserted absent from report, stderr, diagnostics, and echo |

No fixture is a real store entry, file, thumbprint, or passphrase; the mock
never opens them.

## 12. Required tests

One test per line. Every test is in the default gate.

### Host unit (`sdk/src/odbc/auth.rs`; `sdk/src/odbc/connect.rs`)

Key grammar and inference (`auth.rs`):

| Test | Contract |
|---|---|
| `certificate_thumbprint_alone_selects_the_store_source` | A valid thumbprint selects certificate and builds the store arm with `CurrentUser`. |
| `certificate_file_alone_selects_the_file_source` | An absolute file path selects certificate and builds the file arm with no key file and no password. |
| `certificate_store_selects_current_user_or_local_machine_case_insensitively` | `CurrentUser`/`LocalMachine` in any ASCII case are accepted with a thumbprint. |
| `certificate_store_absent_defaults_to_current_user` | No `CertificateStore` sends `CurrentUser` (or `UNSPECIFIED` treated as current user). |
| `certificate_store_unknown_or_empty_value_is_im001` | Any other value, including empty, is `IM001`. |
| `certificate_thumbprint_and_file_together_are_im001` | Both sources is `IM001`. |
| `certificate_neither_source_is_im001` | `CertificateStore`/`CertificateKeyFile`/`CertificatePassword` alone is `IM001`. |
| `certificate_store_requires_a_thumbprint` | `CertificateStore` with a file source is `IM001`. |
| `certificate_key_file_and_password_require_a_file` | Either with a thumbprint, or alone, is `IM001`. |
| `relative_certificate_paths_are_im001` | Relative or empty `CertificateFile`/`CertificateKeyFile` is `IM001`. |
| `certificate_thumbprint_requires_forty_hex_digits_ignoring_spaces` | Spaces are removed; 40 hex digits in either case pass; short, long, or non-hex fail `IM001`. |
| `empty_certificate_values_count_as_present` | Empty thumbprint, store, path, key-file, and password each hit their present-value rule. |
| `certificate_keys_are_ascii_case_insensitive` | The five keys match in any ASCII case, first occurrence wins. |
| `unrecognized_certificate_prefix_key_is_not_a_selector` | An unknown `Certificate*` key is forwarded and selects no family. |
| `integrated_and_certificate_are_peer_selectors_and_im001` | Truthy integrated plus each certificate key is `IM001`; falsey integrated plus a valid selector is certificate. |
| `certificate_wins_over_lower_families_and_copies_no_ignored_value` | Certificate plus OAuth2/API-key/bearer/`UID`/`PWD` selects certificate and copies no ignored value. |
| `ignored_pwd_is_dropped_from_the_forwarded_connection_string_and_is_not_used` | `wire_connection_string` drops `PWD` and all other secret keys; only the non-secret certificate keys remain; it is never in material or a log. |

Wire and capability (`auth.rs`):

| Test | Contract |
|---|---|
| `certificate_material_builds_the_store_arm` | `CertificateAuth { store: { store, thumbprint } }` with the enum and the thumbprint sent as exactly 40 hex digits with ASCII spaces removed and case preserved. |
| `certificate_material_builds_the_file_arm` | `CertificateAuth { file: { certificate_file, key_file, password } }` with present/absent combinations. |
| `certificate_material_requires_exactly_one_source` | A `CertificateAuth` with no source fails `validate_material` with `IM001`. |
| `certificate_material_never_carries_the_private_key` | The message has no key-bytes field; only a thumbprint or path plus an optional password. |
| `certificate_password_is_held_behind_secret_and_zeroized` | The password uses `Secret`; its bytes are zeroized on drop. |
| `hello_fields_carry_supports_certificate_auth_in_both_directions` | `HelloRequest` and `HelloResponse` round-trip field 14 independently. |
| `protocol_version_remains_one` | The wire additions do not change `PROTOCOL_VERSION`. |
| `certificate_bit_is_ignored_without_supports_auth_material` | With `supports_certificate_auth` set and `supports_auth_material` clear (the mock switch is `MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL`), the host sends no `CertificateAuth` and an inferred certificate family is `IM001`. |
| `certificate_material_is_sent_only_when_both_bits_are_advertised` | Material+certificate sends it; material-only or certificate-only does not. |
| `required_certificate_without_the_bit_is_im001` | Sidecar `required = CERTIFICATE` with no advertised certificate bit is `IM001`, no `connect`. |
| `sidecar_without_the_material_bit_rejects_certificate_im001` | No material bit plus an inferred certificate family is `IM001`. |

Auth-config merge (`auth.rs`/`connect.rs`):

| Test | Contract |
|---|---|
| `required_certificate_without_a_selector_is_im001_naming_the_two_keys` | Diagnostic names `CertificateThumbprint` and `CertificateFile`, no `connect`. |
| `required_certificate_with_a_selector_sends_it` | A present valid selector is validated and sent. |
| `explicit_family_wins_over_required_certificate` | An explicit Basic family is forwarded, not switched; the sidecar rejects `28000`. |
| `empty_methods_list_keeps_host_certificate_inference` | Empty `methods` leaves the host's certificate inference in effect. |
| `certificate_is_listed_in_methods` | `AUTH_METHOD_CERTIFICATE` round-trips in `methods` and `required`. |
| `failed_auth_config_maps_the_reply_sql_state` | `AuthConfigResponse.success = false` maps to the reply's `sql_state` (unchanged ADR 0009 behavior). |

Redaction (`auth.rs`; `sdk/src/secret.rs`; `sdk/src/config.rs`):

| Test | Contract |
|---|---|
| `certificate_password_is_in_the_redaction_list` | `CertificatePassword` is redacted in every phase. |
| `certificate_password_echo_is_substituted_and_kept_only_when_supplied` | The echo carries `***` only when supplied and never the value. |
| `certificate_diagnostics_name_the_key_never_the_path_thumbprint_or_password` | Diagnostics name the key; no path, thumbprint, or password is echoed. |
| `certificate_material_debug_shows_only_kind_and_source` | `Debug` shows the variant and presence flags, no secret. |
| `certificate_private_key_never_crosses_the_wire` | No key bytes in the material or a trace. |
| `connection_string_is_forwarded_unchanged_and_never_logged` | `OutConnectionString` echo leaves the supplied `PWD` unchanged and is never logged; the wire string is separately redacted (`wire_connection_string` drops `PWD`). |

### ABI (`sdk/abi-tests/tests/auth_certificate_abi.rs`)

| Test | Contract |
|---|---|
| `certificate_store_connect_returns_success_through_the_dll` | Mock certificate mode, valid thumbprint: `SQL_SUCCESS`. |
| `certificate_file_connect_returns_success_through_the_dll` | Mock certificate mode, valid file: `SQL_SUCCESS`. |
| `certificate_both_sources_reports_im001_via_diag_rec` | Both sources: `SQL_ERROR`/`IM001`, no `connect`. |
| `certificate_no_source_key_reports_im001_via_diag_rec` | `CertificateKeyFile` or `CertificatePassword` alone: `SQL_ERROR`/`IM001`. |
| `certificate_store_alone_reports_im001_via_diag_rec` | `CertificateStore` alone: `SQL_ERROR`/`IM001`. |
| `certificate_without_the_bit_reports_im001_via_diag_rec` | A valid selector against a mock without the bit: `SQL_ERROR`/`IM001`, no `connect`. |
| `required_certificate_without_the_bit_reports_im001_via_diag_rec` | Required certificate plus the withheld bit: `SQL_ERROR`/`IM001`. |
| `required_certificate_without_a_selector_reports_im001_via_diag_rec` | No selector: `SQL_ERROR`/`IM001`; the message names both keys. |
| `certificate_store_outcomes_report_im001_via_diag_rec` | `store_missing`, `store_ambiguous`, `store_no_key`: `SQL_ERROR`/`IM001`. |
| `certificate_file_outcomes_report_im001_via_diag_rec` | The six file outcomes: `SQL_ERROR`/`IM001`. |
| `certificate_malformed_wire_reports_hy000_via_diag_rec` | Outcome `malformed`: `SQL_ERROR`/`HY000`. |
| `certificate_handshake_rejection_reports_08001_via_diag_rec` | Outcome `handshake_08001`: `SQL_ERROR`/`08001`. |
| `certificate_principal_rejection_reports_28000_via_diag_rec` | Outcome `reject_28000`: `SQL_ERROR`/`28000`. |
| `certificate_mid_session_rejection_reports_28000_via_diag_rec` | Existing late-reject mode: a later call is `SQL_ERROR`/`28000`. |
| `certificate_login_timeout_reports_hyt00_via_diag_rec` | Outcome `hold` past a short `SQL_ATTR_LOGIN_TIMEOUT`: `SQL_ERROR`/`HYT00`. |
| `cancel_handle_during_certificate_connect_reports_hy008` | Outcome `hold`, `MOCK_SIDECAR_AUTH_CERTIFICATE_CANCEL=1`: `SQLCancelHandle(DBC)` succeeds and the connect reports `SQL_ERROR`/`HY008`. |
| `certificate_echo_redacts_the_password_through_the_dll` | A supplied password appears as `***` in `OutConnectionString`; the value appears nowhere. |

### SDK conformance (`test-harness/tests/auth_certificate.rs`)

| Test | Contract |
|---|---|
| `hello_advertises_the_certificate_bit_in_each_certificate_auth_mode` | Every mode that names `certificate` and advertises material exposes the certificate bit. |
| `certificate_bit_is_ignored_without_the_material_bit` | `MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL=1`: the certificate bit changes no other capability without material. |
| `certificate_store_connect_records_source_and_store` | Report records `source=store` and the enum value; connects. |
| `certificate_file_connect_records_source_and_presence_booleans` | Report records `source=file` and key-file/password presence; connects. |
| `certificate_report_never_records_a_path_thumbprint_or_password` | The `auth certificate ...` lines carry no path or thumbprint value, and the password sentinel appears in no report line, stderr, or diagnostic. |
| `mock_owns_the_certificate_identity_fixture` | The report carries `certificate identity flex-test-certificate-identity`; the host request carries no identity. |
| `store_missing_is_im001` | Outcome `store_missing`: `SQL_ERROR`/`IM001`. |
| `store_ambiguous_is_im001` | Outcome `store_ambiguous`: `SQL_ERROR`/`IM001`. |
| `store_no_key_is_im001` | Outcome `store_no_key`: `SQL_ERROR`/`IM001`. |
| `file_unreadable_is_im001` | Outcome `file_unreadable`: `SQL_ERROR`/`IM001`. |
| `file_malformed_is_im001` | Outcome `file_malformed`: `SQL_ERROR`/`IM001`. |
| `file_missing_key_is_im001` | Outcome `file_missing_key`: `SQL_ERROR`/`IM001`. |
| `file_key_mismatch_is_im001` | Outcome `file_key_mismatch`: `SQL_ERROR`/`IM001`. |
| `file_bad_password_is_im001` | Outcome `file_bad_password`: `SQL_ERROR`/`IM001`. |
| `file_insecure_dacl_is_im001` | Outcome `file_insecure_dacl`: `SQL_ERROR`/`IM001` for the PEM key file or a PKCS#12 container without `CertificatePassword`. |
| `malformed_certificate_wire_is_hy000` | Outcome `malformed`: `SQL_ERROR`/`HY000`. |
| `reject_family_certificate_is_28000` | `MOCK_SIDECAR_AUTH_REJECT_FAMILY=certificate`: `SQL_ERROR`/`28000`. |
| `handshake_08001_is_08001` | Outcome `handshake_08001`: `SQL_ERROR`/`08001`. |
| `required_certificate_from_auth_config_with_a_selector_sends_it` | `required=certificate` plus a selector sends the material. |
| `required_certificate_without_a_selector_is_im001` | `required=certificate` and no selector: `SQL_ERROR`/`IM001`. |
| `explicit_basic_with_required_certificate_is_28000_without_a_switch` | Report shows Basic; the connect is rejected `28000`. |
| `empty_methods_list_uses_host_certificate_inference` | Empty `methods` plus a selector connects certificate. |
| `connection_string_forwarding_omits_pwd` | Non-secret certificate keys are forwarded unchanged; an ignored `PWD` sentinel is dropped entirely (never on the wire, never in the report, never in diagnostics). |
| `certificate_gate_is_hermetic` | No real store, file, TLS, or network; the mock scripts every outcome. |

### Sample routing (`samples/rust-sample`, `samples/csharp-sample`, `samples/java-sample`)

The three samples advertise `supports_certificate_auth`, list
`AUTH_METHOD_CERTIFICATE`, and accept the `CertificateAuth` marker on connect.
The CSV samples do **not** load a real certificate or perform a TLS client
handshake: they route and acknowledge the marker, no more. Each sample updates
its README "Data-source authentication" section to say so.

Rust (`samples/rust-sample/src/controller/mod.rs`, `.../backend/csv_backend.rs`):

| Test | Contract |
|---|---|
| `hello_advertises_supports_certificate_auth` | The controller hello sets the bit. |
| `auth_config_lists_certificate` | The reply lists `AUTH_METHOD_CERTIFICATE`. |
| `accepts_the_certificate_marker` | `connect` accepts one `CertificateAuth` and records the source; no real store or file. |
| `rejects_an_unknown_auth_family` | A non-accepted family is `28000`, as today. |

C# (`samples/csharp-sample/test/Controller/RequestRouterTests.cs`,
`test/Backend/CsvBackendTests.cs`):

| Test | Contract |
|---|---|
| `HelloAdvertisesSupportsCertificateAuth` | The hello sets the bit. |
| `AuthConfigListsCertificate` | The reply lists `AuthMethod.Certificate`. |
| `AcceptsTheCertificateMarker` | `CsvBackend` accepts `CertificateAuth`; no real store or file. |
| `RoutesCertificateConnectRequest` | The router dispatches a certificate `connect` to the backend. |

Java (`samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/RequestRouterTest.java`,
`.../backend/CsvBackendTest.java`):

| Test | Contract |
|---|---|
| `helloAdvertisesSupportsCertificateAuth` | The hello sets the bit. |
| `authConfigListsCertificate` | The reply lists `AUTH_METHOD_CERTIFICATE`. |
| `acceptsTheCertificateMarker` | `CsvBackend` accepts `CertificateAuth`; no real store or file. |
| `routesCertificateConnectRequest` | The router dispatches a certificate `connect` to the backend. |

### Determinism

No real certificate store, certificate file, private key, TLS handshake, or
network in the default gate. The mock scripts every outcome and never opens a
real store or file. ABI/SDK tests that mutate process-global `MOCK_SIDECAR_*`
run with `--test-threads=1`; waits are bounded at 2 s and login-timeout tests
use a short `SQL_ATTR_LOGIN_TIMEOUT`.

## 13. Definition of done

- Proto: `AuthMaterial.certificate = 8`, `CertificateAuth { store = 1,
  file = 2 }`, `StoreCertificate { store = 1, thumbprint = 2 }`,
  `FileCertificate { certificate_file = 1, key_file = 2, password = 3 }`,
  `CertificateStore` with `UNSPECIFIED`/`CURRENT_USER`/`LOCAL_MACHINE`,
  `AuthMethod.AUTH_METHOD_CERTIFICATE = 8`, and
  `supports_certificate_auth = 14` in both hello messages. No
  `PROTOCOL_VERSION` bump.
- Host: certificate inference and precedence, the key grammar and the
  incomplete/contradictory matrix, the peer-selector rule, the capability
  gate, the auth-config merge, the SQLSTATE mapping in §10, redaction, and the
  `OutConnectionString` echo. The old fail-closed blanket rejection is replaced
  per §8.
- Mock: `certificate` accepted by `MOCK_SIDECAR_AUTH_METHODS` and
  `MOCK_SIDECAR_AUTH_REQUIRED` (the default methods list stays the existing
  six; `integrated` and `certificate` are named-only); the certificate bit
  advertised by every material-advertising auth mode unless withheld;
  `MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT`,
  `MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL`,
  `MOCK_SIDECAR_AUTH_CERTIFICATE_OUTCOME`, and
  `MOCK_SIDECAR_AUTH_CERTIFICATE_CANCEL`; `MOCK_SIDECAR_AUTH_REJECT_FAMILY=certificate`;
  the report lines and synthetic fixtures in §11.
- All three samples route the certificate marker and update their README
  claims.
- Every test named in §12 exists and passes with `--test-threads=1` where
  process-global environment is mutated. The no-cancel `HYC00` path has no §12
  ABI/SDK test by design; it remains the generic `plan_cancel` host unit test
  and the open `docs/archive/deferred.md` infrastructure entry (§10 note).
- No baseline scenario, no `REQUIRED_SCENARIOS` change, no
  `function-baselines.json`/`query-baselines.json` change, and no
  `test-data/expected/*` edit.
- Gate (PowerShell): `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`; C# xunit and Java JUnit for the sample routing tests.

## 14. Deferred (ADR 0011 §10)

- A connect-time certificate picker and certificate enumeration over
  `auth_config`; v1 uses explicit keys and no prompt.
- Certificate selection by subject or issuer; v1 accepts a thumbprint or a
  file.
- A custom CA or revocation policy for the data-source server certificate;
  v1 uses the Windows system trust store.
- Combined client-certificate plus user/password authentication; the oneof
  carries one family.
- Certificate rotation or reload without a new connection.
- Encrypted-key passphrase sourcing from anything other than the literal
  `CertificatePassword` key (no file, environment, or Credential Manager
  source).
- Certificate-store selection for the host→sidecar transport; ADR 0008
  remains PEM-only. This spec's store selection is data-source-only.
- Real certificate loading, a real store, and a real TLS client handshake in a
  sample backend; the CSV samples route the marker only.
- A `CertificatePassword` `secret` mark in the setup schema (ADR 0005); a
  follow-up implementation adds it.
