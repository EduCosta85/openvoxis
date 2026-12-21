# Architecture

The desktop app composes four Rust crates. React renders snapshots returned by Tauri commands. Session IDs prevent a delayed stop from affecting a newer session.

| Module | Current responsibility |
| --- | --- |
| apps/desktop | React UI, English and Brazilian Portuguese, Tauri commands and single-instance storage lock |
| crates/meeting-core | Session data, status and clock abstraction |
| crates/platform | Monotonic demo clock anchored to Unix time |
| crates/storage | SQLite transactions, one active simulation and startup recovery |
| crates/worker-host | Standalone v1 ready message validator, exercised by tests |
| contracts/v1 | JSON Schema shared with the Python test suite |

## Boundaries for future work

Add packages with their first implementation and tests. Keep Swift Core Audio and Rust WASAPI adapters under native/macos and native/windows. Audio storage must continue when inference stalls. Capture, final processing and assistant lifecycles must be independent. Preserve the last valid transcript on failure.

Workers under workers/ will use versioned JSON Lines over standard I/O. Keep binary media out of UI messages. Require explicit user choice for remote inference. Connectors under connectors/ should expose scoped read-only search and retrieval. Start with a synthetic Markdown example. Never ship private service addresses, credentials or meeting fixtures.
