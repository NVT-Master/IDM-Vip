# License & Attribution Report — IDM-Vip V2

Date: 2026-12-28
Method: repository review plus generated dependency inventory:
- `cargo metadata --format-version 1` (crates in `Cargo.lock`, all target platforms) was run in WSL;
- `python3 tools/audit/licenses.py /tmp/mdm-metadata.json reports/idm-vip-v2/raw` produced
  `raw/license_summary.json` and `raw/dependency_licenses.csv`;
- `ATTRIBUTION.md` and asset licence files were reviewed directly.

## 1. Project licence

- Publishing crate metadata declares **`license = "GPL-3.0-or-later"`** (root `Cargo.toml`,
  inherited by every workspace crate). `LICENSE` is the GNU GPL v3 text.
- IDM VIP is a fork of Mister Download Manager v0.5.2. It keeps MDM's GPL-3.0-or-later licence and
  attribution (Ahmed Nefzaoui / Mister Download Manager). `ATTRIBUTION.md` states the fork
  contains no IDM code or artwork.
- `SECURITY.md` and `README.md` are inherited from the upstream project; self-update is disabled
  in the fork per README.
- No IDM binaries or proprietary files were found in the repository (`*.exe/*.dll/*.msi/*.sys/*.com`
  outside `target/`, `node_modules/`, `.git/`: none).

## 2. Third-party Rust dependencies

Summary from `raw/license_summary.json` (generated 2026-12-28, all targets in `cargo metadata`):

- **976 third-party packages**, **49 distinct license expressions**, **0 packages with no declared
  license**.
- Top expressions (counts): `MIT OR Apache-2.0` 414; `MIT` 241; `Apache-2.0 OR MIT` 74;
  `MIT/Apache-2.0` 50; `Apache-2.0` 48; `Unicode-3.0` 29; `BSD-3-Clause` 14;
  `Zlib OR Apache-2.0 OR MIT` 14; `Unlicense OR MIT` 10; `Zlib` 7; `ISC` 5; and a long tail of
  permissive combinations (0BSD, BSD-2-Clause, CC0/MIT-0, CDLA-Permissive-2.0, etc.).

Packages requiring attention (not permissive MIT/Apache/BSD style):

| Package(s) | Version(s) | Declared licence | Notes |
|---|---|---|---|
| `adblock` | 0.13.6 | MPL-2.0 | Brave adblock-rust, used by Android browser ad/tracker blocking; MPL-2.0 is file-level copyleft, compatible with GPL-3.0 distribution if source of MPL files is available (crate published on crates.io) |
| `option-ext` | 0.2.0 | MPL-2.0 | Small extension trait crate; same MPL-2.0 note |
| `clipboard-win`, `error-code`, `ryu` | 5.4.3, 3.4.0, 1.0.23 | BSL-1.0 (or `Apache-2.0 OR BSL-1.0` for `ryu`) | Boost Software License 1.0; permissive, GPL-compatible |
| `webpki-root-certs`, `webpki-roots` | 1.0.12 | CDLA-Permissive-2.0 | Data licence for root certificates; permissive, GPL-compatible |
| `r-efi` | 5.3.0, 6.0.0 | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | Dual/triple licensed; choose MIT or Apache-2.0 |
| `self_cell` | 1.3.0 | `Apache-2.0 OR GPL-2.0-only` | Can be used under Apache-2.0 |
| `yaxpeax-arch`, `yaxpeax-x86`, `adler2` | 0.3.3, 2.2.0, 2.0.1 | 0BSD (or `0BSD OR MIT OR Apache-2.0`) | Permissive, GPL-compatible |
| `epaint_default_fonts` | 0.37.0 | `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` | Fonts bundled with egui defaults; OFL/Ubuntu font licence permits bundling with attribution/notices |

Full list: `raw/dependency_licenses.csv` (name, version, license, license_file, repository,
source). Platform-specific crates (Windows, Android, macOS, Linux) are included in the 976 count.

No dependency with a non-GPL-compatible licence was identified among the declared expressions;
evaluation is based on declared SPDX metadata, not a legal opinion.

## 3. Bundled assets (`ATTRIBUTION.md`)

| Asset | Licence | Compatibility note |
|---|---|---|
| Lucide icons v1.63.0 | ISC | Permissive |
| Tango icons (25) | Public domain | Permissive |
| flag-icons 7.6.0 (flags) | MIT | Permissive |
| DB-IP IP-to-Country Lite | CC BY 4.0 | Attribution given in ATTRIBUTION.md and `crates/geo/data/SOURCE.txt` |
| Patrick Hand font (README art only) | SIL OFL 1.1 | Not shipped in app |
| Big Buck Bunny stills (README only) | CC BY 3.0 | Not shipped in app |
| Browser logos | MIT / GPL-3.0 / MPL-2.0 / BSD-3-Clause / none stated per `crates/app/assets/browsers/SOURCES.txt` | Trademarks of owners, used only to identify browsers; browsers list in `SOURCES.txt` |
| Silk icons 1.3 | CC BY 2.5 | Attribution in ATTRIBUTION.md |
| Fluent UI System Icons 1.1.345 | MIT | Permissive |
| Adwaita icons 51.0 | LGPL-3.0 (or CC BY-SA 3.0 US) | Unmodified icon set in its own folder with LICENSE/COPYING; LGPL-3.0 compatible with GPL-3.0 |
| breeze-icons 6.31 | LGPL-3.0-or-later | Unmodified icons with LICENSE; LGPL-3.0-or-later compatible with GPL-3.0-or-later |
| App icon and MDM-drawn icons | Project artwork | Created for MDM (README/ATTRIBUTION) |
| Third-party archives | zip (MIT), lzma-rust2 (Apache-2.0), tar (MIT OR Apache-2.0), sevenz-rust2 (Apache-2.0), librqbit fork (Apache-2.0) | Permissive / compatible |

7-Zip for 7z/RAR on desktop is **not bundled** (UnRAR licence incompatible with GPL linking);
it is invoked as an external program if installed. Android carries its own third-party
components documented in `android/third_party/README.md`.

## 4. Fork-specific and changed files

V2 changes did not add or remove any third-party dependency or asset. The new scripts
(`tools/bench/v2_connections.py`, `tools/audit/licenses.py`, `tools/audit/license_flags.py`) use
only the Python standard library and inherit the repository licence.

## 5. Conclusion

- Licence metadata is complete for all 976 third-party packages (0 missing/unknown).
- No conflict with GPL-3.0-or-later identified under declared licences; MPL-2.0 and LGPL-3.0
  components are compatible for distribution under GPL-3.0 with their notices/sources retained.
- Attribution file covers bundled art/fonts/data, including trademark notice for browser logos
  and CC BY attribution for DB-IP.
- Clean-room rule maintained: no IDM code, binaries or artwork found in the tree.
- Limitation: this is a metadata/static review, not legal advice; a lawyer should confirm the MPL
  and asset notices before a public binary release. `cargo-about`/`cargo-deny` were not run.
