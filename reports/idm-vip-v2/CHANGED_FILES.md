# Changed Files

Generated from `git status --short` / `git diff --name-status` on 2026-12-28 (branch
`feature/idm-vip-v2-complete`, uncommitted).

## Modified

| File | Purpose |
|---|---|
| `crates/engine/src/download.rs` | V2 core: `ConnectionMode`, `Options.connection_mode`, adaptive supervisor ramp-up, `Snapshot` requested/retries/failed counters, `active_connections()`/`receiving_connections()`, retry/failure accounting, requested-connections recording |
| `crates/engine/src/lib.rs` | Re-export `ConnectionMode` |
| `crates/engine/src/remotezip.rs` | `Snapshot` literal updated for new fields |
| `crates/cli/src/lib.rs` | `--adaptive` on `get`/`resume`; JSON progress/done connection metrics; final snapshot before wait |
| `crates/app/src/settings.rs` | `adaptive_connections` setting (legacy default false, VIP default true), tests |
| `crates/app/src/app.rs` | Pass `connection_mode` from settings into engine options; debug summary line |
| `crates/app/src/options.rs` | VIP page "Adaptive connections..." checkbox (i18n) |
| `crates/app/src/aria2.rs` | Report active connections instead of spawned worker count |
| `crates/app/src/model.rs` | `Snapshot` literal updated for new fields |
| `crates/app/src/archtest.rs` | `Snapshot` literal updated for new fields |
| `crates/app/src/torrents.rs` | `Snapshot` literal updated for new fields |
| `crates/debrid/src/torrents.rs` | Copy requested/retry/failed metrics from inner snapshot |
| `crates/app/tests/cli_json.rs` | Assert new JSON metrics; add adaptive CLI end-to-end test |
| `docs/connections-and-speed.md` | Document 256 cap, fresh VIP 128 default, adaptive mode |
| `docs/options.md` | "Allow more than 32 connections" now states 256 |
| `docs/command-line.md` | Document `--adaptive` and new JSON fields |
| `i18n/en.tsv` | Extracted new "Adaptive connections..." string |

## New (untracked, intended)

| File | Purpose |
|---|---|
| `crates/engine/tests/v2_connections.rs` | Engine V2 integration tests (256 fixed, adaptive ramp, retry metrics) |
| `tools/bench/v2_connections.py` | Linux/WSL local benchmark harness (labserver + CLI, CSV/JSON/logs, SHA-256) |
| `tools/audit/licenses.py` | Cargo metadata licence inventory generator |
| `tools/audit/license_flags.py` | Small licence-flag filter over generated JSON |
| `reports/idm-vip-v2/*` | Required audit/plan/test/benchmark/security/license/acceptance reports and raw data |

## Not changed intentionally

- No changes to `.github/workflows/` (audited only).
- No changes to IPC automation schema (`docs/automation-api.schema.json`).
- No changes to release/publish scripts, signing, or self-update.
- No dependency additions/removals in `Cargo.toml` / `Cargo.lock`.
- No website English source files changed; website translation regeneration not run.
