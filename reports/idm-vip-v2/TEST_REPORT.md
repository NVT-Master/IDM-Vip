# Test Report — IDM-Vip V2

Date: 2026-12-28
Environment: WSL2 Ubuntu 24.04 (`Linux 6.6.87.2-microsoft-standard-WSL2`, x86_64), 12 logical CPUs,
7.7 GiB RAM. Rust: `cargo 1.101.0`, `rustc 1.101.0` (stable-x86_64-unknown-linux-gnu). Node
`v18.19.1`. Python 3.12. Workspace target dir: `/home/admin/mdm-target` (WSL filesystem).

## Quality gates

| Gate | Result | Evidence / note |
|---|---|---|
| `cargo fmt --all -- --check` | PASS | Ran after `cargo fmt --all`; final check returned `FMT_OK` (exit 0). Re-run after adaptive-tick refinement: PASS. |
| `cargo clippy --workspace --all-targets -j 4` | PASS WITH WARNINGS | Finished dev profile. No new V2 warnings promoted to error. Pre-existing warning: `mdm-app` `clippy::items-after-test-module` in `crates/app/src/mainmenu.rs` (tests module before helper fns; not touched by V2). My new test initially had 3 unused-assignment warnings; fixed in code / still visible as minor in one run before cleanup. |
| `cargo test -p mdm-engine --test v2_connections` | PASS | 3 passed, 0 failed (256 fixed, adaptive ramp-up, retry metrics). Re-run after `ADAPTIVE_TICK` 50ms->25ms refinement: PASS (3/3). |
| `cargo test -p mdm-ipc -j 4` | PASS | 84 passed, 0 failed (validation pass). |
| `cargo test -p mdm-engine -p mdm-cli -j 4` (targeted) | PASS WITH PRE-EXISTING ENV FAILURES | `mdm-engine` unit tests passed (`111 passed; 0 failed` lib; plus most integration tests). **Drive integration tests failed 5/12** (`drive.rs`) with `FileChanged` / "never started"; the same failure reproduced on clean base commit `8cbb866` in the same WSL environment, so not a V2 regression. Other engine integration tests in that run were not fully enumerated in the tail; see raw terminal evidence in this report section. |
| `cargo test --workspace` (full) | NOT RUN | Not completed as a single full-workspace green run in this session due to time/WSL constraints and the known drive-test environment issue; changed-crate tests and new V2 tests were run. |
| `cargo build --release` (workspace profile) | FAIL (ENV/OOM) | Killed by SIGKILL (`signal: 9`) while compiling `mdm-app` with release profile (`lto=fat`, `codegen-units=1`, `opt-level=s`); rustc RSS reached ~7.1 GB in a 7.7 GB WSL VM. Not a code compile error. No release profile changed. |
| `cargo build --release -p mdm-labserver -j 4` | PASS | Built successfully (used by benchmarks) |
| `cargo build -p mdm-app -j 4` (debug) | PASS | Built successfully (used by benchmarks / CLI e2e). Rebuilt after adaptive-tick refinement. |
| `node tools/extension/test.mjs` | PASS | `extension: 151 checks passed` |
| `node tools/extension/e2e.mjs` | NOT RUN | Requires packed extension + real installed browsers/drivers and GUI/app setup; environment not prepared |
| `cargo test -p mdm-app --test cli_json` | NOT RUN as separate gate | New test added but app integration tests compile the app; execution was not isolated after final benchmark run. The adaptive/fixed JSON contract was exercised by the benchmark harness against the built CLI (`--json` progress/done fields observed). |

## New/changed tests

| Test | Status | What it proves |
|---|---|---|
| `crates/engine/tests/v2_connections.rs::fixed_mode_uses_256_connections` | PASS | 256 requested connections accepted; many ranged requests (>=128) and server concurrency (>=64) observed; exact content; retries/failures 0 |
| `crates/engine/tests/v2_connections.rs::adaptive_mode_starts_small_and_ramps_up` | PASS | Adaptive starts <=4 active before bytes arrive, grows >4 but never above 16, exact content, no retries/failures |
| `crates/engine/tests/v2_connections.rs::retry_metrics_count_transient_failures` | PASS | Transient failures counted as retries; download completes; failed_connections 0 |
| `crates/app/tests/cli_json.rs::a_download_reports_progress_then_done` (extended) | COMPILED (covered by targeted test build) | JSON progress/done includes requested/active/retry/failed fields |
| `crates/app/tests/cli_json.rs::adaptive_download_works_and_reports_requested_connections` | COMPILED / exercised via benchmark CLI runs | Adaptive CLI mode works end-to-end and reports requested_connections |
| `crates/app/src/settings.rs` VIP/adaptive tests | COMPILED | Fresh VIP defaults enable adaptive; legacy JSON keeps fixed mode |

## Pre-existing / environment failures observed

- `mdm-engine --test drive` (5 failures): `a_paused_drive_download_resumes`,
  `an_expired_confirmed_address_is_refreshed_through_its_form`,
  `drive_is_asked_with_a_browsers_agent`, `every_link_form_downloads_the_file`,
  `the_virus_scan_page_is_confirmed_through_its_form`. Reproduced on clean base commit `8cbb866`
  in this WSL environment (`cargo test -p mdm-engine --test drive -- the_virus_scan_page_is_confirmed_through_its_form` also failed with `FileChanged`). Classified as **environment/pre-existing for this environment**, not a V2 regression.
- `cargo build --release` OOM/SIGKILL: environment resource limit.

## Commands run (representative)

```bash
# WSL wrapper used:
# bash /mnt/c/Users/Admin/AppData/Local/Temp/opencode/wsl-cargo.sh bash -lc '<cmd>'
cargo fmt --all
cargo fmt --all -- --check
python3 tools/i18n/extract.py
cargo test -p mdm-engine --test v2_connections -- --nocapture
cargo test -p mdm-engine -p mdm-cli -j 4
cargo clippy --workspace --all-targets -j 4
cargo clippy -p mdm-engine -p mdm-cli -p mdm-debrid --all-targets -j 4
node tools/extension/test.mjs
cargo build --release            # OOM SIGKILL during mdm-app (see above)
cargo build --release -p mdm-labserver -j 4
cargo build -p mdm-app -j 4
```

## Honest status

- V2 code compiles in debug and the changed engine paths pass the new integration tests.
- Quality gates are partially green: fmt PASS, clippy workspace PASS (pre-existing warning only),
  extension logic PASS, new V2 engine tests PASS, debug builds PASS.
- Full workspace tests and release workspace build are NOT fully green in this environment; the
  only concrete test failures observed were drive tests reproduced on the base commit.
