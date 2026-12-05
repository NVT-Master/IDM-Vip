# IDM VIP V1 Benchmark

## Scope

Task 7 verification for `idm-vip-v1` (portable build from commit `1967e60`).

- Portable zip: `C:\Users\NVT-Master\idm-vip\target\dist\IDM-VIP-0.5.2-portable.zip`
- Extracted bench exe: `C:\Users\NVT-Master\Downloads\idm-vip-bench-portable\IDM-VIP-0.5.2-portable\misterdownloadmanager.exe`
- Benchmark URL: `https://sourceforge.net/projects/eliteroms/files/HyperOS-STABLE-UPDATES/HyperOS-v2.0/EliteRomLite_v1.17_ONYX_OS2.0.209.0_ChinaStable-A15.zip/download`
- Baseline (recorded): IDM 6.43b19 = **2.4 MB/s**

## Step 1: Static checks

Run from `C:\Users\NVT-Master\idm-vip` with `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.

| Check | Result | Notes |
| --- | --- | --- |
| `cargo fmt --all -- --check` | PASS | No formatting diffs. |
| `cargo clippy --all-targets` | PASS (with warning) | Finished `dev` profile; remaining warning recorded below, not fixed (unrelated upstream/workspace). |
| `cargo test --workspace` | FAIL (env-caused) | Failed in `mdm-tools --test fake_ytdlp` at `crates/tools/tests/fake_ytdlp.rs:1165`: expected `part-env.txt` to be empty, got `"127.0.0.1,localhost,::1"` because `NO_PROXY`/`no_proxy` was set in the environment. Rerun with `NO_PROXY=''` and `no_proxy=''`: `cargo test -p mdm-tools --test fake_ytdlp` passed (`fake_ytdlp: ok`). |

### Remaining warnings/issues (not fixed)

- `cargo clippy --all-targets`: `warning: unused workspace dependency \`mdm-mcp\`` / `warning: workspace (manifest) generated 1 warning`.
- `cargo test --workspace` environment sensitivity: `mdm-tools` `fake_ytdlp` asserts empty proxy env in `part-env.txt`; fails when `NO_PROXY=127.0.0.1,localhost,::1` is present. Rerun with cleared NO_PROXY passed. Treated as environment issue, not a Task 7 regression.

## Step 2: IDM download confirmation

Before benchmark, confirmed IDM ROM download was complete:

```powershell
$p = Get-ItemProperty 'HKCU:\Software\DownloadManager\4'
$d = [BitConverter]::ToUInt64([byte[]]$p.Downloaded,0)
$f = [BitConverter]::ToUInt64([byte[]]$p.FileSize,0)
"status=$($p.Status) downloaded=$d filesize=$f match=$($d -eq $f)"
```

Observed: `status=3 downloaded=6667770861 filesize=6667770861 match=True`.

## Step 3/4: SourceForge benchmark (stopped by user request)

Benchmark command (from brief) was started from the extracted portable folder against the same 6.6 GB SourceForge URL with `-c 128`. **The benchmark was stopped at user request to avoid re-downloading the 6.6 GB ROM.** No final measured MB/s/time is claimed.

### Provisional observed data (incomplete, not final)

From `target\task7-bench.txt` partial run before stop:

- Observed progress: **~35.9%** (`2285.99 MB / 6358.88 MB`) at stop.
- Observed speed range: **~4.2-6.1 MB/s** during observed window (last observed line: `35.9% 2285.99 MB / 6358.88 MB  6.11 MB/s  conns 127  segs 128`).
- Observed connections/segments: **127-128 connections, 128 segments** (`-c 128` requested).
- Status: **incomplete / stopped by user request**; not a full-download measurement.

### Comparison (provisional only)

| Metric | IDM 6.43b19 baseline | IDM VIP V1 (provisional, incomplete) |
| --- | --- | --- |
| Requested connections | n/a (IDM baseline record) | 128 (`-c 128`) |
| Observed connections | n/a | 127-128 |
| Observed speed | 2.4 MB/s | ~4.2-6.1 MB/s observed during partial run; **not final** |
| Full download time | n/a | Not measured (stopped by user request) |

**Interpretation:** The partial run provisionally observed higher throughput than the 2.4 MB/s IDM baseline with 128 requested connections, but this is **not a final benchmark**. Server/bandwidth contention can dominate SourceForge downloads; per the approved design, keep the app regardless of whether a full run is under 2× IDM, and record server bottleneck if that occurs.

## Deliverables

- `target/dist/IDM-VIP-0.5.2-portable.zip` (existing, from Task 6)
- `README.md` self-build instructions (existing)
- `docs/bench/idm-vip.md` (this record)
