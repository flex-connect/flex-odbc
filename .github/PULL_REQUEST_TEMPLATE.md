## Summary

<!-- What changes, and why. Link the issue or tracking item. -->

## Checklist

- [ ] One ODBC function per branch and PR (ADR 0045 D18); an intake batch may bundle at most 5 functions in one PR, with one commit pair and one reviewer pass per function.
- [ ] The fixture commit (scenarios, captured JSON, spec) precedes the implementation commit and is frozen once coding starts.
- [ ] `.\scripts\gate.ps1` is green.
- [ ] Review findings are resolved or explicitly deferred in `docs/tracking/items/<YYYY-MM>/<id>.md`.
- [ ] No baseline is hand-edited (`function-baselines.json`, `query-baselines.json`, `test-data/expected/*`); regenerate it with the capture tool.

## Security

Follow the reviewer checklist in `docs/developer/security-review.md` when the change touches the FFI boundary, authentication, TLS, tokens, diagnostics, or a parser of application, registry, or sidecar input.

- [ ] Every new `unsafe` block has a `SAFETY` comment.
- [ ] No secret reaches a log, SQLSTATE text, error string, or `Debug` output.
- [ ] Token and key material is zeroized on drop.
- [ ] TLS verification and hostname checks are never disabled.
- [ ] Lengths and pointers are validated before allocating or reading.
- [ ] Registry and configuration values are treated as untrusted input.
