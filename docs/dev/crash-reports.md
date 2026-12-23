<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<!-- SPDX-FileCopyrightText: 2026 Auto Crop contributors -->

# Crash reports (B26)

Opt-in, off by default (decision B26; user text in [docs/privacy.md](../privacy.md)). The code is
`crates/crash` (UI-agnostic; the only network code of the app). The server is
`https://crashes.bashfulbuck.dev`; the app id there is `autocrop` (never change it).

## What is caught

| Where | How | `kind` / `what` | `fatal` |
|---|---|---|---|
| A Rust panic in the app, any thread | panic hook (`install`) | `rust` / `panic` | main thread: true; other threads: false |
| A Rust panic in a command-line run | the same hook, installed by `cli_crash_handlers` (`crates/shell/src/lib.rs`) | `rust` / `panic` | as above |
| A native crash of the app (access violation, a C++ exception that nobody catches, a stack overflow) | `SetUnhandledExceptionFilter` (`ffi/windows.rs`), then the previous filter and WER as before | `native` / `0xc0000005` etc. | true |
| A sandboxed decode worker that crashes (libheif, libde265, dav1d, a panic outside the decoder guard) | the parent, from the worker's exit code (`classify_crash` in `crates/sandbox/src/pool.rs`); a kill by the pool (deadline, cancel) or a limit is not a crash | `native` / the code, or `rust` / `panic` (exit 101, with the panic location from its stderr) | false |
| An uncaught error or rejected promise in the window | `ui/src/lib/crash.ts` (installed before the app mounts), then the `report_ui_error` command; only `Error` objects, at most 3 per run | `javascript` / the error class | false |

Not caught: `std::process::abort` and `__fastfail` (they skip every handler; a double panic is one);
a crash inside the handler itself; a WebView2 process crash (another process). The decode worker
installs no handler (it cannot write files); the parent reports it.

## Reports

- Built and checked in `report.rs`: every limit of the server's schema 1 (32 KB, 64 frames, 16
  `doing` words, field lengths, characters), and the privacy rules: a file path is kept only as
  `autocrop/<path in the repo>`, `cargo/registry/<crate-version>/...`, `cargo/git/...` or
  `rust/library/...`, anything else (a folder on the user's PC) is dropped; a module is its file
  name only; a panic message only when it is a `&'static str` (fixed text), never a formatted one;
  JavaScript messages are never sent, only frames in the app's own pages.
- Saved in `<data dir>/crash-reports/<id>.json` (`store.rs`), at most 10 (the oldest go first).
  Turning the setting off deletes them (`set_settings` in the shell calls `set_enabled(false)`).
- Sent by `send_waiting_in_background` at the start of the app (not of a CLI run), 5 seconds in,
  on its own thread, one request each, oldest first: 200 or 201 deletes the file; any other 4xx
  but 429 deletes it unsent; 429, 5xx or no answer keeps it and stops until the next start.
- `doing` words come from `auto_crop_crash::doing("...")` in the shell's commands (`startup`,
  `open`, `samples`, `save`, `restore`, `backups`, `redetect`, `convert.open`, `convert`, `pdf`;
  `cli` for a command-line run; `worker` is added to a worker's report).

## Only release builds send

`sending_allowed()` is false in a development build (`debug_assertions`), unless
`AUTO_CROP_CRASH_CHECK=1` is set. That variable works in every build: it sends to
`/v1/crashes/check` instead (stores nothing, emails nobody) and appends what was sent and the
answer to `crash-reports/check-answers.log`.

## Testing

- `cargo test -p auto-crop-crash`: the report builder, limits and privacy rules (`report.rs`), the
  waiting list and the answers (`store.rs`, with a fake transport), and the handlers in a real
  process (`tests/handlers.rs`). No network.
- Real crashes, development build only (`AUTO_CROP_TEST_CRASH`; a release build has no test hooks,
  `packaging/package-windows.ps1` checks): `panic` (main thread), `thread`, `native` (a write to
  address 0), `ui` (the window throws after 2 s), `cli` (a command-line run, e.g. `auto-crop
  --version`), `worker-native` (the worker crashes while decoding a HEIC or AVIF). Turn crash
  reports on in Settings (or put `crash_reports = true` in `settings.toml` under
  `AUTO_CROP_HOME`), crash, then start again with `AUTO_CROP_CRASH_CHECK=1` and read
  `check-answers.log`: each report should come back as `"kept"`, with nothing private in it.

## Reading a report

Rust frames after the first one, and native frames, are `module` + `offset` (the app ships without
its PDB). `packaging/package-windows.ps1` keeps `symbols/<version>/AutoCrop.pdb` and the matching
`auto-crop.exe` (ignored by Git, never shipped; back the folder up). Look an offset up with
`llvm-symbolizer`, giving it the image base (`0x140000000` for a 64-bit exe) plus the offset in
hex; offset 4660 is `0x1234`. Offsets of callers are already one byte back inside the call.

```powershell
llvm-symbolizer --obj=symbols\0.0.11\auto-crop.exe 0x140001234
```

The first frame of a panic already has its file and line. Window errors come from the unminified
bundle (`ui/vite.config.ts`: `minify: false`), so their function names and lines are readable as
they are.
