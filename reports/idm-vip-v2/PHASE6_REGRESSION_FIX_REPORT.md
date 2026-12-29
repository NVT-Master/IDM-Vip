# Phase 6 - Regression Fixes and Baseline Reconciliation Report

Date: 2026-12-29  
Branch: `feature/idm-vip-v2-complete`  
HEAD: `9c9cb8aa4c15acc51c36aabdf84d05e62f2eb633` (`feat(v2): adaptive connections, 256-conn validation, reports`)  
Base/parent: `8cbb8662e754e9a9004ba4baa73cc51200228c6f` (`snapshot: IDM VIP v1 (Group B + conn cap 256 + review fixes)`)  
No commit, push, merge, tag, or release was performed.

## 1. Executive summary and verdict

Phase 6 fixed the V2 `cli_json` `requested_connections` regression, reconciled the stale 128-vs-256 settings expectation, and baseline-compared every observed `mdm-engine` drive/unlock failure against clean base `8cbb866`.

Key outcomes:

- `requested_connections` is now seeded from the requested download options before the first progress event in every `Download` start/resume path, while preserving the existing JSON schema and download behavior.
- `cli_json` now passes all 5 tests, including first/later progress events for fixed mode, adaptive mode, resume, and an initialization failure.
- The stale settings test that expected 128 for an unlocked 500-connection exception now expects the designed ceiling of 256. Fresh IDM VIP defaults remain 128 connections with the unlock enabled; legacy saved settings remain 8 connections in fixed mode. Stale ceiling wording in English docs and an i18n comment was corrected.
- All 7 failures in the final full workspace test run (`6` in `mdm-engine --test drive`, `1` in `mdm-engine --test unlock`) were reproduced identically on clean base `8cbb866` in a temporary detached worktree. They are classified **PRE-EXISTING**, not V2 regressions. No drive/unlock source was changed and no test was weakened or skipped.
- Formatting, Clippy (`-D warnings`), CI analyzer tests, extension checks, targeted V2 tests, and `mdm-ipc` tests pass. The full workspace suite is still non-green solely because of the 7 pre-existing drive/unlock failures.
- Release build, Windows build/GUI checks, real-browser E2E, and external audit tooling remain environment-blocked/unavailable as recorded in Phase 5.

**Phase 6 verdict: PASS WITH LIMITED.** The Phase 6 regression fixes and reconciliation are complete and verified, but the repository is **not release-ready** while the pre-existing drive/unlock failures remain and release/Windows/GUI verification is unavailable in this environment.

## 2. Git baseline and working-tree inventory

### Repository state

- Branch: `feature/idm-vip-v2-complete`.
- HEAD: `9c9cb8a`.
- Base used for comparison: `8cbb866`.
- Staged changes: none (`git diff --cached --name-only` empty).
- No destructive Git command (`reset --hard`, `clean -fd`, branch rewrite/restore) was used; pre-existing uncommitted changes were preserved.
- Temporary baseline worktree: detached worktree at `8cbb866` under `C:\Users\Admin\AppData\Local\Temp\opencode\mdm-base-8cbb866`, with separate Cargo target `/home/admin/mdm-base-target`; removed after comparison. `git worktree list` shows only the main `D:/IDM-Vip` working tree.

### Tracked modified files

Net working-tree diff: **16 tracked files**, `472 insertions(+), 330 deletions(-)`.

