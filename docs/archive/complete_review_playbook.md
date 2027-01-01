> **Archived 2026-12-31.** Superseded by the per-domain audit skills
> (`.claude/skills/*-audit/SKILL.md`). This file keeps the original review
> prompt playbook as historical record. Its premises are superseded: the driver
> is 64-bit Windows only, gRPC is the only transport, SQL handling is a
> conservative string normalizer with no AST or `sqlparser`, exports are
> `extern "system"`, and handles are opaque tokens.

# `flex-odbc` Complete Review Prompt Playbook

Run these prompts **one perspective at a time** in separate sessions (or sequential turns after clearing/compacting context) against `https://github.com/flex-connect/flex-odbc`. Keeping each pass focused produces sharper findings than bundling everything into a single prompt.

**Recommended Order:**
1. Architecture Review
2. Software Design Patterns, OO & Best Practices Review
3. Performance & Throughput Review
4. Memory Usage, Lifetimes & Leak Review
5. ODBC 3.5 Compliance & Error Semantics Review
6. FFI / ABI & Panic Safety Review
7. Security, Auth & Wire-Protocol Resilience Review
8. Agentic AI Workflow Review

---

## 1. Architecture Review

```text
Perform a deep, critical systems architecture review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- This is an open-source, cross-platform ODBC 3.5 driver SDK with a Rust host layer (AST parsing, ODBC escape-sequence rewriting, driver state/handles) and optional sidecar transport (gRPC / Protocol Buffers) to external runtimes/backends.
- Evaluate it from the perspective of a systems/database connectivity architect who understands ODBC driver managers, ABI boundaries, SQL/AST rewriting, and wire protocols.
- Ground every critique in actual files, structs, traits, modules, or proto definitions in the repository. Do not speculate or invent symbols that aren't there.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium issues you find, ordered by severity. Omit Low/nitpick issues unless they directly compound a higher-severity risk.

Please structure your review into:
1. Component Boundaries & Responsibilities: Is the split between the ODBC C ABI / Rust host, query/AST rewriter, state/handle lifecycle, and sidecar/transport clean or leaky?
2. Data Flow, State & Error Propagation: Trace a query from ODBC API call -> AST parse/rewrite -> transport/execution -> result/diagnostic mapping (SQLSTATE, row/column binding, partial errors, cancellation/timeouts). Where are state machines brittle or ambiguous?
3. Concurrency, Thread Safety & Reentrancy: How are connection/statement handles, shared state, async/blocking boundaries, and sidecar channels synchronized? Flag potential deadlocks, lock contention, or reentrancy bugs across ODBC calls.
4. Extensibility & Protocol Evolution: How easily can new SQL dialects, ODBC escape patterns, auth/session properties, or gRPC/Protobuf schemas evolve without breaking existing clients?
5. Complete Structural Risks & Concrete Refactors: List all Critical, High, and Medium architectural risks, explain why each matters under real BI/ODBC workloads, and give concrete structural fixes (no vague hand-waving).

For each finding, state: [Severity: Critical / High / Medium], [Location], [Issue], [Impact], and [Recommended Refactor]. If an area is sound or an intentional trade-off, say so explicitly.
```

---

## 2. Software Design Patterns, OO & Best Practices Review

