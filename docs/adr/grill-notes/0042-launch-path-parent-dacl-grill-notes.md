# ADR 0042 grill notes

Review record, not normative. The decisions are in
[0042-launch-path-parent-dacl.md](../0042-launch-path-parent-dacl.md).

- **Date:** 2026-12-27
- **Scope:** design only (ADR 0042); no code changes in the grilled draft.
- **Lenses:** reference, code-impact, adversarial.

## Method

Three independent read-only reviewers, one per lens, read the draft ADR and the
cited code and Windows ACL facts:

- **reference** — checked the Windows access-control, file-sharing, and
  CreateProcessW claims against the Win32 documentation and the shipped
  `sdk/src/platform/security.rs`, `sdk/src/config.rs`, and
  `sdk/src/launcher.rs`.
- **code-impact** — checked the draft against the shipped host code and named
  the files, constants, diagnostics, and tests an implementation touches.
- **adversarial** — attacked the design for path aliasing, reparse points,
  ACE types and flags, DACL laundering, handle lifetime, and scope gaps.

One counter-round followed: each reviewer received the architect's answers to
its challenges and could concede or defend each one, with new evidence. The
table below lists the challenges with global IDs in the order the lenses
reported them (reference G1-G12, code-impact G13-G22, adversarial G23-G36,
and two `new` code-impact challenges G37-G38 from the counter-round).

## Outcome

