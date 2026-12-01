# Local checks

The project does not use GitHub Actions (decision [B24](../plan/00-decision-log.md), 2026-11-30), so **nothing checks a commit unless you do**. Run these before you push or open a pull request, and say which ones you ran, on which operating system, and which you could not run. The commands come from the disabled `ci.yml`.

On 2026-12-01 every command in the first two sections passed on the owner's Windows 11 PC, taking about 34 minutes in total with part of the build already cached (the workspace tests alone took 13). That is one machine: it is no evidence for macOS or Linux.

Needed beside Rust (`rust-toolchain.toml`) and Git: `cargo-nextest`, `cargo-deny` and `cargo-about`, and for the second section Node.js and the UI packages (`npm --prefix ui ci --ignore-scripts`). Run everything from the repository root; stop at the first failure.

## Every change

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo nextest run -p auto-crop-engine --release
```

The second test run checks that `panic = "unwind"` holds in release builds. The workspace tests include the replay of the committed fuzzing crashes.

```powershell
cargo xtask check-deps
cargo xtask check-profiles
cargo xtask check-identity
cargo xtask provenance
cargo xtask ci-guards
cargo xtask ci-guards --selftest
cargo xtask roadmap-check --baseline origin/main
cargo xtask check-dco origin/main..HEAD
```

The last two compare with `origin/main`, so run them after committing and before pushing.

```powershell
cargo deny check
cargo xtask deny-selftest
cargo xtask licenses --check
cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md
```

## Desktop app and UI

For a change under `ui/` or `crates/shell/`, or in anything the shell uses. Build the UI first: the shell embeds `ui/dist`.

```powershell
npm --prefix ui run build
npm --prefix ui test
npm --prefix ui run check
cargo clippy -p auto-crop-shell --features gui,custom-protocol --all-targets -- -D warnings
cargo test -p auto-crop-shell --features gui,custom-protocol
```

The workflow used Node 22; the run above used Node 26.

## Now and then

These ran on a schedule. Nobody is reminded now, so run them **before every release**, and every week or so while work is going on (B12 asks for libheif security releases to be picked up within days).

| Check | Command |
|---|---|
| Known vulnerabilities in Rust crates | `cargo deny check advisories` (also part of `cargo deny check`). The workflow also ran `cargo audit`, which needs `cargo-audit` |
| Newer releases of the pinned native libraries | `cargo xtask native-watch`. It prints `STALE` lines and no longer opens issues. It ran on 2026-12-01; it cannot read `microsoft/onnxruntime`, which returns 404 |
| Licence headers | `pipx run "reuse[charset-normalizer]==6.2.0" lint` (needs `pipx`) |
| Fuzzing | See [fuzzing](../testing/fuzzing.md). On Windows only the mutation loop without coverage feedback works; coverage-guided fuzzing needs Linux |

`cargo audit`, the licence header lint and fuzzing were **not** run on 2026-12-01 (`cargo-audit` and `pipx` were not installed).

## Not covered by the commands above

The other workflows have no equivalent in this list. When a change touches one of these areas, read the workflow file in `.github/workflows/` for what it did, run what your machine can, and say what you did not run.

| Area | Workflow files | What stands in the way on the owner's PC |
|---|---|---|
| HEIC and AVIF with the real native libraries, the decode worker | `heif.yml`, `native.yml`, `worker.yml` | they use the shared library build; only the static release build has been tried here (see [packaging](../packaging.md)) |
| libjpeg-turbo, output formats, oracle comparisons | `turbojpeg.yml`, `output-formats.yml`, `oracles.yml`, `ocr-oracle.yml` | extra tools (NASM, Tesseract, unpaper and others) |
| Instruction-count performance gate | `perf-gate.yml` | Valgrind is Linux only |
| Accuracy, parity, baselines, synthetic data | `accuracy-smoke.yml`, `eval-parity.yml`, `baselines.yml`, `synth.yml`, `nightly-metrics.yml` | Python environments; not tried |
| ONNX Runtime and inference | `standin.yml`, `inference.yml` | the pinned ONNX Runtime download returns 404 (since November 2026) |
| macOS and Linux (frozen, B23), arm64, devcontainer | the matrices, `package-*.yml`, `nightly.yml`, `sandbox.yml`, `devcontainer.yml` | needs those systems |
| Building and smoke-testing the release file | `package-windows.yml` | done locally: follow [packaging](../packaging.md) |
| Workflow lint | the `zizmor` job in `ci.yml` | only matters if workflows are enabled again |

The nightly accuracy numbers on the `metrics` branch are no longer updated.
