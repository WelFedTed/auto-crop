# Packaging: one stand-alone executable per platform

Status: since decision **B22** (2026-11-19) every release is **one file per platform**, not a zip, installer or app bundle. Nothing is signed or notarised (B15: no paid signing, no Apple account). Decisions: B9 (Windows first, CI on all three OSes), B12 as amended by B22 (the decoders are linked in), ADR-0004, ADR-0005, ADR-0009, ADR-0013. The HEIC details are in [testing/heif-native.md](testing/heif-native.md).

> **GitHub Actions is off (decision [B24](plan/00-decision-log.md), 2026-11-30).** All the workflows below are disabled. Releases up to 0.0.7 were built and smoke-tested by them. A release is now built and tested on the owner's Windows PC ([Building it](#building-it)); the first such build passed on 2026-12-01; 0.0.8 (2026-12-03) was the first release made this way, 0.0.9 and 0.0.10 (2026-12-07) the next. The workflow files stay in the repository as a record of how earlier releases were made.

> **macOS and Linux are frozen (decision B23, 2026-11-19).** Only the Windows file is released and looked after. `package-macos.yml` and `package-linux.yml` last built and passed their smoke tests on 2026-11-20 (Apple silicon and Linux; Intel macOS was best-effort and its last run failed only on a missing ad-hoc signature, changed since and not re-run). The sections about macOS and Linux below describe how those workflows worked, not something that ships.

## What a release contains

| OS | Workflow | Runner | File (release asset) |
|---|---|---|---|
| Windows x64 | `package-windows.yml` | `windows-2025` | `auto-crop.exe` |
| macOS Apple silicon | `package-macos.yml` | `macos-latest` (arm64) | `auto-crop-macos-arm64` |
| macOS Intel | `package-macos.yml` | `macos-26-intel` (best-effort) | `auto-crop-macos-x86_64` |
| Linux x86_64 | `package-linux.yml` | `ubuntu-22.04` (glibc 2.35) | `auto-crop-linux-x86_64` |

Next to the files a release carries `SHA256SUMS` (one file for all of them) and `THIRD_PARTY_NOTICES.md`.

The one file has three faces, chosen by its arguments (`entry()` in `crates/shell/src/lib.rs`):

- **no arguments**: the desktop app (`auto-crop gui` does the same);
- **`--decode-worker ...`**: the sandboxed decode worker. The app starts **its own executable** with this flag (ADR-0013); users never type it. The worker is the code of `crates/worker` (a library; the `auto-crop-worker` binary is a thin wrapper used by tests and development builds);
- **anything else**: the command-line tool of `crates/cli` (`auto-crop process ...`, `auto-crop doctor`, `auto-crop --help`; see [cli.md](cli.md)).

**Windows console note.** `auto-crop.exe` is a GUI-subsystem program (no console window when you double-click it). When it is started from a console with arguments it attaches to that console and prints there, but `cmd` does not wait for a GUI program: in a script use `start /wait auto-crop.exe process ...` (cmd) or `& .\auto-crop.exe process ... | Out-Host` (PowerShell), and the exit code is then available as usual.

## How the decoders are in the file

libheif, libde265 (HEVC) and dav1d (AV1) are built from the hash-checked, pinned sources of `native-deps.toml` as **static archives** (`cargo xtask build-native --static`, into `target/native/prefix-static`), with libde265 built into libheif (no plugin) and no encoder, then linked into the executable (`AUTOCROP_NATIVE_PREFIX=<prefix-static> AUTOCROP_HEIF_STATIC=1`, `crates/codecs/build.rs`). `cargo xtask check-native --binary <file>` fails the build when the file contains an x265, x264 or AV1-encoder symbol or imports a heif, dav1d or de265 library. On Windows the Visual C++ runtime is linked in as well: a static build compiles the three libraries with the static runtime (`/MT`), Tauri's static VC runtime setting covers the rest, and the same check fails on an imported Visual C++ runtime DLL such as `msvcp140.dll` or `vcruntime140.dll` ([runtimes](#not-verified-known-limits)). Only the system's own libraries stay dynamic: system DLLs, the Universal C Runtime among them, on Windows, libSystem and the WebKit framework on macOS, glibc, libstdc++, WebKitGTK and GTK on Linux.

