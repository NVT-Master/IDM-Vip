# Security Audit Report — IDM-Vip V2

Date: 2026-12-28
Scope: static review of the working tree (base `8cbb866` + V2 changes). No penetration testing
against external hosts, no IDM binaries inspected (clean-room rule).

## 1. Trust boundaries and local control surfaces

| Surface | Binding / auth | Findings | Status |
|---|---|---|---|
| `mdm-ipc` (automation API / single instance) | Local loopback socket with random token; `MAX_MESSAGE` 1 MB; JSON schema checked by test | Automated schema + token design appropriate for local IPC; no new endpoints added by V2 | Reviewed |
| `mdm-nmhost` (native messaging host) | Started by browser; only accepts messages from MDM's own extension (manifest `allowed_origins`/Firefox add-on ID); host registers only its own extension | No reliance on message-provided shell commands; downloads handed over as data; temp-copy/portable registration guarded | Reviewed |
| `mdm-remote` (phone/PC remote control) | HTTPS with self-signed cert; SPAKE2 pairing bound to certificates; device tokens stored as SHA-256 hashes (`devices.rs::hash`); pairing attempt limit (`TRIES`); per-request `Host` and `Origin` same-origin checks; body limits (`MAX_BODY` 64 KiB, `MAX_TORRENT` 10 MiB, URL/header caps) | Design is sound for LAN use; pairing code never crosses the wire; token comparison/storage hashed | Reviewed |
| `mdm-aria2` JSON-RPC | HTTP + WebSocket on 127.0.0.1 (or LAN when explicitly allowed); `token:` secret in constant time; pacing on wrong secret; `Host`/DNS-rebinding and `Origin` checks; CORS only for allowed callers; arbitrary directories only for loopback programs; local network/web callers restricted to MDM download folders; 16 MiB/4 MiB body limits; 30 s read timeout | Strong guards. One correctness fix in V2: `connections` now reports active connections rather than spawned workers (not security-critical, data accuracy) | Reviewed / small fix |
| Browser extension (`extension/`) | MV3; permissions: `downloads`, `contextMenus`, `nativeMessaging`, `cookies`, `storage`, `webRequest`, `scripting`, `declarativeNetRequestWithHostAccess`, `proxy` (Chromium), `webRequestBlocking` + optional `proxy` (Firefox), `<all_urls>` host permission | Broad permissions are intrinsic to capturing browser downloads/cookies/media; no remote code loading/eval found in quick grep; 151 logic checks pass. Real-browser e2e not run here | Accepted risk; e2e deferred |

## 2. Engine and file handling

- Download file names sanitised in `crates/engine/src/naming.rs`; folder traversal guarded in
  link-grabber/folder/zip-preview code; archive extraction uses dedicated crate with explicit
  refusal of unsupported/encrypted entries.
- Resume validates ETag/Last-Modified/Content-Range and overlap before writing.
- `unsafe_code = "deny"` for the workspace except platform modules (`win32.rs`, `unix.rs`,
  `android.rs`), checked by architecture test (`crates/app/src/archtest.rs`). V2 edits added no
  `unsafe`.
- New V2 fields (`requested_connections`, `retries`, `failed_connections`) are atomics with no
  pointer/length exposure; adaptive logic only reads atomic counters and byte totals.

## 3. Helper and dependency integrity

- yt-dlp, gallery-dl, Node.js verified against developers' signing keys; ffmpeg and Mesa builds
  verified against MDM's signed list / SHA-256 before running (`mdm-tools`, `ATTRIBUTION.md`).
- Crates fetched from crates.io with `Cargo.lock` pinned; workspace uses patched forks for rqbit
  and other crates declared in `Cargo.toml`.
- V2 adds no new crate dependencies. Only Python standard library used by
  `tools/bench/v2_connections.py` and `tools/audit/licenses.py`.

## 4. CI / supply chain

- All 17 workflow files under `.github/workflows/` declare top-level or job `permissions:`.
- Third-party actions inspected are pinned to full commit SHAs with version comments.
- `dependabot.yml` enables weekly grouped updates for GitHub Actions, Cargo and other ecosystems
  with a 7-day cooldown.
- CodeQL, Scorecard and supply-chain workflows exist in `.github/workflows/`.
- **NOT RUN locally**: `cargo audit`, `cargo deny`, `cargo geiger`, CodeQL, OSV-Scanner (tools not
  installed; network fetch for crates was allowed, but installing scanning tools was not necessary
  for the V2 code change). CI is expected to run them.

## 5. Clean-room / licence compliance (security-adjacent)

- No `.exe`, `.dll`, `.msi`, `.sys` or `.com` binaries exist outside `target/`, `node_modules/`
  and `.git/` (checked with `Get-ChildItem -Recurse` on 2026-12-28).
- No IDM code, artwork, icons or reverse engineering; `ATTRIBUTION.md` documents all third-party
  assets and their licences. Detailed inventory in [LICENSE_REPORT.md](LICENSE_REPORT.md).

## 6. Findings summary

| ID | Severity | Finding | Action |
|---|---|---|---|
| S-01 | Info | Extension requests `<all_urls>` and cookie/webRequest permissions | Accepted: needed for browser integration; documented; users install from source/store knowingly |
| S-02 | Low | aria2 RPC reported spawned worker count as `connections`, overstating real active connections | Fixed in V2 (`active_connections()`) |
| S-03 | Info | Local vulnerability scanning (`cargo audit`/`deny`) not run in this session | Documented; run in CI before release |
| S-04 | Info | Real-browser extension e2e not executed | Documented in KNOWN_ISSUES |
| S-05 | Low | Adaptive mode could open more connections than some servers tolerate while data flows | Mitigated: starts at 4, respects learned host caps (`max_conns` test/benchmark), holds on retries/stalls; fresh VIP setting only; fixed remains default for existing settings |

No new high/critical security defect was introduced by the V2 changes.
