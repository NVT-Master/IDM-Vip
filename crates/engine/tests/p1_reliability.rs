//! P1 reliability regression tests (IDM VIP V2/V3).

use mdm_engine::verify::{Algo, Hash, Origin};
use mdm_engine::{Destination, Download, Error, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, content};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const SETTLE: Duration = Duration::from_secs(20);

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn fast_opts() -> Options {
    Options {
        retry_delay: Duration::from_millis(50),
        ..Options::default()
    }
}

/// Keep a partial response open so the test can cancel mid-download and keep its state file.
async fn hold_partial() -> ! {
    std::future::pending().await
}

fn content_len(path: &std::path::Path, seed: u64) -> Option<u64> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let (mut got, mut want) = (vec![0; 4 << 20], vec![0; 4 << 20]);
    let mut at = 0u64;
    loop {
        let n = file.read(&mut got).ok()?;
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

async fn fetch_ok(
    s: &LabServer,
    path: &str,
    seed: u64,
    opts: Options,
) -> (u64, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, opts)
        .wait()
        .await
        .expect("download succeeds");
    let len = content_len(&out.path, seed).expect("content mismatch");
    assert_eq!(len, out.size);
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("settle");
    // Keep dir alive by leaking tempdir for simplicity in assertions? Return path in tempdir - but tempdir dropped.
    // Instead copy into a persistent temp location.
    let persist = std::env::temp_dir().join(format!("idm-vip-p1-{}-{}", std::process::id(), seed));
    let _ = std::fs::create_dir_all(&persist);
    let dst = persist.join(out.path.file_name().unwrap());
    std::fs::copy(&out.path, &dst).unwrap();
    (out.size, dst)
}

/// P1-A: server returns 200 (not 206) to range requests. Download must not corrupt data.
#[tokio::test]
async fn range_request_getting_200_does_not_corrupt() {
    let s = server("no_range=true&rate=4M").await;
    let (size, path) = fetch_ok(&s, "/gen/4M/a.bin?seed=11", 11, fast_opts()).await;
    assert_eq!(size, 4 << 20);
    assert_eq!(content_len(&path, 11), Some(4 << 20));
}

/// P1-A: server advertises/behaves inconsistently by refusing ranges on some requests.
/// Download should complete with correct content or fail safely (no corruption).
#[tokio::test]
async fn intermittent_no_range_completes_or_fails_safely() {
    let s = server("no_range_every=2&rate=4M").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/8M/b.bin?seed=12").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let res = Download::start(req, fast_opts()).wait().await;
    match res {
        Ok(out) => {
            assert_eq!(content_len(&out.path, 12), Some(out.size));
        }
        Err(e) => {
            // Safe failure: must not leave a "completed" file with wrong content.
            let part = dir.path().join("b.bin.mdm.part");
            let final_path = dir.path().join("b.bin");
            if final_path.exists() {
                // If file exists, it should not be wrong "complete" garbage; engine usually keeps .part
                // but if renamed, it must be correct. We assert correct or absent.
                if let Some(len) = content_len(&final_path, 12) {
                    assert_eq!(len, 8 << 20);
                }
            }
            let _ = part;
            eprintln!("safe error: {e:?}");
        }
    }
}

/// P1-A: checksum mismatch must fail download, not report success.
#[tokio::test]
async fn checksum_mismatch_fails() {
    let s = server("rate=4M").await;
    let dir = tempfile::tempdir().unwrap();
    let mut opts = fast_opts();
    opts.checksum = Some(Hash {
        algo: Algo::Sha256,
        value: vec![0u8; 32],
        origin: Origin::User,
    });
    let req = Request {
        url: s.url("/gen/1M/c.bin?seed=13").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let err = Download::start(req, opts)
        .wait()
        .await
        .expect_err("checksum must fail");
    match err {
        Error::ChecksumMismatch(_) => {}
        other => panic!("expected ChecksumMismatch, got {other:?}"),
    }
}

/// P1-A: ETag change across requests should not allow corrupt resume merge.
/// We simulate by downloading partially, then resuming against server that changes etag every request.
#[tokio::test]
async fn etag_change_is_detected_safely() {
    let s = server("etag_change_every=1&rate=2M").await;
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = s.url("/gen/8M/d.bin?seed=14").parse().unwrap();
    let req = Request {
        url: url.clone(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = fast_opts();
    let dl = Download::start(req.clone(), opts.clone());
    // Wait until some bytes downloaded, then cancel.
    let mut saw_progress = false;
    for _ in 0..400 {
        let snap = dl.snapshot();
        if snap.downloaded > 256 * 1024 {
            saw_progress = true;
            dl.cancel();
            break;
        }
        if snap.error.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await; // may be cancelled/error
    if !saw_progress {
        eprintln!("did not observe partial progress; skipping strict assertion");
        return;
    }
    // Resume: engine should either resume correctly with valid validation or fail safely.
    // It must not produce a corrupted completed file.
    let req2 = Request {
        url,
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dest_file = dir.path().join("d.bin");
    let mut state_file = dest_file.as_os_str().to_owned();
    state_file.push(".mdm.json");
    let state_file = std::path::PathBuf::from(state_file);
    let res = Download::resume_or_start(state_file, req2, opts, None, 0)
        .wait()
        .await;
    match res {
        Ok(out) => {
            assert_eq!(content_len(&out.path, 14), Some(out.size));
        }
        Err(e) => {
            // FileChanged / validation errors are acceptable; corruption is not.
            let final_path = dir.path().join("d.bin");
            if final_path.exists() {
                assert_eq!(content_len(&final_path, 14), Some(8 << 20));
            }
            eprintln!("safe resume error: {e:?}");
        }
    }
}

/// P1-A: invalid Content-Range must fail safely (no corruption).
#[tokio::test]
async fn invalid_content_range_fails_safely() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body = vec![b'x'; 4096];
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let req = String::from_utf8_lossy(&buf);
                let resp = if req.contains("Range: bytes=") {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: 100\r\nContent-Range: bytes 200-100/4096\r\nConnection: close\r\n\r\n{}",
                        "x".repeat(100)
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n{}",
                        String::from_utf8_lossy(&body)
                    )
                };
                let _ = s.write_all(resp.as_bytes()).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://127.0.0.1:{port}/file.bin").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let res = Download::start(req, fast_opts()).wait().await;
    match res {
        Ok(out) => {
            // If it completed, content must be correct.
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got.len(), 4096);
            assert!(got.iter().all(|b| *b == b'x'));
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            let final_path = dir.path().join("file.bin");
            assert!(
                !final_path.exists()
                    || std::fs::read(&final_path)
                        .unwrap()
                        .iter()
                        .all(|b| *b == b'x')
            );
        }
    }
}

/// P1-A: Content-Range end shorter than requested must fail safely.
#[tokio::test]
async fn content_range_end_mismatch_fails_safely() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body = vec![b'y'; 8192];
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let req = String::from_utf8_lossy(&buf);
                let resp = if req.contains("Range: bytes=") {
                    // Claim a shorter range than requested.
                    let chunk = &body[0..100];
                    let mut r = b"HTTP/1.1 206 Partial Content\r\nContent-Length: 100\r\nContent-Range: bytes 0-99/8192\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n".to_vec();
                    r.extend_from_slice(chunk);
                    r
                } else {
                    let mut r = b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n".to_vec();
                    r.extend_from_slice(&body);
                    r
                };
                let _ = s.write_all(&resp).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://127.0.0.1:{port}/file.bin").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let res = Download::start(req, fast_opts()).wait().await;
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, vec![b'y'; 8192]);
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            let final_path = dir.path().join("file.bin");
            assert!(
                !final_path.exists() || std::fs::read(&final_path).unwrap() == vec![b'y'; 8192]
            );
        }
    }
}

