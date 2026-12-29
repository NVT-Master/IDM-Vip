# Phase 3 — CI Failure + Workspace Clippy Cleanup + Release Gate Revalidation

Date: 2026-12-28  
Branch: `feature/idm-vip-v2-complete`  
No commit / no push / no merge / no tag / no release.

## 1. Git state

### Before (start of Phase 3)
- Branch: `feature/idm-vip-v2-complete`
- `git status --short`:
  - `M crates/engine/src/download.rs`
  - `M crates/engine/src/slowdisk.rs`
  - `M crates/engine/tests/v2_connections.rs`
  - `?? .github/workflows/v2-release-gate.yml`
  - `?? reports/idm-vip-v2/CI_PREFLIGHT_REPORT.md`
  - `?? reports/idm-vip-v2/CI_SETUP_REPORT.md`
  - `?? reports/idm-vip-v2/CLIPPY_CLEANUP_REPORT.md`
- `git diff --stat`: 3 files, 30+/40- (Phase 2 lint cleanup)

### After (end of Phase 3)
- `git status --short`:
  - `M crates/crash/src/report.rs`
  - `M crates/debrid/src/torrents.rs`
  - `M crates/engine/src/download.rs`
  - `M crates/engine/src/limiter.rs`
  - `M crates/engine/src/slowdisk.rs`
  - `M crates/engine/tests/p1_reliability.rs`
  - `M crates/engine/tests/v2_connections.rs`
  - `M tools/ci/affected.py`
  - `?? .github/workflows/v2-release-gate.yml`
  - `?? reports/idm-vip-v2/CI_PREFLIGHT_REPORT.md`
  - `?? reports/idm-vip-v2/CI_SETUP_REPORT.md`
  - `?? reports/idm-vip-v2/CLIPPY_CLEANUP_REPORT.md`
  - `?? reports/idm-vip-v2/PHASE3_CI_REPAIR_REPORT.md` (this report)
- Tracked changes (all small/mechanical): clippy lint fixes + affected.py classification update.
- Untracked: v2 workflow + reports only.

## 2. GitHub Actions Run #36 investigation

Run: https://github.com/NVT-Master/IDM-Vip/actions/runs/52298026720  
CI workflow (`.github/workflows/ci.yml`), PR #15, branch `feature/idm-vip-v2-complete`, commit `9c9cb8a` ("feat(v2): adaptive connections, 256-conn validation, reports").

### Log access
- `gh` CLI not installed locally.
- GitHub web logs require sign-in ("Sign in to view logs") — **full job logs not accessible**.
- Evidence used: run page annotations + local reproduction.

### Observed from run page
- Failed: `format, catalog and CI analyzer` (25s), `windows-latest` / `ubuntu-latest` / `macos-latest` (rust matrix, 3 jobs completed), `CI passed` (aggregator).
- Passed: `translations` (8s), `browser extension` (1m 23s).
- Annotation: `format, catalog and CI analyzer` step 6 exit code 1.
- Annotation: `CI passed` exit code 1.

### Root-cause table

| Job | Root cause (evidence) | Repro local? | Classification | Action |
|---|---|---|---|---|
| format, catalog and CI analyzer | **Confirmed local repro:** `tools/ci/affected.py` did not classify new tracked files added in commit 9c9cb8a (`reports/idm-vip-v2/raw/*.json|csv`, `tools/audit/*.py`). `python3 -I -m unittest discover -s tools/ci/tests -v` failed with "add these to tools/ci/affected.py's RULES or INERT" (7 files). This matches analyzer-test failure. | Yes | V2 commit / CI-config mismatch (caused by new files not classified) | Fixed `tools/ci/affected.py` (added `reports/**` and `tools/audit/**` to INERT). Analyzer tests now PASS (39/39). |
| windows-latest / ubuntu-latest / macos-latest (rust) | **Not log-confirmed (no log access). Strong local evidence:** commit 9c9cb8a contains V2 clippy lints (manual_clamp in `download.rs`, unused assignments in `v2_connections.rs`) and pre-existing workspace clippy debt; CI runs clippy with `-D warnings`. Also affected packages include mdm-engine/debrid/crash etc. | Partially (clippy issues reproduced) | Likely V2 regression (new lints) + pre-existing lint debt | Fixed V2 lints locally; fixed several pre-existing lints; full affected-scope clippy still blocked by remaining pre-existing lint(s) (see below). |
| CI passed | Aggregator fails when required jobs fail (`sys.exit(any(v["result"] not in ("success","skipped") for v in needs.values()))`) | Yes (by design) | Consequence of upstream failures | No aggregator weakening; will pass only when upstream passes. |

## 3. Clippy cleanup

### Starting point (confirmed in preflight/phase2)
- 7 lints from preflight: 1 V2 + 6 pre-existing in `mdm-engine`/`slowdisk`.
- 3 additional V2 test lints in `v2_connections.rs`.

### Fixed in this phase (mechanical, no behavior change)

