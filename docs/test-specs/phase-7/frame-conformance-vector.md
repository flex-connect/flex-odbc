# Frame conformance vector (Phase 7)

Task: `7-frame-conformance-vector` (design-review G5, part 1 of 2). Branch:
`feat/frame-conformance-vector`. Frozen fixture and contract for the coder;
this task adds one language-neutral vector and the host/Rust-sample tests.

There is no ODBC entrypoint and no SQL Server capture. The pipe frame codec is
not defined by the ODBC reference and no baseline captures it. The normative
sources are ADR 0007 (the vector stays pipe-codec-only) and design-review
finding G5, quoted verbatim below, plus the architect's frozen design. There is
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` name, no query case, no
`function-baselines.json` / `query-baselines.json` entry, and no export-table
change. The oracle is the vector file plus the unit tests listed here.

## Reference

- `docs/architecture/design-review.md` finding G5 (lines 124-145).
- `docs/adr/0007-grpc-transport.md` lines 154-159.
- `sdk/src/ipc/frame.rs` (host codec: 4-byte little-endian prefix, 64 MiB
  bound, empty rejected, truncated payload `FrameError::Closed`).
- `samples/rust-sample/src/transport/frame.rs` (sample codec: empty and
  too-large `io::ErrorKind::InvalidData`, truncated payload `UnexpectedEof`,
  clean EOF before any prefix `Ok(None)`).

## Reference digest

Verbatim from design-review G5, "Fix (smallest)" and "Scope". Do not
paraphrase.

> - **Fix (smallest):** decide and record in the gRPC ADR whether the framed
>   stream is the protocol contract (gRPC carries the frames as opaque bytes) or
>   framing moves below the transport seam. Either way, add one shared frame
>   conformance vector (length, endianness, empty, oversize) and point the samples
>   at it; do not rewrite the samples now.
> - **Scope:** one docs/ADR decision plus a small shared-vector test.

Verbatim from ADR 0007 lines 154-159. Do not paraphrase.

> The shared frame conformance vector remains valuable, but only for the pipe
> codec it describes: the same length, endianness, empty-frame, 64 MiB oversize,
> and truncated-frame cases in the host and all three samples
> (`7-frame-conformance-vector` and its C#/Java part). It does not become the
> gRPC conformance contract; the gRPC contract is the envelope and its dispatch
> semantics.

## Frozen design (architect-settled)

Vector path: `test-data/frame-conformance-vector.json`.

Schema:

```json
{
  "format": 1,
  "description": "<one line>",
  "cases": [
    { "name": "<string>", "description": "<one sentence>",
      "payload_hex": "<optional>", "wire_hex": "<optional>",
      "expect": "<category>" }
  ]
}
```

All hex is lowercase, no `0x`, no spaces. `expect` is language-neutral:
`roundtrip` means encode(`payload_hex`) == `wire_hex` AND
decode(`wire_hex`) == `payload_hex`; `reject-empty`, `reject-too-large`, and
`reject-truncated` map to each implementation's own error type. The case
descriptions do not promise an implementation-specific type.

The vector describes only the 4-byte little-endian length-prefixed pipe frame
codec, protocol version 1 (64 MiB bound). It does not describe gRPC and is not
a gRPC conformance contract.

Five cases, exactly these names, in this order, with exactly these bytes:

| # | Case | Bytes | `expect` |
|---|---|---|---|
| 1 | `length` | payload `6162` (ASCII `ab`); wire `020000006162` (LE length 2, then payload) | `roundtrip` |
| 2 | `endianness` | payload 512 hex chars (`ab` x256); wire `00010000` (LE 256) followed by the same 512 hex chars | `roundtrip` |
| 3 | `empty-frame` | wire `00000000`; no payload | `reject-empty` |
| 4 | `64-mib-oversize` | wire `01000004` (LE `0x04000001` = 64 MiB + 1); no payload follows | `reject-too-large` |
| 5 | `truncated-frame` | wire `0a00000073686f7274` (prefix claims 10, only 5 bytes `short` present) | `reject-truncated` |

Implementation mapping for the reject categories (for the coder's assertions;
the vector itself stays neutral):

| Case | Host `sdk/src/ipc/frame.rs` | Rust sample `transport/frame.rs` |
|---|---|---|
| `empty-frame` | `FrameError::Empty` | `io::ErrorKind::InvalidData` |
| `64-mib-oversize` | `FrameError::TooLarge` | `io::ErrorKind::InvalidData` |
| `truncated-frame` | `FrameError::Closed` | `io::ErrorKind::UnexpectedEof` |

Case 4 is a decode-side rejection in both codecs: the host checks the prefix
before allocating; the sample's `write` has no size check, so the case is
decode-only there too. The sample's clean-EOF `Ok(None)` does not apply to case
5, which has a complete prefix and a short payload.

## Expected outcomes

No capture exists; the expectation column is the frozen vector mapping.

| Case | Expect | Host test result | Sample test result |
|---|---|---|---|
| `length` | `roundtrip` | encode == wire, decode == payload | encode == wire, decode == payload |
| `endianness` | `roundtrip` | encode == wire, decode == payload (256 bytes) | encode == wire, decode == payload (256 bytes) |
| `empty-frame` | `reject-empty` | `FrameError::Empty` | `InvalidData` |
| `64-mib-oversize` | `reject-too-large` | `FrameError::TooLarge`, no allocation | `InvalidData` |
| `truncated-frame` | `reject-truncated` | `FrameError::Closed` | `UnexpectedEof` |

## Required tests for part 1

One line per test. Names are the required intents; the coder may adjust names.
Tests parse the vector with `serde_json` (already a host dependency) via
`include_str!` and assert only the case name, the roundtrip bytes, and the
reject category. They must not duplicate literal wire bytes that the vector
already carries.

### `sdk/src/ipc/frame.rs` `#[cfg(test)]`

