# Known Issues / Limitations

## Blocking / environment

1. **Windows-native build not verified.** No Rust/MSVC/CMake/NASM/LLVM toolchain on the Windows
   host; build/test work was performed in WSL2 Ubuntu 24.04 (`rustc 1.101.0 / cargo 1.101.0`).
   The desktop GUI was not launched.
2. **Release build OOM in WSL (initial attempt).** `cargo build --release` (workspace profile:
   `lto = "fat"`, `codegen-units = 1`, `opt-level = "s"`) was killed by SIGKILL while compiling
   `mdm-app` after rustc RSS reached ~7.1 GB in a 7.7 GB VM. See `reports/idm-vip-v2/TEST_REPORT.md`
   for the exact outcome and any follow-up build used for benchmarks.
3. **Real-browser extension e2e not run.** `node tools/extension/test.mjs` passed (151 logic
   checks). `node tools/extension/e2e.mjs` requires packed extension + installed browsers/drivers
   (Chrome/Firefox/Edge/etc.) and a built app; not executed in this session.
4. **Android build not run.** No Android SDK/NDK configured in this environment.
5. **GUI screenshots not captured.** The new VIP checkbox compiles and i18n extraction includes it,
   but no before/after screenshots were taken (no desktop session). This violates the repo's
   usual PR screenshot rule for UI changes; the final acceptance records it as NOT VERIFIED.

## Functional / design limits

6. **Adaptive mode heuristic is intentionally simple (tuned once).** It starts at `min(4, max)`,
   doubles the pool every 25 ms (tuned from 50 ms after measured latency-regression validation)
   while total received bytes increase and no retry happened, and holds otherwise. It does not
   shrink the pool, does not model RTT/loss, and does not persist per-host learning. It should be
   treated as "safe ramp-up" rather than a full congestion controller.
7. **Peak active connections are not persisted in snapshots.** The engine exposes current
   `active_connections()` / `receiving_connections()` and counters; peak must be sampled (CLI
   progress) or derived from server logs (labserver). Benchmarks report both.
8. **`requested_connections` is 0 for non-segmented/special snapshots** (single-stream, remote-zip,
   torrent pseudo-downloads) because those paths do not go through the segmented supervisor.
9. **Benchmark scope is local loopback only.** All measurements use `mdm-labserver` on
   127.0.0.1 with artificial faults. They prove correctness and relative behaviour under controlled
   conditions, not real-Internet throughput.
10. **Website translations not regenerated.** Docs were updated (`docs/command-line.md`,
    `docs/connections-and-speed.md`, `docs/options.md`) but `python tools/website/translate_site.py`
    was not run. The website build consumes docs; English pages are the source of truth but
    translated pages may lag until regenerated.
11. **No new dependency/security scanner run.** `cargo audit` / `cargo deny` / OSV scanner were
    not installed/run locally. CI workflows include CodeQL/scorecard/dependency review.
12. **Pre-existing workspace warning.** `cargo` reports `warning: unused workspace dependency
    \`mdm-mcp\`` (existing, not introduced by V2).
13. **Post-fix full benchmark matrix not rerun.** After `ADAPTIVE_TICK` 50ms->25ms, the regressed
    latency scenario was re-measured (5/5 fixed+adaptive, SHA-256 OK) and recorded in
    `raw/post_fix_latency_compare.json`; the original 90-run matrix was not rerun.

## Not addressed (out of scope / blocked)

- HTTP/2 or HTTP/3 multiplexing redesign.
- Per-connection QoS / scheduler beyond existing global+per-download limiters.
- Full IDM `.ef2`/proprietary format compatibility beyond clean-room/public behavior.
- Code signing / release publishing.
- WAN performance claims.