38 challenges: 38 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | Walking to the volume root with the full directory mask refuses every path on `C:` because `C:\` grants `Authenticated Users` `(AD)` (`FILE_ADD_SUBDIRECTORY`), and `C:\` has no TrustedInstaller ACE. | resolved — the ancestor mask above the immediate parent is `DELETE`, `FILE_DELETE_CHILD`, `WRITE_DAC`, `WRITE_OWNER`; create-child rights are excluded; the TrustedInstaller rationale is corrected to `C:\Program Files` and `C:\Windows`; a test against the real `C:\` DACL is added. | decision 1, decision 3, decision 6 |
| G2 | reference | `C:\Program Files` and `C:\Program Files\flex-odbc` carry inherit-only `CREATOR OWNER:(OI)(CI)(IO)(F)`; `walk_dacl` ignores ACE flags and refuses `CREATOR OWNER`. | resolved — inherit-only ACEs (`INHERIT_ONLY_ACE`, `0x08`) are skipped for the directory's own DACL; a test is added. | decision 1, decision 6 |
| G3 | reference | The directory open needs `FILE_FLAG_BACKUP_SEMANTICS` and `FILE_FLAG_OPEN_REPARSE_POINT`; the exe open needs `FILE_FLAG_OPEN_REPARSE_POINT`; share mode and flags must be stated separately. | resolved — decision 4 states desired access, share mode, and flags separately for the exe and the parent; decision 2 states the directory flags. | decision 2, decision 4 |
| G4 | reference | The exe open follows a symbolic link, so a link in a trusted directory to an exe in an untrusted directory bypasses the parent walk. | resolved — the exe is opened with `FILE_FLAG_OPEN_REPARSE_POINT` and refused on `FILE_ATTRIBUTE_REPARSE_POINT`; the final path must equal the configured path. | decision 2, decision 4 |
| G5 | reference | `\\?\` and `\\.\` prefixes and non-local roots are not defined; `GetDriveTypeW` is the non-local test. | resolved — decision 2 refuses `\\?\` and `\\.\` prefixes, UNC and device paths, and non-fixed drives (`GetDriveTypeW` != `DRIVE_FIXED`). | decision 2 |
| G6 | reference | The walk is not atomic; an ancestor junction swapped during the walk is not covered. | resolved — the walk runs top-down from the volume root and holds each directory handle until the walk completes; ancestor handles are dropped after the walk. | decision 2 |
| G7 | reference | `MapGenericMask` uses the passed `GENERIC_MAPPING`; `file_generic_mapping` maps `GenericWrite` to `FILE_GENERIC_WRITE`, whose bits coincide with directory `FILE_ADD_FILE`/`FILE_ADD_SUBDIRECTORY`. | resolved — decision 3 states the mapping and that a generic-write ACE on an ancestor grants create-child rights only and is not a refusal; `GENERIC_ALL` maps to `FILE_ALL_ACCESS`, which includes the ancestor mask. | decision 3 |
| G8 | reference | `walk_dacl` does not call `GetAce`; the actual bounds checks must be described. | resolved — decision 3 states the raw-byte walk and its bounds checks (`MAX_ACES` 4096, ACE header/size, SID length). | decision 3 |
| G9 | reference | `CreateProcessW` access/share compatibility with the held handles is not cited or tested. | resolved — decision 4 adds a test that spawn succeeds with both handles held and the child cwd is the executable's directory. | decision 4, decision 6 |
| G10 | reference | The TrustedInstaller SID has six sub-authorities (32 bytes); `SidBuffer([u8; 16])` and `build_sid` overflow. | resolved — `SidBuffer` grows to 32 bytes; a unit test asserts the TrustedInstaller SID is accepted. | decision 1, decision 6 |
| G11 | reference | `OWNER RIGHTS` owner resolution is not stated explicitly. | resolved — decision 1 states the owner must be an accepted principal (current user, Administrators, Local System, or TrustedInstaller); an owner that is itself `OWNER RIGHTS` is refused. | decision 1 |
| G12 | reference | The `ConfigError` to `IM001` mapping is not cited. | resolved — decision 5 cites `ConfigError::InvalidLaunchPath` -> `IM001` in `sdk/src/error.rs`. | decision 5 |
| G13 | code-impact | Walking to the volume root refuses every path on `C:` because `C:\` grants `Authenticated Users` `(AD)` and inherit-only Modify. | resolved — same as G1: ancestor mask excludes create-child rights; inherit-only ACEs are skipped; real `C:\` test added. | decision 1, decision 3, decision 6 |
| G14 | code-impact | `C:\Program Files` and `C:\Windows` carry inherit-only `CREATOR OWNER`; `walk_dacl` refuses it. | resolved — same as G2: inherit-only ACEs are skipped; test added. | decision 1, decision 6 |
| G15 | code-impact | `C:\` carries a mandatory-label ACE type `0x11`; `walk_dacl`'s `_ => Err(UNVERIFIABLE)` fails closed on it. | resolved — decision 1 skips non-access system ACE types `0x11`-`0x15` defensively; the mandatory label is a SACL entry and `GetSecurityInfo` reads only the DACL and owner, so it is not in the walked DACL; unknown types still fail closed. | decision 1 |
| G16 | code-impact | The draft's claims that `C:\Program Files\flex-odbc` passes and that the volume root grants TrustedInstaller Full Control are false. | resolved — decision 1 and Consequences are corrected: `C:\` has no TrustedInstaller ACE; `C:\Program Files` and `C:\Windows` do; the default install path and user-owned dev trees pass under the amended rules. | decision 1, Consequences |
| G17 | code-impact | The reparse-point check omits the executable's final component; `open_for_check` follows a symlink exe. | resolved — same as G4: the exe is opened with `FILE_FLAG_OPEN_REPARSE_POINT` and refused on `FILE_ATTRIBUTE_REPARSE_POINT`. | decision 2, decision 4 |
| G18 | code-impact | Subst drives and mounted VHD volumes are local roots; the walk stops at `Z:\` or `D:\` and never checks the real ancestors or backing file. | resolved — decision 2 resolves the final path with `GetFinalPathNameByHandleW` and requires equality with the configured path; subst, symlink, junction, and 8.3 aliases are refused; a mounted VHD is trusted at its root DACL and the backing file is a documented residual. | decision 2, Consequences |
| G19 | code-impact | `..` components, `\\?\` prefixes, and trailing dots/spaces are not canonicalized before the walk. | resolved — decision 2 refuses `..` components, `\\?\` and `\\.\` prefixes, and components ending in a dot or space; the final path must equal the normalized configured path. | decision 2 |
| G20 | code-impact | The parent DACL check is point-in-time; an attacker with `WRITE_DAC`/`WRITE_OWNER` on the parent can plant the exe and launder the parent DACL; without a SHA-256 pin the payload runs. | resolved — decision 4 states the residual: the check is not an integrity proof; the SHA-256 pin is the integrity control and is required for a previously writable parent. | decision 4, Consequences |
| G21 | code-impact | Scope omits `sdk/src/platform.rs` and `sdk/src/platform/windows.rs`; the held-handle contract needs a spawn API that takes the handles. | resolved — decision 6 adds `sdk/src/platform.rs` for the handle-based SHA-256 helper; `spawn_child` keeps its signature because the guard is held in `launcher.rs::spawn`'s frame across the call; a spawn test with both handles held is added. | decision 4, decision 6 |
| G22 | code-impact | SEC011 `SetupProvider` reuses the check but `provider.rs` spawns via `Command::new`, not `platform::spawn_child`, and holds no handles. | resolved — decision 6 states SEC011 reuses the guard-returning check in `provider.rs::invoke` and holds the guard across `Command::spawn()`; if SEC011 lands first it records the TOCTOU gap. | decision 6 |
| G23 | adversarial | Walking to the volume root refuses every path on `C:` because `C:\` grants `Authenticated Users` `(AD)` and inherit-only Modify. | resolved — same as G1: ancestor mask excludes create-child rights; inherit-only ACEs are skipped; real `C:\` test added. | decision 1, decision 3, decision 6 |
| G24 | adversarial | `C:\Program Files` and `C:\Windows` carry inherit-only `CREATOR OWNER`; `walk_dacl` refuses it. | resolved — same as G2: inherit-only ACEs are skipped; test added. | decision 1, decision 6 |
| G25 | adversarial | `C:\` carries a mandatory-label ACE type `0x11`; `walk_dacl` fails closed on it. | resolved — same as G15: non-access system ACE types `0x11`-`0x15` are skipped defensively; the mandatory label is a SACL entry, not in the walked DACL; unknown types still fail closed. | decision 1 |
| G26 | adversarial | The draft's claims that `C:\Program Files\flex-odbc` passes and that the volume root grants TrustedInstaller Full Control are false. | resolved — same as G16: claims corrected; default install path and user-owned dev trees pass under the amended rules. | decision 1, Consequences |
| G27 | adversarial | The reparse-point check omits the executable's final component; `open_for_check` follows a symlink exe. | resolved — same as G4: the exe is opened with `FILE_FLAG_OPEN_REPARSE_POINT` and refused on `FILE_ATTRIBUTE_REPARSE_POINT`. | decision 2, decision 4 |
| G28 | adversarial | Subst drives and mounted VHD volumes are local roots; the walk stops at `Z:\` or `D:\` and never checks the real ancestors or backing file. | resolved — same as G18: final path equality; subst, symlink, junction, and 8.3 aliases refused; mounted VHD backing file is a documented residual. | decision 2, Consequences |
| G29 | adversarial | `..` components, `\\?\` prefixes, and trailing dots/spaces are not canonicalized before the walk. | resolved — same as G19: refused; final path must equal the normalized configured path. | decision 2 |
| G30 | adversarial | The parent DACL check is point-in-time; an attacker with `WRITE_DAC`/`WRITE_OWNER` on the parent can plant the exe and launder the parent DACL; without a SHA-256 pin the payload runs. | resolved — same as G20: residual stated; SHA-256 pin is the integrity control and is required for a previously writable parent. | decision 4, Consequences |
| G31 | adversarial | Scope omits `sdk/src/platform.rs` and `sdk/src/platform/windows.rs`; the held-handle contract needs a spawn API that takes the handles. | resolved — same as G21: `platform.rs` added for the handle-based SHA-256 helper; `spawn_child` signature unchanged; spawn test with both handles held. | decision 4, decision 6 |
| G32 | adversarial | SEC011 `SetupProvider` reuses the check but `provider.rs` spawns via `Command::new` and holds no handles. | resolved — same as G22: SEC011 holds the guard across `Command::spawn()`; if SEC011 lands first it records the TOCTOU gap. | decision 6 |
| G33 | adversarial | Decision 5 says the diagnostic never contains a path, but `ConfigError::InvalidLaunchPath` carries `value` (the path) and tests assert it. | resolved — decision 5 says the reason fragment never contains a path; `value` carries the configured path as today; Debug redacts `value`. | decision 5 |
| G34 | adversarial | The SHA-256 check at spawn opens the file by path (`file_sha256`) rather than hashing the held handle. | resolved — decision 4 hashes the held executable handle (seek to 0, read, hash) and compares with the pin. | decision 4 |
| G35 | adversarial | The child's cwd remains the executable's directory; the parent check accepts the current user, so same-user sibling planting remains possible and is not stated as out of scope. | resolved — the Context threat model states same-user and administrator attackers are out of scope; the child cwd stays the executable's directory; the parent DACL check prevents other-principal sibling planting. | Context, decision 4 |
| G36 | adversarial | The ADR says the parent is opened with `FILE_SHARE_READ` and `FILE_FLAG_BACKUP_SEMANTICS`; `FILE_FLAG_BACKUP_SEMANTICS` is a flags parameter, not a share mode, and desired access must include `READ_CONTROL` for `GetSecurityInfo`. | resolved — decision 4 specifies desired access `READ_CONTROL` and `FILE_READ_ATTRIBUTES`, share mode `FILE_SHARE_READ`, flags `FILE_FLAG_BACKUP_SEMANTICS` and `FILE_FLAG_OPEN_REPARSE_POINT`. | decision 4 |
| G37 | code-impact (counter-round, new) | Decision 1 says skipping ACE types `0x11`-`0x15` "lets `C:\` pass despite its mandatory-label ACE", but mandatory labels live in the SACL, not the DACL; `GetSecurityInfo` requests only `DACL_SECURITY_INFORMATION` and `OWNER_SECURITY_INFORMATION`, so `walk_dacl` never sees `0x11`. | resolved — decision 1 says the `0x11`-`0x15` skip is defensive for future SACL reads and drops the `C:\` mandatory-label rationale. | decision 1 |
| G38 | code-impact (counter-round, new) | Decision 1's `OWNER RIGHTS` bullet says the owner must be "the current user, Administrators, or Local System", but `is_accepted_principal` delegates to `is_accepted_sid`, which after adding TrustedInstaller also accepts a TrustedInstaller owner. | resolved — decision 1 says the owner must be an accepted principal (current user, Administrators, Local System, or TrustedInstaller), matching the code. | decision 1 |