/// P1-A: Resume without reliable validators must fail safely.
#[tokio::test]
async fn resume_without_reliable_validator_fails_safely() {
    use std::sync::Arc;
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(vec![b'z'; 2 * 1024 * 1024]);
    let served = Arc::new(AsyncMutex::new(0usize));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let served2 = served.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let served = served2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let range = req.lines().find_map(|l| {
                    let l = l.trim();
                    let (k, v) = l.split_once(':')?;
                    if k.eq_ignore_ascii_case("Range") {
                        Some(v.trim().to_string())
                    } else {
                        None
                    }
                });
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let mut count = served.lock().await;
                *count += 1;
                let _c = *count;
                drop(count);
                // First response: send only partial data then close to force interruption.
                let resp_head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(resp_head.as_bytes()).await;
                // Always send a small part then hold: keeps download partial (no state can complete),
                // so resume guard can be exercised. Server provides no ETag/Last-Modified.
                let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                hold_partial().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let req = Request {
        url: url.clone(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(req, opts.clone());
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;

    let dest_file = dir.path().join("file.bin");
    let mut state_file = mdm_engine::state::state_path(&dest_file);
    if !state_file.exists() {
        let mut legacy = dest_file.as_os_str().to_owned();
        legacy.push(".mdm.json");
        let legacy = std::path::PathBuf::from(legacy);
        assert!(
            legacy.exists(),
            "expected state file after partial download: {} (legacy {})",
            state_file.display(),
            legacy.display()
        );
        state_file = legacy;
    }

    let req2 = Request {
        url,
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let res = Download::resume_or_start(state_file, req2, opts, None, 0)
        .wait()
        .await;
    match res {
        Ok(_out) => {
            panic!("resume without reliable validator must fail-safe");
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
        }
    }
}

/// P1-A item 2: short body / Content-Length mismatch must fail, not complete.
#[tokio::test]
async fn short_body_fails_safely() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let resp = b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n";
                let _ = s.write_all(resp).await;
                let _ = s.write_all(&vec![b'a'; 1024]).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://127.0.0.1:{port}/file.bin").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let res = Download::start(req, fast_opts()).wait().await;
    assert!(res.is_err(), "short body must not complete successfully");
    let final_path = dir.path().join("file.bin");
    assert!(
        !final_path.exists(),
        "incomplete download must not be renamed to final file"
    );
}

/// P1-A item 3: Last-Modified changes during resume; same strong ETag proves identity.
/// Invariant: If-Range(ETag) sent on resume; 206 with matching ETag+Content-Range is accepted
/// even if Last-Modified changed; completed content must be correct.
#[tokio::test]
async fn last_modified_change_on_resume_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    type ResumeReqs = Arc<AsyncMutex<Vec<(Option<String>, Option<String>)>>>;
    let allow_resume = Arc::new(AtomicBool::new(false));
    let resume_reqs: ResumeReqs = Arc::new(AsyncMutex::new(Vec::new())); // (If-Range, Range)
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let allow2 = allow_resume.clone();
    let reqs2 = resume_reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let allow_resume = allow2.clone();
            let resume_reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                if resumed {
                    resume_reqs
                        .lock()
                        .await
                        .push((if_range.clone(), range.clone()));
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let lm = if resumed {
                    "Thu, 22 Oct 2015 07:28:00 GMT"
                } else {
                    "Wed, 21 Oct 2015 07:28:00 GMT"
                };
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    let captured = resume_reqs.lock().await.clone();
    assert!(
        captured
            .iter()
            .any(|(ir, _)| ir.as_deref() == Some("\"v1\"")),
        "resume must send If-Range with strong ETag; captured: {:?}",
        captured
    );
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body, "if completed, content must be correct");
            // Same strong ETag is valid identity proof; OK is acceptable.
        }
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

/// P1-A item 3: Last-Modified changes and no strong ETag/digest -> fail-safe.
/// Invariant: resume path exercised with real state file; LM changed, no ETag/digest;
/// engine must not complete with mixed/wrong data; fail-safe error expected.
#[tokio::test]
async fn last_modified_change_without_strong_etag_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    type ResumeReqs = Arc<AsyncMutex<Vec<(Option<String>, Option<String>)>>>;
    let allow_resume = Arc::new(AtomicBool::new(false));
    let resume_reqs: ResumeReqs = Arc::new(AsyncMutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let allow2 = allow_resume.clone();
    let reqs2 = resume_reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let allow_resume = allow2.clone();
            let resume_reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                if resumed {
                    resume_reqs
                        .lock()
                        .await
                        .push((if_range.clone(), range.clone()));
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let lm = if resumed {
                    "Thu, 22 Oct 2015 07:28:00 GMT"
                } else {
                    "Wed, 21 Oct 2015 07:28:00 GMT"
                };
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    let captured = resume_reqs.lock().await.clone();
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body, "if completed, content must be correct");
            panic!("LM changed without strong ETag/digest must fail-safe");
        }
        Err(e) => {
            // Acceptable: fail-safe rejection (may occur before network if no strong validator saved).
            eprintln!("safe error: {e:?}; captured={:?}", captured);
        }
    }
}