| File | Phase 6 participation | Tracked diff stat |
|---|---|---:|
| `crates/engine/src/download.rs` | Seeded/updated `requested_connections` (plus earlier uncommitted work retained) | 197 lines changed |
| `crates/app/tests/cli_json.rs` | First/later-event assertions; resume and init-failure tests | 138 lines changed |
| `crates/app/src/settings.rs` | Reconciled stale unlocked-exception expectation to 256 | 6 lines changed |
| `crates/app/src/requestedit.rs` | Updated i18n context comment from 128 to 256 | 2 lines changed |
| `docs/aria2-rpc.md` | Corrected stale 32/128 connection ceiling to 32/256 | 2 lines changed |
| `docs/command-line.md` | Corrected stale video `-c` range from 1..128 to 1..256 | 2 lines changed |
| `docs/options.md` | Clarified fresh IDM VIP default of 128 beside the 8 default | 2 lines changed |
| `crates/app/src/app.rs` | Pre-existing uncommitted work, preserved | 2 lines changed |
| `crates/app/src/phonekit.rs` | Pre-existing uncommitted work, preserved | 274 lines changed |
| `crates/crash/src/report.rs` | Pre-existing uncommitted work, preserved | 15 lines changed |
| `crates/debrid/src/torrents.rs` | Pre-existing uncommitted work, preserved | 2 lines changed |
| `crates/engine/src/limiter.rs` | Pre-existing uncommitted work, preserved | 4 lines changed |
| `crates/engine/src/slowdisk.rs` | Pre-existing uncommitted work, preserved | 13 lines changed |
| `crates/engine/tests/p1_reliability.rs` | Pre-existing uncommitted work, preserved | 111 lines changed |
| `crates/engine/tests/v2_connections.rs` | Pre-existing uncommitted work, preserved | 30 lines changed |
| `tools/ci/affected.py` | Pre-existing uncommitted work, preserved | 2 lines added |

### Untracked files preserved

- `.github/workflows/v2-release-gate.yml` (Phase 5 artifact-path fix, untouched in Phase 6).
- `reports/idm-vip-v2/CI_PREFLIGHT_REPORT.md`
- `reports/idm-vip-v2/CI_SETUP_REPORT.md`
- `reports/idm-vip-v2/CLIPPY_CLEANUP_REPORT.md`
- `reports/idm-vip-v2/PHASE3_CI_REPAIR_REPORT.md`
- `reports/idm-vip-v2/PHASE4_FINAL_CLIPPY_REPORT.md`
- `reports/idm-vip-v2/PHASE5_FINAL_VALIDATION_REPORT.md`
- `reports/idm-vip-v2/PHASE6_REGRESSION_FIX_REPORT.md` (this report)

`git diff --check` exits `0` (no whitespace errors). No build artifacts or test logs were added to the repository; temporary logs and comparison scripts were kept outside the working tree.

## 3. `cli_json` V2 regression: root cause and fix

### Root cause

- V2 commit `9c9cb8a` added `Snapshot.requested_connections` and initialized it to `0` in `Download::spawn_showing`.
- It was only assigned when `segmented()` began, using `ctx.opts.connections()`.
- `crates/cli/src/lib.rs::watch` uses `tokio::time::interval(Duration::from_millis(500))`; Tokio's first tick fires immediately. The CLI could therefore emit its first JSON `progress` line before the spawned download task reached `segmented()`.
- That first line carried `requested_connections: 0`; later lines and `done` carried the real value (`8`/`16`), causing the V2 assertions on every progress event to fail deterministically while the download itself completed correctly.

### Fix in `crates/engine/src/download.rs`

- Compute `requested_connections = opts.connections()` in all `Download` spawn constructors:
  - `start_with`
  - `resume`
  - `resume_or_start`
  - `start_or_resume_own`
- Pass that value through `spawn` / `spawn_showing` and initialize the initial `Snapshot.requested_connections` with it.
- Update `Snapshot.requested_connections` after a service connection cap is applied in `run_fresh`.
- Retain the existing assignment in `segmented()` and preserve the existing `Snapshot` contract: "the connection limit this download asked for (after service caps, before learned/size limits)".
- `remotezip.rs` already initialized from `opts.connections()` and was left behaviorally unchanged.
- No JSON field was added, removed, or renamed; no download planning, adaptive algorithm, or segmented download behavior was changed.

## 4. `requested_connections` test coverage

`crates/app/tests/cli_json.rs` now covers the first and later events, completion, resume, and failure paths while retaining the existing JSON schema/download assertions.

