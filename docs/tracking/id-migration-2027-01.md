# Tracking and audit ID migration (2027-01)

One-time rename of tracking item IDs and audit ledger finding IDs to the
category-code convention in `docs/tracking/README.md` and `docs/audits/README.md`.
Old IDs remain in git history, PR titles, archived docs, and historical item
bodies (short old IDs in item prose are not rewritten); use this table to
resolve them.

- Tracking items: 611 renamed (PR 2).
- Audit ledger findings: 465 renamed (PR 3), including 174 findings that also have tracking items.

## Tracking items

| Old ID | New ID | Kind | Track |
|---|---|---|---|
| `F26` | `ARC026-ansi-truncation-reencode` | issue | architecture |
| `F27` | `ARC027-export-surface-guard-gaps` | issue | architecture |
| `F28` | `ARC028-wire-rule-date-time-kinds` | issue | architecture |
| `F29` | `ARC029-deadline-exceeded-fatal-protocol` | issue | architecture |
| `F30` | `ARC030-host-module-dependency-cycles` | issue | architecture |
| `F31` | `ARC031-cursor-guard-state-overwrite` | issue | architecture |
| `F32` | `ARC032-tsql-profile-fn-renames` | issue | architecture |
| `F33` | `ARC033-deferred-teardown-notice-flush` | issue | architecture |
| `F34` | `ARC034-proto-types-public-fields` | issue | architecture |
| `G1-1` | `ARC035-transport-oauth-sqlstates` | grooming | architecture |
| `G1-X2` | `ARC036-wire-rule-page-size-kinds` | grooming | architecture |
| `G7-20` | `ARC037-odbc-function-five-layer-edits` | grooming | architecture |
| `G8-30` | `ARC038-core-flows-abi-grpc-test` | grooming | architecture |
| `DEF-2026-12-02-host-sql-parsing-rewriting-and-optimizat` | `ARC039-host-sql-parsing-rewriting-and-optimizat` | def | architecture |
| `DEF-2026-12-06-connection-and-connect-prompt-orchestrat` | `ARC040-connection-and-connect-prompt-orchestrat` | def | architecture |
| `DEF-2026-12-18-server-sdk-router-adr` | `ARC041-server-sdk-router-adr` | def | architecture |
| `DEF-2026-12-18-sidecar-client-seam-adr` | `ARC042-sidecar-client-seam-adr` | def | architecture |
| `DEF-2026-12-18-sql-normalization-seam-adr` | `ARC043-sql-normalization-seam-adr` | def | architecture |
| `DEF-2026-12-23-odbc-async-adr-0002-amendment` | `ARC044-odbc-async-adr-0002-amendment` | def | architecture |
| `CI1` | `CI001-ci-docs-only-rust-read` | issue | ci |
| `CI2` | `CI002-unit-tests-build-parity-wait` | issue | ci |
| `CI3` | `CI003-perf-benchmarks-in-unit-job` | issue | ci |
| `CI4` | `CI004-gate-missing-fixture-freeze-check` | issue | ci |
| `CI5` | `CI005-ci-jobs-missing-timeouts` | issue | ci |
| `CI6` | `CI006-launch-dacl-block-duplicated` | issue | ci |
| `CI7` | `CI007-ci-cargo-cache-duplication` | issue | ci |
| `CI8` | `CI008-rust-sample-rebuilds-sidecar` | issue | ci |
| `CI9` | `CI009-cargo-deny-source-install` | issue | ci |
| `CI10` | `CI010-csharp-sample-baseline-build` | issue | ci |
| `CI11` | `CI011-script-self-test-critical-path` | issue | ci |
| `DEF-2026-12-06-a-failed-mode-hides-the-other-mode-s-con` | `CI012-a-failed-mode-hides-the-other-mode-s-con` | def | ci |
| `DEF-2026-12-06-sample-job-conformance-quoting-is-not-wo` | `CI013-sample-job-conformance-quoting-is-not-wo` | def | ci |
| `DEF-2026-12-07-dm-diagnostics-and-cleanup-coverage-is-i` | `CI014-dm-diagnostics-and-cleanup-coverage-is-i` | def | ci |
| `DEF-2026-12-07-no-ci-job-runs-the-dm-lifecycle-on-a-pro` | `CI015-no-ci-job-runs-the-dm-lifecycle-on-a-pro` | def | ci |
| `DEF-2026-12-11-local-sample-tiers-still-pre-quote-sidec` | `CI016-local-sample-tiers-still-pre-quote-sidec` | def | ci |
| `DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf` | `CI017-scorecard-ciibestpracticesid-no-openssf` | def | ci |
| `DEF-2026-12-11-scorecard-codereviewid-main-has-no-requi` | `CI018-scorecard-codereviewid-main-has-no-requi` | def | ci |
| `DEF-2026-12-11-scorecard-securitypolicyid-policy-detect` | `CI019-scorecard-securitypolicyid-policy-detect` | def | ci |
| `DEF-2026-12-15-nightly-perf-job-is-report-only-and-cann` | `CI020-nightly-perf-job-is-report-only-and-cann` | def | ci |
| `DEF-2026-12-16-the-checked-in-mock-driver-manager-basel` | `CI021-the-checked-in-mock-driver-manager-basel` | def | ci |
| `DEF-2026-12-16-the-nightly-ratio-gate-is-blind-to-a-mac` | `CI022-the-nightly-ratio-gate-is-blind-to-a-mac` | def | ci |
| `DEF-2026-12-19-static-analysis-coverage-codeql-rust-only` | `CI023-static-analysis-coverage-codeql-rust-only` | def | ci |
| `DEF-2026-12-24-perf-ci-stage2-compare-enforce` | `CI024-perf-ci-stage2-compare-enforce` | def | ci |
| `C4-2` | `CMP002-autocommit-endtran-txn-capable` | issue | compliance |
| `C4-4` | `CMP004-free-handle-dbc-connected-check` | issue | compliance |
| `C4-15` | `CMP015-ansi-column-dbcs-split` | issue | compliance |
| `C5` | `CMP025-deadline-exceeded-timeout-mapping` | issue | compliance |
| `C6` | `CMP026-getinfo-types-format-default` | issue | compliance |
| `C7` | `CMP027-odbc-escape-sequence-translation` | issue | compliance |
| `C8` | `CMP028-getfunctions-browse-connect-support` | issue | compliance |
| `C14-1` | `CMP034-remove-transport-max-call-ms` | issue | compliance |
| `DEF-2026-12-01-c-odbcbackend-consumes-a-lookahead-row-t` | `CMP035-c-odbcbackend-consumes-a-lookahead-row-t` | def | compliance |
| `DEF-2026-12-01-c-odbcbackend-execdirect-uses-placeholde` | `CMP036-c-odbcbackend-execdirect-uses-placeholde` | def | compliance |
| `DEF-2026-12-01-repeated-sqlgetdata-on-a-null-column-ret` | `CMP037-repeated-sqlgetdata-on-a-null-column-ret` | def | compliance |
| `DEF-2026-12-01-sql-server-reports-source-byte-indicator` | `CMP038-sql-server-reports-source-byte-indicator` | def | compliance |
| `DEF-2026-12-01-sqlfetch-advances-the-cursor-but-cannot` | `CMP039-sqlfetch-advances-the-cursor-but-cannot` | def | compliance |
| `DEF-2026-12-01-sqlfetch-sqlgetdata-conflate-never-execu` | `CMP040-sqlfetch-sqlgetdata-conflate-never-execu` | def | compliance |
| `DEF-2026-12-01-sqlgetdata-partial-reads-use-cp-acp-byte` | `CMP041-sqlgetdata-partial-reads-use-cp-acp-byte` | def | compliance |
| `DEF-2026-12-02-a-zero-row-select-reports-a-row-count-of` | `CMP042-a-zero-row-select-reports-a-row-count-of` | def | compliance |
| `DEF-2026-12-02-approximate-numeric-to-character-text-is` | `CMP043-approximate-numeric-to-character-text-is` | def | compliance |
| `DEF-2026-12-02-bound-sql-c-char-truncation-indicator-is` | `CMP044-bound-sql-c-char-truncation-indicator-is` | def | compliance |
| `DEF-2026-12-02-bound-sql-c-wchar-indicators-are-bytes-i` | `CMP045-bound-sql-c-wchar-indicators-are-bytes-i` | def | compliance |
| `DEF-2026-12-02-character-stringlengthptr-is-wide-bytes` | `CMP046-character-stringlengthptr-is-wide-bytes` | def | compliance |
| `DEF-2026-12-02-closing-an-executed-prepared-statement-s` | `CMP047-closing-an-executed-prepared-statement-s` | def | compliance |
| `DEF-2026-12-02-invalid-infotype-9999-returns-hyc00-not` | `CMP048-invalid-infotype-9999-returns-hyc00-not` | def | compliance |
| `DEF-2026-12-02-output-parameters-and-data-at-execution` | `CMP049-output-parameters-and-data-at-execution` | def | compliance |
| `DEF-2026-12-02-prepared-non-query-sqlrowcount-is-0-not` | `CMP050-prepared-non-query-sqlrowcount-is-0-not` | def | compliance |
| `DEF-2026-12-02-server-side-prepare-validation-is-deferr` | `CMP051-server-side-prepare-validation-is-deferr` | def | compliance |
| `DEF-2026-12-02-sidecar-query-catalogs-must-accept-host` | `CMP052-sidecar-query-catalogs-must-accept-host` | def | compliance |
| `DEF-2026-12-02-sql-bit-s-sql-desc-num-prec-radix-is-10` | `CMP053-sql-bit-s-sql-desc-num-prec-radix-is-10` | def | compliance |
| `DEF-2026-12-02-sql-c-wchar-indicators-are-bytes-in-the` | `CMP054-sql-c-wchar-indicators-are-bytes-in-the` | def | compliance |
| `DEF-2026-12-02-sql-c-wchar-part-reads-can-split-a-surro` | `CMP055-sql-c-wchar-part-reads-can-split-a-surro` | def | compliance |
| `DEF-2026-12-02-sqlbindcol-column-out-of-range-reference` | `CMP056-sqlbindcol-column-out-of-range-reference` | def | compliance |
| `DEF-2026-12-02-sqlbindcol-deferred-c-targets-are-captur` | `CMP057-sqlbindcol-deferred-c-targets-are-captur` | def | compliance |
| `DEF-2026-12-02-sqlbindparameter-requires-strlen-or-indp` | `CMP058-sqlbindparameter-requires-strlen-or-indp` | def | compliance |
| `DEF-2026-12-02-sqlcolattribute-in-the-prepared-state-is` | `CMP059-sqlcolattribute-in-the-prepared-state-is` | def | compliance |
| `DEF-2026-12-02-sqlcolattribute-stringlengthptr-is-wide` | `CMP060-sqlcolattribute-stringlengthptr-is-wide` | def | compliance |
| `DEF-2026-12-02-sqldescribecol-in-the-prepared-state-is` | `CMP061-sqldescribecol-in-the-prepared-state-is` | def | compliance |
| `DEF-2026-12-02-sqlgetdata-argument-validation-deviation` | `CMP062-sqlgetdata-argument-validation-deviation` | def | compliance |
| `DEF-2026-12-02-sqlgetdata-on-a-bound-column-is-driver-m` | `CMP063-sqlgetdata-on-a-bound-column-is-driver-m` | def | compliance |
| `DEF-2026-12-02-sqlgetdata-step-8-versus-the-sql-to-c-ma` | `CMP064-sqlgetdata-step-8-versus-the-sql-to-c-ma` | def | compliance |
| `DEF-2026-12-02-sqlnumresultcols-in-the-prepared-state-i` | `CMP065-sqlnumresultcols-in-the-prepared-state-i` | def | compliance |
| `DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount` | `CMP066-sqlnumresultcols-with-a-null-columncount` | def | compliance |
| `DEF-2026-12-02-the-dm-classifies-flex-odbc-as-odbc-2-x` | `CMP067-the-dm-classifies-flex-odbc-as-odbc-2-x` | def | compliance |
| `DEF-2026-12-02-the-dm-s-3-x-path-faults-at-sqlexecdirec` | `CMP068-the-dm-s-3-x-path-faults-at-sqlexecdirec` | def | compliance |
| `DEF-2026-12-02-the-dm-screens-cursor-sequencing-before` | `CMP069-the-dm-screens-cursor-sequencing-before` | def | compliance |
| `DEF-2026-12-02-the-dm-uses-unicode-entrypoints-internal` | `CMP070-the-dm-uses-unicode-entrypoints-internal` | def | compliance |
| `DEF-2026-12-02-unimplemented-infotypes-return-hyc00-ins` | `CMP071-unimplemented-infotypes-return-hyc00-ins` | def | compliance |
| `DEF-2026-12-03-catalog-reply-hardening-and-fetch-contin` | `CMP072-catalog-reply-hardening-and-fetch-contin` | def | compliance |
| `DEF-2026-12-03-sample-backends-keep-a-prior-catalog-cur` | `CMP073-sample-backends-keep-a-prior-catalog-cur` | def | compliance |
| `DEF-2026-12-03-sqldescribeparam-after-sqlexecdirect-is` | `CMP074-sqldescribeparam-after-sqlexecdirect-is` | def | compliance |
| `DEF-2026-12-03-sqlgetstmtattr-sql-attr-row-number-retur` | `CMP075-sqlgetstmtattr-sql-attr-row-number-retur` | def | compliance |
| `DEF-2026-12-03-sqlnumparams-reports-the-prepared-text-s` | `CMP076-sqlnumparams-reports-the-prepared-text-s` | def | compliance |
| `DEF-2026-12-03-the-samples-answer-sqldescribeparam-with` | `CMP077-the-samples-answer-sqldescribeparam-with` | def | compliance |
| `DEF-2026-12-03-the-samples-do-not-substitute-parameters` | `CMP078-the-samples-do-not-substitute-parameters` | def | compliance |
| `DEF-2026-12-05-ansi-sqlnativesql-lengths-are-bytes-not` | `CMP079-ansi-sqlnativesql-lengths-are-bytes-not` | def | compliance |
| `DEF-2026-12-05-binding-an-explicit-descriptor-as-app-ro` | `CMP080-binding-an-explicit-descriptor-as-app-ro` | def | compliance |
| `DEF-2026-12-05-descriptor-diagnostics-are-posted-on-the` | `CMP081-descriptor-diagnostics-are-posted-on-the` | def | compliance |
| `DEF-2026-12-05-header-field-recnumber-is-ignored-for-he` | `CMP082-header-field-recnumber-is-ignored-for-he` | def | compliance |
| `DEF-2026-12-05-ipd-rejects-sql-desc-rows-processed-ptr` | `CMP083-ipd-rejects-sql-desc-rows-processed-ptr` | def | compliance |
| `DEF-2026-12-05-ird-reads-before-prepare-or-after-close` | `CMP084-ird-reads-before-prepare-or-after-close` | def | compliance |
| `DEF-2026-12-05-quoted-cursor-name-case-sensitivity-is-n` | `CMP085-quoted-cursor-name-case-sensitivity-is-n` | def | compliance |
| `DEF-2026-12-05-sqlnativesqlw-truncation-splits-a-stradd` | `CMP086-sqlnativesqlw-truncation-splits-a-stradd` | def | compliance |
| `DEF-2026-12-05-sqlsrv32-reports-utf-16-byte-lengths-fro` | `CMP087-sqlsrv32-reports-utf-16-byte-lengths-fro` | def | compliance |
| `DEF-2026-12-06-a-copied-ard-to-apd-descriptor-is-not-us` | `CMP088-a-copied-ard-to-apd-descriptor-is-not-us` | def | compliance |
| `DEF-2026-12-06-sqlcopydesc-does-not-run-the-data-ptr-co` | `CMP089-sqlcopydesc-does-not-run-the-data-ptr-co` | def | compliance |
| `DEF-2026-12-06-sqlgetdescfieldw-odd-bufferlength-refere` | `CMP090-sqlgetdescfieldw-odd-bufferlength-refere` | def | compliance |
| `DEF-2026-12-06-sqlgetdescfieldw-truncation-splits-a-sur` | `CMP091-sqlgetdescfieldw-truncation-splits-a-sur` | def | compliance |
| `DEF-2026-12-06-sqlgetdescrec-lengthptr-returns-sql-desc` | `CMP092-sqlgetdescrec-lengthptr-returns-sql-desc` | def | compliance |
| `DEF-2026-12-06-sqlgetdescrec-negative-bufferlength-is-h` | `CMP093-sqlgetdescrec-negative-bufferlength-is-h` | def | compliance |
| `DEF-2026-12-06-sqlgetdescrec-posts-no-hy007-for-an-unpo` | `CMP094-sqlgetdescrec-posts-no-hy007-for-an-unpo` | def | compliance |
| `DEF-2026-12-06-sqlprocedurecolumns-catalogname-semantic` | `CMP095-sqlprocedurecolumns-catalogname-semantic` | def | compliance |
| `DEF-2026-12-06-sqlsetdescfield-does-not-enforce-22001-f` | `CMP096-sqlsetdescfield-does-not-enforce-22001-f` | def | compliance |
| `DEF-2026-12-06-sqlsetdescfield-reference-capture-confli` | `CMP097-sqlsetdescfield-reference-capture-confli` | def | compliance |
| `DEF-2026-12-06-sqlsetdescfield-writable-record-field-se` | `CMP098-sqlsetdescfield-writable-record-field-se` | def | compliance |
| `DEF-2026-12-06-sqlsetdescfieldw-bufferlength-is-a-byte` | `CMP099-sqlsetdescfieldw-bufferlength-is-a-byte` | def | compliance |
| `DEF-2026-12-06-sqlsetdescfieldw-rejects-wide-ipd-sql-de` | `CMP100-sqlsetdescfieldw-rejects-wide-ipd-sql-de` | def | compliance |
| `DEF-2026-12-06-sqlsetdescrec-implicit-apd-recnumber-0-r` | `CMP101-sqlsetdescrec-implicit-apd-recnumber-0-r` | def | compliance |
| `DEF-2026-12-07-an-01s02-substitute-does-not-revert-when` | `CMP102-an-01s02-substitute-does-not-revert-when` | def | compliance |
| `DEF-2026-12-07-bookmarks-are-out-of-v1` | `CMP103-bookmarks-are-out-of-v1` | def | compliance |
| `DEF-2026-12-07-keyset-driven-dynamic-and-mixed-cursors` | `CMP104-keyset-driven-dynamic-and-mixed-cursors` | def | compliance |
| `DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` | `CMP105-per-row-diagnostic-ordering-beyond-01s01` | def | compliance |
| `DEF-2026-12-07-positioned-update-delete-and-bulk-operat` | `CMP106-positioned-update-delete-and-bulk-operat` | def | compliance |
| `DEF-2026-12-07-sensitive-updatable-cursors-and-sql-attr` | `CMP107-sensitive-updatable-cursors-and-sql-attr` | def | compliance |
| `DEF-2026-12-07-sql-attr-retrieve-data-sql-rd-off-is-acc` | `CMP108-sql-attr-retrieve-data-sql-rd-off-is-acc` | def | compliance |
| `DEF-2026-12-07-sql-diag-cursor-row-count-and-the-crc-bi` | `CMP109-sql-diag-cursor-row-count-and-the-crc-bi` | def | compliance |
| `DEF-2026-12-07-static-cursors-do-not-detect-their-own-c` | `CMP110-static-cursors-do-not-detect-their-own-c` | def | compliance |
| `DEF-2026-12-08-a-driver-side-sqldriverconnectw-error-le` | `CMP111-a-driver-side-sqldriverconnectw-error-le` | def | compliance |
| `DEF-2026-12-08-block-sqlgetdata-on-a-scrollable-rowset` | `CMP112-block-sqlgetdata-on-a-scrollable-rowset` | def | compliance |
| `DEF-2026-12-08-infotype-999-odbc-reserved-undefined-ret` | `CMP113-infotype-999-odbc-reserved-undefined-ret` | def | compliance |
| `DEF-2026-12-08-sql-attr-concurrency-substitution-order` | `CMP114-sql-attr-concurrency-substitution-order` | def | compliance |
| `DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the` | `CMP115-sql-driver-odbc-ver-capture-is-03-52-the` | def | compliance |
| `DEF-2026-12-08-sql-odbc-ver-requires-an-open-connection` | `CMP116-sql-odbc-ver-requires-an-open-connection` | def | compliance |
| `DEF-2026-12-08-sqlextendedfetch-does-not-alias-sql-attr` | `CMP117-sqlextendedfetch-does-not-alias-sql-attr` | def | compliance |
| `DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server` | `CMP118-sqlgetinfo-cursor-values-are-sql-server` | def | compliance |
| `DEF-2026-12-08-sqlsetdescfield-data-ptr-consistency-che` | `CMP119-sqlsetdescfield-data-ptr-consistency-che` | def | compliance |
| `DEF-2026-12-08-sqlsetenvattr-rejects-sql-attr-output-nt` | `CMP120-sqlsetenvattr-rejects-sql-attr-output-nt` | def | compliance |
| `DEF-2026-12-08-sqlsrv32-accepts-native-keyset-dynamic-c` | `CMP121-sqlsrv32-accepts-native-keyset-dynamic-c` | def | compliance |
| `DEF-2026-12-08-sqlsrv32-applies-the-bind-offset-on-sqle` | `CMP122-sqlsrv32-applies-the-bind-offset-on-sqle` | def | compliance |
| `DEF-2026-12-08-sqlsrv32-keeps-sql-rowset-size-separate` | `CMP123-sqlsrv32-keeps-sql-rowset-size-separate` | def | compliance |
| `DEF-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a` | `CMP124-sqlsrv32-leaves-the-rows-fetched-count-a` | def | compliance |
| `DEF-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is` | `CMP125-sqlsrv32-s-default-cursor-sensitivity-is` | def | compliance |
| `DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq` | `CMP126-the-dm-posts-no-01004-for-a-truncated-sq` | def | compliance |
| `DEF-2026-12-09-sqldisconnect-connection-timeout-expiry` | `CMP127-sqldisconnect-connection-timeout-expiry` | def | compliance |
| `DEF-2026-12-10-sqlsetenvattr-sql-attr-cp-match-is-hy092` | `CMP128-sqlsetenvattr-sql-attr-cp-match-is-hy092` | def | compliance |
| `DEF-2026-12-11-c-odbc-sample-backend-does-not-materiali` | `CMP129-c-odbc-sample-backend-does-not-materiali` | def | compliance |
| `DEF-2026-12-11-character-to-sql-c-numeric-rejects-more` | `CMP130-character-to-sql-c-numeric-rejects-more` | def | compliance |
| `DEF-2026-12-11-exact-numeric-to-a-single-field-interval` | `CMP131-exact-numeric-to-a-single-field-interval` | def | compliance |
| `DEF-2026-12-11-guid-source-truncation-returns-01004-ins` | `CMP132-guid-source-truncation-returns-01004-ins` | def | compliance |
| `DEF-2026-12-11-invalid-datetime-text-sqlgetdata-22007-v` | `CMP133-invalid-datetime-text-sqlgetdata-22007-v` | def | compliance |
| `DEF-2026-12-11-mismatched-date-time-text-to-a-temporal` | `CMP134-mismatched-date-time-text-to-a-temporal` | def | compliance |
| `DEF-2026-12-11-sql-c-binary-accepts-only-the-binary-sou` | `CMP135-sql-c-binary-accepts-only-the-binary-sou` | def | compliance |
| `DEF-2026-12-11-sql-c-default-for-sql-uniqueidentifier-r` | `CMP136-sql-c-default-for-sql-uniqueidentifier-r` | def | compliance |
| `DEF-2026-12-11-sql-c-default-for-sql-wvarchar-reference` | `CMP137-sql-c-default-for-sql-wvarchar-reference` | def | compliance |
| `DEF-2026-12-11-sqlbindparameter-validates-decimaldigits` | `CMP138-sqlbindparameter-validates-decimaldigits` | def | compliance |
| `DEF-2026-12-11-sqlrowcount-after-a-zero-row-intermediat` | `CMP139-sqlrowcount-after-a-zero-row-intermediat` | def | compliance |
| `DEF-2026-12-11-sqlsrv32-continues-a-character-part-read` | `CMP140-sqlsrv32-continues-a-character-part-read` | def | compliance |
| `DEF-2026-12-11-sqlsrv32-rejects-a-guid-target-on-a-null` | `CMP141-sqlsrv32-rejects-a-guid-target-on-a-null` | def | compliance |
| `DEF-2026-12-11-sqlsrv32-rejects-returning-to-an-earlier` | `CMP142-sqlsrv32-rejects-returning-to-an-earlier` | def | compliance |
| `DEF-2026-12-12-bookmark-capture-deviations-column-0-sho` | `CMP143-bookmark-capture-deviations-column-0-sho` | def | compliance |
| `DEF-2026-12-12-bulk-operations-are-out-of-v1` | `CMP144-bulk-operations-are-out-of-v1` | def | compliance |
| `DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag` | `CMP145-sqlparamdata-with-a-null-valueptrptr-pag` | def | compliance |
| `DEF-2026-12-12-sqlputdata-after-a-sql-null-data-chunk-h` | `CMP146-sqlputdata-after-a-sql-null-data-chunk-h` | def | compliance |
| `DEF-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl` | `CMP147-sqlsetpos-on-an-unpositioned-forward-onl` | def | compliance |
| `DEF-2026-12-14-java-sample-decimal-scale-and-sql-all-ca` | `CMP148-java-sample-decimal-scale-and-sql-all-ca` | def | compliance |
| `DEF-2026-12-15-exact-numeric-to-single-field-interval-c` | `CMP149-exact-numeric-to-single-field-interval-c` | def | compliance |
| `DEF-2026-12-15-odbc-2-x-c-identifiers-bind-but-the-sql` | `CMP150-odbc-2-x-c-identifiers-bind-but-the-sql` | def | compliance |
| `DEF-2026-12-15-odbc-2-x-numeric-c-identifiers-are-outsi` | `CMP151-odbc-2-x-numeric-c-identifiers-are-outsi` | def | compliance |
| `DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit` | `CMP152-sqlgetdescrec-rejects-populated-implicit` | def | compliance |
| `DEF-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t` | `CMP153-sqlsrv32-rejects-the-sql-type-date-sql-t` | def | compliance |
| `DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql` | `CMP154-the-apd-reports-the-concise-type-for-sql` | def | compliance |
| `DEF-2026-12-16-a-deferred-teardown-notice-s-failed-writ` | `CMP155-a-deferred-teardown-notice-s-failed-writ` | def | compliance |
| `DEF-2026-12-16-need-data-hy010-gate-covers-the-nine-lis` | `CMP156-need-data-hy010-gate-covers-the-nine-lis` | def | compliance |
| `DEF-2026-12-17-b1-residual-the-statement-text-cap-and-i` | `CMP157-b1-residual-the-statement-text-cap-and-i` | def | compliance |
| `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a` | `CMP158-parameter-arrays-are-single-row-an-apd-a` | def | compliance |
| `DEF-2026-12-17-sqlbindcol-cannot-keep-an-indicator-only` | `CMP159-sqlbindcol-cannot-keep-an-indicator-only` | def | compliance |
| `DEF-2026-12-19-datetime-interval-code-write-does-not-rederive-the-concise-type` | `CMP160-datetime-interval-code-write-does-not-rederive-the-concise-type` | def | compliance |
| `DEF-2026-12-19-decimal-digits-validation-misses-2x-time-types` | `CMP161-decimal-digits-validation-misses-2x-time-types` | def | compliance |
| `DEF-2026-12-19-failed-fetch-clears-the-fetch-family` | `CMP162-failed-fetch-clears-the-fetch-family` | def | compliance |
| `DEF-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits` | `CMP163-ipd-does-not-report-column-size-and-decimal-digits` | def | compliance |
| `DEF-2026-12-19-null-data-writes-the-separate-length-buffer` | `CMP164-null-data-writes-the-separate-length-buffer` | def | compliance |
| `DEF-2026-12-19-sql-desc-type-accepts-concise-datetime-types` | `CMP165-sql-desc-type-accepts-concise-datetime-types` | def | compliance |
| `DEF-2026-12-19-sql-describe-param-timeout-sqlstate` | `CMP166-sql-describe-param-timeout-sqlstate` | def | compliance |
| `DEF-2026-12-19-sql-unbind-clears-the-bookmark-record` | `CMP167-sql-unbind-clears-the-bookmark-record` | def | compliance |
| `DEF-2026-12-19-sqlsetconnectattr-need-data-gate` | `CMP168-sqlsetconnectattr-need-data-gate` | def | compliance |
| `DEF-2026-12-19-sqlsetpos-position-moves-the-rowset` | `CMP169-sqlsetpos-position-moves-the-rowset` | def | compliance |
| `DEF-2026-12-20-driver-owned-call-trace-log` | `CMP170-driver-owned-call-trace-log` | def | compliance |
| `DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row` | `CMP171-sqlsetpos-update-delete-do-not-position-the-row` | def | compliance |
| `DEF-2026-12-22-bulk-data-at-execution-need-data` | `CMP172-bulk-data-at-execution-need-data` | def | compliance |
| `DEF-2026-12-22-sql-diag-class-origin-implementation` | `CMP173-sql-diag-class-origin-implementation` | def | compliance |
| `DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt` | `CMP174-sql-driver-connect-pwd-without-uid-non-prompt` | def | compliance |
| `DEF-2026-12-22-sql-user-name-empty-fallback` | `CMP175-sql-user-name-empty-fallback` | def | compliance |
| `DEF-2026-12-22-sqlgetinfo-ca1-bit-values` | `CMP176-sqlgetinfo-ca1-bit-values` | def | compliance |
| `DEF-2026-12-23-java-catalog-identity-statistics-privileges` | `CMP177-java-catalog-identity-statistics-privileges` | def | compliance |
| `DEF-2026-12-23-sql-attr-metadata-id-all-special-values` | `CMP178-sql-attr-metadata-id-all-special-values` | def | compliance |
| `DEF-2026-12-23-sql-c-numeric-output-struct-precision` | `CMP179-sql-c-numeric-output-struct-precision` | def | compliance |
| `DEF-2026-12-23-sqlbulkoperations-numeric-ard-precision` | `CMP180-sqlbulkoperations-numeric-ard-precision` | def | compliance |
| `DEF-2026-12-23-sqlfetch-bound-interval-ard-precision` | `CMP181-sqlfetch-bound-interval-ard-precision` | def | compliance |
| `DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate` | `CMP182-sqlsetenvattr-streamed-phase-gate` | def | compliance |
| `T1` | `CON001-oauth-shared-flight-mutex-io` | issue | concurrency |
| `T2` | `CON002-cancel-pre-publish-window` | issue | concurrency |
| `T3` | `CON003-cancel-queued-no-wake` | issue | concurrency |
| `T4` | `CON004-trace-writer-mutex-file-io` | issue | concurrency |
| `T5` | `CON005-restore-connections-dbc-free-race` | issue | concurrency |
| `T6` | `CON006-descriptor-free-associate-race` | issue | concurrency |
| `T7` | `CON007-java-idle-close-publication-race` | issue | concurrency |
| `T8` | `CON008-mock-report-line-append-race` | issue | concurrency |
| `T9` | `CON009-reserve-notice-bypasses-stop-claim` | issue | concurrency |
| `T10` | `CON010-enumerate-establish-guard` | issue | concurrency |
| `G5-17` | `CON011-parent-teardown-child-race` | grooming | concurrency |
| `DEF-2026-12-09-the-rust-c-and-java-csv-backends-remain` | `CON012-the-rust-c-and-java-csv-backends-remain` | def | concurrency |
| `DEF-2026-12-29-q3-queued-cancel-observable-race` | `CON013-q3-queued-cancel-observable-race` | def | concurrency |
| `DOC1` | `DOC103-repository-folder-layout` | issue | docs |
| `DOC-2026-12-31-docs-cleanup` | `DOC104-docs-cleanup` | issue | docs |
| `DOC-2027-01-01-test-specs-refs` | `DOC105-test-specs-refs` | issue | docs |
| `G5` | `DOC107-roadmap-phase-12-drift` | grooming | docs |
| `G6` | `DOC108-backlog-audit-stale-line-ranges` | grooming | docs |
| `G7` | `DOC109-archive-terminal-state-vocabulary` | grooming | docs |
| `G7-24` | `DOC110-documentation-hygiene-items` | grooming | docs |
| `G8` | `DOC111-id-only-detail-anchors` | grooming | docs |
| `G10` | `DOC112-open-md-condensed-format` | grooming | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlforeignk` | `DOC113-claude-rules-are-stale-after-sqlforeignk` | def | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlgetcur-2` | `DOC114-claude-rules-are-stale-after-sqlgetcur-2` | def | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlgetcurso` | `DOC115-claude-rules-are-stale-after-sqlgetcurso` | def | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlgetdescf` | `DOC116-claude-rules-are-stale-after-sqlgetdescf` | def | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlsetcur-2` | `DOC117-claude-rules-are-stale-after-sqlsetcur-2` | def | docs |
| `DEF-2026-12-05-claude-rules-are-stale-after-sqlsetcurso` | `DOC118-claude-rules-are-stale-after-sqlsetcurso` | def | docs |
| `DEF-2026-12-05-claude-rules-odbc-behavior-md-is-stale-2` | `DOC119-claude-rules-odbc-behavior-md-is-stale-2` | def | docs |
| `DEF-2026-12-05-claude-rules-odbc-behavior-md-is-stale-a` | `DOC120-claude-rules-odbc-behavior-md-is-stale-a` | def | docs |
| `DEF-2026-12-06-claude-agents-queue-planner-md-names-the` | `DOC121-claude-agents-queue-planner-md-names-the` | def | docs |
| `DEF-2026-12-06-claude-rules-are-stale-after-sqlcolumnpr` | `DOC122-claude-rules-are-stale-after-sqlcolumnpr` | def | docs |
| `DEF-2026-12-06-claude-rules-are-stale-after-sqlproced-2` | `DOC123-claude-rules-are-stale-after-sqlproced-2` | def | docs |
| `DEF-2026-12-06-claude-rules-are-stale-after-sqlproced-3` | `DOC124-claude-rules-are-stale-after-sqlproced-3` | def | docs |
| `DEF-2026-12-06-claude-rules-are-stale-after-sqlprocedur` | `DOC125-claude-rules-are-stale-after-sqlprocedur` | def | docs |
| `DEF-2026-12-06-claude-rules-are-stale-after-sqltablepri` | `DOC126-claude-rules-are-stale-after-sqltablepri` | def | docs |
| `DEF-2026-12-06-spec-precedence-rule-in-claude-agent-fil` | `DOC127-spec-precedence-rule-in-claude-agent-fil` | def | docs |
| `DEF-2026-12-07-claude-agents-architecture-evaluator-md` | `DOC128-claude-agents-architecture-evaluator-md` | def | docs |
| `DEF-2026-12-07-claude-rules-odbc-behavior-md-lacks-the` | `DOC129-claude-rules-odbc-behavior-md-lacks-the` | def | docs |
| `DEF-2026-12-07-claude-rules-odbc-behavior-md-still-desc` | `DOC130-claude-rules-odbc-behavior-md-still-desc` | def | docs |
| `DEF-2026-12-07-claude-rules-still-says-to-update-the-re` | `DOC131-claude-rules-still-says-to-update-the-re` | def | docs |
| `DEF-2026-12-07-claude-rules-wire-protocol-md-still-desc` | `DOC132-claude-rules-wire-protocol-md-still-desc` | def | docs |
| `DEF-2026-12-07-generated-architecture-snapshots-predate` | `DOC133-generated-architecture-snapshots-predate` | def | docs |
| `DEF-2026-12-07-phase-5-function-specs-still-describe-th` | `DOC134-phase-5-function-specs-still-describe-th` | def | docs |
| `DEF-2026-12-08-catalog-info-deadline-sqlstate-hyt01-vs` | `DOC135-catalog-info-deadline-sqlstate-hyt01-vs` | def | docs |
| `DEF-2026-12-08-claude-md-replay-sidecar-path-is-relativ` | `DOC136-claude-md-replay-sidecar-path-is-relativ` | def | docs |
| `DEF-2026-12-08-claude-rules-odbc-behavior-md-is-stale-a` | `DOC137-claude-rules-odbc-behavior-md-is-stale-a` | def | docs |
| `DEF-2026-12-08-claude-rules-odbc-behavior-md-sqlgetdata` | `DOC138-claude-rules-odbc-behavior-md-sqlgetdata` | def | docs |
| `DEF-2026-12-08-claude-rules-odbc-behavior-md-stays-stal` | `DOC139-claude-rules-odbc-behavior-md-stays-stal` | def | docs |
| `DEF-2026-12-08-claude-rules-odbc-behavior-md-still-says` | `DOC140-claude-rules-odbc-behavior-md-still-says` | def | docs |
| `DEF-2026-12-08-grpc-cancel-hang-cannot-produce-the-canc` | `DOC141-grpc-cancel-hang-cannot-produce-the-canc` | def | docs |
| `DEF-2026-12-08-grpc-only-contract-slice-count-reads-as` | `DOC142-grpc-only-contract-slice-count-reads-as` | def | docs |
| `DEF-2026-12-08-grpc-only-transport-is-split-into-ordere` | `DOC143-grpc-only-transport-is-split-into-ordere` | def | docs |
| `DEF-2026-12-08-review-fallout-stale-export-counts-lists` | `DOC144-review-fallout-stale-export-counts-lists` | def | docs |
| `DEF-2026-12-08-slice-3-spec-matrix-omits-the-grpc-host` | `DOC145-slice-3-spec-matrix-omits-the-grpc-host` | def | docs |
| `DEF-2026-12-08-stale-dm-tier-references-after-the-dm-ti` | `DOC146-stale-dm-tier-references-after-the-dm-ti` | def | docs |
| `DEF-2026-12-08-wire-protocol-md-rule-omits-the-scroll-f` | `DOC147-wire-protocol-md-rule-omits-the-scroll-f` | def | docs |
| `DEF-2026-12-09-adr-0008-6-abort-grace-backstop-retired` | `DOC148-adr-0008-6-abort-grace-backstop-retired` | def | docs |
| `DEF-2026-12-09-architecture-audit-accepted-findings-nee` | `DOC149-architecture-audit-accepted-findings-nee` | def | docs |
| `DEF-2026-12-09-claude-rules-odbc-behavior-md-still-call` | `DOC150-claude-rules-odbc-behavior-md-still-call` | def | docs |
| `DEF-2026-12-09-current-facing-docs-claude-rules-and-age` | `DOC151-current-facing-docs-claude-rules-and-age` | def | docs |
| `DEF-2026-12-09-documentation-audit-rows-d1-d21-closed` | `DOC152-documentation-audit-rows-d1-d21-closed` | def | docs |
| `DEF-2026-12-09-frame-conformance-vector-retired-with-th` | `DOC153-frame-conformance-vector-retired-with-th` | def | docs |
| `DEF-2026-12-09-grpc-credential-lifecycle-contract-settl` | `DOC154-grpc-credential-lifecycle-contract-settl` | def | docs |
| `DEF-2026-12-09-grpc-system-trust-only-follow-ups-for-th` | `DOC155-grpc-system-trust-only-follow-ups-for-th` | def | docs |
| `DEF-2026-12-09-static-credential-file-env-sources-and-a` | `DOC156-static-credential-file-env-sources-and-a` | def | docs |
| `DEF-2026-12-09-the-three-sample-readmes-still-describe` | `DOC157-the-three-sample-readmes-still-describe` | def | docs |
| `DEF-2026-12-09-windows-integrated-and-certificate-authe` | `DOC158-windows-integrated-and-certificate-authe` | def | docs |
| `DEF-2026-12-10-architecture-audit-refresh-accepted-find` | `DOC159-architecture-audit-refresh-accepted-find` | def | docs |
| `DEF-2026-12-10-claude-rules-odbc-behavior-md-sqlgetinfo` | `DOC160-claude-rules-odbc-behavior-md-sqlgetinfo` | def | docs |
| `DEF-2026-12-10-claude-rules-wire-protocol-md-does-not-d` | `DOC161-claude-rules-wire-protocol-md-does-not-d` | def | docs |
| `DEF-2026-12-10-claude-rules-wire-protocol-md-predates-t` | `DOC162-claude-rules-wire-protocol-md-predates-t` | def | docs |
| `DEF-2026-12-10-docs-sidecar-guide-md-still-describes-th` | `DOC163-docs-sidecar-guide-md-still-describes-th` | def | docs |
| `DEF-2026-12-10-phase-5-specs-still-name-the-deleted-sdk` | `DOC164-phase-5-specs-still-name-the-deleted-sdk` | def | docs |
| `DEF-2026-12-10-stale-abi-line-numbers-and-out-of-scope` | `DOC165-stale-abi-line-numbers-and-out-of-scope` | def | docs |
| `DEF-2026-12-10-token-cache-redaction-clause-names-drive` | `DOC166-token-cache-redaction-clause-names-drive` | def | docs |
| `DEF-2026-12-11-claude-rules-are-stale-after-the-free-cu` | `DOC167-claude-rules-are-stale-after-the-free-cu` | def | docs |
| `DEF-2026-12-11-claude-rules-odbc-behavior-md-sqlcolattr` | `DOC168-claude-rules-odbc-behavior-md-sqlcolattr` | def | docs |
| `DEF-2026-12-11-claude-rules-sqlmoreresults-and-batch-te` | `DOC169-claude-rules-sqlmoreresults-and-batch-te` | def | docs |
| `DEF-2026-12-11-claude-rules-still-say-connection-attrib` | `DOC170-claude-rules-still-say-connection-attrib` | def | docs |
| `DEF-2026-12-11-claude-rules-still-say-statement-attribu` | `DOC171-claude-rules-still-say-statement-attribu` | def | docs |
| `DEF-2026-12-11-connection-spec-claims-a-rejected-set-de` | `DOC172-connection-spec-claims-a-rejected-set-de` | def | docs |
| `DEF-2026-12-11-connection-spec-overstates-cross-impleme` | `DOC173-connection-spec-overstates-cross-impleme` | def | docs |
| `DEF-2026-12-11-csv-samples-route-integratedauth-but-do` | `DOC174-csv-samples-route-integratedauth-but-do` | def | docs |
| `DEF-2026-12-11-integrated-hyc00-no-supports-cancel-abi` | `DOC175-integrated-hyc00-no-supports-cancel-abi` | def | docs |
| `DEF-2026-12-12-adr-0015-starter-tier-wording-conflicts` | `DOC176-adr-0015-starter-tier-wording-conflicts` | def | docs |
| `DEF-2026-12-12-claude-agents-architecture-evaluator-md` | `DOC177-claude-agents-architecture-evaluator-md` | def | docs |
| `DEF-2026-12-12-claude-rules-odbc-behavior-md-still-desc` | `DOC178-claude-rules-odbc-behavior-md-still-desc` | def | docs |
| `DEF-2026-12-12-claude-rules-reject-output-parameters-an` | `DOC179-claude-rules-reject-output-parameters-an` | def | docs |
| `DEF-2026-12-12-connectionfactory-seam-adr` | `DOC180-connectionfactory-seam-adr` | def | docs |
| `DEF-2026-12-12-dialect-default-flip-normalized-sql-beco` | `DOC181-dialect-default-flip-normalized-sql-beco` | def | docs |
| `DEF-2026-12-12-exported-symbols-txt-comment-names-the-d` | `DOC182-exported-symbols-txt-comment-names-the-d` | def | docs |
| `DEF-2026-12-12-java-h2-backend-default-flip-and-executi` | `DOC183-java-h2-backend-default-flip-and-executi` | def | docs |
| `DEF-2026-12-12-performance-gate-promotion-to-a-required` | `DOC184-performance-gate-promotion-to-a-required` | def | docs |
| `DEF-2026-12-12-wire-rule-for-normalization-is-still-uns` | `DOC185-wire-rule-for-normalization-is-still-uns` | def | docs |
| `DEF-2026-12-13-java-epic` | `DOC186-java-epic` | def | docs |
| `DEF-2026-12-13-nightly-driver-manager-perf-job-starts-r` | `DOC187-nightly-driver-manager-perf-job-starts-r` | def | docs |
| `DEF-2026-12-13-restore-adr-0017-2-pass-through-after-th` | `DOC188-restore-adr-0017-2-pass-through-after-th` | def | docs |
| `DEF-2026-12-14-adr-0015-7-three-part-names-narrowed-for` | `DOC189-adr-0015-7-three-part-names-narrowed-for` | def | docs |
| `DEF-2026-12-14-doc-audit-round-4-claude-rules-drift-d54` | `DOC190-doc-audit-round-4-claude-rules-drift-d54` | def | docs |
| `DEF-2026-12-14-doc-audit-round-4-sample-test-harness-re` | `DOC191-doc-audit-round-4-sample-test-harness-re` | def | docs |
| `DEF-2026-12-14-h2-wire-execution-does-not-serve-the-odb` | `DOC192-h2-wire-execution-does-not-serve-the-odb` | def | docs |
| `DEF-2026-12-14-java-arbitrary-sql-metadata-is-jdbc-shap` | `DOC193-java-arbitrary-sql-metadata-is-jdbc-shap` | def | docs |
| `DEF-2026-12-14-java-csv-evaluator-does-not-serve-the-fi` | `DOC194-java-csv-evaluator-does-not-serve-the-fi` | def | docs |
| `DEF-2026-12-14-java-query-wave-covers-the-extended-fixt` | `DOC195-java-query-wave-covers-the-extended-fixt` | def | docs |
| `DEF-2026-12-14-java-seam-does-not-yet-carry-wire-contro` | `DOC196-java-seam-does-not-yet-carry-wire-contro` | def | docs |
| `DEF-2026-12-15-claude-rules-odbc-behavior-md-rowset-siz` | `DOC197-claude-rules-odbc-behavior-md-rowset-siz` | def | docs |
| `DEF-2026-12-15-host-launched-sidecar-auto-spin` | `DOC198-host-launched-sidecar-auto-spin` | def | docs |
| `DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma` | `DOC199-java-h2-signed-tinyint-keeps-the-sql-sma` | def | docs |
| `DEF-2026-12-15-sql-server-has-no-sql-type-time-an-ansi` | `DOC200-sql-server-has-no-sql-type-time-an-ansi` | def | docs |
| `DEF-2026-12-16-claude-rules-call-lifetime-statements-ar` | `DOC201-claude-rules-call-lifetime-statements-ar` | def | docs |
| `DEF-2026-12-16-claude-rules-odbc-behavior-md-diagnostic` | `DOC202-claude-rules-odbc-behavior-md-diagnostic` | def | docs |
| `DEF-2026-12-16-claude-rules-wire-protocol-md-omits-the` | `DOC203-claude-rules-wire-protocol-md-omits-the` | def | docs |
| `DEF-2026-12-16-launch-provisioning-minted-material-file` | `DOC204-launch-provisioning-minted-material-file` | def | docs |
| `DEF-2026-12-16-launched-sidecar-a-tls-trust-rejection-w` | `DOC205-launched-sidecar-a-tls-trust-rejection-w` | def | docs |
| `DEF-2026-12-16-local-launch-mode-host-chosen-random-por` | `DOC206-local-launch-mode-host-chosen-random-por` | def | docs |
| `DEF-2026-12-16-phase-10-part-6-diagnostic-completeness` | `DOC207-phase-10-part-6-diagnostic-completeness` | def | docs |
| `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin` | `DOC208-sql-diag-class-origin-for-the-odbc-defin` | def | docs |
| `DEF-2026-12-17-claude-rules-wire-protocol-md-still-says` | `DOC209-claude-rules-wire-protocol-md-still-says` | def | docs |
| `DEF-2026-12-18-wire-rule-needs-the-rewrite-safety-amend` | `DOC210-wire-rule-needs-the-rewrite-safety-amend` | def | docs |
| `DEF-2026-12-19-claude-rules-odbc-behavior-sql-unbind-bookmark` | `DOC211-claude-rules-odbc-behavior-sql-unbind-bookmark` | def | docs |
| `DEF-2026-12-19-wire-protocol-rule-catalog-timeout` | `DOC212-wire-protocol-rule-catalog-timeout` | def | docs |
| `DEF-2026-12-20-claude-rules-odbc-behavior-sql-getdata-extensions` | `DOC213-claude-rules-odbc-behavior-sql-getdata-extensions` | def | docs |
| `DEF-2026-12-20-claude-rules-odbc-behavior-streamed-kinds` | `DOC214-claude-rules-odbc-behavior-streamed-kinds` | def | docs |
| `DEF-2026-12-21-column-detail-metadata-behavior-rule` | `DOC215-column-detail-metadata-behavior-rule` | def | docs |
| `DEF-2026-12-21-column-detail-metadata-wire-rule` | `DOC216-column-detail-metadata-wire-rule` | def | docs |
| `DEF-2026-12-21-sql-normalization-seam-wire-rule` | `DOC217-sql-normalization-seam-wire-rule` | def | docs |
| `DEF-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning` | `DOC218-claude-rules-odbc-behavior-sqlsetpos-positioning` | def | docs |
| `DEF-2026-12-22-describe-param-timeout-wire-rule` | `DOC219-describe-param-timeout-wire-rule` | def | docs |
| `DEF-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length` | `DOC220-claude-rules-odbc-behavior-sql-attr-max-length` | def | docs |
| `DEF-2026-12-23-sql-browse-connect-wire-rule` | `DOC221-sql-browse-connect-wire-rule` | def | docs |
| `DEF-2026-12-24-claude-rules-odbc-behavior-data-at-execution` | `DOC222-claude-rules-odbc-behavior-data-at-execution` | def | docs |
| `DEF-2026-12-24-claude-rules-odbc-behavior-host-local-07002` | `DOC223-claude-rules-odbc-behavior-host-local-07002` | def | docs |
| `DEF-2026-12-24-perf-tolerance-docs-stale` | `DOC224-perf-tolerance-docs-stale` | def | docs |
| `DP1` | `DP001-cursor-restore-generation` | issue | design-patterns |
| `DP2` | `DP002-connection-lifecycle-state` | issue | design-patterns |
| `DP3` | `DP003-setup-dialog-god-module` | issue | design-patterns |
| `DP4` | `DP004-production-module-cycles` | issue | design-patterns |
| `DP5` | `DP005-too-many-lines-ratchet-scope` | issue | design-patterns |
| `DP6` | `DP006-live-handles-public-visibility` | issue | design-patterns |
| `DP7` | `DP007-async-panic-control-flow` | issue | design-patterns |
| `DP8` | `DP008-ffi-statement-domain-modules` | issue | design-patterns |
| `DP9` | `DP009-domain-diagnostics-sqlreturn` | issue | design-patterns |
| `DP10` | `DP010-long-functions-ratchet` | issue | design-patterns |
| `DP11` | `DP011-mock-sidecar-mod-dispatch` | issue | design-patterns |
| `DP12` | `DP012-ffi-statement-id-usize` | issue | design-patterns |
| `DP13` | `DP013-take-cursor-ambiguous-name` | issue | design-patterns |
| `DP14` | `DP014-descriptor-diags-public` | issue | design-patterns |
| `DP15` | `DP015-timeout-override-test-seam` | issue | design-patterns |
| `DP16` | `DP016-cursor-public-fields` | issue | design-patterns |
| `DP17` | `DP017-capabilities-mutex-clone` | issue | design-patterns |
| `DP18` | `DP018-proto-types-leak-domain` | issue | design-patterns |
| `DP19` | `DP019-diagnostic-message-copies` | issue | design-patterns |
| `G7-8` | `DP020-large-files-agent-tooling` | grooming | design-patterns |
| `G8-7` | `DP021-statement-lifecycle-state-machine` | grooming | design-patterns |
| `A1` | `FFI001-dm-proxy-catch-unwind` | issue | ffi |
| `A2` | `FFI002-dm-proxy-variadic-transmute` | issue | ffi |
| `A3` | `FFI003-dialog-stale-wndproc` | issue | ffi |
| `A4` | `FFI004-setup-pipe-thread-module-pin` | issue | ffi |
| `A5` | `FFI005-unregister-class-result-ignored` | issue | ffi |
| `A6` | `FFI006-dialog-module-handle-failure` | issue | ffi |
| `A7` | `FFI007-param-array-offset-overflow` | issue | ffi |
| `G5-2` | `FFI008-remaining-panic-sites` | grooming | ffi |
| `G5-5` | `FFI009-assert-unwind-safe-poison-locks` | grooming | ffi |
| `G5-6` | `FFI010-catch-unwind-recovery` | grooming | ffi |
| `G5-11` | `FFI011-unaligned-app-pointer-writes` | grooming | ffi |
| `G5-12` | `FFI012-param-nul-scan-buffer-length` | grooming | ffi |
| `G5-15` | `FFI013-setdescrec-pointer-usize` | grooming | ffi |
| `DEF-2026-12-02-a-freed-connection-handle-as-an-sql-hand` | `FFI014-a-freed-connection-handle-as-an-sql-hand` | def | ffi |
| `DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no` | `FFI015-the-wide-dm-path-access-violates-on-a-no` | def | ffi |
| `DEF-2026-12-06-sqlsetdescrec-has-no-wide-form-sqlsetdes` | `FFI016-sqlsetdescrec-has-no-wide-form-sqlsetdes` | def | ffi |
| `DEF-2026-12-07-the-literal-sqlsetstmtoption-sqlsetscrol` | `FFI017-the-literal-sqlsetstmtoption-sqlsetscrol` | def | ffi |
| `M6` | `MEM006-preconnect-attributes-growth` | issue | memory |
| `M7` | `MEM007-deferred-notice-queue-unbounded` | issue | memory |
| `M8` | `MEM008-detached-async-worker-thread` | issue | memory |
| `M9` | `MEM009-read-material-no-size-cap` | issue | memory |
| `M10` | `MEM010-fetch-diagnostic-cap-growth` | issue | memory |
| `M11` | `MEM011-page-request-old-page-coexist` | issue | memory |
| `M12` | `MEM012-positioned-row-double-clone` | issue | memory |
| `M13` | `MEM013-accept-loop-joinset-retention` | issue | memory |
| `M14` | `MEM014-preauth-tcp-connection-cap` | issue | memory |
| `G3-2` | `MEM015-release-cursor-keeps-page` | grooming | memory |
| `G3-3` | `MEM016-stmt-free-teardown-cursor-leak` | grooming | memory |
| `G3-4` | `MEM017-disconnect-frees-statements-contract` | grooming | memory |
| `G3-X1` | `MEM018-connection-release-leak` | grooming | memory |
| `DEF-2026-12-01-sql-close-and-sqlclosecursor-do-not-rele` | `MEM019-sql-close-and-sqlclosecursor-do-not-rele` | def | memory |
| `DEF-2026-12-07-the-sidecar-static-snapshot-is-not-relea` | `MEM020-the-sidecar-static-snapshot-is-not-relea` | def | memory |
| `DEF-2026-12-11-c-listener-setup-leaks-tls-material-when` | `MEM021-c-listener-setup-leaks-tls-material-when` | def | memory |
| `DEF-2026-12-16-sample-cursors-retain-the-whole-result-n` | `MEM022-sample-cursors-retain-the-whole-result-n` | def | memory |
| `P16` | `PRF016-bound-fetch-diagsink-per-row` | issue | performance |
| `P17` | `PRF017-guid-render-per-byte-alloc` | issue | performance |
| `P18` | `PRF018-capabilities-snapshot-clone` | issue | performance |
| `P19` | `PRF019-cell-copy-page-app-buffer` | issue | performance |
| `P20` | `PRF020-static-cursor-redundant-page` | issue | performance |
| `P21` | `PRF021-static-cursor-row-double-clone` | issue | performance |
| `P22` | `PRF022-request-size-measured-twice` | issue | performance |
| `P23` | `PRF023-reference-samples-two-row-pages` | issue | performance |
| `P24` | `PRF024-rust-sample-page-clone` | issue | performance |
| `P25` | `PRF025-server-blocking-pool-calls` | issue | performance |
| `G2-3` | `PRF026-fetch-getdata-per-call-cost` | grooming | performance |
| `DEF-2026-12-24-perf-mock-dm-baseline-stale` | `PRF027-perf-mock-dm-baseline-stale` | def | performance |
| `S1` | `SEC001-dismissed-alert-classifier-gap` | issue | security |
| `S5` | `SEC005-cargo-deny-missing-bans` | issue | security |
| `S6` | `SEC006-device-code-uri-scheme-check` | issue | security |
| `S7` | `SEC007-launch-path-parent-folder-trust` | issue | security |
| `S8` | `SEC008-fuzz-target-list-sql-normalize` | issue | security |
| `S9` | `SEC009-detached-deps-no-vuln-scan` | issue | security |
| `S10` | `SEC010-deadline-exceeded-ipc-protocol` | issue | security |
| `S11` | `SEC011-setup-provider-exe-trust` | issue | security |
| `S12` | `SEC012-reserved-name-id-token` | issue | security |
| `S13` | `SEC013-read-material-file-size-cap` | issue | security |
| `S14` | `SEC014-dependabot-auto-merge-review` | issue | security |
| `G6-5` | `SEC015-secrets-non-zeroized-buffers` | grooming | security |
| `G6-9` | `SEC016-auth-decode-cap-tls-order` | grooming | security |
| `G6-16` | `SEC017-ansi-double-decode-surrogate` | grooming | security |
| `G6-19` | `SEC018-env-var-seams-in-release` | grooming | security |
| `DEF-2026-12-07-cancel-during-connect-for-interactive-co` | `SEC019-cancel-during-connect-for-interactive-co` | def | security |
| `DEF-2026-12-07-claude-rules-wire-protocol-md-does-not-n` | `SEC020-claude-rules-wire-protocol-md-does-not-n` | def | security |
| `DEF-2026-12-07-data-source-authorization-policy-and-aud` | `SEC021-data-source-authorization-policy-and-aud` | def | security |
| `DEF-2026-12-07-mid-session-oauth2-token-refresh-is-not` | `SEC022-mid-session-oauth2-token-refresh-is-not` | def | security |
| `DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr` | `SEC023-oauth2-grants-beyond-code-pkce-client-cr` | def | security |
| `DEF-2026-12-07-oauth2-http-proxy-and-custom-ca-configur` | `SEC024-oauth2-http-proxy-and-custom-ca-configur` | def | security |
| `DEF-2026-12-07-oidc-discovery-metadata-ttl` | `SEC025-oidc-discovery-metadata-ttl` | def | security |
| `DEF-2026-12-07-the-auth-sentinel-test-cannot-assert-the` | `SEC026-the-auth-sentinel-test-cannot-assert-the` | def | security |
| `DEF-2026-12-07-the-oauth2-token-cache-is-in-memory-only` | `SEC027-the-oauth2-token-cache-is-in-memory-only` | def | security |
| `DEF-2026-12-07-vendor-oauth2-presets-are-not-built-into` | `SEC028-vendor-oauth2-presets-are-not-built-into` | def | security |
| `DEF-2026-12-07-windows-integrated-and-certificate-data` | `SEC029-windows-integrated-and-certificate-data` | def | security |
| `DEF-2026-12-08-custom-scheme-oauth2-redirect-uris-are-d` | `SEC030-custom-scheme-oauth2-redirect-uris-are-d` | def | security |
| `DEF-2026-12-08-encrypted-client-secrets-and-protected-c` | `SEC031-encrypted-client-secrets-and-protected-c` | def | security |
| `DEF-2026-12-08-the-mock-oidc-server-is-an-in-process-tr` | `SEC032-the-mock-oidc-server-is-an-in-process-tr` | def | security |
| `DEF-2026-12-09-cancel-during-connect-contract-frozen-im` | `SEC033-cancel-during-connect-contract-frozen-im` | def | security |
| `DEF-2026-12-09-device-authorization-grant-contract-froz` | `SEC034-device-authorization-grant-contract-froz` | def | security |
| `DEF-2026-12-09-oauth2-ca-and-proxy-contract-frozen` | `SEC035-oauth2-ca-and-proxy-contract-frozen` | def | security |
| `DEF-2026-12-09-oauth2-proxy-contract-frozen-implementat` | `SEC036-oauth2-proxy-contract-frozen-implementat` | def | security |
| `DEF-2026-12-09-sidecar-driven-oauth2-discovery` | `SEC037-sidecar-driven-oauth2-discovery` | def | security |
| `DEF-2026-12-09-sidecar-supplied-oauth2-token-response-f` | `SEC038-sidecar-supplied-oauth2-token-response-f` | def | security |
| `DEF-2026-12-10-auth-config-deadline-reports-hyt00-froze` | `SEC039-auth-config-deadline-reports-hyt00-froze` | def | security |
| `DEF-2026-12-10-auth-sentinel-stderr-assertions-lack-a-h` | `SEC040-auth-sentinel-stderr-assertions-lack-a-h` | def | security |
| `DEF-2026-12-15-conversion-error-messages-echo-the-bound` | `SEC041-conversion-error-messages-echo-the-bound` | def | security |
| `DEF-2026-12-17-launch-executable-signature-pin` | `SEC042-launch-executable-signature-pin` | def | security |
| `DEF-2026-12-17-secrets-auth-hardening-accepted-limitati` | `SEC043-secrets-auth-hardening-accepted-limitati` | def | security |
| `DEF-2026-12-17-sidecar-authoritative-oauth2-provider-co` | `SEC044-sidecar-authoritative-oauth2-provider-co` | def | security |
| `DEF-2026-12-18-oauth-token-buffers` | `SEC045-oauth-token-buffers` | def | security |
| `DEF-2026-12-24-browse-connect-pwd-residual` | `SEC046-browse-connect-pwd-residual` | def | security |
| `DEF-2026-12-24-tonic-bearer-metadata-zeroize` | `SEC047-tonic-bearer-metadata-zeroize` | def | security |
| `DEF-2026-12-30-nuget-maven-dependency-scan-gap` | `SEC048-nuget-maven-dependency-scan-gap` | def | security |
| `Q1` | `TST001-deadline-test-elapsed-bounds` | issue | testing |
| `Q2` | `TST002-wait-upper-bound-assertions` | issue | testing |
| `Q3` | `TST003-fixed-sleep-synchronization` | issue | testing |
| `Q4` | `TST004-idle-close-negative-windows` | issue | testing |
| `Q5` | `TST005-pending-replay-asserts-is-err` | issue | testing |
| `Q6` | `TST006-perf-tests-no-ci-runner` | issue | testing |
| `Q7` | `TST007-perf-tests-ignored-never-run` | issue | testing |
| `Q8` | `TST008-test-root-drop-error-discarded` | issue | testing |
| `Q9` | `TST009-harness-doc-one-test-claim` | issue | testing |
| `Q10` | `TST010-oauth-test-env-not-restored` | issue | testing |
| `Q11` | `TST011-replay-scenarios-no-timeout` | issue | testing |
| `Q12` | `TST012-fixture-freeze-prbase-missing-ci` | issue | testing |
| `Q13` | `TST013-hermetic-script-tests-missing-ci` | issue | testing |
| `Q14` | `TST014-registry-lock-count-proof-missing` | issue | testing |
| `Q15` | `TST015-dm-proxy-no-tests` | issue | testing |
| `FL1` | `TST016-launch-echoed-material-timeout` | issue | testing |
| `FL2` | `TST017-dm-truncated-transport-endpoint` | issue | testing |
| `FL3` | `TST018-cancel-during-exec-direct-timeout` | issue | testing |
| `G7-16` | `TST019-process-global-test-state` | grooming | testing |
| `DEF-2026-12-01-query-tier-and-csv-backend-are-the-next` | `TST020-query-tier-and-csv-backend-are-the-next` | def | testing |
| `DEF-2026-12-02-array-binding-is-not-captured` | `TST021-array-binding-is-not-captured` | def | testing |
| `DEF-2026-12-02-directquery-trace-and-fixture-are-not-ca` | `TST022-directquery-trace-and-fixture-are-not-ca` | def | testing |
| `DEF-2026-12-02-disconnect-with-live-desc-can-crash-a-fu` | `TST023-disconnect-with-live-desc-can-crash-a-fu` | def | testing |
| `DEF-2026-12-02-malformed-typed-cells-have-no-transport` | `TST024-malformed-typed-cells-have-no-transport` | def | testing |
| `DEF-2026-12-02-no-sql-server-capture-for-the-phase-3-fu` | `TST025-no-sql-server-capture-for-the-phase-3-fu` | def | testing |
| `DEF-2026-12-02-null-numericattributeptr-and-a-negative` | `TST026-null-numericattributeptr-and-a-negative` | def | testing |
| `DEF-2026-12-02-null-output-pointers-and-a-negative-buff` | `TST027-null-output-pointers-and-a-negative-buff` | def | testing |
| `DEF-2026-12-02-parameter-markers-are-captured-bind-exec` | `TST028-parameter-markers-are-captured-bind-exec` | def | testing |
| `DEF-2026-12-02-power-bi-import-trace-pins-the-phase-4-5` | `TST029-power-bi-import-trace-pins-the-phase-4-5` | def | testing |
| `DEF-2026-12-02-query-tier-has-a-temporary-timestamp-tol` | `TST030-query-tier-has-a-temporary-timestamp-tol` | def | testing |
| `DEF-2026-12-02-sqlbindcol-before-execute-and-the-ard-fi` | `TST031-sqlbindcol-before-execute-and-the-ard-fi` | def | testing |
| `DEF-2026-12-02-sqlcolattribute-for-an-unnamed-expressio` | `TST032-sqlcolattribute-for-an-unnamed-expressio` | def | testing |
| `DEF-2026-12-03-no-cross-implementation-scenario-binds-a` | `TST033-no-cross-implementation-scenario-binds-a` | def | testing |
| `DEF-2026-12-03-parameter-conversion-covers-a-subset-of` | `TST034-parameter-conversion-covers-a-subset-of` | def | testing |
| `DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is` | `TST035-multibyte-ansi-cursor-name-truncation-is` | def | testing |
| `DEF-2026-12-05-unknown-non-null-descriptor-handles-cann` | `TST036-unknown-non-null-descriptor-handles-cann` | def | testing |
| `DEF-2026-12-06-sqlsetdescrec-subtype-bookmark-records-a` | `TST037-sqlsetdescrec-subtype-bookmark-records-a` | def | testing |
| `DEF-2026-12-07-conformance-test-files-still-mutate-the` | `TST038-conformance-test-files-still-mutate-the` | def | testing |
| `DEF-2026-12-07-sibling-catalog-tests-keep-unbounded-fet` | `TST039-sibling-catalog-tests-keep-unbounded-fet` | def | testing |
| `DEF-2026-12-08-sqlextendedfetch-per-row-warning-status` | `TST040-sqlextendedfetch-per-row-warning-status` | def | testing |
| `DEF-2026-12-08-supports-static-cursor-false-has-no-capt` | `TST041-supports-static-cursor-false-has-no-capt` | def | testing |
| `DEF-2026-12-09-dropped-channel-fails-fast-can-observe-a` | `TST042-dropped-channel-fails-fast-can-observe-a` | def | testing |
| `DEF-2026-12-13-no-captured-query-fixture-exercises-the` | `TST043-no-captured-query-fixture-exercises-the` | def | testing |
| `DEF-2026-12-14-scalar-edge-values-adapted-to-the-sql-se` | `TST044-scalar-edge-values-adapted-to-the-sql-se` | def | testing |
| `DEF-2026-12-15-bound-value-execute-captures-need-mock-s` | `TST045-bound-value-execute-captures-need-mock-s` | def | testing |
| `DEF-2026-12-16-no-200-kb-longvarchar-query-case-for-the` | `TST046-no-200-kb-longvarchar-query-case-for-the` | def | testing |
| `DEF-2026-12-16-part-5-page-retention-has-no-sdk-conform` | `TST047-part-5-page-retention-has-no-sdk-conform` | def | testing |
| `DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt` | `TST048-end-to-end-30x-no-resend-over-a-real-htt` | def | testing |
| `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type` | `TST049-longvarchar-200kb-capture-uses-text-type` | def | testing |
| `DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests` | `TST050-sqlsetpos-follow-up-refresh-failure-tests` | def | testing |
| `DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation` | `TST051-sqlnumparams-bracketed-identifier-capture-deviation` | def | testing |
| `W7` | `WFL007-event-log-doc-producer-drift` | issue | workflow |
| `W9` | `WFL009-apply-record-stale-anchors` | issue | workflow |
| `W11` | `WFL011-missing-reviewer-hooks-docs` | issue | workflow |
| `W12` | `WFL012-conflict-repair-raw-task-json` | issue | workflow |
| `W13` | `WFL013-triage-gate-plan-claude-md` | issue | workflow |
| `W14` | `WFL014-pr-followup-denied-tools-gaps` | issue | workflow |
| `W15` | `WFL015-wait-for-checks-no-rerun` | issue | workflow |
| `W16` | `WFL016-task-display-state-settled` | issue | workflow |
| `W17` | `WFL017-event-log-fields-missing` | issue | workflow |
| `W18` | `WFL018-log-line-stage-padding` | issue | workflow |
| `W19` | `WFL019-reviewer-tree-operator-fixed` | issue | workflow |
| `W20` | `WFL020-architect-followup-recovery-drift` | issue | workflow |
| `W21` | `WFL021-queue-lanes-stale-staging-text` | issue | workflow |
| `W22` | `WFL022-triage-fix-refusal-codeql-policy` | issue | workflow |
| `W23` | `WFL023-unapplied-agent-change-drafts` | issue | workflow |
| `W25` | `WFL025-second-family-risky-path-gaps` | issue | workflow |
| `W26` | `WFL026-codeowners-queue-runner-glob` | issue | workflow |
| `W27` | `WFL027-contributing-lane-worktree-advice` | issue | workflow |
| `W28` | `WFL028-claude-md-clippy-exclude-perf` | issue | workflow |
| `W29` | `WFL029-pr-template-deferred-md-stale` | issue | workflow |
| `W30` | `WFL030-reviewer-tree-status-unchecked` | issue | workflow |
| `W31` | `WFL031-crates-outside-workspace-lints` | issue | workflow |
| `W32` | `WFL032-early-pr-conflict-detection` | issue | workflow |
| `W33` | `WFL033-queue-monitor-repair-gaps` | issue | workflow |
| `W34` | `WFL034-delivery-guard-catchup-merges` | issue | workflow |
| `W35` | `WFL035-queue-monitor-repair-lock` | issue | workflow |
| `W36` | `WFL036-dirty-repair-refusal-hides-paths` | issue | workflow |
| `W37` | `WFL037-refill-operator-strategy-channel` | issue | workflow |
| `W38` | `WFL038-handoff-gate-speed-tiers` | issue | workflow |
| `W39` | `WFL039-parallel-gate-timing-flakes` | issue | workflow |
| `W40` | `WFL040-monitor-poll-and-dashboard-bind` | issue | workflow |
| `W41` | `WFL041-delivery-crash-triage-traps` | issue | workflow |
| `W42` | `WFL042-reviewed-without-implemented-checkpoint` | issue | workflow |
| `W43` | `WFL043-doc-consistency-rust-tests` | issue | workflow |
| `DOC-2027-01-01-second-family-reviewer` | `WFL044-second-family-reviewer` | issue | workflow |
| `G1` | `WFL045-stale-def-perf-mock-baseline` | grooming | workflow |
| `G2` | `WFL046-stale-def-longvarchar-capture` | grooming | workflow |
| `G3` | `WFL047-stale-def-perf-ci-stage2` | grooming | workflow |
| `G4` | `WFL048-stale-def-browse-connect-pwd` | grooming | workflow |
| `G7-1` | `WFL049-self-review-auto-merge` | grooming | workflow |
| `G7-3` | `WFL050-fixture-freeze-main-delivery` | grooming | workflow |
| `G7-6` | `WFL051-one-function-per-pr-bundles` | grooming | workflow |
| `G7-7` | `WFL052-lint-guardrails-crate-opt-in` | grooming | workflow |
| `G7-12` | `WFL053-primary-checkout-guard-gaps` | grooming | workflow |
| `G7-13` | `WFL054-permission-deny-prefix-broad-allow` | grooming | workflow |
| `G7-17` | `WFL055-no-fast-feedback-turn-budgets` | grooming | workflow |
| `G7-22` | `WFL056-readonly-roles-write-shells` | grooming | workflow |
| `G7-23` | `WFL057-no-server-side-rulebook-protection` | grooming | workflow |
| `DEF-2026-12-04-dsn-level-odbc-ini-overrides-are-deferre` | `WFL058-dsn-level-odbc-ini-overrides-are-deferre` | def | workflow |
| `DEF-2026-12-04-im002-im001-for-a-bad-driver-entry-are-d` | `WFL059-im002-im001-for-a-bad-driver-entry-are-d` | def | workflow |
| `DEF-2026-12-05-configdriver-file-dsns-and-save-password` | `WFL060-configdriver-file-dsns-and-save-password` | def | workflow |
| `DEF-2026-12-05-database-schema-enumeration-needs-a-wire` | `WFL061-database-schema-enumeration-needs-a-wire` | def | workflow |
| `DEF-2026-12-06-agent-files-do-not-carry-the-lane-and-ch` | `WFL062-agent-files-do-not-carry-the-lane-and-ch` | def | workflow |
| `DEF-2026-12-06-checkpoint-has-no-notes-option-for-the-a` | `WFL063-checkpoint-has-no-notes-option-for-the-a` | def | workflow |
| `DEF-2026-12-06-claude-agents-task-coder-md-does-not-nam` | `WFL064-claude-agents-task-coder-md-does-not-nam` | def | workflow |
| `DEF-2026-12-06-claude-rules-odbc-behavior-md-is-stale-a` | `WFL065-claude-rules-odbc-behavior-md-is-stale-a` | def | workflow |
| `DEF-2026-12-06-configdsn-add-dialog-reference-says-the` | `WFL066-configdsn-add-dialog-reference-says-the` | def | workflow |
| `DEF-2026-12-06-direct-ffi-and-conformance-connect-tests` | `WFL067-direct-ffi-and-conformance-connect-tests` | def | workflow |
| `DEF-2026-12-06-dsn-names-accept-characters-sqlvaliddsn` | `WFL068-dsn-names-accept-characters-sqlvaliddsn` | def | workflow |
| `DEF-2026-12-06-engine-run-does-not-assert-the-hwnd-hand` | `WFL069-engine-run-does-not-assert-the-hwnd-hand` | def | workflow |
| `DEF-2026-12-06-explicit-driver-with-dsn-reference-says` | `WFL070-explicit-driver-with-dsn-reference-says` | def | workflow |
| `DEF-2026-12-06-non-null-hwnd-confirmation-and-the-gener` | `WFL071-non-null-hwnd-confirmation-and-the-gener` | def | workflow |
| `DEF-2026-12-06-prompt-with-a-null-hwnd-capture-hy024-vs` | `WFL072-prompt-with-a-null-hwnd-capture-hy024-vs` | def | workflow |
| `DEF-2026-12-06-queue-next-does-not-pass-a-lane` | `WFL073-queue-next-does-not-pass-a-lane` | def | workflow |
| `DEF-2026-12-06-sqlwritedsntoini-default-dsn-special-cas` | `WFL074-sqlwritedsntoini-default-dsn-special-cas` | def | workflow |
| `DEF-2026-12-06-the-architect-and-planner-agent-files-do` | `WFL075-the-architect-and-planner-agent-files-do` | def | workflow |
| `DEF-2026-12-06-the-dm-path-for-a-config-failure-diagnos` | `WFL076-the-dm-path-for-a-config-failure-diagnos` | def | workflow |
| `DEF-2026-12-06-two-connection-string-quote-value-implem` | `WFL077-two-connection-string-quote-value-implem` | def | workflow |
| `DEF-2026-12-07-a-schema-valid-secret-enum-renders-as-an` | `WFL078-a-schema-valid-secret-enum-renders-as-an` | def | workflow |
| `DEF-2026-12-07-claude-rules-wire-protocol-md-treats-dea` | `WFL079-claude-rules-wire-protocol-md-treats-dea` | def | workflow |
| `DEF-2026-12-07-es-number-still-permits-pasted-non-digit` | `WFL080-es-number-still-permits-pasted-non-digit` | def | workflow |
| `DEF-2026-12-07-setup-dialog-test-button-and-the-opt-in` | `WFL081-setup-dialog-test-button-and-the-opt-in` | def | workflow |
| `DEF-2026-12-07-sqlpostinstallererror-learn-page-says-re` | `WFL082-sqlpostinstallererror-learn-page-says-re` | def | workflow |
| `DEF-2026-12-07-the-git-ignored-code-map-predates-the-tr` | `WFL083-the-git-ignored-code-map-predates-the-tr` | def | workflow |
| `DEF-2026-12-07-the-git-ignored-code-map-s-adr-index-omi` | `WFL084-the-git-ignored-code-map-s-adr-index-omi` | def | workflow |
| `DEF-2026-12-08-configdsn-name-field-rules-beyond-the-ad` | `WFL085-configdsn-name-field-rules-beyond-the-ad` | def | workflow |
| `DEF-2026-12-08-two-dsn-seeding-fixture-structs-restore` | `WFL086-two-dsn-seeding-fixture-structs-restore` | def | workflow |
| `DEF-2026-12-09-repair-replay-can-force-push-over-a-remo` | `WFL087-repair-replay-can-force-push-over-a-remo` | def | workflow |
| `DEF-2026-12-09-the-background-shell-memory-reaper-kills` | `WFL088-the-background-shell-memory-reaper-kills` | def | workflow |
| `DEF-2026-12-10-first-run-ci-failure-history-has-no-open` | `WFL089-first-run-ci-failure-history-has-no-open` | def | workflow |
| `DEF-2026-12-10-reviewer-and-architect-agent-files-still` | `WFL090-reviewer-and-architect-agent-files-still` | def | workflow |
| `DEF-2026-12-10-rust-codeql-workflow-is-manual-only-and` | `WFL091-rust-codeql-workflow-is-manual-only-and` | def | workflow |
| `DEF-2026-12-10-security-reviewer-checklist-is-not-wired` | `WFL092-security-reviewer-checklist-is-not-wired` | def | workflow |
| `DEF-2026-12-11-savefile-secret-omission-is-decided-but` | `WFL093-savefile-secret-omission-is-decided-but` | def | workflow |
| `DEF-2026-12-12-queue-proposer-rename-and-claude-caller` | `WFL094-queue-proposer-rename-and-claude-caller` | def | workflow |
| `DEF-2026-12-16-openrouter-model-presets-for-the-review` | `WFL095-openrouter-model-presets-for-the-review` | def | workflow |
| `DEF-2026-12-16-test-flex-odbc-server-cancel-metric-asse` | `WFL096-test-flex-odbc-server-cancel-metric-asse` | def | workflow |
| `DEF-2026-12-16-test-flex-odbc-stalls-in-spawn-child-pro` | `WFL097-test-flex-odbc-stalls-in-spawn-child-pro` | def | workflow |
| `DEF-2026-12-18-gitattributes-normalize` | `WFL098-gitattributes-normalize` | def | workflow |
| `DEF-2026-12-20-dev-bundle-test-script-no-selftest` | `WFL099-dev-bundle-test-script-no-selftest` | def | workflow |
| `DEF-2026-12-21-queue-runner-hardening-spec-freeze-prefix` | `WFL100-queue-runner-hardening-spec-freeze-prefix` | def | workflow |
| `DEF-2026-12-26-token-opt-compaction-window` | `WFL101-token-opt-compaction-window` | def | workflow |
| `DEF-2026-12-26-token-opt-per-invocation-reasoning` | `WFL102-token-opt-per-invocation-reasoning` | def | workflow |
| `DEF-2026-12-26-token-opt-soft-maxturns` | `WFL103-token-opt-soft-maxturns` | def | workflow |
| `DEF-2026-12-26-token-opt-usage-open-questions` | `WFL104-token-opt-usage-open-questions` | def | workflow |
| `V1` | `WIR001-apikey-location-reserved-field` | issue | wire |
| `V2` | `WIR002-sdk-reply-shape-omissions` | issue | wire |
| `V3` | `WIR003-cancel-not-in-flight-contract` | issue | wire |
| `V4` | `WIR004-sdk-one-data-request-busy` | issue | wire |
| `V5` | `WIR005-router-unhandled-request-default` | issue | wire |
| `V6` | `WIR006-wire-protocol-doc-omissions` | issue | wire |
| `V7` | `WIR007-wire-results-doc-drift` | issue | wire |
| `V8` | `WIR008-wire-capabilities-auth-drift` | issue | wire |
| `V9` | `WIR009-sql-position-wire-contradiction` | issue | wire |
| `V10` | `WIR010-live-cursors-field-collision` | issue | wire |
| `V11` | `WIR011-samples-ignore-max-bytes` | issue | wire |
| `G9` | `WIR012-wire-capabilities-rule-drift` | grooming | wire |
| `DEF-2026-12-01-operationresponse-cannot-represent-sql-n` | `WIR013-operationresponse-cannot-represent-sql-n` | def | wire |
| `DEF-2026-12-02-bound-parameter-values-are-not-sent-at-e` | `WIR014-bound-parameter-values-are-not-sent-at-e` | def | wire |
| `DEF-2026-12-02-sql-nullable-unknown-is-not-representabl` | `WIR015-sql-nullable-unknown-is-not-representabl` | def | wire |
| `DEF-2026-12-02-sqlrowcount-for-searched-dml-needs-the-r` | `WIR016-sqlrowcount-for-searched-dml-needs-the-r` | def | wire |
| `DEF-2026-12-08-prepared-searched-dml-under-set-nocount` | `WIR017-prepared-searched-dml-under-set-nocount` | def | wire |
| `DEF-2026-12-15-sidecar-hello-capability-advertisement-f` | `WIR018-sidecar-hello-capability-advertisement-f` | def | wire |
| `DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d` | `WIR019-sql-txn-capable-stays-at-the-reference-d` | def | wire |
| `DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s` | `WIR020-sqlgettypeinfo-is-host-only-a-backend-s` | def | wire |

## Audit ledger findings

| Ledger | Old ID | New ID |
|---|---|---|
| architecture | `F1` | `ARC001` |
| architecture | `F2` | `ARC002` |
| architecture | `F3` | `ARC003` |
| architecture | `F4` | `ARC004` |
| architecture | `F5` | `ARC005` |
| architecture | `F6` | `ARC006` |
| architecture | `F7` | `ARC007` |
| architecture | `F8` | `ARC008` |
| architecture | `F9` | `ARC009` |
| architecture | `F10` | `ARC010` |
| architecture | `F11` | `ARC011` |
| architecture | `F12` | `ARC012` |
| architecture | `F13` | `ARC013` |
| architecture | `F14` | `ARC014` |
| architecture | `F15` | `ARC015` |
| architecture | `F16` | `ARC016` |
| architecture | `F17` | `ARC017` |
| architecture | `F18` | `ARC018` |
| architecture | `F19` | `ARC019` |
| architecture | `F20` | `ARC020` |
| architecture | `F21` | `ARC021` |
| architecture | `F22` | `ARC022` |
| architecture | `F23` | `ARC023` |
| architecture | `F24` | `ARC024` |
| architecture | `F25` | `ARC025` |
| architecture | `F26` | `ARC026` |
| architecture | `F27` | `ARC027` |
| architecture | `F28` | `ARC028` |
| architecture | `F29` | `ARC029` |
| architecture | `F30` | `ARC030` |
| architecture | `F31` | `ARC031` |
| architecture | `F32` | `ARC032` |
| architecture | `F33` | `ARC033` |
| architecture | `F34` | `ARC034` |
| architecture | `G1-1` | `ARC035` |
| architecture | `G1-X2` | `ARC036` |
| architecture | `G8-30` | `ARC038` |
| architecture | `G1-2` | `ARC045` |
| architecture | `G1-3` | `ARC046` |
| architecture | `G1-4` | `ARC047` |
| architecture | `G1-5` | `ARC048` |
| architecture | `G1-6` | `ARC049` |
| architecture | `G1-7` | `ARC050` |
| architecture | `G1-8` | `ARC051` |
| architecture | `G1-9` | `ARC052` |
| architecture | `G1-10` | `ARC053` |
| architecture | `G1-11` | `ARC054` |
| architecture | `G1-X1` | `ARC055` |
| architecture | `G8-1` | `ARC056` |
| architecture | `G8-2` | `ARC057` |
| architecture | `G8-3` | `ARC058` |
| architecture | `G8-4` | `ARC059` |
| architecture | `G8-5` | `ARC060` |
| architecture | `G8-6` | `ARC061` |
| architecture | `G8-8` | `ARC062` |
| architecture | `G8-9` | `ARC063` |
| architecture | `G8-10` | `ARC064` |
| architecture | `G8-11` | `ARC065` |
| architecture | `G8-12` | `ARC066` |
| architecture | `G8-13` | `ARC067` |
| architecture | `G8-14` | `ARC068` |
| architecture | `G8-15` | `ARC069` |
| architecture | `G8-16` | `ARC070` |
| architecture | `G8-17` | `ARC071` |
| architecture | `G8-18` | `ARC072` |
| architecture | `G8-19` | `ARC073` |
| architecture | `G8-20` | `ARC074` |
| architecture | `G8-21` | `ARC075` |
| architecture | `G8-22` | `ARC076` |
| architecture | `G8-23` | `ARC077` |
| architecture | `G8-24` | `ARC078` |
| architecture | `G8-25` | `ARC079` |
| architecture | `G8-26` | `ARC080` |
| architecture | `G8-27` | `ARC081` |
| architecture | `G8-28` | `ARC082` |
| architecture | `G8-29` | `ARC083` |
| architecture | `G8-31` | `ARC084` |
| architecture | `G8-32` | `ARC085` |
| architecture | `G8-33` | `ARC086` |
| architecture | `G8-7` | `DP021` |
| ci | `CI1` | `CI001` |
| ci | `CI2` | `CI002` |
| ci | `CI3` | `CI003` |
| ci | `CI4` | `CI004` |
| ci | `CI5` | `CI005` |
| ci | `CI6` | `CI006` |
| ci | `CI7` | `CI007` |
| ci | `CI8` | `CI008` |
| ci | `CI9` | `CI009` |
| ci | `CI10` | `CI010` |
| ci | `CI11` | `CI011` |
| compliance | `C4-1` | `CMP001` |
| compliance | `C4-2` | `CMP002` |
| compliance | `C4-3` | `CMP003` |
| compliance | `C4-4` | `CMP004` |
| compliance | `C4-5` | `CMP005` |
| compliance | `C4-6` | `CMP006` |
| compliance | `C4-7` | `CMP007` |
| compliance | `C4-8` | `CMP008` |
| compliance | `C4-9` | `CMP009` |
| compliance | `C4-10` | `CMP010` |
| compliance | `C4-11` | `CMP011` |
| compliance | `C4-12` | `CMP012` |
| compliance | `C4-13` | `CMP013` |
| compliance | `C4-14` | `CMP014` |
| compliance | `C4-15` | `CMP015` |
| compliance | `C4-16` | `CMP016` |
| compliance | `C4-17` | `CMP017` |
| compliance | `C4-18` | `CMP018` |
| compliance | `C4-19` | `CMP019` |
| compliance | `C4-20` | `CMP020` |
| compliance | `C4-21` | `CMP021` |
| compliance | `C4-22` | `CMP022` |
| compliance | `C4-23` | `CMP023` |
| compliance | `C4-24` | `CMP024` |
| compliance | `C5` | `CMP025` |
| compliance | `C6` | `CMP026` |
| compliance | `C7` | `CMP027` |
| compliance | `C8` | `CMP028` |
| compliance | `C9` | `CMP029` |
| compliance | `C10` | `CMP030` |
| compliance | `C11` | `CMP031` |
| compliance | `C12` | `CMP032` |
| compliance | `C13` | `CMP033` |
| concurrency | `T1` | `CON001` |
| concurrency | `T2` | `CON002` |
| concurrency | `T3` | `CON003` |
| concurrency | `T4` | `CON004` |
| concurrency | `T5` | `CON005` |
| concurrency | `T6` | `CON006` |
| concurrency | `T7` | `CON007` |
| concurrency | `T8` | `CON008` |
| concurrency | `T9` | `CON009` |
| concurrency | `T10` | `CON010` |
| design-patterns | `DP1` | `DP001` |
| design-patterns | `DP2` | `DP002` |
| design-patterns | `DP3` | `DP003` |
| design-patterns | `DP4` | `DP004` |
| design-patterns | `DP5` | `DP005` |
| design-patterns | `DP6` | `DP006` |
| design-patterns | `DP7` | `DP007` |
| design-patterns | `DP8` | `DP008` |
| design-patterns | `DP9` | `DP009` |
| design-patterns | `DP10` | `DP010` |
| design-patterns | `DP11` | `DP011` |
| design-patterns | `DP12` | `DP012` |
| design-patterns | `DP13` | `DP013` |
| design-patterns | `DP14` | `DP014` |
| design-patterns | `DP15` | `DP015` |
| design-patterns | `DP16` | `DP016` |
| design-patterns | `DP17` | `DP017` |
| design-patterns | `DP18` | `DP018` |
| design-patterns | `DP19` | `DP019` |
| documentation | `D1` | `DOC001` |
| documentation | `D2` | `DOC002` |
| documentation | `D3` | `DOC003` |
| documentation | `D4` | `DOC004` |
| documentation | `D5` | `DOC005` |
| documentation | `D6` | `DOC006` |
| documentation | `D7` | `DOC007` |
| documentation | `D8` | `DOC008` |
| documentation | `D9` | `DOC009` |
| documentation | `D10` | `DOC010` |
| documentation | `D11` | `DOC011` |
| documentation | `D12` | `DOC012` |
| documentation | `D13` | `DOC013` |
| documentation | `D14` | `DOC014` |
| documentation | `D15` | `DOC015` |
| documentation | `D16` | `DOC016` |
| documentation | `D17` | `DOC017` |
| documentation | `D18` | `DOC018` |
| documentation | `D19` | `DOC019` |
| documentation | `D20` | `DOC020` |
| documentation | `D21` | `DOC021` |
| documentation | `D22` | `DOC022` |
| documentation | `D23` | `DOC023` |
| documentation | `D24` | `DOC024` |
| documentation | `D25` | `DOC025` |
| documentation | `D26` | `DOC026` |
| documentation | `D27` | `DOC027` |
| documentation | `D28` | `DOC028` |
| documentation | `D29` | `DOC029` |
| documentation | `D30` | `DOC030` |
| documentation | `D31` | `DOC031` |
| documentation | `D32` | `DOC032` |
| documentation | `D33` | `DOC033` |
| documentation | `D34` | `DOC034` |
| documentation | `D35` | `DOC035` |
| documentation | `D36` | `DOC036` |
| documentation | `D37` | `DOC037` |
| documentation | `D38` | `DOC038` |
| documentation | `D39` | `DOC039` |
| documentation | `D40` | `DOC040` |
| documentation | `D41` | `DOC041` |
| documentation | `D42` | `DOC042` |
| documentation | `D43` | `DOC043` |
| documentation | `D44` | `DOC044` |
| documentation | `D45` | `DOC045` |
| documentation | `D46` | `DOC046` |
| documentation | `D47` | `DOC047` |
| documentation | `D48` | `DOC048` |
| documentation | `D49` | `DOC049` |
| documentation | `D50` | `DOC050` |
| documentation | `D51` | `DOC051` |
| documentation | `D52` | `DOC052` |
| documentation | `D53` | `DOC053` |
| documentation | `D54` | `DOC054` |
| documentation | `D55` | `DOC055` |
| documentation | `D56` | `DOC056` |
| documentation | `D57` | `DOC057` |
| documentation | `D58` | `DOC058` |
| documentation | `D59` | `DOC059` |
| documentation | `D60` | `DOC060` |
| documentation | `D61` | `DOC061` |
| documentation | `D62` | `DOC062` |
| documentation | `D63` | `DOC063` |
| documentation | `D64` | `DOC064` |
| documentation | `D65` | `DOC065` |
| documentation | `D66` | `DOC066` |
| documentation | `D67` | `DOC067` |
| documentation | `D68` | `DOC068` |
| documentation | `D69` | `DOC069` |
| documentation | `D70` | `DOC070` |
| documentation | `D71` | `DOC071` |
| documentation | `D72` | `DOC072` |
| documentation | `D73` | `DOC073` |
| documentation | `D74` | `DOC074` |
| documentation | `D75` | `DOC075` |
| documentation | `D76` | `DOC076` |
| documentation | `D77` | `DOC077` |
| documentation | `D78` | `DOC078` |
| documentation | `D79` | `DOC079` |
| documentation | `D80` | `DOC080` |
| documentation | `D81` | `DOC081` |
| documentation | `D82` | `DOC082` |
| documentation | `D83` | `DOC083` |
| documentation | `D84` | `DOC084` |
| documentation | `D85` | `DOC085` |
| documentation | `D86` | `DOC086` |
| documentation | `D87` | `DOC087` |
| documentation | `D88` | `DOC088` |
| documentation | `D89` | `DOC089` |
| documentation | `D90` | `DOC090` |
| documentation | `D91` | `DOC091` |
| documentation | `D92` | `DOC092` |
| documentation | `D93` | `DOC093` |
| documentation | `D94` | `DOC094` |
| documentation | `D95` | `DOC095` |
| documentation | `D96` | `DOC096` |
| documentation | `D97` | `DOC097` |
| documentation | `D98` | `DOC098` |
| documentation | `D99` | `DOC099` |
| documentation | `D100` | `DOC100` |
| documentation | `D101` | `DOC101` |
| documentation | `D102` | `DOC102` |
| ffi | `G5-17` | `CON011` |
| ffi | `A1` | `FFI001` |
| ffi | `A2` | `FFI002` |
| ffi | `A3` | `FFI003` |
| ffi | `A4` | `FFI004` |
| ffi | `A5` | `FFI005` |
| ffi | `A6` | `FFI006` |
| ffi | `A7` | `FFI007` |
| ffi | `G5-2` | `FFI008` |
| ffi | `G5-5` | `FFI009` |
| ffi | `G5-6` | `FFI010` |
| ffi | `G5-11` | `FFI011` |
| ffi | `G5-12` | `FFI012` |
| ffi | `G5-15` | `FFI013` |
| ffi | `G5-1` | `FFI018` |
| ffi | `G5-3` | `FFI019` |
| ffi | `G5-4` | `FFI020` |
| ffi | `G5-7` | `FFI021` |
| ffi | `G5-8` | `FFI022` |
| ffi | `G5-9` | `FFI023` |
| ffi | `G5-10` | `FFI024` |
| ffi | `G5-13` | `FFI025` |
| ffi | `G5-14` | `FFI026` |
| ffi | `G5-16` | `FFI027` |
| ffi | `G5-18` | `FFI028` |
| ffi | `G5-19` | `FFI029` |
| ffi | `G5-20` | `FFI030` |
| ffi | `G5-21` | `FFI031` |
| ffi | `G5-22` | `FFI032` |
| ffi | `G5-23` | `FFI033` |
| ffi | `G5-24` | `FFI034` |
| ffi | `G5-25` | `FFI035` |
| ffi | `G5-26` | `FFI036` |
| ffi | `G5-27` | `FFI037` |
| ffi | `G5-28` | `FFI038` |
| ffi | `G5-29` | `FFI039` |
| memory | `M1` | `MEM001` |
| memory | `M2` | `MEM002` |
| memory | `M3` | `MEM003` |
| memory | `M4` | `MEM004` |
| memory | `M5` | `MEM005` |
| memory | `M6` | `MEM006` |
| memory | `M7` | `MEM007` |
| memory | `M8` | `MEM008` |
| memory | `M9` | `MEM009` |
| memory | `M10` | `MEM010` |
| memory | `M11` | `MEM011` |
| memory | `M12` | `MEM012` |
| memory | `M13` | `MEM013` |
| memory | `M14` | `MEM014` |
| memory | `G3-2` | `MEM015` |
| memory | `G3-3` | `MEM016` |
| memory | `G3-4` | `MEM017` |
| memory | `G3-X1` | `MEM018` |
| memory | `G3-1` | `MEM023` |
| memory | `G3-5` | `MEM024` |
| memory | `G3-6` | `MEM025` |
| memory | `G3-7` | `MEM026` |
| memory | `G3-X2` | `MEM027` |
| memory | `G3-X3` | `MEM028` |
| performance | `P1` | `PRF001` |
| performance | `P2` | `PRF002` |
| performance | `P3` | `PRF003` |
| performance | `P4` | `PRF004` |
| performance | `P5` | `PRF005` |
| performance | `P6` | `PRF006` |
| performance | `P7` | `PRF007` |
| performance | `P8` | `PRF008` |
| performance | `P9` | `PRF009` |
| performance | `P10` | `PRF010` |
| performance | `P11` | `PRF011` |
| performance | `P12` | `PRF012` |
| performance | `P13` | `PRF013` |
| performance | `P14` | `PRF014` |
| performance | `P15` | `PRF015` |
| performance | `P16` | `PRF016` |
| performance | `P17` | `PRF017` |
| performance | `P18` | `PRF018` |
| performance | `P19` | `PRF019` |
| performance | `P20` | `PRF020` |
| performance | `P21` | `PRF021` |
| performance | `P22` | `PRF022` |
| performance | `P23` | `PRF023` |
| performance | `P24` | `PRF024` |
| performance | `P25` | `PRF025` |
| performance | `G2-3` | `PRF026` |
| performance | `G2-1` | `PRF028` |
| performance | `G2-2` | `PRF029` |
| performance | `G2-4` | `PRF030` |
| performance | `G2-X1` | `PRF031` |
| performance | `G2-X2` | `PRF032` |
| performance | `G2-X3` | `PRF033` |
| performance | `G2-X4` | `PRF034` |
| security | `S1` | `SEC001` |
| security | `S2` | `SEC002` |
| security | `S3` | `SEC003` |
| security | `S4` | `SEC004` |
| security | `S5` | `SEC005` |
| security | `S6` | `SEC006` |
| security | `S7` | `SEC007` |
| security | `S8` | `SEC008` |
| security | `S9` | `SEC009` |
| security | `S10` | `SEC010` |
| security | `S11` | `SEC011` |
| security | `S12` | `SEC012` |
| security | `S13` | `SEC013` |
| security | `S14` | `SEC014` |
| security | `G6-5` | `SEC015` |
| security | `G6-9` | `SEC016` |
| security | `G6-16` | `SEC017` |
| security | `G6-19` | `SEC018` |
| security | `G6-1` | `SEC049` |
| security | `G6-2` | `SEC050` |
| security | `G6-3` | `SEC051` |
| security | `G6-4` | `SEC052` |
| security | `G6-6` | `SEC053` |
| security | `G6-7` | `SEC054` |
| security | `G6-8` | `SEC055` |
| security | `G6-10` | `SEC056` |
| security | `G6-11` | `SEC057` |
| security | `G6-12` | `SEC058` |
| security | `G6-13` | `SEC059` |
| security | `G6-14` | `SEC060` |
| security | `G6-15` | `SEC061` |
| security | `G6-17` | `SEC062` |
| security | `G6-18` | `SEC063` |
| security | `G6-20` | `SEC064` |
| security | `G6-21` | `SEC065` |
| security | `G6-22` | `SEC066` |
| testing | `Q1` | `TST001` |
| testing | `Q2` | `TST002` |
| testing | `Q3` | `TST003` |
| testing | `Q4` | `TST004` |
| testing | `Q5` | `TST005` |
| testing | `Q6` | `TST006` |
| testing | `Q7` | `TST007` |
| testing | `Q8` | `TST008` |
| testing | `Q9` | `TST009` |
| testing | `Q10` | `TST010` |
| testing | `Q11` | `TST011` |
| testing | `Q12` | `TST012` |
| testing | `Q13` | `TST013` |
| testing | `Q14` | `TST014` |
| testing | `Q15` | `TST015` |
| wire | `V1` | `WIR001` |
| wire | `V2` | `WIR002` |
| wire | `V3` | `WIR003` |
| wire | `V4` | `WIR004` |
| wire | `V5` | `WIR005` |
| wire | `V6` | `WIR006` |
| wire | `V7` | `WIR007` |
| wire | `V8` | `WIR008` |
| wire | `V9` | `WIR009` |
| wire | `V10` | `WIR010` |
| wire | `V11` | `WIR011` |
| workflow | `G7-20` | `ARC037` |
| workflow | `G7-24` | `DOC110` |
| workflow | `G7-8` | `DP020` |
| workflow | `G7-16` | `TST019` |
| workflow | `W1` | `WFL001` |
| workflow | `W2` | `WFL002` |
| workflow | `W3` | `WFL003` |
| workflow | `W4` | `WFL004` |
| workflow | `W5` | `WFL005` |
| workflow | `W6` | `WFL006` |
| workflow | `W7` | `WFL007` |
| workflow | `W8` | `WFL008` |
| workflow | `W9` | `WFL009` |
| workflow | `W10` | `WFL010` |
| workflow | `W11` | `WFL011` |
| workflow | `W12` | `WFL012` |
| workflow | `W13` | `WFL013` |
| workflow | `W14` | `WFL014` |
| workflow | `W15` | `WFL015` |
| workflow | `W16` | `WFL016` |
| workflow | `W17` | `WFL017` |
| workflow | `W18` | `WFL018` |
| workflow | `W19` | `WFL019` |
| workflow | `W20` | `WFL020` |
| workflow | `W21` | `WFL021` |
| workflow | `W22` | `WFL022` |
| workflow | `W23` | `WFL023` |
| workflow | `W24` | `WFL024` |
| workflow | `W25` | `WFL025` |
| workflow | `W26` | `WFL026` |
| workflow | `W27` | `WFL027` |
| workflow | `W28` | `WFL028` |
| workflow | `W29` | `WFL029` |
| workflow | `W30` | `WFL030` |
| workflow | `W31` | `WFL031` |
| workflow | `G7-1` | `WFL049` |
| workflow | `G7-3` | `WFL050` |
| workflow | `G7-6` | `WFL051` |
| workflow | `G7-7` | `WFL052` |
| workflow | `G7-12` | `WFL053` |
| workflow | `G7-13` | `WFL054` |
| workflow | `G7-17` | `WFL055` |
| workflow | `G7-22` | `WFL056` |
| workflow | `G7-23` | `WFL057` |
| workflow | `G7-2` | `WFL105` |
| workflow | `G7-4` | `WFL106` |
| workflow | `G7-5` | `WFL107` |
| workflow | `G7-9` | `WFL108` |
| workflow | `G7-10` | `WFL109` |
| workflow | `G7-11` | `WFL110` |
| workflow | `G7-14` | `WFL111` |
| workflow | `G7-15` | `WFL112` |
| workflow | `G7-18` | `WFL113` |
| workflow | `G7-19` | `WFL114` |
| workflow | `G7-21` | `WFL115` |

Compliance round-based IDs were renumbered sequentially in ledger order:
`C4-1`..`C4-24` -> `CMP001`..`CMP024`, `C5`..`C13` -> `CMP025`..`CMP033`,
and the operator item `C14-1` -> `CMP034`.
A bare `C4` in the ledger is a round reference, not a finding; it becomes
"round 4" in prose.

Items with the old non-category tracks (`odbc`, `cross-cutting`, `tooling`,
`flaky-tests`) are recategorized by content. Six items already in a category
move to a different one: `G7-20` workflow -> architecture, `G5-17` ffi ->
concurrency, `G7-24` workflow -> docs, `G7-8` workflow -> design-patterns,
`G8-7` architecture -> design-patterns, `G7-16` workflow -> testing.