```text
Perform a focused Software Design Patterns, Object-Oriented Design (idiomatic Rust/trait-based), and Best Practices review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Treat this as a follow-up to the high-level architecture review. Do not repeat broad system-level commentary; zoom in on module-level design, abstractions, cohesion, coupling, and code craftsmanship.
- Ground every finding in actual files, structs, traits, enums, impl blocks, or functions in the repository. Do not invent symbols.
- Evaluate Rust code through idiomatic Rust lenses (traits, enums, newtypes, ownership/borrowing, typestate, composition over inheritance) while applying timeless OO/SOLID principles where they fit.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium issues you find, ordered by severity. Omit trivial style nitpicks.

Please structure your review into:
1. Modularity, Cohesion & Coupling:
   - Are modules, crates, and files organized around single, clear responsibilities?
   - Flag tight coupling, circular conceptual dependencies, leaky abstractions, or overly broad visibility (`pub` where `pub(crate)` or private suffices).
2. SOLID Principles & Idiomatic OO/Trait Design:
   - Single Responsibility: Are any structs/modules doing too much?
   - Open/Closed & Extensibility: Can new SQL dialects, ODBC escape rewrites, type mappings, or sidecar transports be added without modifying central match blocks or core logic?
   - Liskov Substitution / Interface Segregation: Are traits focused and cleanly scoped, or are they bloated "kitchen-sink" traits forcing dummy/no-op implementations?
   - Dependency Inversion: Does core domain logic depend on abstractions/traits rather than concrete I/O, gRPC, or parser implementations?
3. Design Patterns in Use vs. Missing Patterns:
   - Identify patterns already applied well (e.g., Adapter/Facade at the ODBC boundary, Strategy/Visitor for AST rewriting, State Machine for handle lifecycles, Builder/Factory for config/handles, Command/Pipeline for execution).
   - Point out places where a well-known pattern would clearly simplify branching, duplication, or fragile state handling.
4. Anti-Patterns & Code Smells:
   - Explicitly scan for: God Objects/modules, Primitive Obsession (raw `String`, `i32`, magic numbers/codes instead of newtypes/enums), Shotgun Surgery, Feature Envy, Anemic Models vs. misplaced business logic, excessive cloning/stringly-typed dispatch, deep nesting, or copy-paste logic across ODBC entry points.
5. Error Handling, API Ergonomics & Maintainability Best Practices:
   - Consistency of error types (`thiserror`/`anyhow`/custom enums), context preservation, doc comments on public APIs, naming conventions, and testability (ease of unit-testing core logic without spinning up gRPC or a Driver Manager).

For each finding, provide:
- [Severity: Critical / High / Medium]
- [Location] (file / struct / trait / function)
- [Pattern or Anti-Pattern]
- [Issue & Why It Matters]
- [Concrete Refactor] (brief, idiomatic snippet or structural change)

End with a prioritized summary of all findings grouped by Critical, High, and Medium, ordered by maintainability payoff vs. risk.
```

---

## 3. Performance & Throughput Review

```text
Perform a focused performance and throughput review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Focus on hot paths under realistic BI/ODBC workloads (high query volume, wide/large result sets, repeated prepared statements, concurrent connections).
- Separate hot-path bottlenecks from cold setup/connection paths. Do not recommend micro-optimizations that hurt readability without meaningful payoff.
- Ground every finding in actual files, functions, loops, allocations, or proto definitions in the repo.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium performance issues you find, ordered by severity and expected real-world impact.

Please structure your review into:
1. Query Parsing & Rewriting Overhead: AST parsing (`sqlparser`), cloning, ODBC escape-sequence scanning/regexes, string allocations, and dialect handling on every query.
2. Transport & Serialization: gRPC / Protobuf message framing, batching, streaming vs. buffering, redundant encoding/decoding, and metadata overhead.
3. Result Materialization & Row/Column Binding: Allocations per row/cell, type conversions, copying across Rust/C boundaries, and `SQLFetch` / `SQLGetData` hot paths.
4. Concurrency & Runtime Handoffs: Async/blocking bridge overhead (e.g., Tokio runtime entry/exit), lock contention on shared handles/caches, and channel backpressure.
5. Prioritized Optimization Plan: Group all Critical, High, and Medium findings by expected real-world gain vs. implementation complexity, including what benchmark or metric should validate each change.

For each finding, state: [Severity: Critical / High / Medium], [Location], [Hot vs. Cold Path], [Issue], [Expected Gain], and [Concrete Optimization].
```

---

## 4. Memory Usage, Lifetimes & Leak Review

