//! V2 connection tests: 256 connections, adaptive ramp-up, and retry/failure metrics.

use mdm_engine::download::State;
use mdm_engine::{ConnectionMode, Destination, Download, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, content};
use std::time::{Duration, Instant};

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn fast_opts(max_connections: u32, mode: ConnectionMode) -> Options {
    Options {
        max_connections,
        connection_mode: mode,
        retry_delay: Duration::from_millis(20),
        ..Options::default()
    }
}

/// Length of `path` if it matches the lab's content for `seed` byte for byte.
fn content_len(path: &std::path::Path, seed: u64) -> Option<u64> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).unwrap();
    let (mut got, mut want) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    let mut at = 0u64;
    loop {
        let n = file.read(&mut got).unwrap();
        if n == 0 {
            return Some(at);
        }
        content::fill(seed, at, &mut want[..n]);
        if got[..n] != want[..n] {
            return None;
        }
        at += n as u64;
    }
}

fn max_concurrent(log: &[mdm_labserver::LogEntry]) -> usize {
    let mut edges: Vec<(u64, i32)> = log
        .iter()
        .flat_map(|e| [(e.t_start_ms, 1), (e.t_end_ms, -1)])
        .collect();
    edges.sort();
    edges
        .iter()
        .scan(0, |n, (_, d)| {
            *n += d;
            Some(*n)
        })
        .max()
        .unwrap_or(0) as usize
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fixed_mode_uses_256_connections() {
    let s = server("rate=1M&latency_ms=20").await;
    let dir = tempfile::tempdir().unwrap();
    let size = 16 << 20; // 256 pieces of 64 KiB
    let req = Request {
        url: s.url("/gen/16M/a.bin?seed=11").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = fast_opts(256, ConnectionMode::Fixed);
    let dl = Download::start(req, opts);
    let mut seen_active = 0usize;
    let mut requested = 0u32;
    let mut final_snap = None;
    let mut ticker = tokio::time::interval(Duration::from_millis(5));
    loop {
        ticker.tick().await;
        let snap = dl.snapshot();
        requested = requested.max(snap.requested_connections);
        seen_active = seen_active.max(snap.active_connections());
        if snap.error.is_some() {
            panic!("download failed: {:?}", snap.error);
        }
        let running = matches!(
            snap.state,
            State::Probing | State::Downloading | State::Completing
        );
        let done = !running;
        final_snap = Some(snap);
        if done {
            break;
        }
    }
    let final_snap = final_snap.expect("snapshot captured");
    let out = tokio::time::timeout(Duration::from_secs(30), dl.wait())
        .await
        .expect("download finishes")
        .expect("download succeeds");
    assert_eq!(out.size, size as u64);
    assert_eq!(requested, 256, "snapshot reports the requested limit");
    assert_eq!(
        content_len(&out.path, 11),
        Some(size as u64),
        "file matches the lab content byte for byte"
    );
    tokio::time::timeout(Duration::from_secs(30), s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    // The probe's plain GET plus ranged requests from many workers.
    assert!(
        log.iter().filter(|e| e.status == 206).count() >= 128,
        "expected many ranged requests, got {}",
        log.iter().filter(|e| e.status == 206).count()
    );
    assert!(
        max_concurrent(&log) >= 64,
        "expected many connections in parallel, got {}",
        max_concurrent(&log)
    );
    assert_eq!(final_snap.retries, 0);
    assert_eq!(final_snap.failed_connections, 0);
    assert!(seen_active > 0, "the snapshot showed active connections");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adaptive_mode_starts_small_and_ramps_up() {
    let s = server("rate=512K&latency_ms=200").await;
    let dir = tempfile::tempdir().unwrap();
    let size = 16 << 20;
    let req = Request {
        url: s.url("/gen/16M/b.bin?seed=12").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, fast_opts(16, ConnectionMode::Adaptive));
    let started = Instant::now();
    let mut seen_active = 0usize;
    let mut early_active = 0usize;
    let mut requested = 0u32;
    let mut final_snap = None;
    let mut ticker = tokio::time::interval(Duration::from_millis(10));
    loop {
        ticker.tick().await;
        let snap = dl.snapshot();
        requested = requested.max(snap.requested_connections);
        seen_active = seen_active.max(snap.active_connections());
        if snap.downloaded == 0 && started.elapsed() < Duration::from_millis(150) {
            early_active = early_active.max(snap.active_connections());
        }
        if snap.error.is_some() {
            panic!("download failed: {:?}", snap.error);
        }
        let running = matches!(
            snap.state,
            State::Probing | State::Downloading | State::Completing
        );
        final_snap = Some(snap);
        if !running {
            break;
        }
    }
    let final_snap = final_snap.unwrap();
    let out = tokio::time::timeout(Duration::from_secs(30), dl.wait())
        .await
        .expect("download finishes")
        .expect("download succeeds");
    assert_eq!(out.size, size as u64);
    assert_eq!(content_len(&out.path, 12), Some(size as u64));
    assert_eq!(requested, 16);
    assert!(
        early_active <= 4,
        "adaptive mode opened {early_active} connections before any data arrived (expected at most 4)"
    );
    assert!(
        seen_active > 4,
        "adaptive mode never grew past its initial pool (max active {seen_active})"
    );
    assert!(seen_active <= 16, "adaptive mode exceeded the limit");
    tokio::time::timeout(Duration::from_secs(30), s.settled())
        .await
        .expect("every request ends");
    assert_eq!(final_snap.retries, 0);
    assert_eq!(final_snap.failed_connections, 0);
}

#[tokio::test]
async fn retry_metrics_count_transient_failures() {
    let s = server("fail_first=3").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/2M?seed=4").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, fast_opts(4, ConnectionMode::Fixed));
    let mut snap = None;
    let mut ticker = tokio::time::interval(Duration::from_millis(5));
    loop {
        ticker.tick().await;
        let s = dl.snapshot();
        let running = matches!(
            s.state,
            State::Probing | State::Downloading | State::Completing
        );
        snap = Some(s);
        if !running {
            break;
        }
    }
    let snap = snap.unwrap();
    let out = dl.wait().await.expect("download succeeds after retries");
    assert_eq!(content_len(&out.path, 4), Some(2 << 20));
    assert!(snap.retries >= 3, "retries counted: {}", snap.retries);
    assert_eq!(snap.failed_connections, 0, "no connection gave up");
    assert_eq!(snap.requested_connections, 4);
}
