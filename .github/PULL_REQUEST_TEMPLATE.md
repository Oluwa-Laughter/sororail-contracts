## Summary

<!-- What changed and why. Link the issue. -->

## Checklist

- [ ] Tests added (auth failure for new privileged entry points; arithmetic edges)
- [ ] New entry point implementation and authorization: `contracts/<contract>/src/contract.rs`
- [ ] Events: `contracts/<contract>/src/events.rs`, `tests/tests/event_topics.rs`, and `docs/events.md`; run `make check-event-docs`
- [ ] Errors: `contracts/<contract>/src/errors.rs` and `docs/ERRORS.md`; run `make docs-errors` and `make check-error-docs`
- [ ] Interface snapshot: `contracts/<contract>/spec_snapshot.json`; run `make update-spec-snapshots` and `make check-spec-snapshots`
- [ ] Storage footprint: `contracts/<contract>/src/storage.rs`; run `make check-storage-footprint`
- [ ] Tests: `contracts/<contract>/src/test.rs` (or its existing test module) and `tests/tests/system.rs` for cross-contract behavior; run `make test`
- [ ] Follow the detailed [entry point checklist in CONTRIBUTING.md](../CONTRIBUTING.md#adding-an-entry-point-checklist)
- [ ] `make check` green locally (fmt, clippy, tests, wasm build, docs, deployments)
- [ ] Docs updated when public behavior changes
- [ ] No unrelated changes
- [ ] Breaking changes called out explicitly below (if any)
- [ ] Error variants only appended — never renumbered or removed

## Test plan

<!-- Commands you ran and what you checked. -->

## Breaking changes

<!-- None / describe ABI or Error changes. -->
