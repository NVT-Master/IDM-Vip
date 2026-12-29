# Phase 7 - Release Environment Validation Report

Date: 2026-12-30  
Branch: `feature/idm-vip-v2-complete`  
HEAD: `9c9cb8aa4c15acc51c36aabdf84d05e62f2eb633` (`feat(v2): adaptive connections, 256-conn validation, reports`)  
Base/parent: `8cbb8662e754e9a9004ba4baa73cc51200228c6f` (`snapshot: IDM VIP v1 (Group B + conn cap 256 + review fixes)`)  
Scope: Phase 7 release-environment/artifact validation for IDM-Vip V2.  
No commit, push, merge, tag, release, or Phase 8 work was performed. No release profile, LTO setting, compiler flag, test gate, or CI assertion was changed or weakened.

## 1. Git state

- Current branch: `feature/idm-vip-v2-complete`.
- HEAD: `9c9cb8a`; base for comparison: `8cbb866`.
- Staged changes: none.
- Working-tree tracked changes preserved from Phases 1-6: **16 modified files**, net `472 insertions(+), 330 deletions(-)`.
- No destructive Git command (`reset --hard`, `clean -fd`, branch rewrite) was used.
- `Cargo.toml` and `Cargo.lock` have **no working-tree diff**; the workspace release profile remains unchanged (`version = "0.5.2"`, `rust-version = "1.98"`, `license = "GPL-3.0-or-later"`, `[profile.release] lto = "fat"`, `codegen-units = 1`, `opt-level = "s"`).
- `git diff --check` exited `0` (no whitespace errors).
- Preserved untracked files before this report: `.github/workflows/v2-release-gate.yml` and the untracked Phase reports (`CI_PREFLIGHT_REPORT.md`, `CI_SETUP_REPORT.md`, `CLIPPY_CLEANUP_REPORT.md`, `PHASE3_CI_REPAIR_REPORT.md`, `PHASE4_FINAL_CLIPPY_REPORT.md`, `PHASE5_FINAL_VALIDATION_REPORT.md`, `PHASE6_REGRESSION_FIX_REPORT.md`).
- Added by Phase 7: `reports/idm-vip-v2/PHASE7_RELEASE_ENVIRONMENT_REPORT.md` (this file, untracked; no commit).
- Temporary build/verification scripts, logs, and temporary data folders were kept outside the repository under `C:\Users\Admin\AppData\Local\Temp\opencode` or `/tmp`.

Modified tracked files (unchanged by Phase 7):

`crates/app/src/app.rs`, `crates/app/src/phonekit.rs`, `crates/app/src/requestedit.rs`, `crates/app/src/settings.rs`, `crates/app/tests/cli_json.rs`, `crates/crash/src/report.rs`, `crates/debrid/src/torrents.rs`, `crates/engine/src/download.rs`, `crates/engine/src/limiter.rs`, `crates/engine/src/slowdisk.rs`, `crates/engine/tests/p1_reliability.rs`, `crates/engine/tests/v2_connections.rs`, `docs/aria2-rpc.md`, `docs/command-line.md`, `docs/options.md`, `tools/ci/affected.py`.

## 2. Environment and toolchain

### Linux build environment (WSL2)

| Item | Observed value |
|---|---|
| OS / kernel | Ubuntu 24.04.5 LTS; `Linux 6.18.58.1-microsoft-standard-WSL2 x86_64` |
| CPU | 12 logical processors |
| RAM / swap | 7.6 GiB RAM (`MemTotal: 7920388 kB`), 2.0 GiB swap (`2097152 kB`) |
| Disk | 892 GB available on `/` (1007 GB filesystem); 16 GB available on `/mnt/d` |
| Rust / Cargo | `rustc 1.101.0 (4fe83d837 2026-12-22)`, LLVM 23.1.8; `cargo 1.101.0 (6b5fa4792 2026-12-16)` |
| Installed Rust target | `x86_64-unknown-linux-gnu` |
| Native build tools | `cmake`, `clang`, `gcc`, `cc`, `pkg-config`, `dpkg-deb`, `objdump`, `strip`, `curl`, `file`, `sha256sum`, `timeout`, `/usr/bin/time` present |
| GTK / Wayland / GL / XCB development libs | Present from prior Phase 7 environment audit (`gtk+-3.0` 3.24.41, `xkbcommon` 1.6.0, `wayland-client` 1.22.0, GL 1.2, EGL 1.5, xcb 1.15) |
| Python / Node | Python 3.12.3; Node v18.19.1 (`mdm_tools::jsruntime` log notes Node 18 is too old; MDM requires >=22 for its bundled JS runtime) |
| WSLg / display | `DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/run/user/1000`; `/tmp/.X11-unix/X0` and `/run/user/1000/wayland-0` present; `libxkbcommon-x11.so.0` missing |
| Tools missing in WSL | `pwsh`, `gh`, `actionlint`, `cargo-audit`, `cargo-deny`, `gitleaks`, `xvfb-run`, `Xvfb`, `google-chrome`, `chromium`, `chromium-browser`, `firefox`, `rpmbuild`, `zsyncmake` |

The Linux build used `CARGO_TARGET_DIR=/home/admin/mdm-target`; binaries were therefore under `/home/admin/mdm-target/release` rather than repository `target/release`, using the same `release/<binary-name>` layout that the workflow collects.

