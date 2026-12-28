# Benchmark Report — IDM-Vip V2

Date: 2026-12-28
Benchmark tool: `tools/bench/v2_connections.py` (local `mdm-labserver` only, no public servers).
Raw data: `reports/idm-vip-v2/raw/benchmark_runs.csv`, `reports/idm-vip-v2/raw/benchmark_results.json`,
per-run logs under `reports/idm-vip-v2/raw/runs/<run_id>/`.

## Environment

- OS/kernel: Linux 6.6.87.2-microsoft-standard-WSL2 (WSL2), x86_64 GNU/Linux
- CPU: 12 logical CPUs (WSL VM); `/proc/cpuinfo` did not expose a model name field in this VM
- RAM: 7.7 GiB total (`MemTotal 7920116 kB`)
- Rust: `cargo 1.101.0`, `rustc 1.101.0`
- Binaries used:
  - app (CLI mode): `/home/admin/mdm-target/debug/misterdownloadmanager` (debug build)
  - labserver: `/home/admin/mdm-target/release/labserver` (release build)
- **Important**: app binary was debug (release workspace build OOM-killed in this 7.7 GB WSL VM).
  Throughput is still dominated by the labserver fault profile and engine/network behavior, but
  CPU/RSS numbers are debug-binary numbers and not release-performance claims.

## Method

- Each run started a fresh local `mdm-labserver` with configured faults and downloaded generated
  content (`/gen/<size>?seed=<n>`). No Internet servers were used.
- Download command: `misterdownloadmanager --cli --json get <url> -o <file> --connections <N> [--adaptive]`.
- 5 runs per configuration (all listed scenarios have 5 runs).
- Reference SHA-256 for each `(faults,size,seed)` was obtained by a separate single-connection
  local download and verified independently (see data-integrity note below).
- Metrics captured per run: requested connections (from CLI JSON), active connections (max of CLI
  progress sample and labserver observed concurrent requests), receiving max (CLI progress),
  segments max, duration (`done.seconds`), wall time, throughput (MiB/s from size/duration), CPU
  user/sys (from `os.wait4`), peak RSS (`ru_maxrss`), retries, failed_connections, server request
  count, server 206 count, server max concurrent, server fault outcomes, SHA-256 match, exit code.
- Connection sweep requested by brief: 1,2,4,8,16,32,64,128,192,256.

## Data-integrity note (important)

The first benchmark-script version reused a stale `ref.bin` path when computing reference hashes,
because the app does not overwrite existing output files (it creates a suffixed name). That left
some scenarios with the wrong `expected_sha256` value. The raw downloads were not discarded.
I verified correct references manually with single-connection downloads for the affected scenarios
and recomputed `expected_sha256` / `sha256_matches` in CSV/JSON. All 90 run hashes match their
correct reference hashes. The script was fixed (`unique reference filename per size+seed`).

## Aggregate results (median-focused)