**LGPL.** libheif and libde265 are LGPL-3.0-or-later. Linking them statically replaces the "separate, replaceable shared library" form of B12; the recipient's right to relink is met by the public source: the exact versions and hashes are in `native-deps.toml`, `cargo xtask build-native --static` rebuilds the archives and `cargo build --release -p auto-crop-shell --features gui,custom-protocol,heif` with the two environment variables above rebuilds the file. The licence texts are in `THIRD_PARTY_NOTICES.md` and in the repository.

## Building it

These steps passed on the owner's Windows 11 PC on 2026-12-01 (B24). That PC is a developer machine, not the clean runner the workflow used, so the result says nothing about what a fresh Windows install is missing.

Needed: Visual Studio 2022 with the C++ tools, CMake, Ninja, Meson, NASM (these four build the decoders), Rust (`rust-toolchain.toml`), Node and `cargo-about`. Versions used: Visual C++ 19.44, CMake 4.4.4, Ninja 1.13.2, Meson 1.12.1, NASM 3.02, Node 26. `cargo xtask doctor` reports which build tools are missing. An ordinary PowerShell was enough: Meson found the compiler by itself.

Ninja and Meson were installed with `python -m pip install --user meson==1.12.1 ninja==1.13.2` and NASM with `winget install --id NASM.NASM -e`. Neither folder is put on `PATH` by those commands, so first add them for the current PowerShell window (the Python version is part of the first path):

```powershell
$env:PATH = "$env:APPDATA\Python\Python314\Scripts;$env:LOCALAPPDATA\bin\NASM;$env:PATH"
```

Then, from the repository root (the library step took about 11 minutes and the release build about 9):

```powershell
cargo xtask build-native --static
```

After changing compiler or build settings, delete `target\native\prefix-static` and the `build-static` folders under `target\native` before that step: the build tools can keep earlier settings in an existing folder. The first build with the static runtime was made from empty folders.

```powershell
npm --prefix ui ci --ignore-scripts; npm --prefix ui run build
```

```powershell
$env:AUTOCROP_NATIVE_PREFIX = "$PWD\target\native\prefix-static"; $env:AUTOCROP_HEIF_STATIC = "1"
```

```powershell
cargo build --release -p auto-crop-shell --features gui,custom-protocol,heif
```

```powershell
cargo xtask check-native --binary target/release/AutoCrop.exe
```

```powershell
cargo about generate about.hbs --manifest-path crates/shell/Cargo.toml --features gui,heif -o THIRD_PARTY_NOTICES.md
```

The build writes `target\release\AutoCrop.exe`; releases call it `auto-crop.exe`.

**Before publishing**, assemble the release files and test the executable on its own. A window appears for ten seconds; leave it alone, because the test fails if the app exits early:

```powershell
pwsh -NoProfile -File packaging\package-windows.ps1
```

It checks that the file holds no test-only hooks, runs `check-native --binary` on it (no forbidden symbols, no decoder or Visual C++ runtime DLL imported), writes `auto-crop.exe`, `THIRD_PARTY_NOTICES.md` and `SHA256SUMS` (LF line ends) to `target\package-local\<time>\dist` and runs the smoke test described below. In the first session the app stayed up in five of six starts; in one it exited with code 0 inside ten seconds. The cause was not found (a closed window would look like that), and the following starts passed.

On macOS and Linux (frozen, B23) the needs were `brew install cmake meson ninja` (plus `nasm` on Intel) with `MACOSX_DEPLOYMENT_TARGET=12.0`, and on Ubuntu 22.04 `nasm meson ninja-build cmake pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`.

## What the smoke tests prove

`packaging/smoke-single.sh` (macOS and Linux; `packaging/package-windows.ps1` has the same steps for Windows) copies the file **alone** into an empty folder, after the native build tree has been moved away and the library search variables cleared, and runs it:

