# CI policy guards

> **GitHub Actions is off (decision [B24](../plan/00-decision-log.md), 2026-11-30).** The workflows are disabled, so where this document says that something runs in CI or in a workflow, it no longer runs by itself. Run it by hand: see [local checks](../dev/local-checks.md). Results of past runs stay as records.

Roadmap: M1.72 (`cargo xtask ci-guards`), M1.73 (licence gates), M1.80 (workflow hardening), M1.36 (dataset-bytes guard), M1.32 (synthetic generator independence); extends M0.31 (`check-profiles` owns the `panic = "abort"` ban). Decisions: B2 (licences), B12 (no GPL encoders, sandboxed C parsers), B18 and C4 (offline, no telemetry). Code: `xtask/src/ci_guards/`.

`cargo xtask ci-guards` runs in the `repo checks` job of `ci.yml`; `cargo xtask ci-guards --selftest` runs next to it. A guard that is not proven red is not a guard, so every rule below has planted violations (the `CASES` tables in each module) that must be detected, plus controls that must pass. The same cases run under `cargo test -p xtask`.

## 1. `unsafe` placement

- `unsafe` code is allowed only inside a module **directory** named `ffi` or `simd` (`crates/<crate>/src/**/ffi/**`, `.../simd/**`). A file called `ffi.rs` does not count.
- Every `unsafe` block, `unsafe impl` and `unsafe extern` block carries a `// SAFETY:` comment directly above it (attributes in between are fine, a blank line is not) or on the same line. An `unsafe fn` or `unsafe trait` declaration may carry a `# Safety` doc section instead. An `unsafe fn` inside an `unsafe impl` is covered by the impl's comment.
- The lint escape hatch follows the same rule: `#[allow(unsafe_code)]` outside `ffi/` and `simd/`, or `unsafe_code = "allow"` in any manifest, fails. The workspace default stays `unsafe_code = "deny"`. The shipped crates `forbid` it, except three that hold an `ffi/` directory and therefore use `deny`: `sandbox` (`src/os/ffi/`, ADR-0013: Win32 process creation with an AppContainer, restricted token and job object, handle whitelists and file-mapping sections; `fork`-time descriptor set-up, `mmap` of the pixel arena, `setrlimit`, `prctl` and `_exit`; the Seatbelt `sandbox_init` call and a resident-size query on macOS; Landlock and seccomp go through the safe `landlock` and `seccompiler` crates and need no `unsafe`), `codecs` (`src/turbo/ffi/`, `src/heif/ffi/`: libjpeg-turbo and libheif) and `engine` (`src/ffi/`, M2.31 and M2.34: the Win32 `ReplaceFileW` swap and `GetDiskFreeSpaceExW` free-space query, two hand-declared `kernel32` functions with safe wrappers that `std` does not offer; the Unix side uses the safe `rustix` API). No new allow-list row was needed: the placement rule above is the policy, and these directories are inside it.
- Scanned: `crates/**`, `xtask/src/**`, `xtask/tests/**`. `crates/worker` has no `unsafe` at all (`[lints] workspace = true`). Not scanned: `spikes/` (throwaway code outside the workspace, never shipped) and third-party crates (cargo-deny and cargo-audit cover those).

### Allow-list (explicit, in `unsafe_guard::ALLOWED_FILES`)

| File | Why |
|---|---|
| `xtask/src/alloc_count.rs` | A counting `GlobalAlloc` that forwards to `System`; `hostile-run` uses it to measure how much heap a hostile file makes a decoder allocate, the same way on every OS (M1.69), and `cargo xtask perf memory` uses it for the per-stage peak heap of the pipeline skeleton (M1.60); the engine's own memory test uses the safe `peak_alloc` crate instead, so no second unsafe allocator wrapper exists. `GlobalAlloc` is an unsafe trait, so there is no safe version. `xtask` is a developer tool and is never shipped. Its `unsafe` still needs `// SAFETY:` comments. |

Anything else needs the owner's agreement and a new row here.

## 2. No network crates in shipped code

Two layers, both in `network_guard.rs`:

1. **Manifests.** No first-party manifest (`crates/*/Cargo.toml`, `[workspace.dependencies]`) may name a banned or restricted crate, in any dependency kind or target table, including through a `package = "..."` rename.
2. **The shipped dependency graph.** `cargo metadata` is resolved for `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` with all workspace features. From `auto-crop-cli` and `auto-crop-shell` only normal edges are followed (dev and build dependencies do not ship; proc-macro crates run at build time).
   - **Banned** anywhere in that closure, even through Tauri: HTTP clients and servers (`reqwest`, `hyper`, `h2`, `ureq`, `curl`, ...), TLS stacks (`rustls`, `openssl`, `native-tls`, `schannel`, ...), QUIC and WebSocket crates.
   - **Restricted**: `tokio`, `mio`, `socket2`, `http`, `soup3` and similar low-level crates. Allowed only when reachable solely through the GUI framework stack (`tauri*`, `wry`, `tao`, `rfd`, `webkit2gtk*`, ...), which needs them internally (Tauri's async runtime; `soup3` is WebKitGTK's own binding). First-party code may not use them.

