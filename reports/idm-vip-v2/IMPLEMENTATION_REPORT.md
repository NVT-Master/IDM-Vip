# Implementation Report — IDM-Vip V2

Date: 2026-12-28
Branch: `feature/idm-vip-v2-complete` (uncommitted working tree on top of `idm-vip-v1` @ `8cbb866`)

## 1. Summary of changes

| Area | Change | Files |
|---|---|---|
| Engine | Added `ConnectionMode::{Fixed, Adaptive}` (serde lowercase, default `Fixed`) to `Options`; exported from `mdm_engine` | `crates/engine/src/download.rs`, `crates/engine/src/lib.rs` |
| Engine | Added `Snapshot` metrics: `requested_connections: u32`, `retries: u64`, `failed_connections: u64`, plus `active_connections()` / `receiving_connections()` helpers | `crates/engine/src/download.rs` |
| Engine | `Shared` atomics count retries and permanently failed connections; propagated into snapshots | `crates/engine/src/download.rs` |
| Engine | Adaptive supervisor: starts with `min(4, max)` connections, doubles up to effective limit on each 25 ms tick (tuned from 50 ms after measured validation) only when bytes received grew and retries did not change; holds on stall/retry; respects requested/learned/size caps | `crates/engine/src/download.rs` |
| Engine | `requested_connections` recorded during `segmented()` from effective options | `crates/engine/src/download.rs` |
| Engine | Adapted all `Snapshot` literal constructors for new fields (zero or copied from inner download) | `crates/engine/src/remotezip.rs`, `crates/app/src/model.rs`, `crates/app/src/archtest.rs`, `crates/app/src/torrents.rs`, `crates/debrid/src/torrents.rs` |
| App | New `Settings::adaptive_connections` with legacy-safe serde default `false`; `vip_defaults()` sets `true`; `Default` false | `crates/app/src/settings.rs` |
| App | `App` passes `settings.adaptive_connections` as `Options::connection_mode`; debug settings summary prints it | `crates/app/src/app.rs` |
| App UI | VIP options page checkbox "Adaptive connections (start with 4, add more while data flows)"; i18n text extracted (`i18n/en.tsv`) | `crates/app/src/options.rs`, `i18n/en.tsv` |
| App aria2 | aria2 RPC `connections` now reports `active_connections()` instead of spawned worker count | `crates/app/src/aria2.rs` |
| CLI | `--adaptive` flag on `get` and `resume`; JSON `progress` adds `active_connections`, `requested_connections`, `retries`, `failed_connections`; JSON `done` adds `requested_connections`, `retries`, `failed_connections`; final snapshot captured before `wait()` | `crates/cli/src/lib.rs` |
| Tests | New engine integration tests: 256-connection fixed download, adaptive ramp-up, retry metrics | `crates/engine/tests/v2_connections.rs` (new) |
| Tests | CLI JSON test extended for new fields; new adaptive CLI test | `crates/app/tests/cli_json.rs` |
| Tests | Settings tests for VIP adaptive default and legacy saved settings | `crates/app/src/settings.rs` |
| Tooling | New cross-platform benchmark harness against local labserver with per-run CPU/RSS, SHA-256 verification and per-run logs | `tools/bench/v2_connections.py` (new) |
| Tooling | Dependency licence inventory generator + flag helper | `tools/audit/licenses.py`, `tools/audit/license_flags.py` (new) |
| Docs | Connection defaults/cap updated to 256; adaptive mode documented; CLI `--adaptive` and JSON fields documented | `docs/connections-and-speed.md`, `docs/options.md`, `docs/command-line.md` |
| Reports | All reports and raw data under `reports/idm-vip-v2/` | this directory |

## 2. Compatibility contract

- `Options::default()` still uses `ConnectionMode::Fixed` and 8 connections: library users and
  existing tests behave identically.
- Existing saved settings deserialize with `adaptive_connections = false` (fixed), so upgrading
  does not silently change connection behaviour. Fresh VIP defaults (no setting yet / Restore VIP
  defaults) enable adaptive mode.