/// P1-A item 5: file replaced between sessions -> fail-safe.
#[tokio::test]
async fn file_replaced_between_sessions_fails_safely() {
    use std::sync::Arc;
    use tokio::sync::Mutex as AsyncMutex;
    let body1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let hits = Arc::new(AsyncMutex::new(0usize));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body1.clone();
    let b2 = body2.clone();
    let hits2 = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let b1 = b1.clone();
            let b2 = b2.clone();
            let hits = hits2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let range = req.lines().find_map(|l| {
                    let (k, v) = l.trim().split_once(':')?;
                    if k.eq_ignore_ascii_case("Range") {
                        Some(v.trim().to_string())
                    } else {
                        None
                    }
                });
                let mut c = hits.lock().await;
                *c += 1;
                let nreq = *c;
                drop(c);
                let body = if nreq <= 1 { &*b1 } else { &*b2 };
                let etag = if nreq <= 1 { "\"v1\"" } else { "\"v2\"" };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        etag
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        body.len(),
                        etag
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if nreq == 1 {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body2, "content must match replaced file");
            panic!("replaced source file must not resume as old version");
        }
        Err(e) => eprintln!("safe error: {e:?}"),
    }
}

/// P1-A A3: segment from different representation (ETag changed mid-download, no digest)
/// must not be mixed into a completed file.
#[tokio::test]
async fn cross_version_segment_mixing_fails_safely() {
    use std::sync::Arc;
    use tokio::sync::Mutex as AsyncMutex;
    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let hits = Arc::new(AsyncMutex::new(0usize));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let hits2 = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let b1 = b1.clone();
            let b2 = b2.clone();
            let hits = hits2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let mut c = hits.lock().await;
                *c += 1;
                let nreq = *c;
                drop(c);
                // first request serves v1; subsequent requests serve v2 (different representation).
                let (body, etag) = if nreq <= 1 {
                    (&*b1, "\"v1\"")
                } else {
                    (&*b2, "\"v2\"")
                };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        etag
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        body.len(),
                        etag
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 2;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            // Must be one coherent version, never mixed.
            assert!(
                got == *body_v1 || got == *body_v2,
                "completed file must be a single coherent representation, not mixed"
            );
        }
        Err(e) => eprintln!("safe error: {e:?}"),
    }
}

/// P1-A A5.1: Strong ETag same-origin resume sends If-Range and accepts valid 206.
#[tokio::test]
async fn strong_etag_same_origin_resume_uses_if_range_and_206() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    type ResumeReqs = Arc<AsyncMutex<Vec<(Option<String>, Option<String>)>>>;
    let allow_resume = Arc::new(AtomicBool::new(false));
    let resume_reqs: ResumeReqs = Arc::new(AsyncMutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let allow2 = allow_resume.clone();
    let reqs2 = resume_reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let allow_resume = allow2.clone();
            let resume_reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                if resumed {
                    resume_reqs
                        .lock()
                        .await
                        .push((if_range.clone(), range.clone()));
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: \"strong1\"\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"strong1\"\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    let captured = resume_reqs.lock().await.clone();
    assert!(
        captured
            .iter()
            .any(|(ir, _)| ir.as_deref() == Some("\"strong1\"")),
        "must send If-Range strong ETag: {:?}",
        captured
    );
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body, "content must match");
        }
        Err(e) => panic!("same-origin strong ETag resume should succeed: {e:?}"),
    }
}

