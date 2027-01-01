# 0042 — Launch path trust: parent and ancestor directory DACLs, held handles through spawn

- **Status:** Accepted
- **Implementation:** implemented — `scripts/restrict-launch-dacl.ps1`, `sdk/src/platform/security.rs`
- **Date:** 2026-12-27
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Grill:** required — [notes](grill-notes/0042-launch-path-parent-dacl-grill-notes.md)
- **Related:** ADR 0021 (optional host-side sidecar launch; decision 5 is
  amended here), ADR 0007 (gRPC-only transport), ADR 0008 (TLS and launch
  material), `docs/audits/security/agreed-findings.md` SEC007 and SEC011,
  `docs/developer/grpc-deployment.md`, `sdk/src/config.rs`,
  `sdk/src/platform/security.rs`, `sdk/src/launcher.rs`,
  `sdk/src/platform.rs`, `sdk/src/setup_engine/provider.rs`,
  `installer/flex-odbc.wxs`
- **Amends:** ADR 0021 decision 5, "The launch executable is re-checked at
  every spawn, not only at configuration discovery." The file DACL and
  SHA-256 rules stay; this ADR adds the parent and ancestor directory checks
  and the held-handle spawn contract, and removes the "admin-only tree"
  deployment requirement.
- **Wire impact:** none. No proto field, capability bit, or
  `PROTOCOL_VERSION` change.

## Context

ADR 0021 decision 5 checks the launch executable's file DACL and optional
SHA-256 at configuration load and again at every spawn. The file DACL may
grant write only to the current user, the owner when an ACE uses the
`OWNER RIGHTS` SID and the owner is the current user, Administrators, or Local
System. `sdk/src/platform/security.rs` implements the walk; `sdk/src/config.rs`
runs it from `validate_launch_path` and `recheck_launch_path`;
`sdk/src/launcher.rs` rechecks immediately before `CreateProcessW`.

Security finding SEC007 (`docs/audits/security/agreed-findings.md`) records the gap: a
writable parent folder allows replacing the executable with a file whose DACL
passes (an attacker can set an ACE for the current user). Without a SHA-256
pin the replacement runs; with a pin, a TOCTOU window remains between the
spawn-time recheck and `CreateProcessW`. A hostile folder also allows sibling
planting because the child's current directory is the executable's directory.

The owner's 2026-12-27 decision was: check the immediate parent directory
DACL, hold the `FILE_SHARE_READ` check handle from `recheck_launch_path`
through `CreateProcessW`, do not walk every ancestor, and document that the
executable must sit under an admin-only tree. The owner then objected that the
admin-only-tree requirement is impractical: users may have access to
`C:\Program Files\flex-odbc` (administrator accounts, a custom `INSTALLDIR`,
or a development build under a user-owned tree). The installer defaults to
`ProgramFiles64Folder\flex-odbc` (`installer/flex-odbc.wxs`) and allows a
custom `INSTALLDIR`; `docs/developer/grpc-deployment.md` uses
`C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe` as its example.

This ADR replaces the admin-only-tree requirement with the same
accepted-principal rule the file check already uses, applied to the parent and
ancestor directories, and closes the TOCTOU with held handles.

Threat model: the attacker is another principal (another user, a service
account, or a group the current user is not in) that can write to a directory
in the executable's path. Same-user attackers are out of scope: a process
running as the current user can already replace the executable, read the
launch material, and act as the driver. Administrator attackers are out of
scope: Administrators are accepted principals and can already do anything.

## Decisions

### 1. Directory trust rule: accepted principals, not an admin-only tree

The executable's immediate parent directory and every ancestor up to and
including the volume root must grant write access only to accepted principals.
The accepted principals are the same as the file check:

- the current user;
- the object's owner when an ACE uses the `OWNER RIGHTS` SID and the owner is
  an accepted principal (current user, Administrators, Local System, or
  TrustedInstaller); an owner that is itself `OWNER RIGHTS` is refused;
- Administrators (`S-1-5-32-544`);
- Local System (`S-1-5-18`);
- `NT SERVICE\TrustedInstaller`
  (`S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464`).