### Windows host environment

| Item | Observed value |
|---|---|
| OS / CPU / RAM | Windows 11 Pro x64 (`Microsoft Windows NT 10.0.26200.0`), Intel Core i5-13420H, 12 logical processors, 15.59 GB RAM |
| Rust / MSVC / native tools | `rustc`, `cargo`, `rustup`, `cl`, `link`, `msbuild`, `cmake`, `nasm`, Inno Setup `ISCC` all **MISSING** |
| Other tools | Node v24.22.1; Python 3.14.7; `gh`, `actionlint`, `cargo-audit`, `cargo-deny`, `gitleaks` **MISSING** |
| Browsers | Google Chrome `159.0.8154.113` installed at `C:\Program Files\Google\Chrome\Application\chrome.exe`; Firefox and Edge **not installed** |

### macOS

No macOS host, runner, SDK, or cross-toolchain is available in this environment (`swiftc`, `sips`, `iconutil`, and macOS Rust targets are macOS-only). No macOS artifact or runtime was available for testing.

## 3. Linux Release build

### Build result

Command (run in WSL2 Ubuntu 24.04, repository root `/mnt/d/IDM-Vip`):

```bash
CARGO_TARGET_DIR=/home/admin/mdm-target /usr/bin/time -v cargo build --release --workspace
```

| Attempt | Result | Evidence |
|---|---|---|
| First attempt (attached to the interactive tool) | **Terminated by harness timeout, not a completed build** | The tool call exceeded its 600-second limit and was sent `SIGTERM` (exit code 143). The last monitor sample showed `system_used_kib=5862776` (~5.59 GiB), top `rustc` RSS ~5.14 GB, and no OOM-kill message or kernel OOM evidence was present. The cause recorded is the harness timeout, not OOM. It did not produce a build verdict. |
| Detached attempt (same command, no parallel release build) | **PASS** | Wrapper started `2026-12-29T16:59:19Z` and ended `2026-12-29T17:16:01Z`; `/usr/bin/time` reports `Exit status: 0`, `Elapsed (wall clock) time: 16:40.56`, `Maximum resident set size (kbytes): 7374056`; Cargo reports `Finished release profile [optimized + debuginfo] target(s) in 16m 33s`. The only warning was pre-existing `unused workspace dependency mdm-mcp`. |

Memory/CPU evidence for the detached run:

- Peak sampled system-used memory: **7,863,396 KiB (~7.50 GiB)** of 7,920,388 KiB total.
- Peak sampled swap used: **2,052,276 KiB (~1.96 GiB)** of 2.0 GiB.
- Peak compiler-process sum RSS observed by the monitor: ~7.29 GiB; `/usr/bin/time` maximum RSS for the timed process: **7,374,056 kB (~7.03 GiB)**.
- Cgroup `memory.peak`: **7,753,162,752 bytes (~7.22 GiB)**; `memory.max` is `max`.
- Cargo CPU usage: 85% average over 16m40s; no signal or OOM line in the build result (`Signals delivered: 0`, `Exit status: 0`).
- No release profile/LTO/compiler setting was modified to obtain the build; the build ran very close to the 7.6 GiB WSL memory limit and used swap during `mdm-app` fat-LTO compilation.

### Release binaries and architecture

All five workflow binary names exist under `/home/admin/mdm-target/release` (equivalent to `target/release` when `CARGO_TARGET_DIR` is unset). `misterdownloadmanager-cli`, `misterdownloadmanager-nmhost`, `misterdownloadmanager-mcp`, and `labserver` had older mtimes because Cargo considered those unchanged crates fresh; the workspace release build completed with exit 0. All are executable mode `755`.

| Binary | Size (bytes) | `file` architecture | SHA-256 |
|---|---:|---|---|
| `misterdownloadmanager` | 260,816,888 | ELF 64-bit LSB pie executable, x86-64, dynamically linked, with debug_info, not stripped | `b694a27667376fc5d169523a4c94db8e62aa5ab4a3e6b36286d5fe9eebefbbe4` |
| `misterdownloadmanager-cli` | 2,255,480 | ELF 64-bit LSB pie executable, x86-64, dynamically linked, with debug_info, not stripped | `26bd5e56209ae3db93167041dd46e61e0e4d25500832c15d4194ce78297ec727` |
| `misterdownloadmanager-nmhost` | 4,196,784 | ELF 64-bit LSB pie executable, x86-64, dynamically linked, with debug_info, not stripped | `9bdc6bee684555b99c8099ca0e14944f8b5c29c00b2cda0a6ee99aba0d11b567` |
| `misterdownloadmanager-mcp` | 10,868,032 | ELF 64-bit LSB pie executable, x86-64, dynamically linked, with debug_info, not stripped | `0c8cd20b1a8a1494a1eb1deabc664a68e9e1ab937a797e00cb7537de07beb137` |
| `labserver` | 23,530,640 | ELF 64-bit LSB pie executable, x86-64, dynamically linked, with debug_info, not stripped | `880fff3554b5d0f4c75f6a2c6a35a4e6f05ed07ad261adb67ef5cdb1d57c9bbd` |

### Version checks