```text
Perform a dedicated memory usage, allocation lifetime, and leak review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Assume long-running host processes (e.g., BI servers, ETL workers, ODBC driver managers) where small leaks or unbounded caches accumulate into OOMs over hours or days.
- Ground every finding in actual structs, collections, handles, buffers, `Arc`/`Mutex`/`RwLock` graphs, and FFI boundary code in the repo.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium memory/leak/lifetime issues you find, ordered by severity.

Please structure your review into:
1. Unbounded Caches & Growth: Prepared statement caches, AST/rewrite caches, diagnostic record queues, metadata caches, connection/statement maps, or gRPC buffers that can grow without eviction or caps.
2. Reference Cycles & Retained Memory: `Arc`/lock patterns, closures, async tasks, or long-lived handle references that accidentally keep large result batches, buffers, or dead connections alive.
3. FFI / Handle Ownership & Cleanup: Allocation/deallocation symmetry across Rust and C ABI boundaries, partial-init cleanup on error, disconnect/free-handle order (`SQLFreeHandle`), and cancellation cleanup.
4. Peak RSS & Per-Query Allocation Reduction: Opportunities for streaming/chunking, buffer reuse, slicing instead of cloning, or bounded arenas/pools to lower peak memory on large result sets.
5. Complete Risk Summary: Group all Critical, High, and Medium risks by leak/OOM severity under sustained workloads.

For each finding, state: [Severity: Critical / High / Medium], [Location], [Issue], [Leak/OOM Scenario], and [Concrete Fix].
```

---

## 5. ODBC 3.5 Compliance & Error Semantics Review

```text
Perform a strict ODBC 3.5 compliance, edge-case, and error-semantics review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Evaluate against how real ODBC Driver Managers (unixODBC, iODBC, Windows ODBC DM) and BI tools (Tableau, Power BI, Excel, pyodbc, DBeaver) behave in practice.
- Ground every finding in actual files, API implementations, SQLSTATE mappings, and buffer-handling logic in the repo.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium compliance issues you find, ordered by severity and likelihood of breaking real clients.

Please structure your review into:
1. Handle Hierarchy & State Transitions: `SQL_HANDLE_ENV` -> `SQL_HANDLE_DBC` -> `SQL_HANDLE_STMT` -> `SQL_HANDLE_DESC` lifecycle, invalid state transitions, and cleanup order.
2. Diagnostics & SQLSTATE Mapping: Accuracy of `SQLSTATE` codes, `SQLGetDiagRec` / `SQLGetDiagField`, truncation vs. error distinction (`01004` vs. hard error), and preserving multiple/nested diagnostics.
3. Buffer, Truncation & Encoding Rules: `SQL_NTS`, output length indicators, null-termination guarantees, UTF-8 vs. UTF-16 (`W` vs. `A` functions), and `SQL_NULL_DATA`.
4. Result Fetching & Parameter Edge Cases: `SQLGetData` chunked reads, `SQLBindCol` / `SQLBindParameter`, indicator pointers, empty result sets, multi-result sets, and zero-row updates.
5. Complete Compliance Summary: Group all Critical, High, and Medium findings by likelihood of breaking common ODBC clients.

For each finding, state: [Severity: Critical / High / Medium], [Location], [Client Symptom], [ODBC Expectation], and [Concrete Fix].
```

---

## 6. FFI / ABI & Panic Safety Review

```text
Perform an FFI, ABI, and panic-safety review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Focus strictly on `extern "C"` entry points, `unsafe` blocks, raw pointer handling, string/slice conversions, and cross-language contracts.
- Unwinding a Rust panic across an `extern "C"` boundary is undefined behavior and can crash the entire host process.
- Ground every finding in actual `unsafe` code, FFI signatures, and handle casts in the repo.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium soundness/crash/UB issues you find, ordered by severity.

Please structure your review into:
1. Panic Containment: Are all `extern "C"` entry points wrapped in `std::panic::catch_unwind` (or equivalent)? Are there panic paths via `unwrap()`, `expect()`, indexing, or integer casts that could unwind or abort unexpectedly?
2. Raw Pointer & Slice Validation: Null checks, alignment, aliasing (`&mut` from raw pointers), length overflow checks, and `CStr`/`CString` or wide-string bounds validation.
3. Handle Validity & Use-After-Free: How raw `SQLHANDLE` pointers are validated, cast, shared across threads, and invalidated on `SQLFreeHandle`.
4. ABI Stability & Calling Conventions: `#[repr(C)]`, integer widths (`SQLLEN`, `SQLULEN`, `SQLINTEGER`, etc.), calling conventions on Windows vs. Unix, and symbol exports.
5. Complete Soundness Summary: Group all Critical, High, and Medium risks by severity and give concrete, minimal fixes.

