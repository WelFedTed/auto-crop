# Auto Crop

> [!WARNING]
> **Beta: untested, use at your own risk.** Auto Crop is still being tested and may have bugs. Keep copies of any photos you can't replace before you run it on them.

**The offline batch fixer for scans, receipts and photos.**

Auto Crop is an open-source desktop app for Windows, macOS and Linux. Drop in images or a whole folder and it finds the page, receipt or photo, crops it, rotates it, removes skew and perspective distortion, and offers to whiten the paper and sharpen the text of black-and-white documents. It also converts formats, first of all HEIC/HEIF to JPG. Results land in a review grid where anything the app is unsure about comes first, and every change can be adjusted with large touch-friendly handles and undone.

Everything runs locally: no account, no upload, no telemetry. Crash reports are opt-in and off by default ([privacy](docs/privacy.md)).

> **Status: pre-alpha.** Early Windows builds are on the [Releases page](https://github.com/WelFedTed/auto-crop/releases) (currently 0.0.8; see [Install](#install)). They find the page with a classical detector, let you adjust the crop, save with a verified automatic backup and restore originals, and also work as a command-line tool; [CHANGELOG.md](CHANGELOG.md) says what each build does and does not do. Much of the plan below is not built. The app can also be built from source (see [Try the early GUI](#try-the-early-gui)).

## Try the early GUI

Windows 10/11 (WebView2 is already part of Windows 11), Rust (see `rust-toolchain.toml`) and Node.js LTS are needed.

```sh
cd ui && npm ci && npm run build && cd ..
cargo run -p auto-crop-shell --release --features gui,custom-protocol
```

Click **Try sample images** to get synthetic receipts and documents with a spread of difficulty, or open your own JPG or PNG files or a folder (or drop them on the window). Nothing leaves your computer. Originals are replaced only after a verified backup; **Save as copy** (Settings or Home) leaves them alone, and **Backups** restores them. To work on the interface without the Rust side, run `npm --prefix ui run dev` in a browser: it uses a built-in mock.

Known limits of this slice: JPEG and PNG only (no HEIC yet), EXIF other than orientation is dropped on save, the confidence score is an uncalibrated heuristic, no enhancement, no multi-item splitting, Windows is the only tested platform. The detector is a simple baseline; expect to adjust some crops by hand.

## Try the early command line

The same engine is available headless, for scripts and batch jobs (build from source: `cargo build --release -p auto-crop-cli`, the binary is `auto-crop`; it is not in a release package yet). Commands: `process` (crop, straighten and write), `analyze` (report the detection and its confidence, write nothing), `render` (write one crop to a file you choose), `restore`, `backups list | show | purge` and `doctor`.

```sh
auto-crop process --dry-run receipts/        # the plan, nothing written
auto-crop process --suffix _cropped receipts/ # copies beside the originals
auto-crop process receipts/*.jpg             # replaces the originals after a verified backup...
auto-crop restore receipts/a.jpg             # ...and puts one back byte for byte
```

With no output option `process` **overwrites your files**, after saving a verified backup of each one; `--output`, `--suffix` and `--copy` write new files instead, and `--dry-run` writes nothing. Results the detector is not sure about (its confidence is an uncalibrated heuristic) are held: not written, and the run exits 4. A scan with several photos is held unless you pass `--accept-splits` (copies of it are written). It never connects to a network. Known limits: it replaces JPEG, PNG, single-page TIFF and lossless WebP in place (a lossy WebP, a 1-bit TIFF and everything it can only open are copy-only), it writes TIFF, lossless WebP and PDF but not yet lossy WebP, AVIF or JPEG XL, no HEIC unless built with the `heif` feature, and the numbers behind the defaults are provisional. See [docs/cli.md](docs/cli.md) for the reference, what happens to your originals, the exit codes and the JSON run manifest.

## Planned features

- **Auto crop, rotate, deskew and perspective correction** for phone photos of documents and receipts, flatbed scans, multi-photo scans (split into separate files) and ordinary photos; curved-page dewarping.
- **Readability enhancement** for black-and-white documents: whiter paper, crisper text, optional black and white. Suggested with a live before/after preview, never forced.
- **Honest confidence:** results the app is unsure about are held for your review instead of being written.
- **Preview and manual adjustment:** draggable corner handles with a magnifier, rotation dial, before/after, undo and redo, designed for touch screens as well as mouse and keyboard.
- **Safe overwrite by default:** originals are replaced only after a verified automatic backup, and "Restore original" works even after saving or restarting.
- **Format conversion**, especially HEIC/HEIF to JPG, and exports to JPEG, PNG, WebP, AVIF, TIFF (including 1-bit CCITT G4), PDF and JPEG XL.
- **Headless command-line tool** that shares the same engine, for scripting and batch jobs (an early version exists, see above).
- **Fast:** speed and accuracy targets are measured by a benchmark harness before any claim is made.

"All image formats" means a documented support matrix (all common formats plus a long tail), not a literal promise.

## Project documents

| Document | What it is |
|---|---|
| [PLAN.md](PLAN.md) | The plan in about ten minutes: scope, decisions, architecture, milestones, risks |
| [ROADMAP.md](ROADMAP.md) | The living checklist: every task, grouped by milestone and release |
| [docs/plan/](docs/plan/) | Decision log and eight design documents |
| [docs/cli.md](docs/cli.md) | The command-line tool: quickstart, reference, what happens to your originals, exit codes, run manifest |
| [docs/research/](docs/research/README.md) | Research and fact-check snapshots behind the decisions |

## Install

Version 0.0.10 is on the [Releases page](https://github.com/WelFedTed/auto-crop/releases). **Windows 10/11 x64 is the only supported platform for now** (macOS and Linux are frozen until the app is otherwise finished, decision B23). The release is **one file**: no archive to unzip and no installer. Check the download against `SHA256SUMS`.

- **Windows 10/11 x64:** download `auto-crop.exe` and run it. It needs the Microsoft Edge WebView2 runtime (part of Windows 11 and current Windows 10). The Visual C++ runtime is inside the file since 0.0.8 (not yet tried on a PC without a developer setup); **0.0.7 and earlier** need the [Microsoft Visual C++ Redistributable (x64)](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist), and without it Windows is expected to report that `MSVCP140.dll` is missing.

The same file is the app (run it with no arguments), the command-line tool (run it with arguments, for example `auto-crop process --help`; see [docs/cli.md](docs/cli.md)) and the sandboxed decoder helper (the app starts itself for it). HEIC, HEIF and AVIF decoding is built in. Run it from `cmd` as `start /wait auto-crop.exe process ...` so the prompt waits for it. `auto-crop doctor` prints the sandbox level. How the file is built, how to rebuild it yourself and what is not verified: [docs/packaging.md](docs/packaging.md). These are early builds: see [CHANGELOG.md](CHANGELOG.md) for what they do and do not do. No macOS or Linux files are released. The project no longer uses GitHub Actions (decision B24), so the macOS and Linux code is not being built or tested.

Early builds will not be code-signed (the project has a $0 budget), so Windows SmartScreen will show a warning. Step-by-step instructions and checksums will accompany every release.

## Privacy

Auto Crop makes no network requests by default. There is no telemetry. The one network use today is opt-in crash reports (Settings > Privacy > Send crash reports, off by default); a manual "Check for updates" and an opt-in weekly update notification are planned. Your images never leave your machine. Details: [docs/privacy.md](docs/privacy.md).

## HEIC and patents

Reading HEIC/HEIF files requires an HEVC decoder. Official builds are planned to bundle libde265 (with a decode-only libheif) as separate, replaceable libraries. HEVC is covered by patents in some jurisdictions, and this is not legal advice; a legal read is planned before 1.0. Distro packagers can build without HEVC support.

## AI assistance

This project is planned and written with AI assistance (Claude). All output is reviewed by the maintainer. No code is knowingly copied from GPL, AGPL or non-commercial projects; algorithms derived from such work are reimplemented clean-room from papers.

## Contributing

The project is in early development and is not yet accepting code contributions. Feedback on the [plan](PLAN.md) is welcome through issues. Contributions will use the Developer Certificate of Origin (`git commit -s`); the rules are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Dual-licensed under either of

- [MIT licence](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project, as defined in the Apache-2.0 licence, is dual-licensed as above, without any additional terms or conditions.
