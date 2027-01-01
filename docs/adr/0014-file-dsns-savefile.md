# ADR 0014: File DSNs, SAVEFILE, and save-password

- **Status:** Accepted (2026-12-11)
- **Implementation:** implemented — `sdk/src/odbc/auth/echo.rs`, `sdk/src/oauth/protected_store.rs`
- **Date:** 2026-12-11
- **Deciders:** project owner (delegated to the task architect for queue task
  `6-filedsn-savepassword-adr`)
- **Related:** ADR 0005 (DSN and setup dialog), ADR 0013 (protected credential
  storage), ADR 0009 (data-source authentication), ADR 0007 (gRPC transport
  and registry-only discovery)
- **Amends:** ADR 0005 §2, §7, §8, §12, Alternatives considered, and
  Follow-ups. No other decision changes.
- **Wire impact:** none. No proto field, no capability bit, no
  `PROTOCOL_VERSION` change, and no new configuration source the host reads.

## Context

`docs/deferred.md` (2026-12-05) left three surfaces open after v1:
`ConfigDriver` (driver installation), file DSNs (`FILEDSN`,
`SAVEFILE`, `.dsn` read/write), and save-password/secret persistence. v1
covers `ConfigDSN`/`ConfigDSNW` add/configure/remove against the user and
system registry DSNs, all four `SQLDriverConnect` completion modes, and
registry-only driver discovery. ADR 0013 has already decided save-password
and every DSN secret store out of scope; this ADR settles the remaining two
surfaces, file DSNs and `SAVEFILE`, and records the save-password decision
alongside them.

The ODBC reference assigns all file-DSN work to the Driver Manager and the
installer DLL, not to the driver:

- `FILEDSN` names a `.dsn` file from which the Driver Manager builds a
  connection string. The file's `[ODBC]` section supplies keywords, the
  application's connection string wins on overlap, and the constructed driver
  connection string **eliminates `FILEDSN`**. `FILEDSN` and `DSN` are mutually
  exclusive; `FILEDSN` and `DRIVER` are not.
- `SAVEFILE` names a `.dsn` in which the Driver Manager saves the attribute
  values of the present successful connection. It must accompany `DRIVER`,
  `FILEDSN`, or both, or the Driver Manager returns `SQL_SUCCESS_WITH_INFO` /
  `01S09`, and it must appear before `DRIVER` or the result is undefined. On
  `SQL_SUCCESS` the Driver Manager writes the connection information the
  driver returned in `OutConnectionString` to the `.dsn`.
- The `.dsn` `[ODBC]` section requires `DRIVER` for a shareable file DSN; a
  `DSN`-only file is an unshareable file DSN that points at a user or system
  DSN. `UID` and non-secret driver keywords are optional. The reference states
  that **`PWD` is not stored in a `.dsn` file**.
- File-DSN create/read/write are installer-DLL functions
  (`SQLCreateDataSource`, `SQLReadFileDSN`, `SQLWriteFileDSN` in
  `odbccp32`). `ConfigDSN` configures user and system DSNs in `Odbc.ini` /
  the registry and has no file-DSN request type.

Today the host has no `FILEDSN` or `SAVEFILE` handling: the connection-string
parser keeps unknown keywords, the string is forwarded to the sidecar, and
`OutConnectionString` echoes the input (or the DSN-merged completion). The echo
redacts `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` but
not `PWD`, `ApiKey`, or the bearer `AccessToken`; `PWD` is deliberately echoed
when the application supplied it (ADR 0005 §7). The reference does not say the
Driver Manager strips `SAVEFILE` from the driver's string (it does say it
eliminates `FILEDSN`), so a `SAVEFILE` write would persist whatever secret the
host echoed. That is the one security question this ADR must answer.

## Decision

### 1. Save-password and persisted secrets stay out of scope

ADR 0013 stands unchanged. v1 adds no save-password checkbox, no DSN or
`.dsn` secret, no encrypted client-secret store, and no credential-manager
integration. Secrets are supplied per connect. Any future store needs its own
ADR with a named consumer and must explicitly amend ADR 0005 §8 and ADR 0013
decision 4.

### 2. File DSNs are the Driver Manager's surface, not the driver's