- CLI default remains fixed; `--adaptive` opts in.
- Existing CLI JSON keys are unchanged; new keys are additive.
- IPC automation schema is untouched (no `docs/automation-api.schema.json` change).

## 3. Adaptive supervisor details

- Initial pool: `max.min(ADAPTIVE_INITIAL)` where `ADAPTIVE_INITIAL = 4`, at least 1.
- `max` is the minimum of: requested connections (after site rules), learned host cap, and
  file-size-based cap (`INITIAL_PIECE`-based, preserving existing small-file behaviour).
- Browser-like/POST "held" flows still start with scouts and wait for a 206; in adaptive mode after
  ranges are confirmed the pool starts small (`max(min(4+1, max))`) and then ramps.
- Ticker (`ADAPTIVE_TICK = 25 ms`, tuned from 50 ms after latency benchmark evidence; `MissedTickBehavior::Delay`) checks `shared.received` and
  `shared.retries`; growth only if both progress and no new retries.
- Growth doubles total spawned workers (`next_id * 2`, min `next_id + 1`, capped at `max`); the
  ticker stops once `max` is reached. Fixed mode keeps `ramp = false`, ticker branch disabled.
- Existing worker respawn behavior (`set.is_empty()` -> spawn one) preserved.

## 4. Metrics semantics

- `requested_connections`: effective limit for segmented downloads; `0` for single-stream,
  remote-zip and torrent pseudo-snapshots that do not run the segmented supervisor.
- `retries`: increments in probe/worker retry loops whenever a transient error is retried (including
  before an optional delay) and in the first-request retry helper.
- `failed_connections`: increments when a connection permanently fails (exhausted retries / fatal
  error), not when a worker retires normally due to a learned host cap.
- `active_connections()`: connections in `Connecting`, `Receiving` or `Retrying` status.
- `receiving_connections()`: connections in `Receiving` status (this stays the CLI `connections`
  field and is what aria2 previously mis-reported; aria2 now uses `active_connections()`).

## 5. Tests added

- `crates/engine/tests/v2_connections.rs`:
  - `fixed_mode_uses_256_connections`: `rate=1M&latency_ms=20`, 16 MiB, 256 requested; verifies
    exact content via `mdm_labserver::content::fill`, `requested_connections == 256`, >= 128
    ranged (206) requests, server log concurrency >= 64, zero retries/failures.
  - `adaptive_mode_starts_small_and_ramps_up`: `rate=512K&latency_ms=200`, 16 MiB, 16 requested;
    verifies no more than 4 active connections before data arrives (first 150 ms while
    `downloaded == 0`), grows above 4 and never above 16, exact content, zero retries/failures.
  - `retry_metrics_count_transient_failures`: `fail_first=3`; verifies download succeeds,
    `retries >= 3`, `failed_connections == 0`, `requested_connections == 4`.
- `crates/app/tests/cli_json.rs`:
  - Existing test now asserts new progress/done fields and `requested_connections == 8`.
  - `adaptive_download_works_and_reports_requested_connections`: runs `--json get ... -c 16
    --adaptive`, asserts done size, requested 16, progress fields.
- `crates/app/src/settings.rs`:
  - `vip_defaults_sets_128_and_two_sourceforge_patterns` asserts `adaptive_connections == true`.
  - `legacy_saved_settings_keep_fixed_connections` deserializes a minimal old settings JSON and
    asserts `adaptive_connections == false` and `max_connections == 8`.

## 6. Known limitations of this implementation

- Adaptive growth is a simple progress/retry heuristic; no RTT/loss model, no per-host adaptive
  profile history, no asymmetric decrease (it holds rather than shrinks; workers may still retire
  via existing learned-host-cap logic).
- Benchmarks run on loopback inside WSL2; results are not indicative of WAN behaviour.
- Real-graphical-UI and Windows-native builds were not executed in this environment.
- Peak active connections is not stored in the engine snapshot; the benchmark uses labserver's
  log-derived peak concurrency plus CLI progress samples for the "active" column.
