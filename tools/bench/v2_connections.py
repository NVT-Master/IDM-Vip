#!/usr/bin/env python3
"""V2 connection benchmark: connection sweep, adaptive mode and fault recovery.

Runs only against a local mdm-labserver (never public servers), using the headless CLI in the
app binary (`misterdownloadmanager --cli --json get ...`). Linux/POSIX (including WSL); uses
`os.wait4` for per-run CPU and peak RSS.

Example (from the repository root):
  python3 tools/bench/v2_connections.py \
      --app /home/admin/mdm-target/release/misterdownloadmanager \
      --server /home/admin/mdm-target/release/mdm-labserver
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import platform
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# (scenario, faults, size, seed, mode, connections, runs)
SCENARIOS = [
    ("sweep", "rate=4M&latency_ms=5", "16M", 1, "fixed",
     [1, 2, 4, 8, 16, 32, 64, 128, 192, 256], 5),
    ("adaptive", "rate=4M&latency_ms=5", "16M", 1, "adaptive",
     [16, 64, 256], 5),
    ("fixed_latency", "rate=2M&latency_ms=150", "8M", 5, "fixed", [32], 5),
    ("adaptive_latency", "rate=2M&latency_ms=150", "8M", 5, "adaptive", [32], 5),
    ("server_cap", "rate=4M&max_conns=8&latency_ms=5", "16M", 2, "fixed", [64], 5),
    ("drops", "rate=4M&drop_after=512K&drop_every=3&latency_ms=5", "16M", 3,
     "fixed", [16], 5),
    ("slow_connection", "rate=4M&slow_every=4&slow_rate=128K&latency_ms=5",
     "16M", 4, "fixed", [16], 5),
]

CSV_COLUMNS = [
    "run_id", "scenario", "faults", "mode", "connections_requested",
    "connections_active_max", "connections_active_cli_max", "connections_receiving_max", "segments_max",
    "duration_s", "wall_s", "throughput_mib_s", "size_bytes", "cpu_user_s",
    "cpu_sys_s", "cpu_total_s", "max_rss_kb", "retries", "failed_connections",
    "server_requests", "server_206", "server_max_concurrent",
    "server_faults", "sha256", "expected_sha256", "sha256_matches",
    "exit_code",
]


def free_port() -> int:
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def wait_port(port: int, deadline_s: float = 10.0) -> None:
    end = time.monotonic() + deadline_s
    while time.monotonic() < end:
        with socket.socket() as s:
            s.settimeout(0.2)
            if s.connect_ex(("127.0.0.1", port)) == 0:
                return
        time.sleep(0.02)
    raise RuntimeError(f"labserver on 127.0.0.1:{port} did not start")


class LabServer:
    def __init__(self, binary: Path, faults: str, log_path: Path):
        self.port = free_port()
        self.log_path = log_path
        log_path.parent.mkdir(parents=True, exist_ok=True)
        if log_path.exists():
            log_path.unlink()
        self.proc = subprocess.Popen(
            [str(binary), "--bind", f"127.0.0.1:{self.port}",
             "--faults", faults, "--log-file", str(log_path)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        wait_port(self.port)

    @property
    def base(self) -> str:
        return f"http://127.0.0.1:{self.port}"

    def stop(self) -> None:
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=5)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.stop()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def server_log_stats(log_path: Path):
    """Requests, 206 count, max concurrency and fault outcomes from labserver's JSON log."""
    if not log_path.exists():
        return 0, 0, 0, ""
    time.sleep(0.2)  # let the server log responses it dropped at the end
    entries = []
    for line in log_path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            entries.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    if not entries:
        return 0, 0, 0, ""
    edges = []
    faults = {}
    for e in entries:
        edges.append((int(e.get("t_start_ms", 0)), 1))
        edges.append((int(e.get("t_end_ms", 0)), -1))
        outcome = str(e.get("outcome", ""))
        if "fault" in outcome or "drop" in outcome or "refus" in outcome:
            faults[outcome] = faults.get(outcome, 0) + 1
    edges.sort(key=lambda x: (x[0], -x[1]))
    cur = peak = 0
    for _, d in edges:
        cur += d
        if cur > peak:
            peak = cur
    faults_text = ";".join(f"{k}={v}" for k, v in sorted(faults.items()))
    return (
        len(entries),
        sum(1 for e in entries if e.get("status") == 206),
        peak,
        faults_text,
    )