| Binary | Version evidence | Result |
|---|---|---|
| `misterdownloadmanager` | `misterdownloadmanager --cli --version` -> `mdm-cli 0.5.2`, rc 0 | PASS |
| `misterdownloadmanager-cli` | `misterdownloadmanager-cli --version` -> `mdm-cli 0.5.2`, rc 0 | PASS |
| `misterdownloadmanager-mcp` | `misterdownloadmanager-mcp --version` -> `misterdownloadmanager-mcp 0.5.2`, rc 0 | PASS |
| `misterdownloadmanager-nmhost` | Native-message `{"rules":true,...}` reply contains `"version":"0.5.2"`, rc 0; unauthorized caller `chrome-extension://someoneelse/` refused with rc 1 | PASS |
| `labserver` | No `--version` flag is defined by its CLI; `--help` rc 0; built from workspace package version `0.5.2` (`crates/labserver/Cargo.toml` uses `version.workspace = true`). The literal `0.5.2` string was not found in the binary (no version flag/string is emitted). | Verified by workspace build + functional run; no `--version` output exists |

### CLI smoke tests

| Test | Command / scenario | Result |
|---|---|---|
| Installer binary smoke (`tools/installer/smoke.py`) | `python3 tools/installer/smoke.py /home/admin/mdm-target/release x64` | **PASS** (rc 0). Checked ELF machine x64 for `misterdownloadmanager`, `misterdownloadmanager-nmhost`, `misterdownloadmanager-cli`, `misterdownloadmanager-mcp`; `misterdownloadmanager-mcp --version` printed `misterdownloadmanager-mcp 0.5.2`; app downloaded 3,145,728 bytes from a local HTTP range server, verified SHA-256, ended with JSON `{"event":"done", "requested_connections":8, ...}`. Note: `smoke.py` does not include `labserver` in its architecture list; `labserver` was checked separately with `file`. |
| App CLI download from live labserver | Started `labserver --bind 127.0.0.1:18090`; reference fetched `GET /gen/2M/v2-phase7.bin` (2,097,152 bytes, SHA-256 `19480e363229871170de566bde6c5d37f22fde23dcc73e1302d83a0e7546ccc9`); ran `misterdownloadmanager --cli --json get <url> -o /tmp/.../v2-phase7.bin --connections 8 --adaptive --checksum sha256:<expected>` with isolated `MDM_DATA_DIR`/`MDM_DOWNLOADS` | **PASS** (rc 0). Progress/done JSON emitted; done event reported `requested_connections: 8`, `segments: 12`, `retries: 0`, `failed_connections: 0`, `size: 2097152`; downloaded file SHA-256 matched reference exactly. Labserver log recorded 25 request lines with HTTP 206 range responses. |
| CLI launcher download | Ran `misterdownloadmanager-cli --json get <url> -o ... --checksum sha256:<expected>` for `/gen/1M/v2-launcher.bin` (1,048,576 bytes) | **PASS** (rc 0). Launcher delegated to the app; downloaded SHA-256 `49549f902510fc6e713e323fed8414d9b4eebd808ef738ce4ad10e3220d34793` matched reference exactly; done event reported `requested_connections: 8`, `segments: 10`. |

## 4. Windows native build

**Status: BLOCKED / NOT VERIFIED.**

- The Windows host has no `rustc`, `cargo`, `rustup`, MSVC `cl`/`link`/`msbuild`, `cmake`, `nasm`, or Inno Setup `ISCC.exe` installed; no Windows `cargo build --release --workspace`, `cargo test`, or `cargo clippy` could be run.
- No Windows release binaries exist under `target/release` (`misterdownloadmanager.exe`, `misterdownloadmanager-cli.exe`, `misterdownloadmanager-nmhost.exe`, `misterdownloadmanager-mcp.exe`, `labserver.exe`).
- No Windows CLI smoke, GUI startup, settings, download, resume, adaptive-connection, installer, or artifact validation was performed.
- Chrome 159 is installed on Windows, but real-browser extension E2E still cannot run without the Windows release app/native-host/labserver binaries (see section 7).
- Static workflow review confirms `.github/workflows/v2-release-gate.yml` intends to run on `windows-latest`, install NASM via `./.github/actions/nasm`, build with `cargo build --release --workspace`, and collect `target/release/*.exe` including `labserver.exe`; this is **expected configuration only**, not runtime PASS evidence, because the workflow has not executed remotely and no Windows build ran locally.

## 5. macOS build

**Status: BLOCKED / NOT VERIFIED.**

- No macOS machine, runner, or toolchain is available locally; Swift/icon tools (`swiftc`, `sips`, `iconutil`) and macOS Rust targets cannot run on the Windows/WSL hosts.
- `.github/workflows/v2-release-gate.yml` validation matrix contains only `[windows-latest, ubuntu-latest]`; it has no macOS leg. The separate `ci.yml` lists `macos-latest`, but that is static YAML only and is not a Phase 7 execution result (remote CI runs for SHA `9c9cb8aa` failed, including Clippy on `macos-latest`; see section 10).
- No macOS `.dmg`, app bundle, CLI binary, codesigning artifact, or runtime smoke was produced or verified.
- macOS status cannot be inferred as PASS from workflow YAML or from Linux build success.

## 6. GUI smoke test

### Linux WSLg startup smoke (limited PASS)