- `conformance_vector_length_round_trips` - case `length`: `write_frame` produces `wire_hex` and `read_frame(wire)` returns `payload_hex`.
- `conformance_vector_endianness_round_trips` - case `endianness`: the 256-byte payload round-trips, and the prefix decodes as little-endian 256.
- `conformance_vector_empty_frame_is_rejected` - case `empty-frame`: `read_frame` is `FrameError::Empty`.
- `conformance_vector_oversize_is_rejected` - case `64-mib-oversize`: `read_frame` on the prefix-only input is `FrameError::TooLarge` before any payload allocation.
- `conformance_vector_truncated_frame_is_closed` - case `truncated-frame`: `read_frame` is `FrameError::Closed`.

### `samples/rust-sample/src/transport/frame.rs` `#[cfg(test)]`

- `conformance_vector_length_round_trips` - case `length`: `FrameCodec::write` produces `wire_hex` and `FrameCodec::read` returns `payload_hex`.
- `conformance_vector_endianness_round_trips` - case `endianness`: the 256-byte payload round-trips, and the prefix decodes as little-endian 256.
- `conformance_vector_empty_frame_is_rejected` - case `empty-frame`: `InvalidData`.
- `conformance_vector_oversize_is_rejected` - case `64-mib-oversize`: `InvalidData`.
- `conformance_vector_truncated_frame_is_unexpected_eof` - case `truncated-frame`: `UnexpectedEof`.

The coder may add `serde_json.workspace = true` as a dev-dependency to the
sample `Cargo.toml`; a small local hex-decode helper is preferred over a new
crate.

## Part 2 contract

`7-frame-vector-csharp-java` consumes this exact file with the same case names
and bytes; there is no wire change and no second codec. The C# and Java tests
map `reject-*` to their own error types and assert the same `roundtrip` bytes.

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none. The five vector cases are unit-test-only in the
  host and the Rust sample and are green when the coder lands the tests; none
  is a `ScenarioDefinition`, so `replay` / `portability` classification and
  `step_matches` do not apply. There is no `REQUIRED_SCENARIOS` name, no query
  case, no baseline entry, and no export-table entry.
  `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: vector unit tests only; no `step_matches`.

## Conflicts / pending

- None. The vector matches the host and sample codecs as read at authoring
  time; no ODBC reference applies and no capture exists to conflict with.