Finding recorded when the guard was written (2026-10-02): with the `gui` feature, `tauri` brings `tokio`, `mio`, `socket2` and `http` on every desktop target, and `soup3` on Linux. They are in the framework allow-list above. Tauri's `reqwest` dependency is gated to Android and iOS and is absent from every desktop target, which is why only desktop triples are resolved. This guard bounds the dependency graph; B18's behavioural promise (no network calls without opt-in) is a separate runtime matter (Tauri capabilities and the CSP).

## 3. Workflow policy

A line-based backstop in `workflow_guard.rs`; `zizmor` (the `workflow lint` job, version pinned, online audits on) stays the deep audit.

- Every `uses:` is pinned to a full 40-hex commit SHA; every container image to an `@sha256:` digest.
- A top-level `permissions:` block exists and is read-only; write scopes go on the job that needs them; no `write-all`.
- No `pull_request_target` and no `workflow_run` trigger.
- A `pull_request` trigger has no `paths:` or `paths-ignore:` filter. A required check skipped by a path filter never reports, and a docs-only pull request would wait forever. The filter is a step inside the job (see `accuracy-smoke.yml`, `devcontainer.yml`).
- No tag trigger, no `release` trigger, no `release*.yml` and no publishing step (`cargo publish`, `gh release create`, release-plz) until the release milestone (M2.78): pre-1.0 a test tag creates nothing. The explicit allow-list is `workflow_guard::RELEASE_ALLOWED` (empty).
- `ci.yml` cancels superseded runs on pull requests only, so every push to `main` keeps its own result.

## 4. Licence gates (M1.73)

`cargo deny check` (licences, bans, sources, advisories) runs in `ci.yml`. `cargo xtask deny-selftest` plants one fixture crate for **every entry of the `[bans] deny` list in `deny.toml`** (so a ban added later is tested automatically), plus the AGPL, GPL and non-commercial licence fixtures, and a clean control. Each must fail for the right reason. Confirmed bans: `dssim-core`, `heic`, `heic-decoder`, `jpegxl-rs`, `jpegxl-sys`, `x264`, `x265` (and their `-sys` crates), `opencv`, `purecv`, `birdcage`.

## 5. No dataset bytes in the repository (M1.36, B21)

`corpus_guard.rs` runs over the tracked files (`git ls-files`). Public corpora are fetched into a cache outside the checkout ([corpora guide](../testing/corpora.md)); this guard makes a commit that contains one fail CI.

- **Never tracked, anywhere:** archives, columnar data and video (`zip tar tgz gz xz bz2 zst 7z rar parquet h5 npz avi mp4 mov mkv ...`).
- **Scans and RAW photos** (`tif tiff heic heif dng cr2 nef arw ...`): only inside a fixtures directory (`crates/*/tests/fixtures/`, `crates/*/fixtures/`, `xtask/fixtures/`, `xtask/tests/fixtures/`), at most 5 MiB each (the plan allows small self-made HEIC and TIFF fixtures).
- **Ordinary images** (`png jpg jpeg webp bmp gif avif jxl`): fixtures directories, or `crates/shell/icons/`, `spikes/gui-tauri/icons/`, `ui/`, `docs/`, `packaging/`.
- **No tracked file over 5 MiB**, whatever it is called.
- **No tracked file inside a directory called** `corpus-cache`, `corpus_cache`, `corpora`, `datasets`, `dataset` or `golden`.
- **`.gitignore` must keep** `/corpus-cache/`, `/corpora/`, `/datasets/` and `/golden/` (a unit test also asks the version control tool itself whether it ignores them).
- Exceptions: `corpus_guard::ALLOWED_FILES`, empty today; an entry needs a row here and the owner's agreement.

The planted cases (`corpus_guard::cases()`: a SmartDoc tarball, a CORD parquet, a MIDV TIFF, a RAW photo, an oversized fixture, a cache directory, controls for icons and small fixtures) run in `cargo xtask ci-guards --selftest` and under `cargo test -p xtask`.

### What xtask may use for the network