For each finding, state: [Severity: Critical / High / Medium], [Location], [Issue], [UB/Crash Trigger], and [Concrete Fix].
```

---

## 7. Security, Auth & Wire-Protocol Resilience Review

```text
Perform a security, auth, and wire-protocol resilience review of https://github.com/flex-connect/flex-odbc.

Context & Constraints:
- Treat connection strings, SQL queries, ODBC escape sequences, and gRPC/Protobuf sidecar traffic as untrusted or adversarial inputs.
- Ground every finding in actual code, proto definitions, config parsing, and logging/error paths in the repo.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium security/resilience issues you find, ordered by severity.

Please structure your review into:
1. Secrets, Auth & Credential Handling: Connection string parsing, tokens/passwords in memory, TLS/mTLS defaults, and accidental secret leakage in logs, diagnostics, or error messages.
2. gRPC / Protobuf Resilience: Message size limits, timeouts/deadlines, retries, backpressure, malformed/unexpected payloads, and version skew between host and sidecar.
3. SQL / AST Rewrite Integrity: Edge cases where ODBC escape rewriting or AST transformations could alter query semantics, bypass expectations, or trigger panics/DoS on deeply nested or malformed SQL.
4. Safe Defaults & Configuration: What fails open vs. fails closed? Are unsafe/debug modes clearly gated?
5. Complete Security & Resilience Summary: Group all Critical, High, and Medium risks by severity with concrete remediations.

For each finding, state: [Severity: Critical / High / Medium], [Location], [Issue], [Exploit/Failure Scenario], and [Concrete Fix].
```

---

## 8. Agentic AI Workflow Review

```text
Perform a critical review of the agentic AI development workflow used in https://github.com/flex-connect/flex-odbc.

Context & Goal:
- Evaluate how well this repository is set up for AI coding agents (e.g., Claude Code, Codex, Cursor, Windsurf, Copilot, etc.) to contribute safely, accurately, and with minimal human babysitting.
- Ground every finding in actual files in the repository (e.g., AGENTS.md, CLAUDE.md, .cursor/rules, .github/workflows, scripts, Makefile/Justfile, test suites, docs, skills, or commit/PR patterns). Do not invent files or conventions that are not present.
- Do NOT cap the number of findings. Report ALL Critical, High, and Medium workflow gaps you find, ordered by severity/priority.

Please structure your review into:
1. Agent Context & Repository Instructions: Are rules, architecture boundaries, conventions, and "do not touch" invariants clearly documented in agent-readable files? Is context concise and layered or bloated/scattered/stale? Are critical domain rules (ODBC 3.5 quirks, FFI/ABI safety, SQLSTATE mapping, gRPC/proto evolution) explicit?
2. Tooling, Feedback Loops & Self-Verification: How easily can an agent run targeted builds, unit/integration tests, lints, formatting, and proto/codegen checks? Are commands fast, deterministic, and documented? Where are blind spots where compiling code can silently break runtime behavior?
3. Guardrails, CI & Quality Gates: Do pre-commit hooks, CI workflows, clippy/linter rules, or contract tests catch common AI-generated mistakes (swallowed errors, unnecessary clones, `unwrap()`/`expect()` in unsafe/FFI paths, overly broad refactors, drifting generated code)?
4. Scope, Modularity & Agent Ergonomics: Are module boundaries, file sizes, and naming conventions clean enough for agents to make localized edits without accidentally touching unrelated layers?
5. Complete Workflow Improvement Plan: Group all Critical, High, and Medium recommendations by leverage (impact on agent output quality, speed, and safety).

For each recommendation, state: [Severity: Critical / High / Medium], [Location / New File], [Issue], [Concrete Change], and [Expected Impact]. Keep recommendations practical and tailored to a Rust/ODBC/gRPC systems repository.
```