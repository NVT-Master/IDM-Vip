//! misterdownloadmanager-cli's `--json`, end to end: a download's progress and result as JSON lines, and failures as
//! `{"error"}` with a failing exit code.

use std::process::Command;
use std::time::Duration;

use mdm_labserver::{Config, Faults, LabServer};
use serde_json::Value;

/// The app's program, which runs misterdownloadmanager-cli's commands when its launcher
/// (crates/cli) starts it with `--cli`.
const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");

fn lines(out: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(out)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_reports_progress_then_done() {
    let s = LabServer::start(Config {
        faults: Faults::parse("rate=4M&latency_ms=400").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("json.bin");
    // A data folder of its own: the command line reads the app's proxy settings (#1556), and
    // those of whoever runs the tests stay out of it.
    let data = tempfile::tempdir().unwrap();
    let out = tokio::task::spawn_blocking(move || {
        Command::new(APP)
            .arg(mdm_cli::FLAG)
            .args(["--json", "get", &s.url("/gen/3M?seed=5"), "-o"])
            .arg(&dest)
            .env("MDM_DATA_DIR", data.path())
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let events = lines(&out.stdout);
    let (last, progress) = events.split_last().unwrap();
    assert!(
        progress.len() >= 2,
        "expected first and later events: {progress:?}"
    );
    assert!(progress.iter().all(|e| e["event"] == "progress"));
    assert_eq!(progress[0]["requested_connections"], 8);
    assert_eq!(progress[1]["requested_connections"], 8);
    assert!(progress.iter().any(|e| e["size"] == 3 << 20));
    assert_eq!(last["event"], "done");
    assert_eq!(last["size"], 3 << 20);
    assert!(last["path"].as_str().unwrap().ends_with("json.bin"));
    assert!(progress.iter().all(|e| e["requested_connections"] == 8));
    assert!(progress.iter().all(|e| e["active_connections"].is_u64()));
    assert!(progress.iter().all(|e| e["retries"].is_u64()));
    assert!(progress.iter().all(|e| e["failed_connections"].is_u64()));
    assert_eq!(last["requested_connections"], 8);
    assert!(last["retries"].is_u64());
    assert!(last["failed_connections"].is_u64());
}

#[tokio::test(flavor = "multi_thread")]
async fn adaptive_download_works_and_reports_requested_connections() {
    let s = LabServer::start(Config {
        faults: Faults::parse("rate=2M&latency_ms=400").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("adaptive.bin");
    let data = tempfile::tempdir().unwrap();
    let out = tokio::task::spawn_blocking(move || {
        Command::new(APP)
            .arg(mdm_cli::FLAG)
            .args([
                "--json",
                "get",
                &s.url("/gen/4M?seed=9"),
                "--connections",
                "16",
                "--adaptive",
                "-o",
            ])
            .arg(&dest)
            .env("MDM_DATA_DIR", data.path())
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let events = lines(&out.stdout);
    let (last, progress) = events.split_last().unwrap();
    assert!(
        progress.len() >= 2,
        "expected first and later events: {progress:?}"
    );
    assert_eq!(progress[0]["requested_connections"], 16);
    assert_eq!(progress[1]["requested_connections"], 16);
    assert_eq!(last["event"], "done");
    assert_eq!(last["size"], 4 << 20);
    assert_eq!(last["requested_connections"], 16);
    assert!(progress.iter().all(|e| e["requested_connections"] == 16));
    assert!(progress.iter().all(|e| e["active_connections"].is_u64()));
}

#[tokio::test(flavor = "multi_thread")]
async fn resumed_download_reports_requested_connections_from_first_event() {
    let s = LabServer::start(Config {
        faults: Faults::parse("rate=128K").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("resumed.bin");
    let url = s.url("/gen/4M/resumed.bin?seed=77").parse().unwrap();
    let dl = mdm_engine::Download::start(
        mdm_engine::Request {
            url,
            headers: Default::default(),
            dest: mdm_engine::Destination::File(dest.clone()),
        },
        mdm_engine::Options {
            max_connections: 4,
            save_interval: Duration::from_millis(50),
            ..mdm_engine::Options::default()
        },
    );
    let state = mdm_engine::state::state_path(&dest);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        tokio::time::sleep(Duration::from_millis(25)).await;
        if let Ok(saved) = mdm_engine::state::ResumeState::load(&state)
            && saved.downloaded() > 0
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "resume state was never saved: state_exists={} load={:?} snap={:?}",
            state.exists(),
            mdm_engine::state::ResumeState::load(&state).map(|s| s.downloaded()),
            dl.snapshot()
        );
    }
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(mdm_engine::Error::Cancelled)));
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert!(saved.downloaded() > 0 && saved.downloaded() < 4 << 20);

    // A latency makes the resumed download outlast its first progress tick, so both the
    // first event and a later one are checked.
    s.set_faults(Faults::parse("latency_ms=300").unwrap());
    let data = tempfile::tempdir().unwrap();
    let state_arg = state.clone();
    let data_path = data.path().to_owned();
    let out = tokio::task::spawn_blocking(move || {
        Command::new(APP)
            .arg(mdm_cli::FLAG)
            .args(["--json", "resume"])
            .arg(&state_arg)
            .args(["--connections", "12", "--adaptive"])
            .env("MDM_DATA_DIR", &data_path)
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let events = lines(&out.stdout);
    let (last, progress) = events.split_last().unwrap();
    assert!(
        progress.len() >= 2,
        "expected first and later events: {progress:?}"
    );
    assert_eq!(progress[0]["requested_connections"], 12);
    assert_eq!(progress[1]["requested_connections"], 12);
    assert!(progress.iter().all(|e| e["requested_connections"] == 12));
    assert_eq!(last["event"], "done");
    assert_eq!(last["size"], 4 << 20);
    assert_eq!(last["requested_connections"], 12);
    assert!(!state.exists(), "resume state removed after completion");
    assert_eq!(std::fs::metadata(&dest).unwrap().len(), 4 << 20);
}

#[tokio::test(flavor = "multi_thread")]
async fn init_failure_reports_requested_connections_before_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("never.bin");
    let data = tempfile::tempdir().unwrap();
    let url = format!("http://127.0.0.1:{port}/missing.bin");
    let out = tokio::task::spawn_blocking(move || {
        Command::new(APP)
            .arg(mdm_cli::FLAG)
            .args(["--json", "get"])
            .arg(&url)
            .args(["--connections", "6", "--adaptive", "-o"])
            .arg(&dest)
            .env("MDM_DATA_DIR", data.path())
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(!out.status.success());
    let events = lines(&out.stdout);
    assert!(
        events.len() >= 2,
        "expected progress then error: {events:?}"
    );
    let (last, progress) = events.split_last().unwrap();
    assert_eq!(progress[0]["event"], "progress");
    assert_eq!(progress[0]["requested_connections"], 6);
    assert!(progress.iter().all(|e| e["requested_connections"] == 6));
    assert!(last["error"].as_str().is_some(), "{last}");
}

#[test]
fn failures_are_json_with_a_failing_exit_code() {
    // No app runs on this data folder.
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(APP)
        .arg(mdm_cli::FLAG)
        .args(["--json", "status"])
        .env("MDM_DATA_DIR", dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let e = &lines(&out.stdout)[0];
    assert!(
        e["error"].as_str().unwrap().contains("isn't running"),
        "{e}"
    );

    let out = Command::new(APP)
        .arg(mdm_cli::FLAG)
        .args(["--json", "resume"])
        .arg(dir.path().join("missing.mdm.json"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(lines(&out.stdout)[0]["error"].is_string());
}
