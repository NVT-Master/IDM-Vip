# Feature Matrix

Classifications used (mandatory categories from the brief):
- **Already implemented** — present and working in the codebase (with tests where noted).
- **Needs improvement** — present but incomplete, limited, or improved in V2 without being finished.
- **Missing** — not implemented.
- **Not suitable** — conflicts with licence/clean-room rules, platform model, or product scope.
- **Blocked by license/dependency** — cannot be implemented without a licence/dependency change.
- **Needs more research** — feasibility/design not yet established.

Last column: V2 status after this branch (`Done in V2` / `Unchanged` / `Deferred`).

| # | Feature | Before V2 | V2 classification | Notes | V2 status |
|---|---|---|---|---|---|
| 1 | HTTP/HTTPS segmented download | Already implemented | Already implemented | Range probe, planner, workers, resume state; tests in `mdm-engine` | Unchanged |
| 2 | Up to 256 connections | Already implemented | Already implemented | `MAX_CONNECTIONS_UNLOCKED = 256`; CLI `-c` 1..=256; UI 1..=32 or up to 256 with "Allow more than 32" | Verified by new 256-connection test + benchmark |
| 3 | Fixed connection pool (all at once) | Already implemented | Already implemented | Default for library (`Options::default()`) and saved settings | Unchanged |
| 4 | Adaptive connection ramp-up | Missing | Needs improvement | V2 adds `ConnectionMode::Adaptive`: starts `min(4, max)`, doubles every 50 ms while bytes grow and no retry, holds on stall/retry; fresh VIP settings enable it, CLI `--adaptive` | Done in V2 (heuristic is simple; see KNOWN_ISSUES) |
| 5 | Connection observability (requested/active/receiving/retries/failed) | Missing | Already implemented | `Snapshot` fields + methods; surfaced in CLI JSON and aria2 RPC | Done in V2 |
| 6 | Server connection limit learning | Already implemented | Already implemented | `HostLimits`, `max_conns` fault handling; adaptive respects learned cap | Unchanged (new test covers cap) |
| 7 | Slow-connection shedding | Already implemented | Already implemented | Slow workers dropped and re-split | Unchanged |
| 8 | Retry with `Retry-After` / transient failure recovery | Already implemented | Needs improvement | Retries and resume exist; V2 counts retries/failed connections. Recovery under repeated drops relies on existing loop | Done in V2 (metrics) |
| 9 | Resume / crash-safe state | Already implemented | Already implemented | Atomic state, validators, overlap check | Unchanged |
| 10 | Checksum verification (MD5/SHA-1/SHA-256/SHA-512/CRC32) | Already implemented | Already implemented | CLI `--checksum`; used by benchmark to verify every file | Unchanged |
| 11 | Per-download / global speed limits | Already implemented | Already implemented | Token-bucket limiter | Unchanged |
| 12 | Proxy (manual/system/PAC/site rules/adapter) | Already implemented | Already implemented | `options.md`, `connections-and-speed.md` | Unchanged |
| 13 | Browser-like TLS/HTTP fallback & certificate allow-list | Already implemented | Already implemented | `sites`, `tls`, security alert flow | Unchanged |
| 14 | FTP / FTPS | Already implemented | Already implemented | Engine + labserver FTP; tests | Unchanged |
| 15 | BitTorrent / magnet | Already implemented | Already implemented | librqbit fork, trackers, preview, queue | Unchanged |
| 16 | YouTube / video sites via yt-dlp | Already implemented | Already implemented | Signature-verified helper download, quality/sound selection | Unchanged |
| 17 | Image galleries via gallery-dl | Already implemented | Already implemented | Signature-verified helper | Unchanged |
| 18 | Video/audio preview while downloading | Already implemented | Already implemented | Unreleased 0.6.0 feature in base repo | Unchanged |
| 19 | Link grabber, folders, ZIP preview, Hugging Face/GitHub packages | Already implemented | Already implemented | Multiple modules and tests | Unchanged |
| 20 | Archive extraction (zip/tar/gz/xz; 7z/RAR via 7-Zip) | Already implemented | Already implemented | `mdm-extract` | Unchanged |
| 21 | Debrid accounts | Already implemented | Already implemented | 5 services | Unchanged |
| 22 | Browser extension (Chromium/Firefox/Safari) | Already implemented | Needs improvement | 151 logic checks pass; real-browser e2e not run here | Deferred (verification) |
| 23 | Native messaging host | Already implemented | Already implemented | Registers only for own extension IDs/origins | Unchanged |
| 24 | Desktop UI (themes, 87 languages, scheduler, queues, tray) | Already implemented | Already implemented | GUI not run in this environment | Deferred (verification) |
| 25 | CLI (get/resume/video/torrent/gallery/status/api) | Already implemented | Needs improvement | V2 adds `--adaptive` and richer JSON; headless benchmark uses it | Done in V2 |
| 26 | Automation API (local IPC / JSON schema) | Already implemented | Already implemented | Schema test enforces `docs/automation-api.schema.json`; unchanged by V2 | Unchanged |
| 27 | Remote control (HTTPS, pairing, tokens) | Already implemented | Already implemented | SPAKE2 pairing, device tokens, Host/Origin checks | Unchanged |
| 28 | aria2 JSON-RPC compatibility | Already implemented | Needs improvement | V2 fix: `connections` reports active connections instead of spawned workers | Done in V2 |
| 29 | MCP server for AI assistants | Already implemented | Already implemented | stdio forwarding | Unchanged |
| 30 | "Send to device" over LAN | Already implemented | Already implemented | Pairing bound to certificates, HTTPS | Unchanged |
| 31 | Crash reports / minidumps | Already implemented | Already implemented | `mdm-crash` | Unchanged |
| 32 | Installers (Windows NSIS/portable, Linux AppImage/deb/rpm, macOS dmg) | Already implemented | Needs improvement | Scripts exist; not built/run here | Deferred (verification) |
| 33 | Android app | Already implemented | Needs improvement | Large Android tree; not built here (no Android SDK/NDK) | Deferred (verification) |
| 34 | Adaptive heuristic based on RTT/loss/throughput model | Missing | Needs more research | V2 uses simple 50 ms byte-progress + retry signal; a control loop (AIMD/RTT/loss) needs design and benchmarks on real networks | Deferred |
| 35 | Per-connection bandwidth limiting / scheduling | Missing | Needs more research | Global/per-download limiter exists; per-connection fairness not implemented | Deferred |
| 36 | HTTP/2 or HTTP/3 multiplexing | Missing | Needs more research | Engine is HTTP/1.1 per connection by design; adding h2 would change worker model | Deferred |
| 37 | IDM `.ef2`/`.dlt` full import/export | Needs improvement | Blocked by license/dependency | Basic `.ef2` name import exists; full IDM format compatibility must stay clean-room (public format docs/black-box only) | Deferred |
| 38 | IDM browser integration APIs / native IDM protocol | Not suitable | Not suitable | Clean-room rule: no IDM code or reverse engineering; MDM uses its own extension/native messaging | Not planned |
| 39 | Bundled 7-Zip RAR decoder on desktop | Not suitable | Blocked by license/dependency | UnRAR licence incompatible with GPL-3.0 linking; desktop uses external 7-Zip | Not planned |
| 40 | Windows code signing / release publishing | Missing | Blocked by license/dependency | Requires maintainer certificate/keys; self-update disabled in fork | Deferred |
| 41 | Real-time network/WAN benchmarks | Missing | Needs more research | Brief restricts benchmarks to local labserver; WAN behavior needs separate approved setup | Deferred |
| 42 | Cross-platform benchmark harness | Needs improvement | Already implemented | V2 `tools/bench/v2_connections.py` (Linux/WSL, per-run CPU/RSS, local labserver, SHA-256) | Done in V2 |
| 43 | GUI verification of new checkbox (screenshots) | Missing | Needs improvement | Checkbox compiles and is i18n-extracted; screenshots require a desktop build/display | Deferred |
| 44 | Dependency vulnerability scanning in CI | Needs improvement | Needs more research | CI has CodeQL/dependabot; local `cargo audit` not run | Deferred |
| 45 | Clean-room / licence compliance documentation | Already implemented | Already implemented | `ATTRIBUTION.md`, GPL-3.0-or-later, dependency licence inventory generated in V2 | Done in V2 (inventory) |

## Legend summary

- **Already implemented**: most core download, protocol, integration, UI, security, and packaging
  features inherited from Mister Download Manager v0.5.2.
- **Needs improvement**: adaptive heuristic maturity, browser/real-GUI verification, packaging and
  Android build verification, full IDM import fidelity (also constrained by clean-room rules).
- **Done in V2**: adaptive connection mode, connection metrics, CLI surface, aria2 connection
  count fix, cross-platform benchmark harness, docs update, licence inventory, new tests.
- **Blocked / Not suitable**: anything requiring IDM code/format reverse engineering, UnRAR code
  linked into a GPL binary, or maintainer signing keys.
- **Needs more research**: advanced adaptive control loop, HTTP/2-3, per-connection QoS, WAN
  benchmarking, dependency scanning tooling in this environment.