- WSLg environment was available (`DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/run/user/1000`, `/tmp/.X11-unix/X0` and Wayland socket present).
- `ldd` on `/home/admin/mdm-target/release/misterdownloadmanager` reported **no missing shared libraries**.
- Launched the release GUI with isolated `MDM_DATA_DIR`/`MDM_DOWNLOADS` under a 25-second timeout:
  - Process was still alive after 8 seconds; timeout exited with code **124** (process stayed running until terminated by timeout, not an early crash).
  - Log `/tmp/p7-gui-.../data/logs/mdm.log` contains `INFO main mdm_app::renderer: first frame drawn, 5477 ms after start`.
  - On timeout SIGTERM, log shows clean shutdown path (`asked to end (Terminated): the window saves and ends`, list saved, `ending with the session`), and no crash/panic was observed.
  - The app created its data files (`ipc.json`, `downloads.json`, `logs/mdm.log`, etc.) in the isolated temporary data folder.
- WSLg limitations and warnings observed:
  - `libxkbcommon-x11.so.0` is missing, so MDM logged that its X11 window needs it and opened on Wayland instead (menus may appear away from titles).
  - EGL/Zink warnings occurred (`libEGL warning: failed to get driver name ...`, `MESA: error: ZINK: failed to choose pdev`, `libEGL warning: egl: failed to create dri2 screen`), indicating WSLg software/graphics limitations.
  - Wayland data-control clipboard protocol is unsupported (`ext-data-control`/`wlr-data-control` missing); clipboard falls back to X11 with repeated warnings.
  - Some font glyph warnings were logged for the default fallback font.
  - On startup MDM detected WSL Node 18.19.1 as too old and began fetching a newer Node runtime into the isolated temp data folder; this is a runtime side effect in the temp directory only and is noted as an environment limitation, not a release artifact.
- **Scope limit:** this was a startup/render-and-clean-shutdown smoke test only. No interactive GUI clicks, Options/settings changes, GUI download/resume/adaptive controls, language/RTL rendering, or visual screenshot verification were performed in the Linux GUI. Windows GUI and macOS GUI remain **BLOCKED/NOT VERIFIED** (section 4/5).

## 7. Browser extension E2E

### Logic and packaging tests (PASS, not real-browser E2E)

| Check | Evidence | Result |
|---|---|---|
| Extension logic suite | `node tools/extension/test.mjs` | **PASS** - `extension: 151 checks passed` (log `p7-extension-logic.log`) |
| Extension packaging | `tools/extension/pack.ps1` | **PASS** - built `chromium`, `firefox`, `safari`, `chrome-store` and archives `mdm-chromium.zip`, `mdm-firefox.xpi`, `mdm-chrome-store.zip`; version `0.5.2` |
| Package validation | `node tools/extension/check-pack.mjs` | **PASS** - `packages ok (version 0.5.2, unpacked ID oogbclbbninliongijffeeggalppliok)` |
| Archive SHA-256 | `Get-FileHash` / file check | `mdm-chromium.zip` `FBF7D71EEFC5F2BFBEBC0C02269A3618EE5A3FB77E3EA09042F3CACD5DF1039F`; `mdm-firefox.xpi` `9C66B87526E244D7DE6BE89BD628B6E0D1C5718C563BC63FC5A39DCECB41841B`; `mdm-chrome-store.zip` `8BA7ED1C21C107119BEF5A982115D763A3D70B24FA0A4A2CDCD3236806518331` |

### Manifest, permissions, native messaging, and handoff audit

| Area | Findings |
|---|---|
| Chromium manifest | MV3; source version `0.1.0` is updated to packed version `0.5.2`; minimum Chrome 116; permissions `downloads`, `contextMenus`, `nativeMessaging`, `cookies`, `storage`, `webRequest`, `scripting`, `declarativeNetRequestWithHostAccess`, `proxy`; host permission `<all_urls>`; no optional permissions |
| Firefox manifest | MV3; Gecko add-on ID `integration@misterdownloadmanager.com`; minimum Firefox 140.0; permissions `downloads`, `contextMenus`, `nativeMessaging`, `cookies`, `storage`, `webRequest`, `webRequestBlocking`, `scripting`; optional `proxy`; host permission `<all_urls>` |
| Safari manifest | MV3; minimum Safari 17.0; permissions `contextMenus`, `nativeMessaging`, `cookies`, `storage`, `webRequest`, `scripting`; host permission `<all_urls>`; package is folder-oriented per `tools/extension/pack.ps1` |
| Native host identity | Host name `com.misterdownloadmanager.host`; `extension/background.js` calls `runtime.connectNative(HOST)`; unpacked extension ID from manifest key is `oogbclbbninliongijffeeggalppliok`, matching `crates/ipc/src/extension.rs`; manifest's `allowed_origins`/`allowed_extensions` checked against `crates/ipc`/nmhost callers |
| Native host protocol smoke | Ran release `misterdownloadmanager-nmhost` with authorized caller and framed native message `{"rules":true,...}` -> reply `{"ok":true,"version":"0.5.2",...}`; caller `chrome-extension://someoneelse/` refused with exit 1 and stderr `refusing caller ... not the Mister Download Manager extension` |
| Handoff/cookies/fallback/error handling | Source review confirms download handoff via native messaging, cookie/header forwarding, fallback to browser when Options/bot check/Alt-click says leave it, and error paths; logic suite covers these behavior contracts with fake browser APIs. No real-browser messages, downloads, cookie forwarding, or concurrent download run was executed. |

