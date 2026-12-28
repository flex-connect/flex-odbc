---
id: DEF-2026-12-09-the-three-sample-readmes-still-describe
kind: def
state: resolved
status_text: resolved
title: The three sample READMEs still describe the pipe and `--grpc` surface
date: 2026-12-09
track: docs
order: 184
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-reviewer, while reviewing `7-grpc-only-slice5-docs` (Phase 7)
- Observed: `samples/rust-sample/README.md`, `samples/csharp-sample/README.md`,
  and `samples/java-sample/README.md` predate slice 4: they document
  `--grpc`, a `grpc` feature, and pipe/frame server layers, while the samples
  now run a TLS gRPC server by default with no `--grpc` flag.
- Expected: the gRPC-only sample surface, as linked from `BUILD.md` and
  `docs/grpc-deployment.md`.
- Needed: none. `7-sidecar-developer-guide` rewrote all three sample READMEs
  for the TLS gRPC server surface and linked them to `docs/sidecar-guide.md`.
