// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! Opt-in crash reports (decision B26). Off by default. When the user turns them on:
//!
//! * a crash is caught (a Rust panic on any thread, a native crash of the app, a crash of a
//!   sandboxed decode worker, an uncaught error in the app's window), turned into a small report
//!   with no names, files, folders, addresses or ids ([`report`]), and saved to
//!   `<data dir>/crash-reports/<id>.json`. Nothing else happens at crash time;
//! * at the next start of the app, a background thread sends the waiting reports to
//!   `https://crashes.bashfulbuck.dev/v1/crashes`, one request each ([`store::send_waiting`]);
//! * only release builds send. A development build saves but never sends, unless
//!   `AUTO_CROP_CRASH_CHECK=1` points it at the server's `/check` address, which stores nothing.
//!
//! Turning the setting off deletes the waiting reports. No other code of the app touches the
//! network (B18, B26; `cargo xtask ci-guards` checks it).

pub mod report;
pub mod store;

mod ffi;

pub use report::{APP_ID, Crash, Frame, Report, System};

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The crash server (B26).
pub const HOST: &str = "crashes.bashfulbuck.dev";
pub const PATH: &str = "/v1/crashes";
/// Takes the same report, stores nothing, emails nobody, and answers with what would be stored.
pub const CHECK_PATH: &str = "/v1/crashes/check";

/// `AUTO_CROP_CRASH_CHECK=1`: send to [`CHECK_PATH`] instead, from any build, and write each answer
/// to `crash-reports/check-answers.log`. For testing.
pub const CHECK_ENV: &str = "AUTO_CROP_CRASH_CHECK";
/// `AUTO_CROP_TEST_CRASH=<place>`: crash on purpose, to test the handlers (development builds only;
/// see [`test_crash_requested`]).
pub const TEST_CRASH_ENV: &str = "AUTO_CROP_TEST_CRASH";

/// Reports of errors in the app's window kept per run: an error in a loop must not fill the list.
const MAX_UI_REPORTS: usize = 3;

struct State {
    dir: PathBuf,
    started: Instant,
    sys: OnceLock<System>,
}

static STATE: OnceLock<State> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static DOING: Mutex<VecDeque<&'static str>> = Mutex::new(VecDeque::new());
static UI_REPORTS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static IN_HANDLER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The folder of waiting reports under the app's data folder.
pub fn reports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("crash-reports")
}

/// Installs the handlers once per process (the app and the command-line tool; never the decode
/// worker, which cannot write files). `enabled` is the user's setting. Handlers stay installed when
/// the setting is off: they then save nothing.
pub fn install(dir: PathBuf, enabled: bool) {
    if STATE
        .set(State {
            dir,
            started: Instant::now(),
            sys: OnceLock::new(),
        })
        .is_err()
    {
        set_enabled(enabled);
        return;
    }
    ENABLED.store(enabled, Ordering::SeqCst);
    // The system facts are read now, off the start-up path, so a native crash handler never has to.
    let _ = std::thread::Builder::new()
        .name("crash-sysinfo".into())
        .spawn(system);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        on_panic(info);
    }));
    ffi::install_native_handler();
}

/// The user's setting changed. Off deletes the waiting reports.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
    if !on && let Some(s) = STATE.get() {
        store::clear(&s.dir);
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst) && STATE.get().is_some()
}

/// Records what the app is doing now: a fixed word from the code (a-z, 0-9, `_`, `.`, at most 40).
/// The last 16 go into a report, oldest first.
pub fn doing(word: &'static str) {
    debug_assert!(report::is_word(word), "not a doing word: {word}");
    if let Ok(mut d) = DOING.lock() {
        if d.back() == Some(&word) {
            return;
        }
        if d.len() == report::MAX_DOING {
            d.pop_front();
        }
        d.push_back(word);
    }
}

fn doing_now() -> Vec<&'static str> {
    // `try_lock`: a crash handler must never wait on a lock the crashed thread may hold.
    DOING
        .try_lock()
        .map(|d| d.iter().copied().collect())
        .unwrap_or_default()
}

fn ran() -> Option<u64> {
    STATE.get().map(|s| s.started.elapsed().as_secs())
}

/// This process's system facts (cached).
pub fn system() -> System {
    let fill = || System {
        gpu: ffi::gpu_name(),
        ..basic_system()
    };
    match STATE.get() {
        Some(s) => s.sys.get_or_init(fill).clone(),
        None => fill(),
    }
}

/// What is known without the graphics card: the version and architecture are constants, the
/// Windows version is one registry read. Used by the native handler when the crash came before the
/// background read finished (a crash during start-up).
fn basic_system() -> System {
    System {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: ffi::os_name(),
        arch: match std::env::consts::ARCH {
            "x86_64" => "x64".to_owned(),
            "aarch64" => "arm64".to_owned(),
            a => a.to_owned(),
        },
        gpu: None,
    }
}

fn random_id() -> [u8; 16] {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // No OS random source: still unique enough per crash, and still no id of the user.
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        b.copy_from_slice(&t.to_le_bytes());
    }
    b
}

/// Builds and saves one report if the setting is on. Never panics (a panic inside a panic hook
/// aborts the process).
fn save(crash: Crash, sys: Option<System>) {
    if !enabled() {
        return;
    }
    let Some(state) = STATE.get() else { return };
    let sys = sys.unwrap_or_else(|| state.sys.get().cloned().unwrap_or_else(basic_system));
    let r = Report::build(random_id(), &sys, crash);
    let _ = store::save(&state.dir, &r);
}

