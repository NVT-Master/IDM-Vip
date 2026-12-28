# Architecture Plan — IDM-Vip V2 (Connection Engine & Observability)

## 1. Goals

1. Keep Mister Download Manager's existing engine guarantees (resume safety, validators, checksums,
   host limits, rate limiting, slow-worker shedding, FTP/FTPS, remote-zip, site modules).
2. Make the 256-connection ceiling observable and accurate across UI, CLI, automation and aria2 RPC.
3. Add an **adaptive** connection mode that starts small (4 or fewer) and grows only while data is
   actually arriving and no retry occurred, respecting requested, learned-host and file-size caps.
4. Preserve full backward compatibility: default library and saved-settings behaviour stays fixed
   all-at-once; fresh VIP settings opt into adaptive; CLI `--adaptive` is opt-in.
5. Provide a reproducible, cross-platform (Linux/WSL) benchmark harness against the local
   `mdm-labserver`, never public servers, with per-run CPU/RSS, throughput, timings, retry/failure
   counts and SHA-256 verification.

## 2. Engine data model changes (`crates/engine/src/download.rs`)

### 2.1 Connection mode

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionMode {
    #[default]
    Fixed,
    Adaptive,
}
```

- Added to `Options` as `connection_mode: ConnectionMode`, default `Fixed`, so every existing
  `Options { ..Options::default() }` and serialized config stays fixed.
- Re-exported from `mdm_engine` so CLI/app use the same type (`mdm_engine::ConnectionMode`).
- Constants: `ADAPTIVE_INITIAL = 4`, `ADAPTIVE_TICK = 25 ms` (tuned from 50 ms after measured latency validation).

### 2.2 Snapshot observability

`Snapshot` gained:

| Field | Meaning |
|---|---|
| `requested_connections: u32` | Effective limit the download asked for (already clamped by site rules, `Options`, learned host cap and file size) |
| `active_connections()` | Number of worker/probe connections currently alive (`ConnStatus::Active` / connecting / receiving, i.e. not idle/done) |
| `receiving_connections()` | Connections currently transferring bytes (used for the existing CLI `connections` field) |
| `retries: u64` | Number of retry sleeps performed by probes/workers |
| `failed_connections: u64` | Number of connections that permanently failed after retries |

Implementation notes:
- `Shared` holds atomic counters (`retries`, `failed_connections`); probe and worker retry paths
  increment `retries`; permanent failure paths increment `failed_connections`.
- `Snapshot::requested_connections` is filled during `segmented()` from the effective context
  (`ctx.opts.connections()` after caps). Other download kinds (single stream, remote-zip, torrent
  view) report `0` or copy the inner download's snapshot (`mdm-debrid`).
- `Options::default()` unchanged.

### 2.3 Adaptive supervisor

In `supervise()` the existing worker set is driven by `JoinSet::join_next()` with cancellation.
In adaptive mode a `tokio::time::interval(ADAPTIVE_TICK)` branch is added to the `select!` (25 ms):

- `ramp` is true only in Adaptive mode.
- Initial pool size is `min(ADAPTIVE_INITIAL, effective_max)`; the remaining connections are
  reserved for growth (`held` workers or a pending addition count) so segmentation still follows
  the planner.
- Every tick:
  - Compare total bytes received since the last tick.
  - If bytes increased **and** the retry counter has not changed, grow the active limit by
    doubling (`limit = min(limit * 2, effective_max)`), spawning additional workers for remaining
    segments up to the new limit.
  - If no bytes arrived (stall) or any retry happened since the last tick, hold the current limit.
- The planner remains the single serializer of segment state, so resume state and overlap checks
  are unaffected.
- Fixed mode: `ramp` is false, ticker branch is disabled, all workers are spawned as before.

Invariants:
- Adaptive limit never exceeds `effective_max` (requested `connections`, learned host limit, file
  size).
- The number of live workers never exceeds the current adaptive limit plus already-finished
  workers being joined.
- Retry metrics are incremented at the same points where retry sleeps happen, so the adaptive
  signal is exact and lock-free.

## 3. Application integration

- `Settings` (`crates/app/src/settings.rs`):
  - `adaptive_connections: bool` with `#[serde(default = "legacy_adaptive_connections")]` (false).
  - `vip_defaults()` sets `adaptive_connections: true`.
  - `Default for Settings` starts false, then VIP defaults override fresh state.