1. `--version` and `doctor` start, and doctor reports libheif (linked in) with HEVC and AV1 found.
2. The `worker:` line of doctor names the executable itself; the `sandbox:` line is the level the worker reported from inside it, never `none`; from inside the worker its file access and process creation are denied.
3. `--decode-worker --version` says `escape-tests=off`, and the file contains none of the test-hook strings.
4. A committed AVIF (48x32) and the HEIC of the pinned libheif archive (451x461) decode, forced through the worker (`AUTOCROP_DECODE=worker` never falls back) and in the default mode (which must not say `Sandbox level: none`).

On top of that: `check-native --binary` (no forbidden symbols, no decoder library imported), the size and SHA-256 of what is uploaded, `codesign --verify` on macOS, and the app is started for ten seconds (macOS with `screencapture`, Linux under Xvfb with a window list and a screenshot, Windows with a process check). That last check is informational: nobody drives the window.

## Opening an unsigned file

- **Windows**: SmartScreen may warn about an unrecognised app; choose "More info" then "Run anyway".
- **macOS**: Gatekeeper blocks an unsigned download. Clear the quarantine flag once and make it executable: `xattr -d com.apple.quarantine auto-crop-macos-arm64 && chmod +x auto-crop-macos-arm64`, then run it (`./auto-crop-macos-arm64`). It is a bare executable, not an app bundle: it has no Dock icon of its own until the window opens, and double-clicking it in Finder opens it in Terminal.
- **Linux**: `chmod +x auto-crop-linux-x86_64`. WebKitGTK 4.1 and GTK 3 must be installed (`libwebkit2gtk-4.1-0 libgtk-3-0` on Debian and Ubuntu 22.04 or later, `webkit2gtk4.1 gtk3` on Fedora, `webkit2gtk-4.1 gtk3` on Arch).

## Not verified, known limits

- **Windows runtimes.** From 0.0.8 on, the executable imports no Visual C++ runtime DLL (checked with `check-native --binary` and with `dumpbin /dependents`), so it needs no Visual C++ Redistributable. **0.0.7 and earlier do**: it imports `msvcp140.dll`, which comes with Visual Studio or the "Microsoft Visual C++ Redistributable (x64)", not with Windows. The smoke tests cannot show such a need (a build machine has the runtime installed); only the import check can. What the file still takes from the system is Windows DLLs, the Universal C Runtime among them (`api-ms-win-crt-*`, part of Windows 10 and 11), and the WebView2 runtime for the window. **It has not been tried on a clean PC.** The price: a fix to the Visual C++ runtime reaches users only through a new release, so update Visual Studio before building one.
- Everything up to 0.0.7 ran on GitHub-hosted runners (apart from a run of the released `auto-crop.exe` on the owner's PC); no real Mac or Linux hardware, no real touch input, no screen reader.
- Unsigned and not notarised; macOS and Linux have no `.app`, `.dmg`, AppImage, `.deb` or desktop entry any more (a desktop entry and file associations are a follow-up).
- On Windows the AppContainer worker is started from a **staged copy of the executable** (`%LOCALAPPDATA%\AutoCrop\worker-stage\<fingerprint>`, one copy per build, older ones removed), because an AppContainer cannot read the folder the file sits in.
- The worker is the whole application image (WebView and GUI code included, unused in that mode); on Linux the address-space limit of the worker has to cover the GTK and WebKit libraries the loader maps. If a platform shows that this does not work, the fix is a separate worker binary for that platform, not a change of the one-file promise.
- Linux: WebKitGTK is a host dependency. The plan's WebKitGTK caveats apply (blank window with some NVIDIA/Wayland combinations; `WEBKIT_DISABLE_DMABUF_RENDERER=1` or `GDK_BACKEND=x11` as workarounds). Touch input on Linux is best-effort (B8).
- The Intel macOS job is best-effort (`continue-on-error`); ONNX Runtime is not part of these builds.
- Still on the roadmap: updater, Homebrew cask, Flatpak, arm64 Linux, signed builds, the LGPL relink drill (M8.41).
