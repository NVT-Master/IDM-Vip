# Final Validation — IDM-Vip V2

Date: 2026-12-28
Branch: `feature/idm-vip-v2-complete` (working tree remains uncommitted; no reset/clean/commit/push)

## 1) Current-state protection

- `git status --short`: 17 modified files, 4 untracked paths (`crates/engine/tests/v2_connections.rs`, `reports/`, `tools/audit/`, `tools/bench/v2_connections.py`).
- `git branch --show-current`: `feature/idm-vip-v2-complete`.
- Existing V2 code/reports were preserved; no destructive git operations used.
- Prior reports in `reports/idm-vip-v2/` were read before this pass.

## 2) Adaptive connections investigation (requested)

### Issue investigated
Benchmark anomaly: fixed 32 = 7.98 MiB/s median vs adaptive 32 = 5.32 MiB/s median (8M, `rate=2M&latency_ms=150`, 32 connections, 5 runs).

### Root-cause evidence
- The adaptive supervisor doubled the pool only on healthy 50ms ticks (`ADAPTIVE_TICK=50ms`, start 4).
- Labserver request log for one adaptive-32 run on the same scenario showed ramp waves at ~+0ms/+52ms/+101ms/+152ms after first spawn (4->8->16->32), matching 50ms tick doubling.
- With 150ms per-connection latency and an 8MB/2MBps profile (~1s ideal), this delayed full parallelism enough to reduce throughput.

### Change made (minimal, measured)
- `crates/engine/src/download.rs`: `ADAPTIVE_TICK` changed from `50ms` to `25ms`.
- No other adaptive logic changed (still starts at 4, still doubles only on progress with no retry, still holds on stall/retry, still respects caps).

### Before/after measurement (same local harness conditions, 5 runs each)
Source of "before": `reports/idm-vip-v2/raw/benchmark_results.json` (original run, debug app). "After": post-fix debug rebuild (`raw/post_fix_latency_compare.json`).

| Mode | Before median MiB/s | Before median s | After median MiB/s | After median s | SHA-256 |
|---|---:|---:|---:|---:|---:|
| Fixed 32 | 7.9819 | 1.0023 | 7.9878 | 1.0015 | all match |
| Adaptive 32 | 5.3199 | 1.5038 | 7.9911 | 1.0011 | all match |

Result: the adaptive penalty in this scenario is removed (adaptive ≈ fixed within noise) while preserving the "start small" behavior.

### Not implemented (needs more evidence)
- RTT/throughput controller, hysteresis, connection shedding on throughput decay, per-host adaptive profile. These require broader workload evidence; the 25ms tick fix addressed the measured regression with minimal risk.

## 3) 256-connection verification

| Check | Status | Evidence |
|---|---|---|
| Engine cap/option plumbing | PASS | `MAX_CONNECTIONS_UNLOCKED=256`; `Options` accepts/clamps; engine test uses 256 |
| Settings/UI | PASS (code) / NEEDS MANUAL VERIFICATION (GUI) | settings default VIP 128, `many_connections` allows 256; VIP/options page present; no GUI run |
| CLI | PASS | `-c/--connections` 1..=256; `--adaptive` supported |
| JSON progress/done | PASS | fields observed in CLI JSON and tests (`active_connections/requested_connections/retries/failed_connections`) |
| IPC/RPC | PASS (static) | IPC schema unchanged; aria2 adapter now uses `active_connections()` (code review) |
| Actual 256 download | PASS | `v2_connections` fixed 256 test PASS; benchmark fixed 256: 5/5 runs, SHA-256 match, server peak concurrency 256 |
| Server limit 8 / requested 64 | PASS | benchmark `server_cap` 5/5 SHA-256 match, 646 retries total, no failed connections |
| No Range / 429 / 5xx / network loss / resume / many concurrent | PARTIAL / NOT RUN | existing engine tests cover many cases but full workspace not green; no new dedicated 429/5xx/network-loss/resume/parallel-download campaign executed in this pass |

## 4) Benchmark refinement

