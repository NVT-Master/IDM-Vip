# Executive Summary — IDM-Vip V2

## What was requested

Full audit and upgrade of the IDM-Vip fork (Mister Download Manager v0.5.2 base, branch
`idm-vip-v1` @ `8cbb866`) for: engine V2 (up to 256 connections, adaptive connection mode,
recovery), security/license audit, tests/benchmarks, docs, and 12 report files under
`reports/idm-vip-v2/`.

## What was delivered

- **Code (V2, uncommitted):**
  - `ConnectionMode::{Fixed, Adaptive}` in the engine with conservative ramp-up: starts at
    `min(4, max)`, doubles every 25 ms only while bytes advance and no retry occurs, holds on
    stall/retry, never exceeds requested/learned/size caps.
  - Snapshot observability: `requested_connections`, `active_connections()`,
    `receiving_connections()`, `retries`, `failed_connections`.
  - CLI: `--adaptive` for `get`/`resume` and additive JSON metrics.
  - App: `adaptive_connections` setting (fresh VIP defaults on, legacy saved settings remain fixed),
    VIP options checkbox, debug summary, aria2 active-connection count fix.
  - Docs/i18n updated for 256 cap and adaptive mode.
- **Verification (real):**
  - `cargo fmt --all -- --check`: PASS.
  - `cargo clippy --workspace --all-targets -j 4`: PASS (one pre-existing `mdm-app` warning).
  - New engine V2 tests: 3/3 PASS (256 connections, adaptive ramp-up, retry metrics).
  - `cargo test -p mdm-ipc -j 4`: PASS (84/84).
  - Extension logic tests: 151/151 PASS (`node tools/extension/test.mjs`).
  - Debug builds: `mdm-app` and `mdm-labserver` built in WSL.
  - Local benchmark: 90 runs, 5 per configuration, connection sweep 1..256 plus adaptive/fault
    scenarios, all SHA-256 verified. Raw CSV/JSON/logs in `reports/idm-vip-v2/raw/`.
- **Reports:** 13 reports + raw benchmark/license data (includes `FINAL_VALIDATION.md`).

## Key measured findings

- 256 connections works correctly (SHA-256 verified) in local labserver sweep.
- On the tested local 4 MiB/s/5 ms profile, throughput peaked around 16-64 fixed connections;
  256 fixed was slower and used more CPU/RSS (overhead, not WAN).
- Adaptive 256 requested ramped to observed peak 169 concurrent (not all-at-once) and remained
  correct.
- Original latency case showed adaptive startup penalty (7.98 vs 5.32 MiB/s median). After
  evidence-backed `ADAPTIVE_TICK` 50ms->25ms retune, post-fix re-measure (5 runs, same scenario)
  showed adaptive 7.991 MiB/s vs fixed 7.988 MiB/s (SHA-256 OK).
- Server-cap and drop-fault scenarios completed with retries and correct SHA-256.

## Limits / honesty

- No Windows GUI/installer run, no real-browser e2e, no Android build.
- `cargo build --release` (workspace, fat LTO) OOM-killed in 7.7 GB WSL; release `mdm-labserver`
  and debug `mdm-app` were built. Bench numbers are debug-app/WSL-loopback numbers.
- Full `cargo test --workspace` was not completed as one green run; drive integration tests fail
  in this WSL env on the clean base commit too (environment/pre-existing, not V2 regression).
- No public-server benchmarks; no WAN claims.
- No commit/push/release performed.

## Verdict

**PASS WITH LIMITATIONS** — V2 engine/CLI/settings/docs/tests/bench evidence are real and
consistent for the changed scope, but Windows/GUI/packaging, full-workspace green tests in a
clean environment, and release-profile build verification remain required before release.