The host never reads, writes, searches for, or resolves a `.dsn` file.
`FILEDSN` is not a host configuration source: in the Driver Manager path the
Driver Manager resolves it and eliminates it before calling the driver, so the
driver receives an ordinary `DRIVER`/`DSN` connection string. Driver discovery
therefore stays registry-only (`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>`);
this decision does not add a file-based discovery path or a search of the
process working directory.

A direct-FFI caller has no Driver Manager to read the file. `FILEDSN` is then
an unrecognized driver-defined keyword: the host forwards it unchanged like
any other unknown attribute and resolves nothing from it. A direct-FFI connect
must supply `DRIVER` or `DSN`; there is no host-side file-DSN fallback. This is
documented, not an error invented by the driver.

### 3. File-DSN create/read/write is not a flex-odbc export

`flex_odbc.dll` and `flex_odbc_setup.dll` export no `SQLCreateDataSource`,
`SQLReadFileDSN`, or `SQLWriteFileDSN`; those are `odbccp32` functions.
`ConfigDSN`/`ConfigDSNW` keep their user/system registry scope and gain no
file-DSN request type or "save to file" mode. The setup dialog, its schema, and
the `SetupSchema`/`SetupProvider` driver-key values remain registry/HKLM
surfaces only (ADR 0005 §3, §9).

### 4. The file format, when a Driver Manager or application writes one

A `.dsn` is a Windows INI file with a single `[ODBC]` section:

```ini
[ODBC]
DRIVER=flex-odbc
UID=optional-user-id
; optional non-secret driver-defined keywords
```

- `DRIVER=` identifies the driver for a shareable file DSN. A `DSN=`-only
  file is an unshareable file DSN that points at a user or system DSN.
