# CI Setup Report — IDM-VIP V2

Date: 2026-12-28  
Branch inspected: `feature/idm-vip-v2-complete` (same commit as `idm-vip-v1`: `9c9cb8a`)  
Action taken: static workflow setup only (no commit/push/merge/tag/release, no engine logic changes)

## 1. Files created/modified

| File | Action | Purpose |
|---|---|---|
| `.github/workflows/v2-release-gate.yml` | CREATED | Dedicated V2 release-gate CI for Windows + Linux (full workspace) + extension job |
| `reports/idm-vip-v2/CI_SETUP_REPORT.md` | CREATED | This report |

No existing workflow files were modified. No source/test/engine/benchmark logic was modified.

## 2. Workflow design

Workflow: `V2 Release Gate` (`.github/workflows/v2-release-gate.yml`)

### Triggers
- `workflow_dispatch` (manual run)
- `pull_request` targeting `feature/idm-vip-v2-complete`
- `push` to `feature/idm-vip-v2-complete` (runs after user pushes)

### Jobs
- `validate` (matrix): `windows-latest`, `ubuntu-latest` (`fail-fast: false`, timeout 120 min)
- `extension`: `ubuntu-latest` (Node 22, logic tests + pack + check)

### Permissions / safety
- `permissions: contents: read`
- No `continue-on-error` on important steps
- No release profile changes (`CARGO_INCREMENTAL=0` only; no LTO/codegen/opt-level overrides)
- No publish/release steps
- Concurrency cancels in-progress PR runs only

## 3. Runner configuration / toolchain

| Item | Value |
|---|---|
| Windows runner | `windows-latest` (GitHub-hosted, x64) |
| Linux runner | `ubuntu-latest` (GitHub-hosted) |
| Rust toolchain | from `rust-toolchain.toml` (`channel = "stable"`, components `rustfmt`, `clippy`) via `rustup show active-toolchain || rustup toolchain install` |
| Rust version at inspection (local WSL) | `cargo 1.101.0`, `rustc 1.101.0` |
| Node (extension job) | Node 22 (`actions/setup-node` pinned) |

## 4. Native dependencies

### Windows
- NASM installed via existing local action `.github/actions/nasm` (used by BoringSSL/AWS-LC; same pattern as existing CI/release).
- CMake/LLVM/libclang: not explicitly installed for x64 runner (matches existing CI assumption that runner provides them); if missing, workflow will fail with visible logs (no silent fallback).

### Linux
Installed (same package set as existing CI):
- `libgtk-3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`
- `libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`
- `cmake libclang-dev`

## 5. Commands executed by workflow

### Windows + Linux (`validate` matrix)
- `rustup --version` / `rustc -Vv` / `cargo -V`
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build --release --workspace`

### Extension job
- `node tools/extension/test.mjs`
- `./tools/extension/pack.ps1`
- `node tools/extension/check-pack.mjs`

## 6. Static/local verification performed (this session)

| Check | Result | Notes |
|---|---|---|
| `git status` / branch check | PASS | confirmed branch/cleanliness before setup |
| Workflow YAML basic sanity | PASS (basic) | no tabs; file is UTF-8 text with newlines; YAML parser module not installed locally for full schema parse |
| `node tools/extension/test.mjs` (Windows Node v24.22.1) | PASS | `extension: 151 checks passed` |
| `cargo clippy -p mdm-app --all-targets -- -D warnings` (local WSL) | FAIL | fails with pre-existing clippy lint errors (`clippy::io-other-error` reported in `mdm-engine` lib; command surfaced errors before completing full workspace). This means current workspace is **not** clean under `-D warnings` on this toolchain. |
| `cargo test --workspace` (local) | NOT RUN (full) | not executed in this session; prior evidence shows drive-test pre-existing/env-sensitive failure on clean base 8cbb866 in WSL |
| `cargo build --release --workspace` (local) | NOT RUN / prior FAIL (OOM in WSL) | prior WSL 7.7GB OOM; GitHub runners have more RAM (16GB) but result unverified |

## 7. Known failures / risks (must be classified by CI run)

- **Pre-existing clippy -D warnings risk (source/lint):** local check shows `cargo clippy ... -- -D warnings` fails with `clippy::io-other-error` in `mdm-engine` (lib) on stable 1.101.0. Needs confirmation on GitHub runner; if reproduced, classify as pre-existing/toolchain-lint failure (not V2 functional regression) unless introduced by V2. No code fix applied.
- **Drive test pre-existing/env-sensitive failure:** `mdm-engine --test drive` reproduced on clean base `8cbb866` in WSL (FileChanged/never started). GitHub runner result may differ; classify based on actual logs.
- **Release build OOM/resource risk:** WSL 7.7GB OOM previously during fat-LTO release build; GitHub runners (16GB) may pass/fail.
- **Windows GUI smoke / real-browser E2E:** not covered by this workflow (manual).

## 8. How to run manually

1. Push (user action) or open PR targeting `feature/idm-vip-v2-complete`.
2. In GitHub: Actions -> **V2 Release Gate** -> **Run workflow** -> select `feature/idm-vip-v2-complete`.
3. Wait for both `validate (windows-latest)`, `validate (ubuntu-latest)`, and `extension`.
4. Download artifacts from the run: `v2-release-gate-windows-latest`, `v2-release-gate-ubuntu-latest`, `v2-release-gate-extension`.

## 9. Artifact locations (when produced)

- Windows binaries: artifact `v2-release-gate-windows-latest` (`misterdownloadmanager.exe`, `misterdownloadmanager-cli.exe`, `misterdownloadmanager-nmhost.exe`, `misterdownloadmanager-mcp.exe`, `mdm-labserver.exe` if built)
- Linux binaries: artifact `v2-release-gate-ubuntu-latest` (same names without `.exe`)
- Extension packages: artifact `v2-release-gate-extension` (`mdm-chromium.zip`, `mdm-firefox.xpi`, `mdm-chrome-store.zip`)
- Logs: GitHub Actions step logs (retained per GitHub settings)

## 10. Remaining blockers

- Workflow has not been executed on GitHub Actions (static setup only; no push performed by agent).
- `clippy -D warnings` may fail on pre-existing lint(s) (evidence from local check) — needs CI confirmation and decision.
- Full `cargo test --workspace` / release build on GitHub runners unverified.
- Windows GUI smoke and real-browser extension E2E remain manual.
- `cargo audit` / `cargo deny` not installed locally; not added to this workflow.

## 11. Safe-stop note

Stopped after static setup and local static checks. No commit/push made. Awaiting user review before any GitHub push/run/release action.