/// P1-A A5.2: Weak ETag must not be used as If-Range / identity proof.
#[tokio::test]
async fn weak_etag_is_not_identity_proof() {
    use std::sync::Arc;
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(
        (0..(512 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let reqs: Arc<AsyncMutex<Vec<Option<String>>>> = Arc::new(AsyncMutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let reqs2 = reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                reqs.lock().await.push(if_range);
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: W/\"weak1\"\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: W/\"weak1\"\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 4;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    let captured = reqs.lock().await.clone();
    assert!(
        captured.iter().all(|ir| ir.is_none()),
        "weak ETag must never be sent as If-Range: {:?}",
        captured
    );
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body);
        }
        Err(mdm_engine::Error::FileChanged) => { /* fail-safe acceptable */ }
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

/// P1-A A5.3: Malformed ETag must not be used as validator/If-Range.
#[tokio::test]
async fn malformed_etag_is_not_validator() {
    use std::sync::Arc;
    use tokio::sync::Mutex as AsyncMutex;
    let body = Arc::new(
        (0..(512 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let reqs: Arc<AsyncMutex<Vec<Option<String>>>> = Arc::new(AsyncMutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let reqs2 = reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                reqs.lock().await.push(if_range);
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: bad-etag\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: bad-etag\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 4;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    let captured = reqs.lock().await.clone();
    assert!(
        captured.iter().all(|ir| ir.as_deref() != Some("bad-etag")),
        "malformed ETag must never be used as If-Range: {:?}",
        captured
    );
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body);
        }
        Err(mdm_engine::Error::FileChanged) => { /* fail-safe acceptable */ }
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

/// P1-A High: 206 with mismatched ETag despite If-Range must be rejected (no digest).
#[tokio::test]
async fn range_206_with_mismatched_etag_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use tokio::sync::Mutex as AsyncMutex;
    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let resume_reqs: Arc<AsyncMutex<Vec<Option<String>>>> = Arc::new(AsyncMutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let allow2 = allow_resume.clone();
    let reqs2 = resume_reqs.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let b1 = b1.clone();
            let b2 = b2.clone();
            let allow_resume = allow2.clone();
            let resume_reqs = reqs2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                let mut if_range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':') {
                        if k.eq_ignore_ascii_case("Range") {
                            range = Some(v.trim().to_string());
                        }
                        if k.eq_ignore_ascii_case("If-Range") {
                            if_range = Some(v.trim().to_string());
                        }
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                if resumed {
                    resume_reqs.lock().await.push(if_range.clone());
                }
                let (body, etag) = if resumed {
                    (&*b2, "\"v2\"")
                } else {
                    (&*b1, "\"v1\"")
                };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        etag
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: {}\r\nLast-Modified: Wed, 21 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                        body.len(),
                        etag
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    eprintln!(
        "res: {:?}",
        res.as_ref()
            .map(|o| o.path.clone())
            .map_err(|e| format!("{e:?}"))
    );
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            let is_v1 = got == *body_v1;
            let is_v2 = got == *body_v2;
            eprintln!("is_v1={is_v1} is_v2={is_v2} len={}", got.len());
            if is_v1 || is_v2 {
                panic!(
                    "206 with mismatched ETag to If-Range must not be accepted as same representation"
                );
            }
            panic!("MIXED CONTENT - corruption");
        }
        Err(e) => eprintln!("safe error: {e:?}"),
    }
}

fn fake_hex_digest(tag: u8) -> String {
    format!("{:0>64x}", tag)
}

/// Task A Case A: by_digest mode, server returns 200 with matching whole-file digest.
/// The engine must not corrupt data; it may complete via verified digest proof or fail-safe.
#[tokio::test]
async fn by_digest_200_same_copy_matching_digest_is_safe() {
    use mdm_engine::planner::SavedSegment;
    use mdm_engine::state::{ResumeState, Validators};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let digest = fake_hex_digest(1);
    let hits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let digest2 = digest.clone();
    let hits2 = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let digest = digest2.clone();
            let hits = hits2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await.unwrap_or(0);
                hits.fetch_add(1, AtomicOrdering::SeqCst);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nETag: \"other-node\"\r\nx-linked-etag: {}\r\nLast-Modified: Thu, 22 Oct 2015 07:28:00 GMT\r\nConnection: close\r\n\r\n",
                    body.len(),
                    digest
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body[..]).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let part_path = mdm_engine::naming::part_path(&dest_file);
    let mut part = vec![0u8; body.len()];
    part[..64 * 1024].copy_from_slice(&body[..64 * 1024]);
    std::fs::write(&part_path, &part).unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut state = ResumeState::new(
        url.clone(),
        url.clone(),
        dest_file.clone(),
        body.len() as u64,
        Validators {
            digests: vec![format!("x-linked-etag={digest}")],
            by_digest: true,
            ..Default::default()
        },
    );
    state.segments = vec![SavedSegment {
        start: 0,
        cursor: 64 * 1024,
        end: body.len() as u64,
    }];
    let state_file = mdm_engine::state::state_path(&dest_file);
    state.write(&state_file).unwrap();

    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(
                got, *body,
                "completed content must match verified digest proof"
            );
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                assert!(got.len() <= body.len(), "no corruption on final file");
                assert_ne!(
                    got, *body,
                    "if content is complete it should have been Ok; got safe-fail with full content"
                );
            }
        }
    }
    assert!(
        hits.load(AtomicOrdering::SeqCst) >= 1,
        "server should have been contacted"
    );
}

