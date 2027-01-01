---
id: ARC034-proto-types-public-fields
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-f34-proto-boundary, PR #1037)
title: `Cursor.page`, `ResultSet.result`, and `TypeInfo` fields expose proto types as `pub`
date: 2026-12-27
track: architecture
priority: low
effort: L
rationale: `Cursor.page`, `ResultSet.result`, and `TypeInfo` fields expose proto types as `pub`
evidence: `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/type_info.rs`
action: make the fields private and expose intent methods, or record the ADR 0003 §3 decision in code comments if the fields must stay public.
source: docs/architecture/agreed-findings.md
plan: PT-16, PT-26
updated: 2026-12-28
---

- Evidence:
  - `sdk/src/odbc/result_set.rs:407-409` `Cursor { pub page: Page, ... }`;
    `:987-991` `ResultSet { pub result: ResultMeta, ... }`.
  - `sdk/src/odbc/type_info.rs:41-44` `TypeInfo { pub result: ResultMeta, pub page: Page }`.
  - `sdk/src/odbc/descriptor/mod.rs:204` `pub diags: DiagSink` is a handle-object
    public field covered by ARC059.
- Problem: `Cursor`, `ResultSet`, and `TypeInfo` expose proto types as `pub`
  fields. A wire change (columnar page, new value kind) reaches into cursor and
  descriptor code; the fields are part of the crate's public surface.
- Smallest fix: make the fields private and expose intent methods, or record
  the ADR 0003 §3 decision in code comments if the fields must stay public.
- Scope: one PR in `sdk/src/odbc/result_set.rs` and `sdk/src/odbc/type_info.rs`;
  overlaps G1 1.1 (accepted by design) and ARC059 (handle encapsulation).
- Classification: encapsulation / visibility (judgment call).
- Counter-round: accepted (low) from the Grok review reconciliation (Grok Minor
  4); re-verified at `b91f730c`.
- Status: open (low).
- Resolved (2026-12-28, task refactor-f34-proto-boundary, PR #1037): made
  `ResultSet.result` and `TypeInfo.result`/`page` private and exposed intent
  methods (`ResultSet::columns`, `column_names`, `column_type_code`;
  `TypeInfo::columns`, `is_empty`, `into_result_set`); `Cursor.page` was
  already private.