def run_download(app: Path, server_binary: Path, url_path: str, faults: str,
                 connections: int, adaptive: bool, expected_sha: str | None,
                 expected_size: int, run_dir: Path, run_id: str):
    run_dir.mkdir(parents=True, exist_ok=True)
    dest = run_dir / "download.bin"
    data_dir = run_dir / "data"
    data_dir.mkdir(exist_ok=True)
    log_path = run_dir / "labserver.jsonl"
    out_path = run_dir / "stdout.jsonl"
    err_path = run_dir / "stderr.txt"
    env = dict(os.environ)
    env["MDM_DATA_DIR"] = str(data_dir)
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy",
              "https_proxy", "all_proxy"):
        env.pop(k, None)
    env["NO_PROXY"] = "*"

    with LabServer(server_binary, faults, log_path) as srv:
        url = f"{srv.base}{url_path}"
        cmd = [str(app), "--cli", "--json", "get", url, "-o", str(dest),
               "--connections", str(connections)]
        if adaptive:
            cmd.append("--adaptive")
        # We verify SHA-256 ourselves so a mismatch is recorded as data, not a hard crash.
        start = time.perf_counter()
        with open(out_path, "wb") as out, open(err_path, "wb") as err:
            p = subprocess.Popen(cmd, stdout=out, stderr=err, env=env)
            pid, status, ru = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status)
        wall = time.perf_counter() - start
        reqs, n206, peak, faults_text = server_log_stats(log_path)

    stderr = err_path.read_text(encoding="utf-8", errors="replace").strip()
    events = []
    for line in out_path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        if line:
            try:
                events.append(json.loads(line))
            except json.JSONDecodeError:
                pass
    progress = [e for e in events if e.get("event") == "progress"]
    done = next((e for e in events if e.get("event") == "done"), None)
    err_event = next((e for e in events if e.get("event") == "error" or e.get("error")), None)
    if p.returncode != 0 or done is None:
        return {
            "run_id": run_id,
            "connections_requested": connections,
            "connections_active_max": max(peak, max((int(e.get("active_connections", 0)) for e in progress), default=0)),
            "connections_active_cli_max": max((int(e.get("active_connections", 0)) for e in progress), default=0),
            "connections_receiving_max": max((int(e.get("connections", 0)) for e in progress), default=0),
            "segments_max": max((int(e.get("segments", 0)) for e in progress), default=0),
            "duration_s": "",
            "wall_s": round(wall, 4),
            "throughput_mib_s": "",
            "size_bytes": int(done["size"]) if done else (dest.stat().st_size if dest.exists() else 0),
            "cpu_user_s": round(ru.ru_utime, 4),
            "cpu_sys_s": round(ru.ru_stime, 4),
            "cpu_total_s": round(ru.ru_utime + ru.ru_stime, 4),
            "max_rss_kb": int(ru.ru_maxrss),
            "retries": int((done or {}).get("retries", 0)),
            "failed_connections": int((done or {}).get("failed_connections", 0)),
            "server_requests": reqs,
            "server_206": n206,
            "server_max_concurrent": peak,
            "server_faults": faults_text,
            "sha256": sha256_file(dest) if dest.exists() else "",
            "expected_sha256": expected_sha or "",
            "sha256_matches": False,
            "exit_code": p.returncode,
            "error": (err_event.get("error") if err_event else "") or stderr[-500:],
        }
    size = int(done["size"])
    duration = float(done["seconds"])
    actual_sha = sha256_file(dest)
    matches = size == expected_size and (
        actual_sha == expected_sha if expected_sha else True
    )
    cli_active = max((int(e.get("active_connections", 0)) for e in progress), default=0)
    return {
        "run_id": run_id,
        "connections_requested": int(done.get("requested_connections", connections)),
        # Peak active connections: the larger of the labserver's own peak concurrent requests
        # (exact, not sampled) and the CLI's 500 ms progress samples.
        "connections_active_max": max(peak, cli_active),
        "connections_active_cli_max": cli_active,
        "connections_receiving_max": max((int(e.get("connections", 0)) for e in progress), default=0),
        "segments_max": max((int(e.get("segments", 0)) for e in progress), default=0),
        "duration_s": round(duration, 4),
        "wall_s": round(wall, 4),
        "throughput_mib_s": round(size / max(duration, 1e-9) / (1 << 20), 4),
        "size_bytes": size,
        "cpu_user_s": round(ru.ru_utime, 4),
        "cpu_sys_s": round(ru.ru_stime, 4),
        "cpu_total_s": round(ru.ru_utime + ru.ru_stime, 4),
        "max_rss_kb": int(ru.ru_maxrss),
        "retries": int(done.get("retries", 0)),
        "failed_connections": int(done.get("failed_connections", 0)),
        "server_requests": reqs,
        "server_206": n206,
        "server_max_concurrent": peak,
        "server_faults": faults_text,
        "sha256": actual_sha,
        "expected_sha256": expected_sha or "",
        "sha256_matches": bool(matches),
        "exit_code": p.returncode,
    }