`TrustedInstaller` is added to the shared accepted set because `C:\Program
Files`, `C:\Windows`, and their subdirectories grant it Full Control; the
volume root `C:\` does not. Without it, the default install path and system
directories would be refused. It is a Windows servicing service SID, not a
user-writable principal. The SID has six sub-authorities (32 bytes), so the
`SidBuffer` in `sdk/src/platform/security.rs` grows from 16 to 32 bytes.

Two ACE classes are skipped when checking a directory's own DACL:

- inherit-only ACEs (`INHERIT_ONLY_ACE`, `0x08`): they apply only to children,
  not to the directory itself. This lets `C:\Program Files` and
  `C:\Program Files\flex-odbc` pass despite
  `CREATOR OWNER:(OI)(CI)(IO)(F)`.
- non-access system ACE types: mandatory label (`0x11`), resource attribute
  (`0x12`), scoped policy (`0x13`), process trust label (`0x14`), and access
  filter (`0x15`). They never grant access. This is defensive:
  `GetSecurityInfo` reads only the DACL and owner, so the mandatory label on
  `C:\` (a SACL entry) is not in the DACL the walk reads. Unknown ACE types
  still fail closed.

Consequences:

- `C:\Program Files\flex-odbc` passes: its parent and ancestors grant write
  only to Administrators, Local System, and TrustedInstaller; the inherit-only
  `CREATOR OWNER` ACE is skipped. A user who is an administrator, or an
  installer that grants the installing user write, still passes because the
  current user is accepted.
- A user-owned tree (for example a development build under
  `C:\Users\<user>\...`) passes: the current user is accepted on the
  user-owned ancestors, `C:\Users` grants `Users` and `Everyone` read/execute
  only, and `C:\` passes the ancestor mask (decision 3).
- A directory writable by `Users`, `Everyone`, `Authenticated Users` (with a
  write right in the applicable mask), or another user is refused, because
  another principal could replace the executable or rename the directory.
- No "admin-only tree" deployment requirement is documented or enforced.

### 2. Walk, path resolution, and reparse points

The check resolves the path before walking:

- A configured path containing a `..` component, a `\\?\` or `\\.\` prefix, or
  a component ending in a dot or space is refused as unverifiable.
- The executable is opened with `FILE_FLAG_OPEN_REPARSE_POINT` and refused if
  it carries `FILE_ATTRIBUTE_REPARSE_POINT`.
- The final path is read with `GetFinalPathNameByHandleW` and must equal the
  normalized configured path (case-insensitive, after stripping the `\\?\`
  prefix). A path that resolves elsewhere (subst drive, symbolic link,
  junction, 8.3 alias) is refused as unverifiable.
- UNC paths (`\\server\share`), device paths, and non-fixed drives
  (`GetDriveTypeW` != `DRIVE_FIXED`) are refused.

The walk runs top-down from the volume root to the immediate parent. Each
directory is opened with `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT`
and refused if it carries `FILE_ATTRIBUTE_REPARSE_POINT`. Each directory
handle is held until the walk completes, so an ancestor cannot be swapped for
a junction mid-walk; ancestor handles are dropped after the walk. The
immediate-parent handle is kept through `CreateProcessW` (decision 4).

A reparse point anywhere in the path is refused; a deployment that needs a
junctioned install directory must use a real directory.

Mounted volumes: the walk stops at the volume root. A volume mounted from a
file (VHD) is trusted at its root DACL; mounting a volume requires
administrator, which is an accepted principal, and the backing file's DACL is
not checked. This is a documented residual.

### 3. Directory write masks

The directory check reuses `walk_dacl` with a mask parameter:

- Immediate parent mask: `FILE_ADD_FILE` (`0x0000_0002`),
  `FILE_ADD_SUBDIRECTORY` (`0x0000_0004`), `FILE_DELETE_CHILD`
  (`0x0000_0040`), `DELETE` (`0x0001_0000`), `WRITE_DAC` (`0x0004_0000`),
  `WRITE_OWNER` (`0x0008_0000`).
- Ancestor mask (above the immediate parent): `DELETE`, `FILE_DELETE_CHILD`,
  `WRITE_DAC`, `WRITE_OWNER`. Creating a file or subdirectory in an ancestor
  does not affect the executable; only deleting or renaming the child
  directory, or rewriting its DACL or owner, does. This is why `C:\`'s
  `Authenticated Users:(AD)` (`FILE_ADD_SUBDIRECTORY`) does not refuse every
  path on `C:`.

The file check passes the existing file `WRITE_MASK`. `MapGenericMask` uses
the file generic mapping: `GENERIC_WRITE` maps to `FILE_GENERIC_WRITE`, whose
`FILE_WRITE_DATA` and `FILE_APPEND_DATA` bits coincide with directory
`FILE_ADD_FILE` and `FILE_ADD_SUBDIRECTORY`; `GENERIC_ALL` maps to
`FILE_ALL_ACCESS`, which includes the ancestor mask rights. A generic-write
ACE on an ancestor grants create-child rights only and is not a refusal; it
cannot delete or rename the child directory or change its DACL.

Any access-allowed ACE granting any mask right to an unaccepted principal
refuses the path. The walk fails closed on a NULL DACL, an oversized ACL, an
ACE count over `MAX_ACES` (4096), an ACE header or size overrun, a SID length
overrun, or an unknown ACE type. `walk_dacl` walks the raw ACL bytes with
these bounds checks; it does not call `GetAce`.

### 4. Hold the executable and immediate-parent handles through `CreateProcessW`

`recheck_launch_path` returns a guard holding the executable handle and the
immediate-parent directory handle. `validate_launch_path` drops the guard
immediately after the check.

- Executable: `CreateFileW` with desired access `GENERIC_READ`, share mode
  `FILE_SHARE_READ`, flags `FILE_FLAG_OPEN_REPARSE_POINT`, `OPEN_EXISTING`.
  The handle denies write, delete, and rename of the executable while the
  child is created.
- Immediate parent: desired access `READ_CONTROL | FILE_READ_ATTRIBUTES`,
  share mode `FILE_SHARE_READ`, flags
  `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT`,
  `OPEN_EXISTING`. The handle denies delete and rename of the parent directory
  while the child is created.

`launcher.rs::spawn` binds the guard, calls
`platform::spawn_child(&spec.executable, Some(&args))` while the guard is
alive, and drops the guard after `spawn_child` returns. `spawn_child` keeps
its signature; the handles are held in the caller's frame. A test spawns a
child with both handles held and asserts the spawn succeeds and the child's
current directory is the executable's directory.

Ancestors are checked for accepted principals and their handles are dropped
after the walk; accepted principals are trusted (the current user runs the
driver; Administrators, Local System, and TrustedInstaller are trusted), so no
ancestor handle is held through `CreateProcessW`.

When a SHA-256 pin is present, the digest is computed from the held executable
handle (seek to 0, read, hash) rather than by reopening the path, and compared
with the pin. The pin remains optional.

Residual: the DACL check is point-in-time and is not an integrity proof. A
principal that once had `WRITE_DAC` or `WRITE_OWNER` on the parent could plant
the executable and then rewrite the parent DACL to accepted principals; the
check would pass. The SHA-256 pin is the integrity control for that case;
deployments that need integrity against a previously writable parent must set
`SidecarLaunchSha256`.

### 5. Check at load and at spawn; fail closed as `IM001`

`validate_launch_path` (configuration load) and `recheck_launch_path` (every
spawn) run the file check, the parent and ancestor directory checks, and the
optional SHA-256 check. Any refusal is `ConfigError::InvalidLaunchPath`, which
maps to `IM001` (`sdk/src/error.rs`), before any process is created.

Reason fragments are fixed and never contain a path, SID, or ACE text. File
fragments keep their current wording; directory fragments are separate:
"the directory could not be opened for a write-sharing check", "the
directory's access control could not be verified", and "the directory grants
write access to another principal". `ConfigError::InvalidLaunchPath` Display
includes the configured path in `value` (existing behavior, asserted by
tests); Debug redacts `value`.

The spawn path holds the handles from decision 4 through `CreateProcessW`.

### 6. Scope, reuse, and tests

The change is in `sdk/src/config.rs`, `sdk/src/platform/security.rs`,
`sdk/src/platform.rs` (handle-based SHA-256 helper), `sdk/src/launcher.rs`,
and `docs/developer/grpc-deployment.md`, plus tests.
`sdk/src/platform/windows.rs` is unchanged (`spawn_child` keeps its
signature). The `launchable_cmd` comment in `sdk/src/launcher.rs` is updated
because `TrustedInstaller` is now accepted. `scripts/build-sdk.ps1`
`Assert-LaunchExecutable` mirrors only the absolute/exists/file checks; it is
a pre-flight check, not a security boundary, and the host rechecks at load and
spawn.

SEC011 (`SetupProvider` executable DACL and optional SHA-256 pin) reuses the
guard-returning check in `sdk/src/setup_engine/provider.rs::invoke` and holds
the guard across `Command::spawn()`. If SEC011 lands before this ADR, it records
the TOCTOU gap until it adopts the guard.

Tests: existing `tempfile::tempdir()` fixtures under the user profile pass the
ancestor walk (the current user is accepted on user-owned ancestors, and
`C:\` passes the ancestor mask). Add tests for: `C:\` and `C:\Program Files`
pass the directory check; inherit-only `CREATOR OWNER` is skipped; a
non-access system ACE type is skipped (defensive); the `TrustedInstaller` SID
is accepted
(`SidBuffer` 32 bytes); a directory with an unaccepted write ACE is refused;
the ancestor mask ignores create-child rights; a reparse point is refused;
`..`, `\\?\`, and trailing-dot paths are refused; UNC and non-fixed drives are
refused; spawn succeeds with both handles held; SHA-256 is computed from the
held handle; directory fragments are exact strings; existing file-fragment
tests are unchanged.

No wire, proto, or capability change.

## Consequences

- The default `C:\Program Files\flex-odbc` install and user-owned development
  trees pass without an admin-only-tree requirement.
- A directory writable by another principal is refused; the deployment guide
  states the accepted-principal rule, the ancestor mask, the UNC and
  reparse-point refusals, and the SHA-256 pin recommendation for a previously
  writable parent.
- The spawn path holds two extra handles across `CreateProcessW`; the walk
  opens one handle per ancestor per spawn and holds them during the walk.
  Spawns are rare (first environment allocation and relaunch after idle stop),
  so no caching is added.
- A junctioned install directory is refused; the guide says to use a real
  directory.
- The existing file DACL and SHA-256 behavior is unchanged except that
  `TrustedInstaller` is accepted as a principal and the SHA-256 check hashes
  the held handle.
- Residual: the DACL check is point-in-time, not an integrity proof; a
  mounted-volume backing file is not checked; same-user and administrator
  attackers are out of scope.

## Alternatives considered

- **Immediate parent only, with an admin-only-tree requirement.** Rejected:
  the owner found the requirement impractical (users may have access to
  `C:\Program Files\flex-odbc`), and a writable grandparent could still be
  renamed by another principal.
- **SHA-256 pin only.** Rejected: the pin is optional, and the TOCTOU between
  the recheck and `CreateProcessW` remains.
- **Authenticode signature.** Out of scope; ADR 0021 decision 5 keeps the
  per-child SPKI pin and token as the authentication.
- **Stop the walk at a trust anchor (`%ProgramFiles%`, `%SystemRoot%`).**
  Rejected: custom install directories and development builds outside those
  anchors would need special cases; walking to the volume root with the
  accepted-principal rule is uniform.
- **Walk to the volume root with the full directory mask.** Rejected: `C:\`
  grants `Authenticated Users` `FILE_ADD_SUBDIRECTORY`, which would refuse
  every path on `C:`; the narrower ancestor mask is used instead.
- **Hold every ancestor handle through `CreateProcessW`.** Rejected: accepted
  principals are trusted, so holding the executable and immediate-parent
  handles is sufficient against untrusted principals.

## References

- `docs/audits/security/agreed-findings.md` SEC007, SEC011
- `docs/adr/0021-sidecar-launch.md` decision 5
- `sdk/src/config.rs` (`validate_launch_path`, `recheck_launch_path`)
- `sdk/src/platform/security.rs` (`check_launch_path_dacl`, `walk_dacl`,
  `is_accepted_principal`)
- `sdk/src/platform.rs` (`file_sha256`)
- `sdk/src/launcher.rs` (`spawn`)
- `sdk/src/error.rs` (`ConfigError::InvalidLaunchPath` → `IM001`)
- `docs/developer/grpc-deployment.md` (host-launched sidecar)
- `installer/flex-odbc.wxs` (`INSTALLDIR`)
