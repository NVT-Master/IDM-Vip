# Repository Audit — IDM-Vip (Mister Download Manager fork v0.5.2)

Date: 2026-12-28
Branch audited: `feature/idm-vip-v2-complete` (base `idm-vip-v1` @ `8cbb866`)
Scope: full repository audit before and after the V2 changes described in
[IMPLEMENTATION_REPORT.md](IMPLEMENTATION_REPORT.md). All findings below are based on reading the
working tree and on commands actually run in this session; anything not run is marked NOT RUN.

## 1. Repository shape

- Rust workspace (Cargo, edition/version inherited from the root manifest, crate version `0.5.2`),
  licence `GPL-3.0-or-later`.
- 19 workspace crates: `engine`, `app`, `cli`, `mcp`, `remote`, `aria2`, `nmhost`, `ipc`,
  `debrid`, `cnl`, `extract`, `geo`, `tools`, `crash`, `torrent`, `labserver`, plus Android-facing
  `adblock` and `android`, and `filedialog`.
- Desktop app (`mdm-app`, egui + storyboard craft libs) with Windows/Linux/macOS targets, an
  Android app (`android/`), a headless command line (`mdm-cli`), an MCP server, a remote-control
  HTTPS server, an aria2-compatible JSON-RPC server, and a Chromium/Firefox/Safari browser
  extension (`extension/`, `tools/safari`).
- 88 i18n files (`i18n/`), generated `i18n/en.tsv` (`python tools/i18n/extract.py` reports
  2844 texts, 60 plurals).
- `tools/bench/bench.py` is a Windows-only benchmark harness (see section 7).
- Local test/benchmark server `crates/labserver` (HTTP Range + fault injection, FTP/FTPS, fake
  host modules for sites) — suitable for offline, reproducible tests. No public servers are
  contacted by tests or by the new benchmark.

## 2. Engine (`crates/engine`)

Already present and verified by reading:

- Segmented HTTP/HTTPS download with `Range` requests, segment planner (`planner.rs`), one HTTP/1.1
  connection per worker, slow-connection shedding, host connection limits (`HostLimits`), learned
  per-host limits, per-download and global token-bucket rate limiters, proxy/PAC/site rules,
  browser-like connection fallback, retry with `Retry-After`, resume state saved atomically,
  validators (ETag / Last-Modified / Content-Range) checked on resume, checksum verification
  (MD5/SHA-1/SHA-256/SHA-512/CRC32), FTP/FTPS through the same planner/state, single-stream
  downloads for non-ranged servers, endless streams (`Stop and keep`), remote-ZIP partial
  downloads, and site modules (Google Drive, MediaFire, Rapidgator, LuluStream).
- Connection ceiling: `MAX_CONNECTIONS_UNLOCKED = 256` already existed in `download.rs`.
  `Options::default().max_connections` is `8` (library default). The app's fresh VIP defaults set
  `max_connections = 128` and `many_connections = true`.
- Gap found: `Snapshot` did not expose the requested connection limit, active connection count,
  receiving count, retry counter or permanently failed connection counter. UI/API could only show
  the number of spawned workers, not whether connections were actually alive.
- Gap found: connections were always opened all at once (fixed pool). There was no adaptive
  ramp-up mode. With 128+ connections against a server that throttles or rejects bursts, the
  client has no way to start small and grow only while data flows.
- Gap found: aria2 RPC reported `connections` = spawned worker count (`connections.len()`), not
  active connections.

V2 changes (see IMPLEMENTATION_REPORT): `ConnectionMode::{Fixed, Adaptive}`, `Snapshot` metrics
(`requested_connections`, `active_connections()`, `receiving_connections()`, `retries`,
`failed_connections`), adaptive pool ramp-up in `supervise()` (start at
`min(4, max)`, double on each 50 ms tick while bytes received increased and no retry happened,
hold otherwise, never exceed the requested/learned/size cap).

## 3. App (`crates/app`)

- Full Windows-first egui application: download list, categories, queues, scheduler, tray,
  dialogs, settings, themes (Luna/Aero/Aqua/Metro/Adwaita/Breeze, classic), 87 languages, site
  rules, browser integration, video/gallery helpers (yt-dlp, ffmpeg, gallery-dl with signature /
  SHA-256 verification), debrid accounts, aria2 RPC, remote control, MCP automation API, LAN
  "Send to device", crash reporting, installer/portable scripts.
- VIP defaults in `settings.rs`: `max_connections = 128`, `many_connections = true`, two
  SourceForge site rules (`sourceforge.net`, `*.sourceforge.net`) with Referer but no User-Agent,
  and now `adaptive_connections = true` for fresh settings.
- Options UI: connection page allows 1..32, "Allow more than 32 connections" up to 256
  (`MAX_CONNECTIONS_UNLOCKED`), and the VIP page now has an **Adaptive connections** checkbox.
- Compatibility: `adaptive_connections` uses `#[serde(default = "legacy_adaptive_connections")]`
  returning `false`, so existing saved settings keep fixed behaviour until the user enables it.

Limitations / not verifiable here: the desktop GUI was not run in this environment (no Windows
Rust/MSVC/CMake/NASM/LLVM toolchain, no display in WSL); UI changes are compile-checked only.