- Used local `mdm-labserver` only (no public server).
- Original 90-run raw data preserved: `raw/benchmark_runs.csv`, `raw/benchmark_results.json`, `raw/runs/*`.
- Found and fixed benchmark reference-hash bookkeeping bug (stale `ref.bin` because app does not overwrite). Raw run data kept; expected hashes corrected with independently verified references; all 90 runs SHA-256 match. Script fixed (`unique ref filename`).
- Post-fix latency comparison added as separate artifact: `raw/post_fix_latency_compare.json`.
- Did not rerun the full 90-run matrix after the 25ms tick change (time/cost); the specific regressed scenario was re-measured (5 fixed + 5 adaptive) and passed.

## 5) Tests/builds (this pass + prior evidence)

| Command / gate | Status | Notes |
|---|---|---|
| `cargo fmt --all -- --check` | PASS | after 25ms tick change |
| `cargo clippy --workspace --all-targets -j 4` | PASS (pre-existing warning) | prior run; no code changes after except 1-const tick |
| `cargo test -p mdm-engine --test v2_connections` | PASS | after 25ms tick change (3/3) |
| `cargo test -p mdm-ipc -j 4` | PASS | 84 passed |
| `cargo test -p mdm-engine -p mdm-cli -j 4` (targeted) | PASS WITH ENV FAILURE | drive integration 5 failures reproduced on clean base `8cbb866` in same WSL env (FileChanged/never started) => not V2 regression |
| `cargo test --workspace` | NOT RUN (full green) | not completed in this environment; targeted crates/tests run |
| `cargo build -p mdm-app -j 4` | PASS | debug build |
| `cargo build --release -p mdm-labserver -j 4` | PASS |  |
| `cargo build --release --workspace` | FAIL (env/OOM) | prior attempt: SIGKILL compiling `mdm-app` with fat LTO (`codegen-units=1`, `lto=fat`, `opt-level=s`) at ~7.1GB RSS in 7.7GB WSL VM. No release-profile change made. |

### Drive-test investigation
- Reproduced failing case on clean base commit `8cbb866` in same WSL env (`the_virus_scan_page_is_confirmed_through_its_form` => FileChanged).
- Classification: **environment/pre-existing in this WSL setup**, not caused by V2 changes.

## 6) Windows / browser validation

| Item | Status |
|---|---|
| Windows release build / GUI smoke | BLOCKED (no Windows Rust/MSVC toolchain in this session) |
| Windows settings/256/fixed-adaptive/pause-resume-cancel GUI | NEEDS MANUAL VERIFICATION |
| Browser extension real e2e (Chrome/Chromium/Firefox) | NOT RUN / BLOCKED (no packed extension + real browser harness here) |
| Extension logic checks | PASS (151/151, prior run) |

## 7) Security / dependency

- Static audit completed (`SECURITY_REPORT.md`): no new high/critical issue found in V2 diff.
- License inventory generated (`LICENSE_REPORT.md`, raw JSON/CSV): 976 third-party packages, 0 missing license metadata.
- `cargo-audit` / `cargo-deny`: NOT RUN (tools not installed in WSL). CI workflows exist.
- No large dependency updates performed.

## 8) Artifacts added/updated in this pass

- New: `reports/idm-vip-v2/FINAL_VALIDATION.md`, `reports/idm-vip-v2/raw/post_fix_latency_compare.json`
- Updated: `reports/idm-vip-v2/EXECUTIVE_SUMMARY.md`, `TEST_REPORT.md`, `BENCHMARK_REPORT.md`, `KNOWN_ISSUES.md`, `FINAL_ACCEPTANCE.md`
- Code change (minimal): `crates/engine/src/download.rs` (`ADAPTIVE_TICK` 50ms -> 25ms)

## 9) Final verdict

**PASS WITH LIMITATIONS**

- Measured V2 goals are met for the validated scope: 256 connections supported/verified, adaptive mode works, and the measured adaptive latency penalty was fixed by evidence-backed tuning.
- Not release-ready yet due to: no Windows GUI/installer/browser real-e2e validation, no full-workspace green test run in clean CI environment, and release workspace build blocked by WSL memory/LTO constraints.
