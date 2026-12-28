# Final Acceptance — IDM-Vip V2

Date: 2026-12-28
Branch: `feature/idm-vip-v2-complete` (uncommitted; no commit/push/release)

## Verdict

**PASS WITH LIMITATIONS**

The requested V2 code changes are implemented, compile in debug, pass the new engine V2 tests and
extension logic tests, and are backed by real local benchmark data (90 runs, SHA-256 verified).
The adaptive latency-regression found during validation (fixed 32 7.98 MiB/s vs adaptive 32 5.32 MiB/s)
was root-caused to the 50 ms ramp tick and fixed with evidence (`ADAPTIVE_TICK` 50ms->25ms); post-fix
re-measure shows adaptive ≈ fixed (7.991 vs 7.988 MiB/s median, 5 runs, SHA-256 OK).
The work is **not** release-ready as a signed/shipped Windows/Android product because
Windows/GUI/installer/Android verification and a clean full-workspace release build were not
completed in this environment.

## Acceptance checklist

| Requirement | Status | Evidence |
|---|---|---|
| Repo audited (engine/app/cli/extension/remote/aria2/security/licensing/tests/bench/docs) | PASS | `reports/idm-vip-v2/AUDIT.md` |
| Feature matrix with mandatory classifications | PASS | `reports/idm-vip-v2/FEATURE_MATRIX.md` |
| V2 architecture plan | PASS | `reports/idm-vip-v2/ARCHITECTURE_PLAN.md` |
| 256-connection support preserved/verified | PASS | Existing `MAX_CONNECTIONS_UNLOCKED=256`; new 256-connection engine test PASS; benchmark sweep includes 256 with SHA-256 match |
| Adaptive connection mode (safe ramp-up) | PASS | `ConnectionMode::Adaptive`, starts <=4, grows on progress/no-retry, holds on stall/retry; tests + benchmark |
| Requested/active/retry/failed metrics exposed | PASS | Engine snapshot + CLI JSON + aria2 active-count fix |
| CLI `--adaptive` and JSON metrics | PASS | `crates/cli/src/lib.rs`, docs, benchmark used CLI JSON |
| Settings/UI adaptive toggle (legacy-safe) | PASS (code) / NEEDS MANUAL VERIFICATION (GUI) | `settings.rs` + `options.rs` + i18n extracted; no GUI screenshot |
| No overwrite/delete/reset of user changes | PASS | No destructive git commands used |
| No commit/push/release | PASS | `git status` shows uncommitted changes only |
| `cargo fmt --all -- --check` | PASS | TEST_REPORT |
| `cargo clippy --workspace --all-targets` | PASS (pre-existing warning) | TEST_REPORT |
| `cargo test --workspace` | NOT FULLY GREEN | Changed/new tests pass; full workspace not completed as single green run; drive env failures reproduced on base commit |
| `cargo build --release` | FAIL (OOM env) | SIGKILL during mdm-app (fat LTO, 7.7 GB WSL); release labserver built |
| Extension logic tests | PASS | 151 checks passed |
| Extension real-browser e2e | NOT RUN | Environment/browsers not prepared |
| Adaptive latency regression investigated/fixed | PASS (measured) | Root cause 50ms ramp tick; retuned to 25ms; post-fix 5-run compare: adaptive 7.991 MiB/s vs fixed 7.988 MiB/s, SHA-256 OK (`raw/post_fix_latency_compare.json`) |
| Windows GUI/browser validation | BLOCKED / NEEDS MANUAL VERIFICATION | No Windows toolchain/GUI; no real-browser harness |
| Benchmarks local-only, 5 runs, connection sweep incl. 256 | PASS | `BENCHMARK_REPORT.md`, raw CSV/JSON/logs |
| SHA-256 correctness recorded | PASS | All 90 runs SHA-256 match (after correcting benchmark reference bookkeeping bug; documented) |
| Security audit | PASS (static) | `SECURITY_REPORT.md` |
| License/attribution audit | PASS (metadata/static) | `LICENSE_REPORT.md`, `raw/license_summary.json` |
| Reports present | PASS | 12 reports + raw files under `reports/idm-vip-v2/` |

## Missing conditions for full release readiness

1. Run and pass full `cargo test --workspace` on a clean CI-capable environment (Windows + Linux),
   and resolve/triage the WSL drive-test failures separately.
2. Produce a successful release build (`cargo build --release`) for target platforms (or CI
   release workflow) with sufficient memory; confirm installer/portable artifacts.
3. Run real-browser extension e2e (`tools/extension/pack.ps1` + `node tools/extension/e2e.mjs`)
   on supported browsers.
4. Manual GUI verification and screenshots for the new Options -> VIP adaptive checkbox (light/dark,
   en/vi/long locale as applicable) per repo rules.
5. Run `cargo audit`/dependency review in CI and confirm no new high/critical advisories.
6. Decide whether adaptive mode should be default-on for fresh VIP settings (current implementation)
   after UX/product review; consider adding telemetry/logging or a visible "active connections"
   indicator in the progress UI.
7. Regenerate website translations if website-facing docs are published from changed `docs/` pages.

## Final statement

**PASS WITH LIMITATIONS** — implementation and measured local evidence are real; release packaging,
GUI/browser/manual verification, and clean-environment full test/release gates remain outstanding.