- `App` (`crates/app/src/app.rs`) maps `settings.adaptive_connections` to
  `Options::connection_mode`.
- Options UI (`crates/app/src/options.rs`): VIP page checkbox
  "Adaptive connections (start with 4, add more while data flows)" at the existing VIP layout;
  text registered through `crate::i18n` and extracted with `python tools/i18n/extract.py`.
- aria2 (`crates/app/src/aria2.rs`): `connections` now uses `s.active_connections()`.

## 4. CLI contract

- `get` and `resume` accept `--adaptive` (boolean flag). Without it, fixed mode.
- JSON `progress` line adds: `active_connections`, `requested_connections`, `retries`,
  `failed_connections`. Existing `connections` remains receiving connections.
- JSON `done` line adds: `requested_connections`, `retries`, `failed_connections`. Existing fields
  unchanged.
- Final snapshot is captured before `dl.wait()` consumes the download handle.
- Help/docs updated: `docs/command-line.md`.

## 5. Tests

- `crates/engine/tests/v2_connections.rs` (uses `mdm-labserver`, loopback):
  - `fixed_mode_uses_256_connections`: 16 MiB / 256 limit, checks byte-for-byte content, many
    ranged requests, concurrency >= 64, requested=256, no retries/failures.
  - `adaptive_mode_starts_small_and_ramps_up`: 16 MiB / 16 limit, latency 200 ms, checks early
    active <= 4 (before data), grows past 4, never > 16, requested=16, content exact.
  - `retry_metrics_count_transient_failures`: `fail_first=3`, checks retries >= 3, failed=0.
- `crates/app/tests/cli_json.rs`:
  - Existing JSON test asserts the new fields on progress/done.
  - New `adaptive_download_works_and_reports_requested_connections` runs the app binary in CLI
    mode against labserver.
- `crates/app/src/settings.rs`: fresh VIP settings have `adaptive_connections == true`; legacy
  saved JSON keeps `false`; `max_connections == 128`.

## 6. Benchmark harness (`tools/bench/v2_connections.py`)

- Runs local `mdm-labserver` per scenario with fault strings
  (`rate=`, `latency_ms=`, `max_conns=`, `drop_after=`, `drop_every=`, `slow_every=`,
  `slow_rate=`), starts the app in `--cli --json get` mode, records:
  - requested/active max/receiving max/segments max,
  - `duration_s` from the `done` event, wall time, throughput MiB/s,
  - CPU user/sys from `os.wait4` (`ru_utime`/`ru_stime`) and peak RSS (`ru_maxrss`),
  - retries/failed connections,
  - server request count, 206 count, peak concurrent requests and fault outcomes from labserver's
    JSON log,
  - SHA-256 of the downloaded file compared against a separate single-connection reference run.
- Scenarios: connection sweep (`1,2,4,8,16,32,64,128,192,256`, 5 runs each), adaptive vs fixed at
  16/64/256, latency 150 ms (fixed vs adaptive 32), server `max_conns=8` with 64 requested,
  drops (`drop_every=3`), and slow connections (`slow_every=4`). All runs use generated local
  content; every run verifies size and SHA-256 plus `--checksum sha256:...` passed to the CLI.
- Raw outputs: `reports/idm-vip-v2/raw/benchmark_runs.csv`,
  `reports/idm-vip-v2/raw/benchmark_results.json`, and per-run logs under
  `reports/idm-vip-v2/raw/runs/<run_id>/` (`stdout.jsonl`, `stderr.txt`, `labserver.jsonl`).

## 7. Non-goals / follow-ups

- No HTTP/2/3, no per-connection QoS, no change to the default fixed behaviour, no WAN tests.
- Advanced adaptive controller (AIMD, RTT/loss feedback, per-host profiling) is future work; the
  current rule is intentionally conservative and independently testable.
- GUI screenshots and real-browser e2e remain manual/CI steps due to the environment.