`xtask` is a developer tool and is never shipped, so the shipped-crate ban of section 2 does not apply to it, but it still carries **no HTTP or TLS crate**: `fetch-corpus` and `build-native` shell out to the system `curl` as a separate program. `fetch-corpus` runs it with `--proto` pinned to the URL's scheme (https, ftp, or http for a loopback host only, which is how the tests serve fixtures), `--proto-redir =https` (a redirect may only lead to https), `--max-filesize` set to the pinned size and `--fail`, and it never moves a download into the cache until the SHA-256 and size match the lock. Adding an HTTP crate to xtask needs the owner's agreement and a row here.

**The labeller's local server (`cargo xtask label`, 2026-10-04)** is not an HTTP crate: it is about 250 lines over `std::net::TcpListener`, bound to `127.0.0.1` only, with a per-run token, Host and Origin checks and no outbound connection (`xtask/src/label/http.rs`). New xtask dependencies for it and for the golden tooling, with the reason: `getrandom` 0.3 (the OS entropy source for the token; already in the lock, MIT OR Apache-2.0, no network) and `auto-crop-imgproc` (previews and the optional detector suggestion; already in the graph through `engine`). `tempfile` was already a dev-dependency and `auto-crop-eval` now has it as one too. The test `golden_set::evalrun::tests::no_network_crate_is_linked_into_the_harness_or_xtask` runs the banned-crate check of section 2 over the dependency closure of `auto-crop-eval` and `xtask`, so a future HTTP crate in either fails `cargo test`.

## 6. The synthetic generator shares no code with the app (M1.32)

`synth_guard.rs` scans every `*.py` under `tools/synth` (not `__pycache__` or a virtual environment). The generator exists to produce ground truth that cannot share a failure mode with the warp, detector or codecs it checks, so it may not depend on them. The application is Rust, so a Python tool can only reach it by importing a built extension, running cargo or its binaries, or reading its sources:

- an `import` or `from ... import` of `auto_crop`, `autocrop`, `imgproc` or `auto_crop_eval` fails;
- a single-line string literal containing `cargo`, `auto-crop`, `auto_crop`, `crates/`, `target/release` or `target/debug` fails.

Comments and triple-quoted strings are prose (a docstring may say what the tool does not do) and are not scanned. The planted cases (`synth_guard::cases()`: an import, a from-import, an indented import, a subprocess call to cargo, a path into `crates/`, the harness binary path, controls for numpy, docstrings and comments) run in `cargo xtask ci-guards --selftest` and under `cargo test -p xtask`. `tools/synth/tests/test_independence.py` is the Python-side twin: it checks the AST of the whole tool (only vetted modules imported, Augraphy only in `degrade.py`, no AlbumentationsX in the lock).

| Allow-listed file | Why |
|---|---|
| `tools/synth/tests/test_independence.py` | carries the forbidden patterns as data for its own checks |

## 7. Inference runtimes (M1.55, ADR-0007)

`inference_guard.rs` checks the manifests, because `ort` brings its network machinery (`ureq`, TLS) only as a *build* dependency of `ort-sys` behind `download-binaries` and `tls-*`, which section 2 does not follow, and those features also mean "link an unpinned runtime downloaded at build time" (hash policy D4):

- `ort` is pinned exactly (`=`), has `default-features = false`, enables `load-dynamic` and no feature outside `std`, `load-dynamic`, `tracing`, `ndarray`, `api-*` (no download, no `copy-dylibs`, no TLS, no GPU provider: those need their own ADR);
- `ort-sys` is never named directly, `tract-*` is never named (ADR-0007 rejected it);
- only `crates/infer` may name `ort`, `rten` or `rten-tensor`; `cargo xtask check-deps` enforces the same on the resolved graph, and only `auto-crop-engine` may use `imageproc`.

Thirteen planted cases (a control with the real spec, default features, a bare version string, `download-binaries`, `tls-native`, `cuda`, no `load-dynamic`, an unpinned version, a renamed package, `ort` and `rten` in another crate, `ort-sys`, `tract`) run in `cargo xtask ci-guards --selftest` and under `cargo test -p xtask`.

**Outcome recorded 2026-10-05:** with `ort =2.0.0-rc.13` (`std`, `load-dynamic`), `rten =0.26.0` (`onnx_format`) and `imageproc =0.27.0` (MIT, `default-features = false`, `rayon`; its tree adds `nalgebra`, `rand` 0.10 and `num` crates, all inside the allow-list) in the workspace, the network guard (all workspace features, three desktop triples), `cargo deny check` (licences, bans, sources, advisories), `licenses --check` and `cargo about` all pass; no HTTP, TLS or socket crate is in the graph.