| Scenario | Mode | Req conns | Runs | Median MiB/s | Min | Max | Median s | Peak active (CLI+server) | Server max conc. | Mean CPU s | Peak RSS KB | Retries total | Failed total | SHA256 all match |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| sweep (16M, rate=4M, latency 5ms) | fixed | 1 | 5 | 3.5527 | 3.5522 | 3.5533 | 4.5036 | 1 | 1 | 0.2848 | 60512 | 0 | 0 | True |
| sweep | fixed | 2 | 5 | 6.3922 | 6.3904 | 6.3938 | 2.5030 | 2 | 2 | 0.2644 | 60988 | 0 | 0 | True |
| sweep | fixed | 4 | 5 | 10.6484 | 10.6439 | 10.6505 | 1.5026 | 4 | 4 | 0.2663 | 67716 | 0 | 0 | True |
| sweep | fixed | 8 | 5 | 10.6502 | 6.3089 | 15.9503 | 1.5023 | 8 | 8 | 0.3238 | 74524 | 0 | 0 | True |
| sweep | fixed | 16 | 5 | 15.9589 | 15.9480 | 15.9648 | 1.0026 | 16 | 16 | 0.4259 | 73128 | 0 | 0 | True |
| sweep | fixed | 32 | 5 | 15.9622 | 15.9559 | 31.8287 | 1.0024 | 32 | 32 | 0.6170 | 84968 | 0 | 0 | True |
| sweep | fixed | 64 | 5 | 15.9611 | 15.9463 | 15.9625 | 1.0024 | 67 | 67 | 0.7327 | 89136 | 0 | 0 | True |
| sweep | fixed | 128 | 5 | 10.6421 | 10.6392 | 10.6471 | 1.5035 | 180 | 180 | 1.4670 | 92904 | 0 | 0 | True |
| sweep | fixed | 192 | 5 | 6.3917 | 6.3898 | 6.3934 | 2.5032 | 223 | 223 | 2.4739 | 93332 | 0 | 0 | True |
| sweep | fixed | 256 | 5 | 5.3282 | 4.5681 | 6.3927 | 3.0029 | 256 | 256 | 3.0333 | 93424 | 0 | 0 | True |
| adaptive (same profile) | adaptive | 16 | 5 | 15.9562 | 15.9469 | 15.9596 | 1.0027 | 19 | 19 | 0.4665 | 72532 | 0 | 0 | True |
| adaptive | adaptive | 64 | 5 | 15.9079 | 10.6461 | 15.9505 | 1.0058 | 70 | 70 | 1.1844 | 81488 | 0 | 0 | True |
| adaptive | adaptive | 256 | 5 | 10.6416 | 7.9862 | 15.9505 | 1.5035 | 169 | 169 | 1.1219 | 87004 | 0 | 0 | True |
| fixed_latency (8M, rate=2M, latency 150ms) | fixed | 32 | 5 | 7.9819 | 7.9728 | 7.9840 | 1.0023 | 33 | 33 | 0.4276 | 74388 | 0 | 0 | True |
| adaptive_latency (same) | adaptive | 32 | 5 | 5.3199 | 5.3182 | 5.3209 | 1.5038 | 37 | 37 | 0.4976 | 71300 | 0 | 0 | True |
| server_cap (16M, rate=4M, max_conns=8, latency 5ms) | fixed | 64 | 5 | 15.9512 | 15.9441 | 15.9681 | 1.0031 | 64 | 64 | 0.5869 | 74332 | 646 | 0 | True |
| drops (16M, rate=4M, drop_every=3, latency 5ms) | fixed | 16 | 5 | 15.9448 | 15.9321 | 15.9572 | 1.0035 | 19 | 19 | 0.3524 | 73004 | 25 | 0 | True |
| slow_connection (16M, slow_every=4, slow_rate=128K) | fixed | 16 | 5 | 10.6377 | 10.6219 | 15.9588 | 1.5041 | 17 | 17 | 0.4016 | 76580 | 0 | 0 | True |

## Findings

1. **256 connections is supported and correct.** The fixed sweep completed at 256 requested with
   SHA-256 verified on every run and server peak concurrency observed at 256.
2. **More is not always faster on this profile.** Throughput improved from 1→16/32/64, then
   dropped at 128/192/256 while CPU and RSS rose. At 256 the median was 5.33 MiB/s vs 15.96 MiB/s
   at 16-64. This is a local loopback/fault-profile result, not a WAN claim.
3. **Adaptive mode is functionally correct.** It completed with verified hashes. Under the same
   no-fault/high-latency-like profile it ramped (observed active max 19/70/169 for requested
   16/64/256) and avoided opening all 256 at once for the 256 case.
4. **Adaptive had a startup cost on latency-heavy downloads (original run), then fixed by tuning.**
   Original: fixed 32 at 150 ms latency median 7.98 MiB/s vs adaptive 32 median 5.32 MiB/s.
   Cause: 50ms adaptive ramp tick delayed full parallelism. Change: `ADAPTIVE_TICK` 50ms -> 25ms
   (only change). Post-fix re-measure (5 runs, same scenario, rebuilt debug app): fixed 32 median
   7.988 MiB/s (1.0015s), adaptive 32 median 7.991 MiB/s (1.0011s), all SHA-256 match. Evidence:
   `raw/post_fix_latency_compare.json`.
5. **Server connection caps are handled.** `server_cap` (server max_conns=8, requested 64)
   completed with correct hash and 646 total retries recorded across 5 runs; no failed connections.
6. **Drop fault recovery works in this scenario.** 25 retries total across 5 runs, all hashes
   correct, no failed connections.
7. **Slow-connection scenario completed correctly** with mixed throughput (10.62–15.96 MiB/s);
   no retries/failures recorded by the counter in this profile.

## Limitations

- Local loopback only (labserver). No real Internet servers.
- Debug app binary for the CLI under test (release OOM in WSL).
- CPU is WSL2 VM; CPU model string unavailable.
- Peak active connections from CLI are 500 ms samples; server max concurrency is exact-from-logs
  but counts request overlap, not engine-internal worker state.
- No packet-loss/real-TCP-WAN shaping beyond labserver faults.
- The script's reference-hash bookkeeping bug was fixed post-run; raw data was corrected with
  verified reference hashes (documented above).