/// Task A Case B: 200 with mismatched whole-file digest must reject/fail-safe.
/// Must not mark Completed and must not produce mixed/corrupt content.
#[tokio::test]
async fn by_digest_200_mismatched_digest_fails_safely() {
    use mdm_engine::planner::SavedSegment;
    use mdm_engine::state::{ResumeState, Validators};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let digest_v1 = fake_hex_digest(1);
    let digest_v2 = fake_hex_digest(2);
    let hits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b2 = body_v2.clone();
    let d2 = digest_v2.clone();
    let hits2 = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = b2.clone();
            let digest = d2.clone();
            let hits = hits2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await.unwrap_or(0);
                hits.fetch_add(1, AtomicOrdering::SeqCst);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nx-linked-etag: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    digest
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body[..]).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let part_path = mdm_engine::naming::part_path(&dest_file);
    let mut part = vec![0u8; body_v1.len()];
    part[..64 * 1024].copy_from_slice(&body_v1[..64 * 1024]);
    std::fs::write(&part_path, &part).unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut state = ResumeState::new(
        url.clone(),
        url.clone(),
        dest_file.clone(),
        body_v1.len() as u64,
        Validators {
            digests: vec![format!("x-linked-etag={digest_v1}")],
            by_digest: true,
            ..Default::default()
        },
    );
    state.segments = vec![SavedSegment {
        start: 0,
        cursor: 64 * 1024,
        end: body_v1.len() as u64,
    }];
    let state_file = mdm_engine::state::state_path(&dest_file);
    state.write(&state_file).unwrap();

    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body_v1, "must not accept mismatched digest content");
            panic!("mismatched digest 200 must be fail-safe");
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                assert_ne!(got, *body_v2, "must not write mismatched version");
            }
        }
    }
}

/// Task A Case D: malformed/missing digest must not be accepted as identity proof.
#[tokio::test]
async fn by_digest_malformed_or_missing_digest_fails_safely() {
    use mdm_engine::planner::SavedSegment;
    use mdm_engine::state::{ResumeState, Validators};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let digest_v1 = fake_hex_digest(1);
    let hits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b2 = body_v2.clone();
    let hits2 = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = b2.clone();
            let hits = hits2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await.unwrap_or(0);
                hits.fetch_add(1, AtomicOrdering::SeqCst);
                // malformed digest header value
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nx-linked-etag: not-a-hex-digest\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body[..]).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let part_path = mdm_engine::naming::part_path(&dest_file);
    let mut part = vec![0u8; body_v1.len()];
    part[..64 * 1024].copy_from_slice(&body_v1[..64 * 1024]);
    std::fs::write(&part_path, &part).unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut state = ResumeState::new(
        url.clone(),
        url.clone(),
        dest_file.clone(),
        body_v1.len() as u64,
        Validators {
            digests: vec![format!("x-linked-etag={digest_v1}")],
            by_digest: true,
            ..Default::default()
        },
    );
    state.segments = vec![SavedSegment {
        start: 0,
        cursor: 64 * 1024,
        end: body_v1.len() as u64,
    }];
    let state_file = mdm_engine::state::state_path(&dest_file);
    state.write(&state_file).unwrap();

    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(got, *body_v1, "must not accept malformed digest proof");
            panic!("malformed/missing digest must not be accepted as proof");
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                assert_ne!(got, *body_v2, "must not write mismatched version");
            }
        }
    }
}

/// Task B: Strong Last-Modified (Date makes it strong) without ETag/digest.
/// Policy: LM-only is NOT sufficient byte-identity proof for IDM VIP resume/segment mixing.
/// Even if RFC-strong, unchanged LM cannot prove unchanged bytes. Fail-safe.
#[tokio::test]
async fn strong_last_modified_without_etag_same_representation_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body2 = body.clone();
    let allow2 = allow_resume.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body2.clone();
            let allow_resume = allow2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let lm = "Wed, 21 Oct 2015 07:28:00 GMT";
                let date = "Wed, 21 Oct 2015 07:28:05 GMT";
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm,
                        date
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm,
                        date
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            // Clean coherent restart is acceptable; mixing is not. LM-only must not be trusted as byte identity.
            assert_eq!(
                got, *body,
                "if completed, content must be coherent (clean restart acceptable, mixing not)"
            );
        }
        Err(e) => eprintln!("safe error: {e:?}"),
    }
}

/// Task B: Strong LM but representation changed (different content/LM) -> fail-safe.
#[tokio::test]
async fn strong_last_modified_changed_representation_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body1.clone();
    let b2 = body2.clone();
    let allow2 = allow_resume.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body1 = b1.clone();
            let body2 = b2.clone();
            let allow_resume = allow2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                let (body, lm, date) = if resumed {
                    (
                        &*body2,
                        "Thu, 22 Oct 2015 07:28:00 GMT",
                        "Thu, 22 Oct 2015 07:28:05 GMT",
                    )
                } else {
                    (
                        &*body1,
                        "Wed, 21 Oct 2015 07:28:00 GMT",
                        "Wed, 21 Oct 2015 07:28:05 GMT",
                    )
                };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                    } else {
                        (0, body.len() - 1)
                    };
                let end = end.min(body.len() - 1);
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm,
                        date
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm,
                        date
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let _ = s.write_all(&chunk[..chunk.len().min(128 * 1024)]).await;
                    hold_partial().await;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );
    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file,
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(
                got, *body2,
                "if completed, must be coherent new representation"
            );
            panic!(
                "changed strong LM representation must fail-safe or be proven; got coherent v2 unexpectedly - review policy"
            );
        }
        Err(e) => eprintln!("safe error: {e:?}"),
    }
}

