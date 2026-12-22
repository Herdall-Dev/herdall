# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

**[AGENTS.md](./AGENTS.md) is the canonical project memory** — architecture invariants, cross-platform parity rules, UI/accessibility standards, the full verification matrix, and the release checklist all live there. Read it before non-trivial changes. Per its documentation policy, distill lasting invariants into `AGENTS.md` (not here, and not as plan/spec files in the repo).

## Focused test commands

The full verification matrix is in `AGENTS.md` §5. For faster iteration:

```bash
cargo test --test integration_test            # one Rust integration test file (tests/*.rs)
cargo test --lib engine::                     # Rust unit tests in one module
cargo test <test_name_substring>              # any Rust test by name
npm --prefix relay test -- <file_or_pattern>  # one vitest file/pattern in the Cloudflare relay
swift test --package-path mac/HerdallMac --filter <TestClassOrMethod>
./mobile/gradlew -p mobile :shared:testDebugUnitTest --tests '<FQN or pattern>'
```

Never run Gradle and `xcodebuild` concurrently (Xcode invokes Gradle for the KMP framework).

## Big-picture data flow

1. **Hook emit (`src/emit.rs`, `src/hooks/`)** — each coding agent's hooks call the `herdall` binary, which must stay passive: fail open within a 50ms budget, redact secrets, and send a `RawHookEnvelope` over a Unix domain socket to the daemon.
2. **Adapters (`src/adapters/<agent>.rs`)** — one per supported agent (Claude, Codex, Gemini, Antigravity, Grok/Cursor, OpenCode, Windsurf, Cline, ACP), normalizing raw hook payloads into `CanonicalEvent`s defined in `src/protocol.rs`.
3. **Engine (`src/engine.rs`, `src/summary.rs`, `src/usage.rs`)** — folds canonical events into per-session `SessionSnapshot` state (goal, plan steps, outcomes, diagnostics); persisted in SQLite by `src/store.rs`.
4. **Projection (`src/a2ui/`)** — snapshots are projected into A2UI "mission control" surfaces consumed by all clients.
5. **Transport (`src/server.rs`)** — serves loopback admin APIs, the pinned-TLS LAN/SSE bridge (`src/bridge/`), and the E2EE relay client (`src/relay/`) to the zero-knowledge Cloudflare relay (`relay/`).
6. **Clients** — macOS menu bar app (`mac/HerdallMac`, `HerdallMacCore` holds testable logic), and iOS/Android apps sharing a KMP core (`mobile/shared`) for models, A2UI store, and E2EE/LAN clients.

Interactive approvals flow back the other way via `src/gate.rs`; Baton Pass handoff briefs are built in `src/handoff.rs`. Crypto framing must stay bit-compatible across TypeScript, Rust `ring`, Android `javax.crypto`, and Apple `CryptoKit` — changes to wire formats or models require parity updates on every surface (see `AGENTS.md` §4).