## 4. CLI (`crates/cli`)

- Commands: `get`, `resume`, batch/video/torrent/gallery/install commands, `status`, `api`,
  automation API, JSON output (`--json`) emitting `progress` and `done` events.
- `-c/--connections` accepts 1..=256 (`MAX_CONNECTIONS_UNLOCKED`).
- V2 additions: `--adaptive` on `get` and `resume`; JSON `progress` adds `active_connections`,
  `requested_connections`, `retries`, `failed_connections`; `done` adds
  `requested_connections`, `retries`, `failed_connections`. Existing fields (`connections`,
  `segments`, `downloaded`, `total`, `speed`, `seconds`, `size`, `path`) are unchanged.

## 5. Protocols and integrations

- HTTP/HTTPS: complete segmented engine, TLS via BoringSSL (`wreq`/`btls-sys`), proxy, DNS
  presets, custom adapters, TLS certificate pinning/allow-list flow. No public-server live tests
  were run (out of scope by brief; loopback labserver only).
- FTP/FTPS: engine FTP client + labserver FTP server; covered by existing tests.
- BitTorrent/magnet: `mdm-torrent` on a vendored librqbit fork (`anefzaoui/rqbit`, Apache-2.0).
- Video/gallery: external yt-dlp / ffmpeg / gallery-dl with signing-key verification and
  isolated work directories.
- Debrid: Real-Debrid, AllDebrid, Premiumize, TorBox, Mega-Debrid.
- Remote control: axum HTTPS server, SPAKE2 pairing over certificates, SHA-256 device tokens,
  Host/Origin checks, body limits. Not changed.
- aria2 JSON-RPC: `mdm-aria2` HTTP+WebSocket on 127.0.0.1, token auth in constant time,
  Host/Origin guards, rate-limited wrong-secret punishment, CORS restricted to allowed callers,
  local-network mode restricted to MDM download folders. V2 fix: `connections` now reports
  `active_connections()`.
- MCP: stdio server forwarding to the automation API (`mdm-ipc`).
- Browser extension: MV3 Chromium/Firefox/Safari manifests, native messaging host, 151 logic
  checks pass under `node tools/extension/test.mjs`. Real-browser e2e (`node tools/extension/e2e.mjs`)
  requires packing the extension and installed browsers; NOT RUN in this session (see
  KNOWN_ISSUES).

## 6. Security posture (summary; details in SECURITY_REPORT.md)

Strengths observed:
- Local IPC listens on loopback with token; native messaging host only registered for the
  extension's own origins/IDs; remote API requires paired device bearer token plus same-origin
  Host/Origin checks; aria2 RPC has explicit Host/Origin/token guards and constant-time secret
  comparison; ZIP/link-grabber paths are sanitised (`naming.rs`, folder traversal guards);
  helpers are signature/hash verified; CI workflows pin third-party actions to commit SHAs.
Weaknesses / notes:
- Browser extension requests broad permissions (`<all_urls>`, `cookies`, `webRequest`, `downloads`,
  etc.) — expected for a download-capturing extension, documented in its manifests; users should
  understand the scope.
- `cargo audit` / `cargo deny` / CodeQL were NOT RUN locally (no tools installed; network policy
  of the session only allowed package fetch). CI has CodeQL and dependency-review workflows.
- No IDM binaries/code/assets present in the tree; clean-room rule respected.

## 7. Tests and benchmarks

- Existing tests: engine integration tests (`crates/engine/tests/e2e.rs`, `planner.rs`,
  `remotezip.rs`, etc.), CLI JSON tests (`crates/app/tests/cli_json.rs`), settings/UI tests,
  extension logic tests, labserver faults.
- `tools/bench/bench.py` is Windows-only (uses Windows process/CPU APIs) and writes to
  `docs/bench/`. It was not usable in WSL/Linux.
- V2 additions: `crates/engine/tests/v2_connections.rs` (256-connection fixed mode, adaptive
  ramp-up, retry metric) and `tools/bench/v2_connections.py` (Linux/WSL harness against local
  `mdm-labserver`, writes raw CSV/JSON under `reports/idm-vip-v2/raw/`).

## 8. Documentation and i18n

- `docs/connections-and-speed.md`, `docs/options.md`, `docs/command-line.md` were stale
  (8 default, 32/128 cap, no `--adaptive`). Updated in V2 to 8 default / fresh VIP 128 / cap 256
  and to describe adaptive mode and the new CLI flag/JSON fields.
- `python tools/i18n/extract.py` was run after the new UI string was added; `i18n/en.tsv` changed.
- Website translations (`tools/website/translate_site.py`) were NOT regenerated: no website
  English page changed (only `docs/` help pages are consumed by the website build; see
  KNOWN_ISSUES for the optional follow-up).

## 9. Audit conclusion

The fork is a mature, feature-complete download manager with strong security engineering in its
local control surfaces. The main V2-relevant gaps were observability of connection activity,
fixed-only connection ramp-up, an inaccurate aria2 connection count, stale connection docs, and
the absence of a cross-platform benchmark harness. These were addressed in this change. Remaining
gaps are environmental (Windows GUI/installer verification, real-browser e2e, CI checks) and are
listed in KNOWN_ISSUES.md and FINAL_ACCEPTANCE.md.
