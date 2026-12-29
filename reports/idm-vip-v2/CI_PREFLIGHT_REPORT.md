# CI Preflight Audit — IDM-VIP V2

Date: 2026-12-28  
Branch: `feature/idm-vip-v2-complete` (HEAD `9c9cb8a`, clean working tree before audit)  
Audited file: `.github/workflows/v2-release-gate.yml`  
Scope: independent static audit only. No source/workflow/engine/benchmark/report modifications.

## Git state

- Before: `?? .github/workflows/v2-release-gate.yml`, `?? reports/idm-vip-v2/CI_SETUP_REPORT.md` (only intended untracked files from prior static setup). No tracked modifications.
- After: same, plus this report file (`reports/idm-vip-v2/CI_PREFLIGHT_REPORT.md`).
- No reset/clean/restore/checkout/commit/push/merge/tag/release.

## Summary verdict

**NOT READY** (workflow is structurally runnable, but `cargo clippy --workspace --all-targets -- -D warnings` is currently expected to fail; includes 1 V2-introduced lint and 6 pre-existing lint errors in `mdm-engine`).

---

## 1. Workflow validation

| Check | Status | Evidence / notes |
|---|---|---|
| YAML syntax (real parser) | PASS | `python` + `PyYAML 6.0.5`: `yaml.safe_load()` parsed successfully. Note: PyYAML (YAML 1.1) exposes `on` as key `True`; this is consistent with existing workflows in this repo and is accepted by GitHub Actions. |
| GitHub Actions schema (actionlint) | BLOCKED | `actionlint` not installed locally; no full schema/lint validation performed. |
| Trigger / branch filters | PASS | `workflow_dispatch`; `pull_request` + `push` branches `[feature/idm-vip-v2-complete]` only (matches request). |
| Matrix Windows/Linux | PASS | `validate` matrix: `windows-latest`, `ubuntu-latest`; `fail-fast: false`. |
| Job dependencies | PASS | Two independent jobs (`validate`, `extension`); no missing `needs`. |
| Timeout / fail-fast | PASS | `validate` 120 min; `extension` 15 min; Linux deps step 20 min; `fail-fast: false`. |
| Permissions/token scopes | PASS | `permissions: contents: read`; checkout uses `persist-credentials: false`. No write scopes. |
| Artifact upload paths | PASS | `artifact/` collected per OS; extension uploads `target/extension/mdm-chromium.zip`, `mdm-firefox.xpi`, `mdm-chrome-store.zip`. |
| Conditional upload on failure | PASS | Upload steps use `if: always()` with `if-no-files-found: warn`. |
| Action versions/references | PASS | Pinned SHAs match existing CI conventions: checkout `11d5960...` (v4.4.0), cache `55cc834...` (v6.1.0), upload-artifact `cf430e0...` (v7.0.2), setup-node `949feb2...` (v7.1.0). Local action `./.github/actions/nasm` exists. |
| Cache keys | PASS | `v2-gate-${{ runner.os }}-${{ runner.arch }}-cargo-${{ hashFiles('Cargo.lock') }}` with restore-keys. |
| Shell compatibility | PASS WITH NOTE | Cross-platform cargo steps use default shell. OS-specific steps set `shell: pwsh` (Windows collect) and `shell: bash` (Linux collect/deps). Extension pack uses `pwsh` on ubuntu (available on GitHub ubuntu runners) — same as existing CI. |
| Release profile unchanged | PASS | No `RUSTFLAGS`/LTO/codegen/opt-level overrides; no profile edits. |
| No continue-on-error on important steps | PASS | None present. |

## 2. Clippy baseline audit (`-D warnings`)

Command inspected locally (WSL, `rustc/cargo 1.101.0`): `cargo clippy -p mdm-engine --lib -- -D warnings`

| Lint / location | Status | Classification | Evidence |
|---|---|---|---|
| `clippy::manual_clamp` — `crates/engine/src/download.rs:5089` (`max.min(ADAPTIVE_INITIAL).max(1)`) | FAIL | **V2-introduced** | Line is inside V2 adaptive code (`ADAPTIVE_INITIAL` added in V2). Base `8cbb866` has no `ADAPTIVE_INITIAL` usage. |
| `clippy::too_many_arguments` — `crates/engine/src/download.rs:3552` (`finish(...)`) | FAIL | Pre-existing | `fn finish(` exists on base `8cbb866` (line ~3488 in base). Not touched by V2. |
| `clippy::collapsible_if` — `crates/engine/src/download.rs:3678` | FAIL | Pre-existing | In finish/rename area; not V2 change. |
| `clippy::collapsible_if` — `crates/engine/src/download.rs:3687` | FAIL | Pre-existing | In finish/rename area; not V2 change. |
| `clippy::collapsible_if` — `crates/engine/src/download.rs:7146` | FAIL | Pre-existing | Outside V2 changes. |
| `clippy::collapsible_if` — `crates/engine/src/slowdisk.rs:131` | FAIL | Pre-existing | Base `8cbb866` contains same pattern (`fail_write_after` / `ErrorKind::Other`). |
| `clippy::io_other_error` — `crates/engine/src/slowdisk.rs:133` | FAIL | Pre-existing | Base `8cbb866` contains same pattern. |