| Test | Scenario | Assertions | Result |
|---|---|---|---|
| `a_download_reports_progress_then_done` | Fixed mode, 8 connections, `rate=4M&latency_ms=400` | At least two progress events; `progress[0]`, `progress[1]`, all progress, and `done` report 8; size/path/retry fields preserved | PASS |
| `adaptive_download_works_and_reports_requested_connections` | Adaptive mode, `--connections 16`, `rate=2M&latency_ms=400` | `progress[0]`, `progress[1]`, all progress, and `done` report 16; download completes with expected size | PASS |
| `resumed_download_reports_requested_connections_from_first_event` | Start 4-connection download, pause via engine state, resume with `--connections 12 --adaptive` | First/later/all progress and `done` report 12; resume state removed; final file is 4 MiB | PASS |
| `init_failure_reports_requested_connections_before_error` | Closed localhost port, `--connections 6 --adaptive` | Failing exit; progress line before error with requested 6; error field present | PASS |
| `failures_are_json_with_a_failing_exit_code` | Existing CLI JSON error behavior | JSON error and failing exit code preserved | PASS |

Targeted run: `cargo test -p mdm-app --test cli_json` -> **5 passed, 0 failed** (exit 0).

## 5. 128-vs-256 settings reconciliation

### Design evidence found in code and docs

| Item | Evidence | Conclusion |
|---|---|---|
| Fresh default | `Settings::default()` applies `vip_defaults`: `max_connections = 128`, `many_connections = true`, `adaptive_connections = true`, plus SourceForge rules and 128-connection exceptions | 128 is the fresh IDM VIP default, not the maximum |
| Legacy saved settings | Serde defaults use `legacy_max_connections` (8), `legacy_many_connections` (false), `legacy_adaptive_connections` (false); `legacy_saved_settings_keep_fixed_connections` asserts 8/fixed | Existing saved settings keep stock 8/fixed behavior until changed |
| Ceiling | `MAX_CONNECTIONS = 32`; `MAX_CONNECTIONS_UNLOCKED = 256`; `Settings::connection_limit()` returns 256 only when `many_connections` is true; `connections_for()` clamps exceptions to that limit | 256 is the explicit upper bound once "Allow more than 32 connections" is enabled |
| Existing docs | `docs/connections-and-speed.md` and `docs/options.md` already described stock/saved 8, fresh VIP 128, 1..32 or up to 256 when unlocked; `AUDIT.md` records the same design | Code and primary user docs were already aligned on 128 default / 256 ceiling |

### Stale expectations and wording reconciled

- `crates/app/src/settings.rs` test `connection_exceptions_and_proxy` had a stale expectation of `128` for a `big.org` exception of `500` after `many_connections = true`. With an exception folded to the unlocked limit, the designed result is `256`; the comment and exact assertion were updated to `256`. The test still checks the locked 32 ceiling, the unlocked default, exact values, and legacy locked settings; no assertion was removed or weakened.
- `docs/aria2-rpc.md`: "32, or 128 when Options allow more" -> "32, or 256 when Options allow more".
- `docs/command-line.md`: video `-c` "1 to 128" -> "1 to 256".
- `docs/options.md`: added the fresh IDM VIP default of 128 alongside the stock 8 default and existing 1..32 / unlocked-256 explanation.
- `crates/app/src/requestedit.rs`: updated the i18n translation-context comment from `(or 128)` to `(or 256)` to match `connection_limit()`; no user-visible string was changed and no catalog entry was added.

Targeted run: `cargo test -p mdm-app --lib settings::tests::connection_exceptions_and_proxy -- --nocapture` -> **1 passed, 0 failed** (exit 0). In the full workspace run, `mdm-app --lib` passed **1029 tests, 0 failed, 2 ignored**, including the fresh-VIP, legacy-saved, and ceiling tests.

## 6. `mdm-engine` drive/unlock baseline comparison and classification

### Method

A temporary detached Git worktree at clean base `8cbb866` was created outside the repository, built in a separate target directory (`/home/admin/mdm-base-target`), and run with:

- `cargo test -p mdm-engine --test drive --no-fail-fast`
- `cargo test -p mdm-engine --test unlock --no-fail-fast`

The current working tree was run with the same commands. Both trees used the same WSL2 Ubuntu 24.04 toolchain and local labserver tests.

### Baseline and current results

| Target | Base `8cbb866` | Final current tree | Failure set comparison |
|---|---|---|---|
| `mdm-engine --test drive` | 6 passed, 6 failed (20.03s) | 6 passed, 6 failed (20.08s) | Identical 6 failure names |
| `mdm-engine --test unlock` | 5 passed, 1 failed (2.33s) | 5 passed, 1 failed (2.31s) | Identical failure |

