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

### Seen to fail now and then

Both are in the release-mode engine run. A rerun that passes does not explain them.

| Test | Seen |
|---|---|
| `group_faults::killing_the_process_at_every_step_never_leaves_a_partial_set` | Once on 2026-12-01: a temporary file was still there after recovery, for a kill at `TempWritten(2)` (the check for a partial set had passed). Then it passed in 5 more full release runs and 40 runs alone. **Probable cause, found on 2026-12-03:** another program (a virus scanner, an indexer) held the temp for longer than the 1.3 s of retries, and rollback then deleted the journal anyway, so nothing named the temp any more. The test `a_temp_that_cannot_be_removed_keeps_the_journal_until_a_later_recovery` holds a temp that way and reproduced exactly this; rollback now keeps the journal until the temp can be removed. Not proven to be what happened that one time (nothing recorded what held the file); if the test fails again, look at who held the file |
| `pdf_assembly::two_hundred_encoded_pages_assemble_flat_and_verify_within_the_bar` | Once on 2026-12-01: the structure check took 54.6 ms against a 50 ms bar |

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
| HEIC and AVIF with the real native libraries, the decode worker | `heif.yml`, `native.yml`, `worker.yml` | they use the shared library build, not tried here. With the static libraries built and the two variables of [packaging](../packaging.md) set, `cargo test -p auto-crop-codecs --features heif` passed on 2026-12-01 (205 tests, 1 ignored; the linker warns `LNK4098` because this test build mixes the two C runtimes) |
| libjpeg-turbo, output formats, oracle comparisons | `turbojpeg.yml`, `output-formats.yml`, `oracles.yml`, `ocr-oracle.yml` | extra tools (NASM, Tesseract, unpaper and others) |
| Instruction-count performance gate | `perf-gate.yml` | Valgrind is Linux only |
| Accuracy, parity, baselines, synthetic data | `accuracy-smoke.yml`, `eval-parity.yml`, `baselines.yml`, `synth.yml`, `nightly-metrics.yml` | Python environments; not tried |
| ONNX Runtime and inference | `standin.yml`, `inference.yml` | the pinned ONNX Runtime download returns 404 (since November 2026) |
| macOS and Linux (frozen, B23), arm64, devcontainer | the matrices, `package-*.yml`, `nightly.yml`, `sandbox.yml`, `devcontainer.yml` | needs those systems |
| Building and smoke-testing the release file | `package-windows.yml` | done locally: follow [packaging](../packaging.md) |
| Workflow lint | the `zizmor` job in `ci.yml` | only matters if workflows are enabled again |

The nightly accuracy numbers on the `metrics` branch are no longer updated.