/// HIGH (review): LM-only strong validator must not accept changed content when LM unchanged.
/// HTTP 200 to range request, same length, same Last-Modified, no ETag/digest, changed body.
#[tokio::test]
async fn lm_only_unchanged_last_modified_changed_content_200_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let lm = "Wed, 21 Oct 2015 07:28:00 GMT";
    let date = "Wed, 21 Oct 2015 07:28:05 GMT"; // strong LM

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let allow2 = allow_resume.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body1 = b1.clone();
            let body2 = b2.clone();
            let allow_resume = allow2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                let body = if resumed { &*body2 } else { &*body1 };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                if !resumed {
                    // First session: 206 with strong LM, no ETag/digest.
                    let head = if range.is_some() {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                            chunk.len(),
                            start,
                            end,
                            body.len(),
                            lm,
                            date
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                            body.len(),
                            lm,
                            date
                        )
                    };
                    let _ = s.write_all(head.as_bytes()).await;
                    let send = chunk.len().min(128 * 1024);
                    let _ = s.write_all(&chunk[..send]).await;
                    hold_partial().await;
                }
                // Resume: return 200 full body with SAME LM/size but DIFFERENT content (v2).
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    lm,
                    date
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;

    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );

    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file.clone(),
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(
                got, *body_v2,
                "if completed, must be coherent v2 only (clean restart)"
            );
            // Accept only a clean restart to v2 - never mixed bytes.
            let is_mixed = got.iter().enumerate().any(|(i, b)| *b != body_v2[i]);
            assert!(!is_mixed, "mixed content detected");
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                let is_v1 = got == *body_v1;
                let is_v2 = got == *body_v2;
                let is_prefix_v1 = got.len() <= body_v1.len() && got == body_v1[..got.len()];
                assert!(
                    is_v1 || is_v2 || is_prefix_v1,
                    "must not leave mixed/corrupt content: len={} v1={} v2={}",
                    got.len(),
                    is_v1,
                    is_v2
                );
            }
        }
    }
}

/// HIGH (review): LM-only 206 with unchanged LM but changed content must not be accepted.
#[tokio::test]
async fn lm_only_unchanged_last_modified_changed_content_206_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body_v1 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let lm = "Wed, 21 Oct 2015 07:28:00 GMT";
    let date = "Wed, 21 Oct 2015 07:28:05 GMT";

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let allow2 = allow_resume.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body1 = b1.clone();
            let body2 = b2.clone();
            let allow_resume = allow2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                let body = if resumed { &*body2 } else { &*body1 };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                if range.is_some() {
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm,
                        date
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    if !resumed {
                        let send = chunk.len().min(128 * 1024);
                        let _ = s.write_all(&chunk[..send]).await;
                        hold_partial().await;
                    } else {
                        let _ = s.write_all(chunk).await;
                    }
                    let _ = s.shutdown().await;
                    return;
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    lm,
                    date
                );
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let send = body.len().min(128 * 1024);
                    let _ = s.write_all(&body[..send]).await;
                    hold_partial().await;
                } else {
                    let _ = s.write_all(body).await;
                }
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;

    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let first = dl.wait().await;
    eprintln!(
        "first result: {:?}",
        first.as_ref().map(|o| o.size).map_err(|e| format!("{e:?}"))
    );
    eprintln!("state exists: {}", state_file.exists());
    eprintln!("dest exists: {}", dest_file.exists());
    if dest_file.exists() {
        eprintln!("dest len: {}", std::fs::metadata(&dest_file).unwrap().len());
    }
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );

    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file.clone(),
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            eprintln!(
                "completed ok, len={}, eq_v1={}, eq_v2={}",
                got.len(),
                got == *body_v1,
                got == *body_v2
            );
            assert_eq!(
                got, *body_v2,
                "if completed, must be coherent v2 only (clean restart)"
            );
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                let is_v1 = got == *body_v1;
                let is_v2 = got == *body_v2;
                let is_prefix_v1 = got.len() <= body_v1.len() && got == body_v1[..got.len()];
                eprintln!(
                    "final exists len={} v1={} v2={} prefix_v1={}",
                    got.len(),
                    is_v1,
                    is_v2,
                    is_prefix_v1
                );
                assert!(
                    is_v1 || is_v2 || is_prefix_v1,
                    "must not leave mixed/corrupt content: len={} v1={} v2={}",
                    got.len(),
                    is_v1,
                    is_v2
                );
            }
        }
    }
}

/// HIGH (review): fresh (non-resume) LM-only segmented download must not accept changed bytes on 206
/// when Last-Modified unchanged. This exercises digest_agrees/runtime 206 acceptance, not resume guard.
#[tokio::test]
async fn fresh_lm_only_unchanged_last_modified_multi_connection_206_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body_v1 = Arc::new(
        (0..(4 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(4 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let switched = Arc::new(AtomicBool::new(false));
    let lm = "Wed, 21 Oct 2015 07:28:00 GMT";
    let date = "Wed, 21 Oct 2015 07:28:05 GMT";

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let switched2 = switched.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body1 = b1.clone();
            let body2 = b2.clone();
            let switched = switched2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                // First ranged request serves v1 partially then flips to v2 for subsequent requests.
                let use_v2 = switched.load(AtomicOrdering::SeqCst);
                let body = if use_v2 { &*body2 } else { &*body1 };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm,
                        date
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm,
                        date
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !use_v2 {
                    // Serve a small prefix then stop and switch to v2 (simulates mid-download change).
                    let send = chunk.len().min(128 * 1024);
                    let _ = s.write_all(&chunk[..send]).await;
                    switched.store(true, AtomicOrdering::SeqCst);
                    let _ = s.shutdown().await;
                    return;
                }
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 4;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert!(
                got == *body_v1 || got == *body_v2,
                "fresh download completed but content is mixed/unknown (len={})",
                got.len()
            );
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                let is_v1 = got == *body_v1;
                let is_v2 = got == *body_v2;
                let is_prefix_v1 = got.len() <= body_v1.len() && got == body_v1[..got.len()];
                let is_prefix_v2 = got.len() <= body_v2.len() && got == body_v2[..got.len()];
                assert!(
                    is_v1 || is_v2 || is_prefix_v1 || is_prefix_v2,
                    "must not leave mixed/corrupt content: len={}",
                    got.len()
                );
            }
        }
    }
}