### Per-failure classification

| Failing test | Exact observed error/location | Base `8cbb866` | Current final run | Classification |
|---|---|---|---|---|
| `mdm-engine --test drive` `an_expired_confirmed_address_is_refreshed_through_the_link` | `FileChanged` at `crates/engine/tests/drive.rs:475:16` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test drive` `a_resource_key_is_kept` | `FileChanged` at `crates/engine/tests/drive.rs:393:16` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test drive` `the_virus_scan_page_is_confirmed_through_its_form` | `FileChanged` at `crates/engine/tests/drive.rs:211:16` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test drive` `drive_is_asked_with_a_browsers_agent` | `FileChanged` at `crates/engine/tests/drive.rs:139:16` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test drive` `every_link_form_downloads_the_file` | "the file changed on the server" at `crates/engine/tests/drive.rs:106:46` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test drive` `a_paused_drive_download_resumes` | `never started` at `crates/engine/tests/drive.rs:431:9` | FAILED | FAILED | **PRE-EXISTING** |
| `mdm-engine --test unlock` `a_download_begun_directly_continues_through_the_service_once_set_to` | `continued through the service: FileChanged` at `crates/engine/tests/unlock.rs:334:10` | FAILED | FAILED | **PRE-EXISTING** |

Observed flakiness note: an earlier current-tree parallel drive run also had a transient failure in `a_private_file_needs_the_browsers_sign_in` (`FileChanged`), which passed on clean base and passed again in the final current full workspace run. Isolated repeats of that test and `a_resource_key_is_kept` showed timing-sensitive pass/fail behavior in both trees. The final full-run failure set is the six drive failures plus one unlock failure listed above, all reproduced on the clean base; no V2-caused drive/unlock failure was identified.

### Why no source fix was applied to drive/unlock

- The same failures occur on the clean base commit, independent of Phase 6 changes.
- The tests and their drive/unlock test harness/validator behavior are unchanged by V2; `git diff 8cbb866 -- crates/engine` shows changes in `download.rs`, `lib.rs`, `limiter.rs`, `remotezip.rs`, `slowdisk.rs`, and tests `p1_reliability.rs`/`v2_connections.rs`, not the drive/unlock test files or a drive-specific implementation.
- Fixing them would be unrelated pre-existing work, and changing tests, ignoring failures, or masking them is outside Phase 6 constraints. They are left untouched and reported honestly.

## 7. Validation commands and results

All Rust/test commands ran in WSL2 Ubuntu 24.04 with `CARGO_TARGET_DIR=/home/admin/mdm-target` (cargo/rustc 1.101.0) unless noted.

| # | Command | Exit | Result |
|---|---|---:|---|
| 1 | `cargo fmt --all -- --check` | 0 | **PASS** - no formatting differences |
| 2 | `cargo clippy --workspace --all-targets -- -D warnings` | 0 | **PASS** - no Clippy errors; only pre-existing Cargo manifest warning `unused workspace dependency mdm-mcp` |
| 3 | `python3 -I -m unittest discover -s tools/ci/tests -v` | 0 | **PASS** - 39/39 tests |
| 4 | `node tools/extension/test.mjs` | 0 | **PASS** - `extension: 151 checks passed` |
| 5 | `cargo test -p mdm-engine --test v2_connections -- --nocapture` | 0 | **PASS** - 3/3 tests (`fixed_mode_uses_256_connections`, `adaptive_mode_starts_small_and_ramps_up`, `retry_metrics_count_transient_failures`) |
| 6 | `cargo test -p mdm-ipc` | 0 | **PASS** - 84/84 unit tests, doc-tests 0 |
| 7 | `cargo test -p mdm-app --test cli_json` | 0 | **PASS** - 5/5 tests |
| 8 | `cargo test -p mdm-app --lib settings::tests::connection_exceptions_and_proxy -- --nocapture` | 0 | **PASS** - 1/1 test |
| 9 | `cargo test --workspace --no-fail-fast` | 101 | **FAIL (pre-existing only)** - 2485 passed, 7 failed, 43 ignored |
| 10 | `git diff --check` | 0 | **PASS** - no whitespace errors |

### Full workspace test breakdown

`cargo test --workspace --no-fail-fast` aggregated across all executed test binaries and doc-tests:

```
2485 passed, 7 failed, 43 ignored
```

Failing targets (all other targets passed, including all doc-tests):

| Target | Passed | Failed | Ignored | Failing tests |
|---|---:|---:|---:|---|
| `mdm-engine --test drive` | 6 | 6 | 0 | 6 PRE-EXISTING drive tests listed in section 6 |
| `mdm-engine --test unlock` | 5 | 1 | 0 | `a_download_begun_directly_continues_through_the_service_once_set_to` |

Selected passing counts from the same run:

- `mdm-app --lib`: 1029 passed, 0 failed, 2 ignored.
- `mdm-app --test cli_json`: 5 passed, 0 failed.
- `mdm-engine --lib`: 277 passed, 0 failed, 2 ignored.
- `mdm-engine --test v2_connections`: 3 passed, 0 failed.
- `mdm-engine --test p1_reliability`: 33 passed, 0 failed.
- `mdm-ipc`: 84 passed, 0 failed.
- `mdm-torrent`: 115 passed, 0 failed.
- All other workspace test binaries and doc-tests reported 0 failures.

Comparison with Phase 5: Phase 5 had 2481 passed / 9 failed / 43 ignored. Phase 6 resolved the three `mdm-app` failures (settings stale expectation and two `cli_json` regression failures), added two new `cli_json` tests, and retained only the seven pre-existing engine failures.

## 8. Residual failures, blockers, risks, and scope limits

- **Pre-existing engine failures remain:** the six `drive` tests and one `unlock` test fail on clean base `8cbb866` as well as the current tree. They are unresolved upstream issues, not V2 regressions, and were not hidden or fixed in Phase 6.
- **Drive-suite timing sensitivity:** drive tests can fluctuate under parallel load; one earlier current run had an extra transient `a_private_file_needs_the_browsers_sign_in` failure that did not reproduce in the final full run and passed on clean base. The final failure inventory is the baseline-reproduced seven.
- **Full workspace tests are not green:** exit 101 due to the pre-existing drive/unlock failures only; lint, targeted tests, IPC, extension, CI analyzer, and all other workspace targets pass.
- **Release build remains blocked:** `cargo build --release --workspace` was not rerun in Phase 6 because the prior fat-LTO build exceeded the ~7.6 GiB WSL2 memory budget and was OOM-killed. Release profile settings (`lto = "fat"`, `codegen-units = 1`, `opt-level = "s"`) were not changed.
- **Platform/GUI/audit verification unavailable:** Windows Rust/MSVC/CMake/NASM, real Windows GUI runs, real-browser extension E2E, macOS build, GitHub Actions logs, `gh`, `actionlint`, `cargo-audit`, and `cargo-deny` remain unavailable in this environment, as detailed in Phase 5.
- **Documentation localization:** the three corrected English docs are the source for the multilingual website; localized site catalogs (`i18n/site/*.json`) still contain the older machine-translated ceiling wording and were not regenerated in Phase 6 because the translation workflow/credentials were not run. No user-visible Rust string was added or changed.
- **Non-engine test fixtures:** manual `Snapshot` fixtures in `crates/app/src/archtest.rs`, `crates/app/src/model.rs`, and `crates/app/src/torrents.rs` still construct `requested_connections: 0`; these are test/model fixtures, not the production engine progress path fixed here.

## 9. Final verdict and Phase 6 stop statement

**Verdict: PASS WITH LIMITED.**

- Phase 6 scope is complete: the `cli_json` V2 regression is fixed and covered for fixed, adaptive, resume, and initialization-failure first/later events; the 128-vs-256 design is established and stale test/docs wording is reconciled; all seven `mdm-engine` drive/unlock failures are classified as PRE-EXISTING from clean-base reproduction; targeted validation, formatting, Clippy, CI analyzer, extension checks, and IPC tests pass.
- Release readiness remains **NOT READY** because the full workspace test suite still has seven pre-existing drive/unlock failures and release/Windows/GUI/browser/audit verification could not be completed in this environment.
- No commit, push, merge, tag, or release was performed. Work stopped after creating `reports/idm-vip-v2/PHASE6_REGRESSION_FIX_REPORT.md`; Phase 7 was not started.