### Real-browser E2E

**Status: BLOCKED / NOT VERIFIED.**

- `tools/extension/e2e.mjs` requires real browsers (Chrome/Brave/Edge/Firefox/Waterfox; Chromium uses `--headless --remote-debugging-pipe`; Firefox uses WebDriver BiDi over remote debugging, not external driver binaries) and release binaries for `misterdownloadmanager`, `misterdownloadmanager-nmhost`, and `labserver` in `target/release` (or `CARGO_TARGET_DIR`'s release folder), plus packed extension `target/extension/chromium` / `mdm-firefox.xpi`.
- Windows has Chrome 159 installed, but **no Windows release binaries** exist because the Windows Rust/MSVC toolchain is missing; Firefox/Edge are not installed. WSL has the five Linux release binaries, but no Chrome/Firefox/Chromium or Xvfb in the WSL environment (and Windows Chrome cannot use Linux native-host binaries). Therefore no real-browser E2E could be launched.
- Not executed: real-browser download capture; handoff to a real IDM-VIP app; native host connection/disconnect/error behavior in real Chrome/Firefox; cookie/referrer/redirect handling in real browsers; concurrent downloads; Firefox ask-dialog behavior; Chrome/Firefox store/package behavior in browsers; Safari real-browser behavior.
- **The 151 passing logic checks and successful packaging/check-pack are not real-browser E2E PASS.** Real-browser extension E2E remains **BLOCKED / NOT VERIFIED**.

## 8. Packaging and artifacts

### Verified artifacts

- **Linux release binaries:** all five exact workflow names exist in the release output folder: `misterdownloadmanager`, `misterdownloadmanager-cli`, `misterdownloadmanager-nmhost`, `misterdownloadmanager-mcp`, `labserver`; all are x86-64 ELF executables with SHA-256 values recorded in section 3.
- **Extension packages (real files):** `target/extension/mdm-chromium.zip` (474,004 bytes), `target/extension/mdm-firefox.xpi` (484,311 bytes), `target/extension/mdm-chrome-store.zip` (473,704 bytes), plus unpacked `chromium`, `firefox`, `safari`, `chrome-store` directories; built at version `0.5.2` and validated by `check-pack.mjs`.
- **Binary smoke:** `tools/installer/smoke.py` completed successfully on the Linux release binaries (section 3).

### Workflow artifact paths

Static verification of `.github/workflows/v2-release-gate.yml`:

| Platform | Workflow artifact paths | Binary-name consistency |
|---|---|---|
| Windows | Lines 89-93: `target/release/misterdownloadmanager.exe`, `target/release/misterdownloadmanager-cli.exe`, `target/release/misterdownloadmanager-nmhost.exe`, `target/release/misterdownloadmanager-mcp.exe`, `target/release/labserver.exe` | **Verified** - `crates/labserver/Cargo.toml` lines 2 and 11-12 declare package `mdm-labserver` with `[[bin]] name = "labserver"`; Windows path correctly uses `labserver.exe` |
| Linux | Lines 105-106: loop over `misterdownloadmanager`, `misterdownloadmanager-cli`, `misterdownloadmanager-nmhost`, `misterdownloadmanager-mcp`, `labserver`, copying from `target/release/$b` into `artifact/` | **Verified** - exact five names match local release output and `labserver` bin name; this fixes the prior `mdm-labserver` naming defect |
| Upload | `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (`v7.0.2`), artifact names `v2-release-gate-${{ runner.os }}` and `v2-release-gate-extension`, paths `artifact/` and the three extension archives; `if: always()`, `if-no-files-found: warn`, retention 14 days | Paths/names syntactically consistent; Windows/Linux execution not run remotely |

Note: both collect steps use existence checks/copies that silently skip a missing expected binary (`if (Test-Path $b) { Copy-Item ... }` on Windows; `if [ -f ... ]` on Linux), and upload uses `if-no-files-found: warn`. Thus a missing binary would not necessarily fail the workflow; the workflow does not enforce exact-count artifact presence. This is a static audit finding, not a reason to claim artifact collection passed on any runner.

### Packaging not verified

- `tools/installer/build-linux.sh` was **not run**: it requires `pwsh`, `rpmbuild`, `zsyncmake`, Python Pillow, and AppImage tooling/network; WSL lacks `pwsh`, `rpmbuild`, and `zsyncmake`. No `.deb`, `.rpm`, `.AppImage`, or Linux `.tar.gz` package was produced; `target/dist` is absent.
- `tools/installer/build.ps1` (Windows installer/portable zip) was **not run**: Inno Setup 6 `ISCC.exe`, Windows Rust/MSVC toolchain, and NASM are missing; no Windows installer/zip exists.
- `tools/installer/build-macos.sh` (macOS `.dmg` and related artifacts) was **not run**: no macOS host/toolchain; no `.dmg` exists.
- Installer-level smoke/install/uninstall testing remains **NOT VERIFIED**.

## 9. Security audit

### License and attribution review

- Repository/project license remains **GPL-3.0-or-later**: root `Cargo.toml` declares `license = "GPL-3.0-or-later"`; `LICENSE` is GNU GPL v3 text; `ATTRIBUTION.md` preserves upstream Mister Download Manager / Ahmed Nefzaoui attribution and clean-room statement; no IDM binaries/proprietary files were found in the tree during prior audit.
- Existing license inventory (`reports/idm-vip-v2/LICENSE_REPORT.md`, `raw/license_summary.json`, `raw/dependency_licenses.csv`, generated 2026-12-28 from `cargo metadata --format-version 1`) reviewed:
  - **976 third-party packages**, **19 workspace packages**, **49 distinct license expressions**, **0 packages with missing/unknown license**.
  - Declared licenses include permissive families (MIT/Apache/BSD/ISC/Zlib/Unicode/0BSD) and flagged components: `adblock` 0.13.6 and `option-ext` 0.2.0 (MPL-2.0), `clipboard-win` 5.4.3 / `error-code` 3.4.0 / `ryu` 1.0.23 (BSL-1.0), `webpki-root-certs` / `webpki-roots` 1.0.12 (CDLA-Permissive-2.0), `r-efi` 5.3.0/6.0.0 (MIT OR Apache-2.0 OR LGPL-2.1-or-later), `self_cell` 1.3.0 (Apache-2.0 OR GPL-2.0-only), `yaxpeax-*` / `adler2` (0BSD variants), `epaint_default_fonts` 0.37.0 (`(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`).
  - No non-GPL-compatible dependency was identified from declared SPDX metadata; MPL-2.0/LGPL notices and sources are retained per report; this is metadata/static review, not legal advice and not a substitute for `cargo-deny`/`cargo-about`.
  - `Cargo.toml` and `Cargo.lock` have no working-tree diff since the inventory was generated; V2 adds no new crate dependency.
- Bundled assets and third-party notices are covered in `ATTRIBUTION.md`/`LICENSE_REPORT.md` (Lucide ISC, Tango public domain, flag-icons MIT, DB-IP CC BY 4.0 with attribution, Adwaita/breeze LGPL icon sets, etc.); no new asset/license issue introduced by Phase 7.

### Scans and unavailable security gates

| Gate | Result |
|---|---|
| `cargo audit` | **NOT RUN / BLOCKED** - `cargo-audit` is not installed in WSL or Windows; no advisory database check was performed. Do not treat as PASS. |
| `cargo deny check` | **NOT PERFORMED / BLOCKED** - `cargo-deny` is not installed; no license/advisory/source ban check was run. Do not treat as PASS. |
| `gitleaks` | **NOT RUN / BLOCKED** - not installed. |
| Manual secret-like scan | **0 matches** for token/private-key patterns across tracked tree (`git grep` patterns for GitHub tokens, AWS keys, private keys, Slack tokens, `sk-` keys) and **0 matches across 297 untracked report/workflow files** under `reports/idm-vip-v2` and `.github/workflows`; workflow uses only `${{ secrets.* }}` references. |
| Supply-chain scanner | `python3 -I tools/security/scan_suspicious.py --tree HEAD` -> `Nothing found.` (11 pre-existing allowlisted long-line findings in `.claude/skills/...`, `extension/background.js`, `extension/video.js`, `funding.json`, `website/vendor/echarts.min.js`); `python3 -I -m unittest discover -s tools/security/tests` -> **53 tests OK**. |
| Static security report review | Existing `reports/idm-vip-v2/SECURITY_REPORT.md` reviewed: IPC/native host/remote/aria2 trust boundaries and extension permissions documented; no new high/critical defect identified statically by that review; broad extension permissions (`<all_urls>`, cookies/webRequest) remain accepted risk; local `cargo audit`/`deny`/CodeQL/OSV gates were explicitly listed as not run there. |
| Extension manifest permission review | Permissions/host permissions documented in section 7; broad `<all_urls>` + cookie/webRequest are inherent to integration and remain an accepted, documented risk; no real-browser E2E performed. |

**Security conclusion:** static review, license metadata review, manual secret scan, and supply-chain scanner tests passed for what they cover; the required dependency-vulnerability/license enforcement gates (`cargo audit`, `cargo deny`) and `gitleaks` were **not executed** and remain blockers/limitations. No claim of full security PASS is made.

## 10. GitHub Actions

### Static audit of `.github/workflows/v2-release-gate.yml`

| Item | Verified content |
|---|---|
| Trigger | `workflow_dispatch` only (manual); no `push`/`pull_request` trigger; `concurrency` group `v2-release-gate-${{ github.ref }}` cancels in-progress only for `pull_request` (which never triggers). |
| Permissions / env | `permissions: contents: read`; `CARGO_TERM_COLOR=always`, `CARGO_INCREMENTAL=0`, `RUST_BACKTRACE=1`; actions pinned to full commit SHAs with version comments (checkout `11d596...`, cache `55cc83...`, upload-artifact `cf430e...`); `persist-credentials: false` on checkout. |
| Platform matrix | `validate` matrix `os: [windows-latest, ubuntu-latest]`, `fail-fast: false`, `timeout-minutes: 120`; **no macOS leg**; separate `extension` job on `ubuntu-latest`, timeout 15. |
| Toolchain / native dependencies | Toolchain step `rustup show active-toolchain || rustup toolchain install`; prints `rustup --version`, `rustc -Vv`, `cargo -V`; cargo/target cache keyed on OS/arch/`Cargo.lock`; Windows uses local composite `./.github/actions/nasm`; Linux apt installs `libgtk-3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev cmake libclang-dev`. |
| Build/test commands | Format: `cargo fmt --all -- --check`; Clippy: `cargo clippy --workspace --all-targets -- -D warnings`; Tests: `cargo test --workspace`; Release build: `cargo build --release --workspace`; no test skip/fail-fast masking in workflow. |
| Artifact collection | Windows lines 89-93 collect five `.exe` names including `target/release/labserver.exe`; Linux lines 105-106 loop over five names including `labserver` from `target/release/$b`; upload `if: always()`, path `artifact/`, `if-no-files-found: warn`; extension job runs Node 22, `node tools/extension/test.mjs`, `pwsh ./tools/extension/pack.ps1`, `node tools/extension/check-pack.mjs`, uploads three archives. |
| Aggregator / required checks | **No aggregator job** in `v2-release-gate.yml`; only `validate` and `extension` jobs. GitHub API query for branch protection on `main` returned **HTTP 401 Unauthorized** without authentication; required-check enforcement and branch protection are **NOT VERIFIED**. |
| Execution state | Workflow is untracked and unpushed; GitHub API lists **14 remote workflows**, and `v2-release-gate.yml` is **absent** remotely. It has never run on GitHub Actions; no workflow artifact was produced remotely and no push was performed to trigger it. |

### Existing CI/release workflows and remote run evidence

- `.github/workflows/ci.yml` observed: triggers push `main`, pull_request, workflow_dispatch, schedule; jobs include `plan`, `rust`, `checks`, `translations`, `extension`, and `ci-ok` aggregator (`needs: [plan, rust, checks, translations, extension]`); Rust matrix includes `windows-latest`, `ubuntu-latest`, `macos-latest` (experimental legs use `continue-on-error` only when `matrix.experimental == true`); extension job runs logic/pack/check; clippy/tests run in rust job.
- Existing `.github/workflows/release.yml` observed statically: tag `v*`/workflow_dispatch trigger; jobs include `geo`, `windows` (x64/arm64/x86), `extension`, `linux`, `macos`, `ffmpeg`, `publish`, `docker`; uses `tools/installer/build*.{sh,ps1}`, `smoke.py`, and GitHub secrets by name (`CWS_REFRESH_TOKEN`, `CWS_CLIENT_SECRET`, `AMO_JWT_SECRET`, `CODESIGN_PASSWORD`); not run for Phase 7.
- Public GitHub API (unauthenticated) results for SHA `9c9cb8aa4c15acc51c36aabdf84d05e62f2eb633`:
  - Run `52298026720` on `feature/idm-vip-v2-complete`, event `pull_request`, `2026-12-28T12:46:57Z`, conclusion **failure**: failing jobs `format, catalog and CI analyzer` (step `The CI analyzer's tests`), `windows-latest`, `ubuntu-latest`, `macos-latest` (all failed at `Clippy`), and `CI passed` aggregator (step `Every needed job passed or was skipped`); `translations` and `browser extension` succeeded; `what to run` succeeded; `nightly failure issue` skipped.
  - Run `52481842471` on `idm-vip-v1`, event `schedule`, `2026-12-29T08:28:34Z`, conclusion **failure**: failing jobs `format, catalog and CI analyzer` (step `The CI analyzer's tests`), `windows-latest`, `ubuntu-latest`, `macos-latest`, `windows-arm64`, `windows-x86`, `linux-arm64` (all failed at `Clippy`), and `CI passed` aggregator; `browser extension` succeeded; `translations` skipped.
  - GitHub logs endpoint `/actions/runs/<id>/logs` returned **HTTP 403 Forbidden** without authentication. Only job/step annotations (failed step names, exit codes/locations where present) were available; **the root cause of those failures cannot be verified from logs** in this environment and is not inferred here.
  - No attempt was made to push the branch or trigger workflows.

## 11. FAIL / BLOCKED / NOT VERIFIED list

| Status | Item | Evidence / reason |
|---|---|---|
| **PASS** | Linux release workspace build | Detached `cargo build --release --workspace`: exit 0, 16m40.56s wall, 16m33s Cargo; peak cgroup 7.22 GiB / system ~7.50 GiB, swap ~1.96 GiB; no OOM evidence. First attached attempt was harness-timeout SIGTERM (exit 143), not a completed build. |
| **PASS** | Linux release binaries, names, architecture, version/messages | All five workflow names present; ELF 64-bit x86-64; versions verified for app/cli/mcp/nmhost; labserver has no `--version` flag and was verified by workspace build + `--help` + live run. |
| **PASS** | Linux CLI/labserver smoke tests | `smoke.py` x64 passed; labserver 2 MiB app download and 1 MiB launcher download both matched reference SHA-256; JSON events and range log recorded. |
| **PASS (limited)** | Linux WSLg GUI startup | Release GUI first frame rendered (5477 ms), stayed alive, clean SIGTERM shutdown; WSLg warnings/limitations documented. No interactive GUI settings/download/resume/adaptive checks. |
| **PASS (logic/packaging only)** | Extension logic and packaging | 151 logic checks passed; pack version 0.5.2; `check-pack.mjs` passed; three archives + hashes exist. |
| **PASS (static/metadata)** | License inventory and clean-room/static security review | 976 third-party packages, 49 expressions, 0 missing/unknown; GPL-3.0-or-later and attribution preserved; no non-GPL-compatible license identified from SPDX metadata; secret scan 0 hits; supply-chain scanner 53 tests pass and tree scan `Nothing found`. |
| **PASS (static)** | Workflow `labserver` artifact naming and paths | Windows `target/release/labserver.exe` and Linux `labserver` match `[[bin]] name = "labserver"` in `crates/labserver/Cargo.toml`; exact five names verified locally. |
| **FAIL (carry-over)** | Full workspace test suite not green | Phase 6 baseline: `cargo test --workspace --no-fail-fast` exit 101; 2485 passed, 7 failed, 43 ignored; all 7 failures are pre-existing drive/unlock tests reproduced on clean base `8cbb866` and left unfixed/unmasked. Not rerun in Phase 7. |
| **BLOCKED** | Windows native release build, tests, CLI/GUI/runtime checks | Missing `rustc`, `cargo`, `rustup`, MSVC (`cl`, `link`, `msbuild`), `cmake`, `nasm`, Inno Setup `ISCC`; no Windows artifacts or runtime evidence. |
| **BLOCKED / NOT VERIFIED** | macOS build, packaging, and runtime | No macOS host/runner/SDK/toolchain; release-gate workflow has no macOS leg; no `.dmg`/app bundle or runtime test; cannot infer from YAML. |
| **BLOCKED / NOT VERIFIED** | Real-browser extension E2E (Chrome/Firefox/Safari) | Logic/package checks pass, but no real browser run: WSL lacks Chrome/Firefox/Xvfb; Windows lacks release binaries (`target/release/misterdownloadmanager.exe`, nmhost, labserver) because Rust/MSVC absent; Firefox/Edge absent. Real download capture, handoff, native-host errors, concurrent downloads, cookies, etc. untested. |
| **BLOCKED / NOT VERIFIED** | Linux packaging (.deb/.rpm/AppImage/tar.gz), Windows installer, macOS dmg | `pwsh`, `rpmbuild`, `zsyncmake`, Pillow/AppImage tooling absent in WSL; `ISCC`/MSVC absent on Windows; no macOS toolchain; `target/dist` absent; installer smoke not run. |
| **BLOCKED / NOT VERIFIED** | Dependency security gates | `cargo audit`, `cargo deny check`, `gitleaks`, `actionlint`, `gh` not installed; not run. Manual secret scan and supply-chain static scanner are not substitutes. |
| **BLOCKED / NOT VERIFIED** | Remote GitHub Actions execution, logs, branch protection/required checks | `v2-release-gate.yml` untracked/unpushed and absent from 14 remote workflows; prior CI runs `52298026720` and `52481842471` failed but logs API returns 403; branch protection API returns 401; root cause not verified; workflow has no aggregator and upload uses `warn` on missing files. |
| **NOT VERIFIED** | Interactive GUI behaviors on Linux/Windows/macOS | Only Linux WSLg startup smoke was run; no interactive Options/settings/download/resume/adaptive GUI checks or screenshots; Windows/macOS GUI blocked. |
| **NOT VERIFIED** | `labserver --version` output | No version flag exists in labserver CLI; workspace package version `0.5.2` and live functionality verified instead. |

## 12. Overall conclusion

**Overall verdict: NOT READY.**

Phase 7 completed the first successful **Linux release workspace build** (`cargo build --release --workspace`, exit 0) with all five expected ELF x86-64 release binaries, verified version/architecture behavior, passing CLI/labserver SHA-256 smoke tests, and a successful limited WSLg GUI startup/render/clean-shutdown smoke. Extension logic tests (151), packaging/check-pack, license inventory review, manual secret scan, and supply-chain scanner tests also passed for their respective scopes.

However, the release is **NOT READY** because:

1. Windows-native release build/GUI/runtime verification is **BLOCKED** by missing Rust/MSVC/CMake/NASM/Inno Setup toolchains and has no Windows artifacts.
2. macOS build and runtime verification is **BLOCKED/NOT VERIFIED**; the release-gate workflow has no macOS leg and no macOS evidence exists.
3. Real-browser extension E2E is **BLOCKED/NOT VERIFIED**; 151 logic checks and packaging checks do not constitute real-browser E2E PASS.
4. Linux packaging/installers and Windows/macOS installers were not built or smoke-tested (**BLOCKED/NOT VERIFIED**).
5. `cargo audit`, `cargo deny check`, `gitleaks`, `actionlint`, and authenticated GitHub Actions logs/branch-protection checks were unavailable (**NOT RUN / BLOCKED**); security audit is partial.
6. The full workspace test suite still has **7 pre-existing engine drive/unlock failures** (FAIL carry-over, reproduced on base `8cbb866` in Phase 6; not hidden or weakened).
7. Remote GitHub Actions execution of `v2-release-gate.yml` has not occurred because the workflow remains untracked/unpushed; existing CI runs for SHA `9c9cb8aa` are failing and their logs are inaccessible without authentication.

No commit, push, merge, tag, release, or Phase 8 work was performed. The working tree changes and untracked Phase reports/workflow were preserved, and only this Phase 7 report was added.