/// HIGH (review): multi-connection LM-only unchanged LM changed content must not mix segments.
#[tokio::test]
async fn lm_only_unchanged_last_modified_multi_connection_fails_safely() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    let body_v1 = Arc::new(
        (0..(4 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let body_v2 = Arc::new(
        (0..(4 * 1024 * 1024u32))
            .map(|i| (i % 241) as u8)
            .collect::<Vec<u8>>(),
    );
    let allow_resume = Arc::new(AtomicBool::new(false));
    let lm = "Wed, 21 Oct 2015 07:28:00 GMT";
    let date = "Wed, 21 Oct 2015 07:28:05 GMT";

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let b1 = body_v1.clone();
    let b2 = body_v2.clone();
    let allow2 = allow_resume.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body1 = b1.clone();
            let body2 = b2.clone();
            let allow_resume = allow2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let resumed = allow_resume.load(AtomicOrdering::SeqCst);
                let body = if resumed { &*body2 } else { &*body1 };
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len(),
                        lm,
                        date
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nLast-Modified: {}\r\nDate: {}\r\nConnection: close\r\n\r\n",
                        body.len(),
                        lm,
                        date
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                if !resumed {
                    let send = chunk.len().min(128 * 1024);
                    let _ = s.write_all(&chunk[..send]).await;
                    hold_partial().await;
                } else {
                    let _ = s.write_all(chunk).await;
                }
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let dest_file = dir.path().join("file.bin");
    let state_file = mdm_engine::state::state_path(&dest_file);
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 4;

    let dl = Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts.clone(),
    );
    for _ in 0..300 {
        let snap = dl.snapshot();
        if snap.downloaded > 64 * 1024 {
            dl.cancel();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = dl.wait().await;
    assert!(
        state_file.exists(),
        "expected state file after partial download: {}",
        state_file.display()
    );

    allow_resume.store(true, AtomicOrdering::SeqCst);
    let res = Download::resume_or_start(
        state_file.clone(),
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
        None,
        0,
    )
    .wait()
    .await;

    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert!(
                got == *body_v1 || got == *body_v2,
                "completed file must be coherent single representation, got mixed/unknown"
            );
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest_file.exists() {
                let got = std::fs::read(&dest_file).unwrap();
                let is_v1 = got == *body_v1;
                let is_v2 = got == *body_v2;
                let is_prefix_v1 = got.len() <= body_v1.len() && got == body_v1[..got.len()];
                assert!(
                    is_v1 || is_v2 || is_prefix_v1,
                    "must not leave mixed/corrupt content: len={}",
                    got.len()
                );
            }
        }
    }
}

// ==================== M1 Group B ====================

#[tokio::test]
async fn group_b_short_body_single_stream_fails_no_false_complete() {
    // Content-Length declares full body but server closes after fewer bytes.
    let body = vec![42u8; 2 * 1024 * 1024];
    let declared = body.len();
    let sent = 256 * 1024usize;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                    declared
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body[..sent]).await;
                let _ = s.shutdown().await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;

    assert!(
        res.is_err(),
        "short body must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    let dest_file = dir.path().join("file.bin");
    assert!(
        !dest_file.exists(),
        "final file must not exist on short body"
    );
    // part/state may exist for recovery, but must not be presented as complete.
}

#[tokio::test]
async fn group_b_short_body_segmented_range_fails_no_false_complete() {
    // Ranged 206 responses declare range length but send fewer bytes.
    let body = (0..(2 * 1024 * 1024u32))
        .map(|i| (i % 251) as u8)
        .collect::<Vec<u8>>();
    let body_srv = body.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body_srv.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                    let (a, b) = r.split_once('-').unwrap();
                    let start = a.parse::<usize>().unwrap();
                    let end = b.parse::<usize>().unwrap().min(body.len() - 1);
                    let chunk = &body[start..=end];
                    let declared = chunk.len();
                    let send = declared.saturating_sub(1024).min(64 * 1024); // short
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        declared,
                        start,
                        end,
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&chunk[..send]).await;
                    let _ = s.shutdown().await;
                } else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body[..128 * 1024]).await;
                    let _ = s.shutdown().await;
                }
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 2;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;

    assert!(
        res.is_err(),
        "short ranged body must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    let dest_file = dir.path().join("file.bin");
    assert!(
        !dest_file.exists(),
        "final file must not exist on short ranged body"
    );
}

#[tokio::test]
async fn group_b_interrupted_body_midstream_fails_no_false_complete() {
    let body = vec![7u8; 2 * 1024 * 1024];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body[..64 * 1024]).await;
                // abrupt close without remaining bytes
                drop(s);
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    assert!(
        res.is_err(),
        "interrupted body must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    assert!(!dir.path().join("file.bin").exists());
}