| File | Lint | Classification | Fix |
|---|---|---|---|
| `crates/engine/src/download.rs:5089` | manual_clamp | V2-introduced | `max.clamp(1, ADAPTIVE_INITIAL)` |
| `crates/engine/src/download.rs:3552` | too_many_arguments | Pre-existing | Local `#[allow(clippy::too_many_arguments)]` on private `finish()` only (not global) |
| `crates/engine/src/download.rs:3678/3687` | collapsible_if | Pre-existing | Collapsed nested ifs |
| `crates/engine/src/download.rs:7146` | collapsible_if | Pre-existing | Collapsed nested if |
| `crates/engine/src/slowdisk.rs:131/133` | collapsible_if + io_other_error | Pre-existing | Collapsed + `std::io::Error::other(...)` |
| `crates/engine/tests/v2_connections.rs` | unused_assignments (3) | V2-introduced | Loop returns snapshot via `break snap` |
| `crates/debrid/src/torrents.rs:866` | unnecessary_lazy_evaluations | Pre-existing | `then_some(...)` |
| `crates/crash/src/report.rs:778` | collapsible_if | Pre-existing | Collapsed nested if |
| `crates/crash/src/report.rs:923` | if_same_then_else | Pre-existing | Combined `http://`/`ftps://` branch |
| `crates/engine/src/limiter.rs:222/281` | unnecessary_box_pin | Pre-existing | `std::pin::pin!(...)` |
| `crates/engine/tests/p1_reliability.rs` (18 errors) | unused var, useless format x2, needless return, complex type x3, collapsible_if x11 | Pre-existing | Mechanical fixes: `_c`, byte-string literals, removed trailing return, local type alias `ResumeReqs`, collapsed ifs |
| `tools/ci/affected.py` | CI analyzer classification | V2-caused CI failure | Added `reports/**`, `tools/audit/**` to INERT |

### Remaining blockers (not fixed)

| Crate/file | Lint | Classification | Why not fixed |
|---|---|---|---|
| `crates/app/src/phonekit.rs` (mdm-app lib test) | `clippy::items-after-test-module` (queue_card/day_toggles/rail_width/nav_rail + related items after test module) | Pre-existing | Requires structural move of large items/functions before test module; not a minimal local change. Risk of noisy refactor. Needs explicit decision. |

Scoped affected-packages clippy (`-p mdm-android -p mdm-app -p mdm-aria2 -p mdm-cli -p mdm-crash -p mdm-debrid -p mdm-engine -p mdm-extract -p mdm-remote -p mdm-tools -p mdm-torrent --all-targets -- -D warnings`) currently fails on this remaining item.

## 4. Tests / checks run

| Command | Result | Notes |
|---|---|---|
| `python3 -I -m unittest discover -s tools/ci/tests -v` | PASS | 39 tests OK (after affected.py fix) |
| `cargo fmt --all -- --check` | PASS |  |
| `cargo clippy -p mdm-engine --lib -- -D warnings` | PASS |  |
| `cargo clippy -p mdm-crash --all-targets -- -D warnings` | PASS |  |
| `cargo clippy -p mdm-engine --test p1_reliability -- -D warnings` | PASS |  |
| `cargo test -p mdm-engine --test v2_connections` | PASS | 3/3 |
| `cargo test -p mdm-ipc -j 4` | PASS | 84/84 |
| `node tools/extension/test.mjs` | PASS | 151 checks |
| `cargo clippy -p mdm-android -p mdm-app -p mdm-aria2 -p mdm-cli -p mdm-crash -p mdm-debrid -p mdm-engine -p mdm-extract -p mdm-remote -p mdm-tools -p mdm-torrent --all-targets -- -D warnings` | FAIL | blocked by pre-existing `items_after_test_module` in `crates/app/src/phonekit.rs` (mdm-app lib test) |
| `cargo test --workspace` | NOT RUN | blocked by unresolved workspace/affected clippy gate and environment cost |
| `cargo build --release --workspace` | NOT RUN / BLOCKED | prior WSL 7.7GB OOM; no release profile change |

## 5. File changes

| File | Purpose | Regression risk |
|---|---|---|
| `crates/engine/src/download.rs` | V2 manual_clamp + pre-existing collapsible_if + local allow for private finish() | Low (mechanical/equivalent) |
| `crates/engine/src/slowdisk.rs` | pre-existing collapsible_if + io_other_error in test fault helper | Low |
| `crates/engine/tests/v2_connections.rs` | V2 test lint cleanup (loop returns snapshot) | Low (same assertions) |
| `crates/debrid/src/torrents.rs` | `then_some` mechanical lint fix | Low |
| `crates/crash/src/report.rs` | collapsible_if + identical-branch merge | Low (same behavior) |
| `crates/engine/src/limiter.rs` | `std::pin::pin!` in tests | Low |
| `crates/engine/tests/p1_reliability.rs` | mechanical lint fixes (no assertion changes) | Low-medium (many small edits; fmt/clippy/test-target clippy pass) |
| `tools/ci/affected.py` | classify reports/audit files as inert | Low (prevents false CI analyzer failure) |
| `.github/workflows/v2-release-gate.yml` | manual dispatch only (no PR/push trigger) to satisfy affected-policy test; still uncommitted | Low; reduces auto trigger but avoids policy conflict |

## 6. CI workflow

- Existing `ci.yml` unchanged.
- New `v2-release-gate.yml` remains uncommitted/local; trigger narrowed to `workflow_dispatch` only to avoid `test_no_other_pull_request_workflow_builds_the_code` failure. No gate weakening to main CI.
- No matrix removed, no `-D warnings` removed, no continue-on-error added.

## 7. Conclusion

**BLOCKED / PASS WITH LIMITATIONS (not PASS)**

- Confirmed/fixed CI-analyzer blocker for run #36: `tools/ci/affected.py` now classifies V2 report/audit files as inert; analyzer tests pass (39/39).
- Fixed V2-introduced clippy lints and multiple pre-existing clippy lints across affected crates; fmt and targeted tests pass.
- Could **not** fully clear affected-scope clippy gate because of remaining pre-existing `items_after_test_module` in `crates/app/src/phonekit.rs` (needs structural move decision).
- Run #36 job logs were not accessible (no gh auth / GitHub requires sign-in for logs), so windows/ubuntu/macos failures are not log-proven; root cause is evidenced but not fully confirmed from logs.
- Not release-ready. No commit/push performed.