- `UID` and non-secret driver keywords are allowed. `PWD`,
  `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
  `AccessToken`, and every keyword the setup schema marks `secret` are never
  written.
- There is no `[flex-odbc]` section, no setup schema or provider path, and no
  registry scope inside the file. flex-odbc does not author the file; the
  format above is the contract a Driver Manager or installer DLL follows.

### 5. `SAVEFILE` is supported through the Driver Manager with no secret in the file

The Driver Manager writes the `.dsn` from the connection information the
driver returns in `OutConnectionString`; the driver writes no file. To keep
secret material out of it, when the incoming connection string contains
`SAVEFILE` the host omits the secret-valued keywords from
`OutConnectionString`: `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
`OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and any connection keyword the
resolved driver's setup schema marks `secret`. Reading that schema for the echo is a
driver-key registry read with no sidecar spawn, and it is not part of DSN
resolution (ADR 0005 §6). If the schema cannot be read, the host still omits
the reserved secret keys; an unreadable schema never relaxes the omission.
`DRIVER`, `UID`, `DSN`, and non-secret connection
keywords remain, so the saved file is still a usable file data source once the
application supplies its credential per connect. This enforces the reference's
rule that `PWD` is not stored in a `.dsn` independently of whether any
particular Driver Manager also strips it, and it keeps ADR 0005 §7's "never
persisted" promise true through the `SAVEFILE` path.

On a failed connection the Driver Manager writes no file; the host adds no
behavior. `SAVEFILE` without `DRIVER` or `FILEDSN` is the Driver Manager's
`01S09`; the host does not synthesize it.

### 6. Security model for anything persisted

Nothing in this design persists a secret. A `.dsn` is plaintext, protected only
by the ACL of the path the caller chose, and is commonly copied or shared; it
is therefore secret-free by construction:

- **Protected:** from another local user only as far as the file ACL protects
  it; from casual inspection of a connection error, because diagnostics never
  contain a secret (ADR 0009 decision 9).
- **Not protected:** from any process in the same user's security context, from
  anyone who can read or copy the file, from a shared file DSN readable by
  every user who can read its path, or from a backup that includes it. None of
  that matters for non-secret connection information; it is why no secret may
  be written.
- **Residual risk accepted:** the caller's own connection string still holds
  the secret the application supplied, exactly as in ADR 0013's residual risk.

### 7. `ConfigDriver` is not decided here

Driver installation remains deferred to its own ADR and its own queue entry.
This ADR neither adds nor removes a `ConfigDriver` export.

## Consequences

### Positive

- File DSNs and `SAVEFILE` work through the Driver Manager without adding a
  driver entrypoint, an installer export, a file parser, or a file-based
  discovery path; the driver export table and the setup DLL's two exports are
  unchanged.
- Registry-only driver discovery and no-persisted-secret stay intact, and the
  `SAVEFILE` rule closes the one path by which the Driver Manager could have
  written a secret the host echoed.
- The setup dialog and `ConfigDSN` scope do not grow; file-DSN CRUD stays with
  `odbccp32`, which owns it.

### Negative

- A direct-FFI caller cannot use `FILEDSN`; it must pass `DRIVER`/`DSN`. This
  is inherent in the reference: there is no Driver Manager to read the file.
- The `SAVEFILE` guarantee is not implemented yet. The host currently echoes
  `PWD`; until decision 5 lands, a Driver Manager that writes
  `OutConnectionString` could persist it. The follow-up below is required to
  make the guarantee true.
- An application that expects `OutConnectionString` to return the password even
  when it asked for a `.dsn` save will not get it back; it must retain the
  password itself. This matches the reference's file-DSN rule.

### Neutral

- No wire or configuration change, so the protocol version and the
  discovery contract are untouched.
- ADR 0005 §2, §7, §8, §12, and Follow-ups now point here; ADR 0013 remains the
  save-password decision.

## Alternatives considered

- **Read and write `.dsn` in the driver or HTTP-free host code.** Rejected:
  duplicates `odbccp32`, makes the driver a second authority over a shareable
  file, adds a file-based configuration source, and would relax the
  registry-only discovery rule the host deliberately keeps.
- **Export `SQLCreateDataSource`/`SQLReadFileDSN`/`SQLWriteFileDSN`.** Rejected:
  they are installer-DLL functions, not driver entrypoints; adding them changes
  the export contract and the ABI tests for no driver capability.
- **Add a file-DSN mode to `ConfigDSN` or the setup dialog.** Rejected:
  `ConfigDSN`'s scope is the user/system registry; file-DSN CRUD belongs to
  `odbccp32` and is not a driver setup surface.
- **Let `SAVEFILE` persist whatever `OutConnectionString` contains.**
  Rejected: it stores `PWD` in a shareable plaintext file, contradicting
  ADR 0005 §7/§8, ADR 0013, and the reference's own `.dsn` rule.
- **Reject `SAVEFILE` with `HYC00`.** Rejected: `SAVEFILE` is a Driver Manager
  feature, not a driver feature; failing the connect breaks applications to
  avoid a file the host can simply keep secret-free.
- **Persist secrets in a `.dsn` under DPAPI.** Rejected: a `.dsn` is
  shareable and copyable, ADR 0013 has no named consumer, and a DPAPI
  ciphertext in a copied file is useless or, with a roamed key, decryptable
  elsewhere (ADR 0013 §5).
- **Unshareable file DSNs that point at a registry DSN.** Accepted as a
  Driver Manager input, but not authored or resolved by the host; the pointed-at
  registry DSN still follows ADR 0005 §6 and §8.

## Follow-ups

- Implement decision 5: when the connection string carries `SAVEFILE`, omit
  secret-valued keywords from `OutConnectionString`, with an SDK conformance
  test and the matching update to
  `docs/test-specs/phase-8/auth-wire.md`. Tracked in `docs/deferred.md`
  (2026-12-11).
- Decide `ConfigDriver` in its own ADR after v1 setup, as the 2026-12-05
  deferred entry already asks.
- Optionally extend the opt-in Driver Manager tier to exercise `FILEDSN` and
  `SAVEFILE` once decision 5 is implemented; the default gate stays DM-free.

## References

- SQLDriverConnect (FILEDSN, SAVEFILE, file data sources, Returns, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- Connecting Using File Data Sources:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/connecting-using-file-data-sources?view=sql-server-ver17
- ConfigDSN (user/system registry scope):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- SQLWriteFileDSN (installer DLL):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlwritefiledsn-function?view=sql-server-ver17
- SQLReadFileDSN (installer DLL):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlreadfiledsn-function?view=sql-server-ver17
- ADR 0005 — DSN and setup dialog, §2 (scope), §6 (connect-time DSN
  resolution), §7 (`DriverCompletion`), §8 (persistence), §9 (driver identity).
- ADR 0013 — protected credential storage; decision 1 (no v1 store),
  decision 4 (future-store constraints), §5 (threat model).