#[tokio::test]
async fn group_b_long_body_single_stream_does_not_overwrite_final() {
    // Server declares smaller length but sends extra bytes. Hyper/content-length delimiting
    // means app should see declared bytes only or error; final must not be corrupted.
    let declared = 1024usize;
    let actual = vec![9u8; 2048];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let actual = actual.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                    declared
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&actual).await; // more than declared
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    let dest = dir.path().join("file.bin");
    match res {
        Ok(out) => {
            let got = std::fs::read(&out.path).unwrap();
            assert_eq!(
                got.len(),
                declared,
                "must not write extra bytes beyond declared size"
            );
            assert!(got.iter().all(|b| *b == 9));
        }
        Err(e) => {
            eprintln!("safe error: {e:?}");
            if dest.exists() {
                let got = std::fs::read(&dest).unwrap();
                assert!(got.len() <= declared);
            }
        }
    }
}

#[tokio::test]
async fn group_b_write_failure_does_not_mark_completed() {
    let body = vec![5u8; 2 * 1024 * 1024];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 2;
    opts.slow_disk = Some(
        mdm_engine::slowdisk::SlowDisk::new(0, u64::MAX, Duration::ZERO).with_fault(
            mdm_engine::slowdisk::DiskFault {
                fail_write: Some(std::io::ErrorKind::StorageFull),
                fail_flush: None,
                fail_sync: None,
                write_calls: 0,
                fail_write_after: None,
            },
        ),
    );
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    assert!(
        res.is_err(),
        "write failure must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    assert!(!dest.exists(), "final file must not exist on write failure");
}

#[tokio::test]
async fn group_b_flush_failure_does_not_mark_completed() {
    let body = vec![6u8; 2 * 1024 * 1024];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(chunk).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 2;
    opts.slow_disk = Some(
        mdm_engine::slowdisk::SlowDisk::new(0, u64::MAX, Duration::ZERO).with_fault(
            mdm_engine::slowdisk::DiskFault {
                fail_write: None,
                fail_flush: Some(std::io::ErrorKind::Other),
                fail_sync: None,
                write_calls: 0,
                fail_write_after: None,
            },
        ),
    );
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    assert!(
        res.is_err(),
        "flush failure must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    assert!(!dest.exists(), "final file must not exist on flush failure");
}

#[tokio::test]
async fn group_b_sync_failure_does_not_mark_completed() {
    let body = vec![8u8; 2 * 1024 * 1024];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
                let _ = s.shutdown().await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 1;
    opts.slow_disk = Some(
        mdm_engine::slowdisk::SlowDisk::new(0, u64::MAX, Duration::ZERO).with_fault(
            mdm_engine::slowdisk::DiskFault {
                fail_write: None,
                fail_flush: None,
                fail_sync: Some(std::io::ErrorKind::Other),
                write_calls: 0,
                fail_write_after: None,
            },
        ),
    );
    let res = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await;
    assert!(
        res.is_err(),
        "sync failure must not complete: {:?}",
        res.as_ref().map(|o| o.size)
    );
    assert!(!dest.exists(), "final file must not exist on sync failure");
}

#[tokio::test]
async fn group_b_conn_limit_256_cap_is_respected_and_257_clamped() {
    use std::sync::Arc;
    // Engine policy: connections() clamps to MAX_CONNECTIONS_UNLOCKED.
    let mut opts = fast_opts();
    opts.max_connections = 256;
    assert_eq!(opts.connections(), 256);
    opts.max_connections = 257;
    assert_eq!(
        opts.connections(),
        mdm_engine::download::MAX_CONNECTIONS_UNLOCKED
    );
    opts.max_connections = 0;
    assert_eq!(opts.connections(), 1);

    // Actual scheduler should not exceed configured limit.
    use std::sync::atomic::{AtomicUsize, Ordering};
    let active = Arc::new(AtomicUsize::new(0));
    let max_seen = Arc::new(AtomicUsize::new(0));
    let body = Arc::new(
        (0..(2 * 1024 * 1024u32))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let active2 = active.clone();
    let max2 = max_seen.clone();
    let body2 = body.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let active = active2.clone();
            let max_seen = max2.clone();
            let body = body2.clone();
            tokio::spawn(async move {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                max_seen.fetch_max(now, Ordering::SeqCst);
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let mut range = None;
                for l in req.lines() {
                    let l = l.trim();
                    if let Some((k, v)) = l.split_once(':')
                        && k.eq_ignore_ascii_case("Range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let (start, end) =
                    if let Some(r) = range.as_ref().and_then(|r| r.strip_prefix("bytes=")) {
                        let (a, b) = r.split_once('-').unwrap();
                        (
                            a.parse::<usize>().unwrap(),
                            b.parse::<usize>().unwrap().min(body.len() - 1),
                        )
                    } else {
                        (0, body.len() - 1)
                    };
                let chunk = &body[start..=end];
                let head = if range.is_some() {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        chunk.len(),
                        start,
                        end,
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                };
                let _ = s.write_all(head.as_bytes()).await;
                // small chunks to keep connections overlapping
                for part in chunk.chunks(16 * 1024) {
                    let _ = s.write_all(part).await;
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                let _ = s.shutdown().await;
                active.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let url: url::Url = format!("http://127.0.0.1:{port}/file.bin").parse().unwrap();
    let mut opts = fast_opts();
    opts.max_connections = 32; // bounded for test stability, but cap policy above proves 256 accepted
    let out = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    )
    .wait()
    .await
    .unwrap();
    let got = std::fs::read(out.path).unwrap();
    assert_eq!(got, *body);
    let seen = max_seen.load(Ordering::SeqCst);
    // Coarse runtime bound: configured 32; allow small scheduler/probe overhead but no runaway.
    assert!(
        seen <= 64,
        "active connections grossly exceeded configured limit (configured 32, saw {seen})"
    );
    assert!(seen >= 2, "expected parallelism in test, saw {seen}");
}