**Result:** workspace clippy under `-D warnings` is **NOT CLEAN** now. 1 V2-introduced lint + 6 pre-existing lints observed in `mdm-engine` lib alone; other crates may also fail under full workspace `-D warnings` (not fully enumerated).

**No source fixes applied (audit only).**

### Handling options (for user decision)
- Fix only V2-introduced `manual_clamp` (small mechanical change in V2 code) to remove V2 regression; separately decide on pre-existing lints.
- Or fix pre-existing 6 lints too (source changes, but mechanical/non-functional) after explicit approval.
- Or temporarily scope clippy command in workflow (would weaken gate; not recommended by instructions).

## 3. Workflow dependency audit

| Area | Status | Evidence |
|---|---|---|
| NASM action parity | PASS | Reuses existing local action `.github/actions/nasm/action.yml` (pinned NASM 2.16.03, SHA256-checked download, Chocolatey fallback). Same as existing CI/release. |
| Existing CI/release comparison | PASS WITH NOTE | New workflow is simpler/full-scope (no affected matrix). It keeps same rustup/toolchain approach, Linux deps, NASM action, pinned action SHAs, `CARGO_INCREMENTAL=0`. It does **not** include Windows ARM/x86 matrix, macOS, Inno Setup, signing, symbol packaging, geo-data, ffmpeg, publish — appropriate because goal is release-gate validation, not release packaging. |
| Toolchain | PASS | `rust-toolchain.toml` stable + rustfmt/clippy; workflow uses `rustup show active-toolchain || rustup toolchain install`. |
| Native deps | PASS | Linux deps match existing CI. Windows x64 NASM matches. No CMake/LLVM explicit install for x64 Windows (same assumption as existing CI x64). |
| Rust targets | PASS WITH NOTE | No explicit target matrix (native x64 only). Existing release builds x64/ARM64/x86; this gate covers x64 Windows/Linux only. |
| Build commands | PASS | fmt/clippy/test/release build match requested gate. Uses `--workspace` (full). |
| Artifact paths | PASS WITH NOTE | Uploads raw binaries from `target/release` (not packaged installer). Sufficient for validation artifacts; not a replacement for release packaging. |
| Extension packaging | PASS | Uses same pack/check scripts as CI (`./tools/extension/pack.ps1`, `node tools/extension/check-pack.mjs`). |

## 4. Extension packaging audit

| Check | Status | Evidence |
|---|---|---|
| `node tools/extension/test.mjs` | PASS | `extension: 151 checks passed` (Windows Node v24.22.1). |
| Pack command | PASS | `./tools/extension/pack.ps1` => built `target/extension` (chromium, firefox, safari, chrome-store, mdm-chromium.zip, mdm-firefox.xpi, mdm-chrome-store.zip; version 0.5.2). |
| Check command | PASS | `node tools/extension/check-pack.mjs` => `packages ok (version 0.5.2, unpacked ID oogbclbbninliongijffeeggalppliok)`. (One earlier ENOENT occurred when pack/check were accidentally started in parallel during audit; rerun after pack completed passed.) |
| Manifest validity/presence | PASS | Each zip contains `manifest.json` (chromium 64 files, firefox 66, chrome-store 64). |
| No token/secret/temp/personal files | PASS (spot check) | ZIP listing scan found no `.env/secret/token/credential/private/.pem/.pfx/.key` names. |
| Artifact names | PASS | Workflow artifact name `v2-release-gate-extension` is unique; zip names fixed and non-colliding. |

## 5. Issues requiring decision (no fixes applied)

1. **V2-introduced clippy lint (blocks `-D warnings`)**: `manual_clamp` at `crates/engine/src/download.rs:5089`.
2. **Pre-existing clippy lints (block `-D warnings`)**: 6 errors in `mdm-engine` (`finish` too_many_arguments/collapsible_if, slowdisk collapsible_if/io_other_error, download collapsible_if at 7146). Full workspace may have more.
3. **actionlint not available**: schema-level workflow lint not fully verified.
4. **Workflow not executed on GitHub Actions**: real runner behavior unverified.

## 6. Recommended next action (needs user approval)

- Decide whether to allow a minimal source fix for item (1) only (V2 lint) before CI run; item (2) still needs separate decision because it will also fail clippy gate.
- Run actionlint in CI/local if you want schema validation.
- After decision, push/run `V2 Release Gate` manually from GitHub Actions.

## Final conclusion

**NOT READY** — workflow is runnable/configured, but the current V2 branch is expected to fail the clippy (`-D warnings`) gate due to a confirmed V2-introduced lint plus pre-existing lint debt in `mdm-engine`.