def reference_hash(app: Path, server_binary: Path, size_name: str, faults: str,
                   seed: int, root: Path) -> tuple[str, int]:
    ref_dir = root / "reference"
    ref_dir.mkdir(parents=True, exist_ok=True)
    dest = ref_dir / f"ref-{size_name}-seed{seed}.bin"
    # The app refuses to overwrite an existing file (it would pick a new name), so start clean.
    if dest.exists():
        dest.unlink()
    data = ref_dir / "data"
    data.mkdir(exist_ok=True)
    log = ref_dir / f"labserver-{size_name}-seed{seed}.jsonl"
    env = dict(os.environ)
    env["MDM_DATA_DIR"] = str(data)
    with LabServer(server_binary, faults, log) as srv:
        cmd = [str(app), "--cli", "--json", "get",
               f"{srv.base}/gen/{size_name}?seed={seed}",
               "-o", str(dest), "--connections", "1"]
        r = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=180)
        if r.returncode != 0:
            raise RuntimeError(f"reference download failed: {r.stderr[-500:]}")
    return sha256_file(dest), dest.stat().st_size


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--app", default=str(ROOT / "target/release/misterdownloadmanager"))
    ap.add_argument("--server", default=str(ROOT / "target/release/mdm-labserver"))
    ap.add_argument("--out", default=str(ROOT / "reports/idm-vip-v2"))
    args = ap.parse_args()
    app = Path(args.app).resolve()
    server = Path(args.server).resolve()
    out_dir = Path(args.out).resolve()
    raw_dir = out_dir / "raw"
    raw_dir.mkdir(parents=True, exist_ok=True)
    runs_dir = raw_dir / "runs"
    runs_dir.mkdir(parents=True, exist_ok=True)

    if not app.exists():
        print(f"missing app binary: {app}", file=sys.stderr)
        return 2
    if not server.exists():
        print(f"missing labserver binary: {server}", file=sys.stderr)
        return 2

    meta = {
        "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "app": str(app),
        "server": str(server),
        "platform": platform.platform(),
        "machine": platform.machine(),
        "python": platform.python_version(),
        "cpu_model": "",
        "cpu_count": os.cpu_count(),
    }
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                meta["cpu_model"] = line.split(":", 1)[1].strip()
                break
        mem = Path("/proc/meminfo").read_text()
        for line in mem.splitlines():
            if line.startswith("MemTotal:"):
                meta["mem_total_kb"] = int(line.split()[1])
                break
    except OSError:
        pass
    try:
        r = subprocess.run(["rustc", "--version"], capture_output=True, text=True, timeout=10)
        meta["rustc"] = r.stdout.strip()
    except Exception:
        pass

    runs = []
    with tempfile.TemporaryDirectory(prefix="mdm-bench-") as tmp:
        tmp_path = Path(tmp)
        # Expected hash per (faults, size, seed), found with a single-connection reference run
        # that is not part of the measured table.
        refs: dict[tuple[str, str, int], tuple[str, int]] = {}
        for scenario, faults, size_name, seed, mode, conns_list, runs_n in SCENARIOS:
            key = (faults, size_name, seed)
            if key not in refs:
                print(f"reference hash: {scenario} {size_name} seed={seed}", flush=True)
                refs[key] = reference_hash(app, server, size_name, faults, seed, tmp_path)
            expected_sha, expected_size = refs[key]
            for conns in conns_list:
                for i in range(1, runs_n + 1):
                    run_id = f"{scenario}-{mode}-c{conns}-r{i}"
                    print(f"run {run_id}", flush=True)
                    res = run_download(
                        app, server, f"/gen/{size_name}?seed={seed}", faults,
                        conns, mode == "adaptive", expected_sha, expected_size,
                        runs_dir / run_id, run_id,
                    )
                    row = {
                        "run_id": run_id,
                        "scenario": scenario,
                        "faults": faults,
                        "mode": mode,
                        **res,
                    }
                    runs.append(row)
                    if not res["sha256_matches"]:
                        print(f"  WARNING: SHA-256 mismatch for {run_id}", flush=True)

    # Raw CSV
    csv_path = raw_dir / "benchmark_runs.csv"
    with open(csv_path, "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=CSV_COLUMNS, extrasaction="ignore")
        w.writeheader()
        for row in runs:
            w.writerow(row)

    # Aggregates per scenario/mode/connections
    groups: dict[tuple, list[dict]] = {}
    for row in runs:
        k = (row["scenario"], row["mode"], row["connections_requested"])
        groups.setdefault(k, []).append(row)
    aggregates = []
    for (scenario, mode, conns), rows in sorted(groups.items()):
        tp = [r["throughput_mib_s"] for r in rows]
        dur = [r["duration_s"] for r in rows]
        active = [r["connections_active_max"] for r in rows]
        cpu = [r["cpu_total_s"] for r in rows]
        rss = [r["max_rss_kb"] for r in rows]
        aggregates.append({
            "scenario": scenario,
            "mode": mode,
            "connections_requested": conns,
            "runs": len(rows),
            "throughput_mib_s_mean": round(statistics.mean(tp), 4),
            "throughput_mib_s_median": round(statistics.median(tp), 4),
            "throughput_mib_s_min": round(min(tp), 4),
            "throughput_mib_s_max": round(max(tp), 4),
            "duration_s_mean": round(statistics.mean(dur), 4),
            "duration_s_median": round(statistics.median(dur), 4),
            "active_max_mean": round(statistics.mean(active), 2),
            "active_max_peak": max(active),
            "cpu_total_s_mean": round(statistics.mean(cpu), 4),
            "max_rss_kb_mean": round(statistics.mean(rss), 1),
            "max_rss_kb_peak": max(rss),
            "retries_total": sum(r["retries"] for r in rows),
            "failed_connections_total": sum(r["failed_connections"] for r in rows),
            "server_requests_total": sum(r["server_requests"] for r in rows),
            "server_max_concurrent_peak": max(r["server_max_concurrent"] for r in rows),
            "all_sha256_match": all(r["sha256_matches"] for r in rows),
        })

    json_path = out_dir / "raw" / "benchmark_results.json"
    with open(json_path, "w", encoding="utf-8") as f:
        json.dump({"meta": meta, "scenarios": [
            {"scenario": s, "faults": f, "size": z, "seed": sd, "mode": m,
             "connections": c, "runs": n}
            for s, f, z, sd, m, c, n in SCENARIOS
        ], "runs": runs, "aggregates": aggregates}, f, indent=2)
    print(f"wrote {csv_path} ({len(runs)} runs)")
    print(f"wrote {json_path}")
    return 0 if all(r["sha256_matches"] for r in runs) else 1


if __name__ == "__main__":
    sys.exit(main())
