# Clippy Cleanup Report — IDM-VIP V2

Date: 2026-12-28  
Branch: `feature/idm-vip-v2-complete` (no commit/push)

## Git state

- **Before edits:** `?? .github/workflows/v2-release-gate.yml`, `?? reports/idm-vip-v2/CI_PREFLIGHT_REPORT.md`, `?? reports/idm-vip-v2/CI_SETUP_REPORT.md` (untracked only; no tracked modifications).
- **After edits:** same untracked files plus 3 tracked modifications from lint cleanup:
  - `M crates/engine/src/download.rs`
  - `M crates/engine/src/slowdisk.rs`
  - `M crates/engine/tests/v2_connections.rs`

No reset/clean/restore/checkout. No workflow/benchmark/report-data deletions.

## Scope

Handled the 7 lints confirmed in `CI_PREFLIGHT_REPORT.md`. No engine behavior/refactor/benchmark/workflow changes.

## Lint disposition (7 confirmed)

| # | Lint | File:line (preflight) | Classification | Action | Result |
|---|---|---|---|---|---|
| 1 | `clippy::manual_clamp` | `crates/engine/src/download.rs:5089` | V2-introduced | Replaced `max.min(ADAPTIVE_INITIAL).max(1)` with `max.clamp(1, ADAPTIVE_INITIAL)` (equivalent for `max >= 1`) | FIXED |
| 2 | `clippy::too_many_arguments` | `crates/engine/src/download.rs:3552` (`finish`) | Pre-existing | Added local `#[allow(clippy::too_many_arguments)]` on private `finish()` with comment. No global allow; no signature/API/behavior change. | SUPPRESSED LOCALLY (safe, minimal) |
| 3 | `clippy::collapsible_if` | `crates/engine/src/download.rs:3678` | Pre-existing | Collapsed nested `if let` into `if let ... && let Ok(...)` (same logic) | FIXED |
| 4 | `clippy::collapsible_if` | `crates/engine/src/download.rs:3687` | Pre-existing | Same as #3 (adjacent identical block) | FIXED |
| 5 | `clippy::collapsible_if` | `crates/engine/src/download.rs:7146` | Pre-existing | Collapsed nested range check into `if let Some(t) = total && (b >= t || t == 0)` | FIXED |
| 6 | `clippy::collapsible_if` | `crates/engine/src/slowdisk.rs:131` | Pre-existing | Collapsed nested injected-failure guard | FIXED |
| 7 | `clippy::io_other_error` | `crates/engine/src/slowdisk.rs:133` | Pre-existing | Used `std::io::Error::other("injected write failure after N calls")` per clippy suggestion | FIXED |

## Additional V2-introduced lint found during workspace clippy (not in original 7)

| Lint | File | Classification | Action |
|---|---|---|---|
| `unused_assignments` (3 errors under `-D warnings`) | `crates/engine/tests/v2_connections.rs` | V2-introduced (my test code) | Rewrote 3 polling loops to return final snapshot from `loop { break snap; }`; removed unused initial `None` assignments. No test behavior/expectation change. |

## Commands run

| Command | Result | Notes |
|---|---|---|
| `cargo fmt --all -- --check` | PASS | after edits (and rechecked after test edit) |
| `cargo clippy -p mdm-engine --lib -- -D warnings` | PASS | finished dev profile; only pre-existing workspace manifest warning (`mdm-mcp` unused workspace dep) remained |
| `cargo test -p mdm-engine --test v2_connections` | PASS | 3 passed, 0 failed (after lint fixes and after test-loop cleanup) |
| `cargo test -p mdm-ipc -j 4` | PASS | 84 passed, 0 failed |
| `node tools/extension/test.mjs` | PASS (prior in same session) | 151 checks passed; no extension code touched |
| `cargo clippy --workspace --all-targets -- -D warnings` | **FAIL** | Blocked by **pre-existing** clippy errors outside the original 7 (see below) |
| `cargo test --workspace` | NOT RUN | stopped after workspace clippy failure per task instructions |

## Workspace clippy blockers (outside original 7, pre-existing)

`cargo clippy --workspace --all-targets -- -D warnings` failed with errors including (non-exhaustive, run stopped at failure output):

- `mdm-engine` (test `v2_connections`): 3 unused-assignment errors — **fixed in this pass** (V2-introduced).
- `mdm-engine` (test `p1_reliability`): collapsible_if and other pre-existing lint errors (example observed: collapsible_if around `p1_reliability.rs:3333`).
- `mdm-debrid` (lib): pre-existing clippy error (`could not compile mdm-debrid (lib) due to 1 previous error`; details earlier in log than tail shown).
- `mdm-engine` (lib test / limiter): `clippy::unnecessary_box_pin` at `crates/engine/src/limiter.rs:222` and `:281` (pre-existing).
- `mdm-crash`: pre-existing clippy error observed in tail.

These were **not** in the 7-lint preflight list and were not modified.

## Behavior/API/risk assessment

- No download behavior, retry policy, connection limits, adaptive tick (25ms), CLI compatibility, serialization/snapshot format, settings defaults, or IPC protocol changed.
- `manual_clamp` is semantically equivalent for valid `max >= 1`.
- Collapsed `if` blocks preserve conditions/order.
- `std::io::Error::other(...)` is equivalent error construction for the injected fault path (test/fault helper).
- `finish()` keeps same signature/body; only local lint allow added.
- V2 connection tests still pass (3/3).

## Conclusion

**NOT CLIPPY GATE READY** (workspace).

- The 7 preflight-confirmed lints are resolved (6 fixed, 1 locally allowed with justification).
- 3 additional V2-introduced test lints were also fixed.
- `cargo clippy -p mdm-engine --lib -- -D warnings` PASS.
- `cargo clippy --workspace --all-targets -- -D warnings` still FAILS due to other pre-existing lint debt outside the 7-lint scope.

Blocked on decision/scope for remaining pre-existing workspace clippy errors (debrid/p1_reliability/limiter/crash/etc.). No commit/push performed.