fn on_panic(info: &std::panic::PanicHookInfo<'_>) {
    if !enabled() || IN_HANDLER.with(|f| f.replace(true)) {
        return;
    }
    let mut frames = Vec::new();
    if let Some(l) = info.location() {
        frames.push(Frame::Code {
            function: "panic".into(),
            file: Some(l.file().to_owned()),
            line: Some(l.line()),
        });
    }
    frames.extend(ffi::stack_here());
    // Fixed text only: `panic!("literal")`, `unwrap()` on `None` and the like carry a `&'static
    // str`; a message with anything filled in is a `String` and is left out.
    let message = info.payload().downcast_ref::<&'static str>().copied();
    save(
        Crash {
            kind: "rust",
            // A panic on the main thread ends the process; on any other it ends that thread only.
            fatal: std::thread::current().name() == Some("main"),
            what: "panic".into(),
            message,
            ran: ran(),
            doing: doing_now(),
            frames,
        },
        Some(system()),
    );
    IN_HANDLER.with(|f| f.set(false));
}

/// Called by the native handler (`ffi`): the system stopped the app.
pub(crate) fn on_native(code: u32, frames: Vec<Frame>) {
    save(
        Crash {
            kind: "native",
            fatal: true,
            what: report::code_name(code),
            message: None,
            ran: ran(),
            doing: doing_now(),
            frames,
        },
        None,
    );
}

/// A sandboxed decode worker ended by itself in a way that is a crash: exit code 101 (a Rust panic
/// outside the decoder's own guard) or a system code (0xC0000005 and the like). Only the panic's
/// location is taken from its error output. The app keeps running.
pub fn worker_crashed(code: Option<i64>, stderr: &str) {
    let Some(code) = code else { return };
    let crash = if code == 101 {
        let frames = report::panic_location(stderr)
            .map(|(file, line)| Frame::Code {
                function: "panic".into(),
                file: Some(file),
                line: Some(line),
            })
            .into_iter()
            .collect();
        Crash {
            kind: "rust",
            fatal: false,
            what: "panic".into(),
            message: None,
            ran: ran(),
            doing: with(doing_now(), "worker"),
            frames,
        }
    } else if let Ok(c) = u32::try_from(code)
        && c >= 0xC000_0000
    {
        Crash {
            kind: "native",
            fatal: false,
            what: report::code_name(c),
            message: None,
            ran: ran(),
            doing: with(doing_now(), "worker"),
            frames: Vec::new(),
        }
    } else {
        return;
    };
    save(crash, Some(system()));
}

fn with(mut v: Vec<&'static str>, w: &'static str) -> Vec<&'static str> {
    v.push(w);
    v
}

/// An uncaught error or rejected promise in the app's window. `name` is the error's class
/// (`TypeError`); `stack` is `Error.stack`, of which only the frames in the app's own pages are kept
/// (never the message). The app keeps running.
pub fn ui_error(name: &str, stack: &str) {
    if !enabled() || UI_REPORTS.fetch_add(1, Ordering::SeqCst) >= MAX_UI_REPORTS {
        return;
    }
    let what: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(60)
        .collect();
    save(
        Crash {
            kind: "javascript",
            fatal: false,
            what: if what.is_empty() {
                "Error".into()
            } else {
                what
            },
            message: None,
            ran: ran(),
            doing: doing_now(),
            frames: report::js_frames(stack),
        },
        Some(system()),
    );
}

fn check_mode() -> bool {
    std::env::var_os(CHECK_ENV).is_some_and(|v| v == "1")
}

/// Only release builds send; a development build only with [`CHECK_ENV`] (which stores nothing).
pub fn sending_allowed() -> bool {
    !cfg!(debug_assertions) || check_mode()
}

/// Sends the waiting reports on a background thread, a few seconds after start-up, if the setting
/// is on and this build may send. Returns at once.
pub fn send_waiting_in_background() {
    if !enabled() || !sending_allowed() {
        return;
    }
    let Some(state) = STATE.get() else { return };
    let dir = state.dir.clone();
    let check = check_mode();
    let _ = std::thread::Builder::new()
        .name("crash-reports".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(if check { 1 } else { 5 }));
            let path = if check { CHECK_PATH } else { PATH };
            store::send_waiting(&dir, &mut |body| {
                if !enabled() {
                    return None;
                }
                let r = ffi::post(HOST, path, body);
                if check {
                    log_answer(&dir, body, r.as_ref());
                }
                r.map(|(status, _)| status)
            });
        });
}

fn log_answer(dir: &Path, sent: &[u8], r: Option<&(u16, Vec<u8>)>) {
    use std::io::Write;
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("check-answers.log"))
    else {
        return;
    };
    let _ = writeln!(f, "SENT {}", String::from_utf8_lossy(sent));
    match r {
        Some((s, body)) => {
            let _ = writeln!(f, "ANSWER {s} {}", String::from_utf8_lossy(body));
        }
        None => {
            let _ = writeln!(f, "ANSWER none");
        }
    }
}

/// `AUTO_CROP_TEST_CRASH=<place>` asks for a crash at `place`. Development builds only: a release
/// build has no test hooks (`packaging/package-windows.ps1` checks the executable).
pub fn test_crash_requested(place: &str) -> bool {
    cfg!(debug_assertions) && std::env::var(TEST_CRASH_ENV).is_ok_and(|v| v == place)
}

/// Crashes this process the way faulty native code does (a write to address 0), for testing
/// the native handler.
pub fn crash_natively_now() -> ! {
    ffi::crash_natively_now()
}
