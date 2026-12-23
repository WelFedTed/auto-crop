// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! The report the crash server takes (`POST /v1/crashes`, schema 1), and the rules that keep it
//! small and private. Everything here is pure: no clock, no OS calls, no network, so the tests can
//! build reports from fixed facts.

use serde::{Deserialize, Serialize};

/// This app's id on the crash server. Never change it: the server groups by it.
pub const APP_ID: &str = "autocrop";
/// The largest request the server takes.
pub const MAX_BYTES: usize = 32 * 1024;
/// Frames, `doing` words and field lengths the server accepts.
pub const MAX_FRAMES: usize = 64;
pub const MAX_DOING: usize = 16;
const MAX_WORD: usize = 40;
const MAX_WHAT: usize = 120;
const MAX_MESSAGE: usize = 300;
const MAX_OS: usize = 80;
const MAX_ARCH: usize = 20;
const MAX_GPU: usize = 160;
/// Not a server limit: keeps one long generic name from crowding out the other frames.
const MAX_FUNCTION: usize = 200;

/// One report, exactly as it is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    /// 32 lower-case hex digits, random per crash: sending twice counts once.
    pub id: String,
    pub app: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
    /// `rust`, `javascript` or `native` (the system stopped a process).
    pub kind: String,
    /// The app stopped.
    pub fatal: bool,
    /// `panic`, the error class, or the system's code such as `0xc0000005`.
    pub what: String,
    /// Only fixed text from the code; never text that had anything filled in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Whole seconds since the process started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<u64>,
    /// Fixed words from the code, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doing: Vec<String>,
    /// Innermost first.
    pub frames: Vec<Frame>,
}

/// One call-stack frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Frame {
    /// A function, with the file (`autocrop/...`, `cargo/...`, `rust/...`) and line when known.
    Code {
        function: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
    },
    /// An address in a program or library: its file name (no folder) and the address minus the
    /// module's load address. Look it up in the release's PDB (docs/dev/crash-reports.md).
    Module { module: String, offset: u64 },
}

/// The system the report comes from (filled once per process; see `sysinfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct System {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub gpu: Option<String>,
}

/// What a crash handler knows about one crash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crash {
    pub kind: &'static str,
    pub fatal: bool,
    pub what: String,
    pub message: Option<&'static str>,
    pub ran: Option<u64>,
    pub doing: Vec<&'static str>,
    pub frames: Vec<Frame>,
}

impl Report {
    /// Builds a report and applies every limit and privacy rule ([`Report::sanitised`]).
    pub fn build(id: [u8; 16], sys: &System, crash: Crash) -> Report {
        Report {
            schema: 1,
            id: hex(&id),
            app: APP_ID.to_owned(),
            version: sys.version.clone(),
            os: sys.os.clone(),
            arch: sys.arch.clone(),
            gpu: sys.gpu.clone(),
            kind: crash.kind.to_owned(),
            fatal: crash.fatal,
            what: crash.what,
            message: crash.message.map(str::to_owned),
            ran: crash.ran,
            doing: crash.doing.iter().map(|w| (*w).to_owned()).collect(),
            frames: crash.frames,
        }
        .sanitised()
    }

    /// The report with every limit applied: lengths, characters, frame and word counts, file paths
    /// that could name a folder on the user's PC dropped, and frames removed from the end until
    /// the JSON fits in [`MAX_BYTES`]. Also used on a saved report before it is sent.
    pub fn sanitised(mut self) -> Report {
        self.schema = 1;
        self.app = APP_ID.to_owned();
        if !is_id(&self.id) {
            self.id = "0".repeat(32);
        }
        self.version = self
            .version
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .take(20)
            .collect();
        if self.version.is_empty() {
            self.version = "0".into();
        }
        self.os = one_line(&self.os, MAX_OS);
        if self.os.is_empty() {
            self.os = "unknown".into();
        }
        self.arch = one_line(&self.arch, MAX_ARCH);
        if self.arch.is_empty() {
            self.arch = "unknown".into();
        }
        self.gpu = self
            .gpu
            .map(|g| one_line(&g, MAX_GPU))
            .filter(|g| !g.is_empty());
        self.kind = match self.kind.as_str() {
            "rust" | "javascript" | "native" => self.kind,
            _ => "native".into(),
        };
        let what: String = one_line(&self.what, MAX_WHAT)
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | '@') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        self.what = if what.trim().is_empty() {
            "unknown".into()
        } else {
            what
        };
        self.message = self
            .message
            .map(|m| one_line(&m, MAX_MESSAGE))
            .filter(|m| !m.is_empty());
        let words: Vec<String> = self.doing.into_iter().filter(|w| is_word(w)).collect();
        let skip = words.len().saturating_sub(MAX_DOING);
        self.doing = words.into_iter().skip(skip).collect();
        self.frames = self
            .frames
            .into_iter()
            .filter_map(Frame::sanitised)
            .take(MAX_FRAMES)
            .collect();
        while self.frames.len() > 1 && self.to_json().len() > MAX_BYTES {
            self.frames.pop();
        }
        self
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

impl Frame {
    fn sanitised(self) -> Option<Frame> {
        match self {
            Frame::Code {
                function,
                file,
                line,
            } => {
                let function = one_line(&function, MAX_FUNCTION);
                let function = if function.is_empty() {
                    "unknown".to_owned()
                } else {
                    function
                };
                let file = file.and_then(|f| repo_path(&f));
                // A line means nothing without its file.
                let line = line.filter(|_| file.is_some());
                Some(Frame::Code {
                    function,
                    file,
                    line,
                })
            }
            Frame::Module { module, offset } => {
                let name = module
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let ok = !name.is_empty()
                    && name.len() <= 80
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
                ok.then_some(Frame::Module {
                    module: name,
                    offset,
                })
            }
        }
    }
}

/// Where this workspace was when it was built (`crates/crash`'s manifest dir, two levels up), with
/// forward slashes: absolute paths under it are this app's own files.
fn build_root() -> String {
    let dir = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    let dir = dir.trim_end_matches('/');
    let mut parts: Vec<&str> = dir.split('/').collect();
    parts.truncate(parts.len().saturating_sub(2));
    let mut root = parts.join("/");
    root.push('/');
    root
}

/// A source path as the server takes it, or `None` when it could name a folder on someone's PC:
/// this app's files become `autocrop/<path in the repo>`, crates from the registry
/// `cargo/registry/<crate-version>/...`, the standard library `rust/library/...`.
pub fn repo_path(raw: &str) -> Option<String> {
    let p = raw.trim().replace('\\', "/");
    if p.is_empty() || p.len() > 400 || p.split('/').any(|s| s == "..") {
        return None;
    }
    let p = p.strip_prefix("./").unwrap_or(&p);
    let ours = |rest: &str| -> Option<String> {
        let rest = rest.trim_start_matches('/');
        let first = rest.split('/').next().unwrap_or_default();
        matches!(
            first,
            "crates" | "xtask" | "ui" | "fuzz" | "spikes" | "packaging"
        )
        .then(|| format!("{APP_ID}/{rest}"))
    };
    let root = build_root();
    if p.len() > root.len() && p[..root.len()].eq_ignore_ascii_case(&root) {
        return ours(&p[root.len()..]);
    }
    // Workspace crates are compiled with paths relative to the workspace root.
    if !p.starts_with('/')
        && !p.contains(':')
        && let Some(s) = ours(p)
    {
        return Some(s);
    }
    // Already mapped (a saved report that is sanitised again before it is sent).
    for ok in ["autocrop/", "cargo/", "rust/", "lib/", "node_modules/"] {
        if p.starts_with(ok) {
            return Some(p.to_owned());
        }
    }
    if let Some(i) = p.find("/.cargo/registry/src/") {
        // `<index>-<hash>/<crate>-<version>/...`: drop the index folder.
        let rest = &p[i + "/.cargo/registry/src/".len()..];
        let rest = rest.split_once('/')?.1;
        return Some(format!("cargo/registry/{rest}"));
    }
    if let Some(i) = p.find("/.cargo/git/checkouts/") {
        return Some(format!(
            "cargo/git/{}",
            &p[i + "/.cargo/git/checkouts/".len()..]
        ));
    }
    if let Some(rest) = p.strip_prefix("/rustc/") {
        // `/rustc/<commit>/library/...`
        let rest = rest.split_once('/')?.1;
        return Some(format!("rust/{rest}"));
    }
    None
}

/// One line, no control characters, at most `max` characters.
fn one_line(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

/// A `doing` word: 1 to 40 of a-z, 0-9, `_` and `.`.
pub fn is_word(w: &str) -> bool {
    !w.is_empty()
        && w.len() <= MAX_WORD
        && w.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

pub fn is_id(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The `what` of a system code: `0xc0000005`.
pub fn code_name(code: u32) -> String {
    format!("0x{code:08x}")
}

/// The panic location from a Rust worker's stderr (`thread 'main' panicked at <file>:<line>:<col>:`),
/// the only part of that text that is used: the message after it is not.
pub fn panic_location(stderr: &str) -> Option<(String, u32)> {
    let i = stderr.rfind("panicked at ")?;
    let rest = &stderr[i + "panicked at ".len()..];
    let loc = rest.lines().next()?.trim_end_matches(':');
    // `<file>:<line>:<col>`; a Windows file has a drive colon too, so split from the right.
    let (head, _col) = loc.rsplit_once(':')?;
    let (file, line) = head.rsplit_once(':')?;
    let line: u32 = line.parse().ok()?;
    Some((file.to_owned(), line))
}

/// The frames of a JavaScript `Error.stack` (V8: `    at fn (url:line:col)` or `    at url:line:col`).
/// Only frames in this app's own pages are kept, as `autocrop/ui/...`; the first line (the message)
/// and every other URL are dropped.
pub fn js_frames(stack: &str) -> Vec<Frame> {
    let mut out = Vec::new();
    for l in stack.lines().take(200) {
        let Some(rest) = l.trim_start().strip_prefix("at ") else {
            continue;
        };
        let rest = rest.strip_prefix("async ").unwrap_or(rest);
        let (function, loc) = match rest.rfind(" (") {
            Some(i) if rest.ends_with(')') => (&rest[..i], &rest[i + 2..rest.len() - 1]),
            _ => ("<anonymous>", rest),
        };
        let function = if function
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '<' | '>' | ' '))
        {
            function
        } else {
            "<anonymous>"
        };
        let mut file = None;
        let mut line = None;
        if let Some((head, _col)) = loc.rsplit_once(':')
            && let Some((url, ln)) = head.rsplit_once(':')
        {
            file = ui_path(url);
            line = file.as_ref().and(ln.parse().ok());
        }
        out.push(Frame::Code {
            function: function.to_owned(),
            file,
            line,
        });
        if out.len() == MAX_FRAMES {
            break;
        }
    }
    out
}

/// A URL of the app's own pages as a repository path: the built app serves `ui/dist`
/// (`http://tauri.localhost/assets/x.js`), the dev server `ui/` (`http://localhost:5173/src/x.ts`).
fn ui_path(url: &str) -> Option<String> {
    let url = url.split(['?', '#']).next()?;
    let (base, path) = [
        ("http://tauri.localhost/", "ui/dist/"),
        ("https://tauri.localhost/", "ui/dist/"),
        ("tauri://localhost/", "ui/dist/"),
        ("http://localhost:5173/", "ui/"),
    ]
    .into_iter()
    .find(|(b, _)| url.starts_with(b))?;
    let rest = &url[base.len()..];
    if rest.is_empty()
        || rest.split('/').any(|s| s == ".." || s.is_empty())
        || !rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        return None;
    }
    Some(format!("{APP_ID}/{path}{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys() -> System {
        System {
            version: "0.0.10".into(),
            os: "Windows 11 (26300)".into(),
            arch: "x64".into(),
            gpu: Some("NVIDIA GeForce RTX 4070, 32.0.15.9144".into()),
        }
    }

    fn crash(frames: Vec<Frame>) -> Crash {
        Crash {
            kind: "rust",
            fatal: true,
            what: "panic".into(),
            message: Some("called `Option::unwrap()` on a `None` value"),
            ran: Some(12),
            doing: vec!["startup", "open", "analyse"],
            frames,
        }
    }

    #[test]
    fn a_panic_report_matches_the_schema() {
        let frames = vec![
            Frame::Code {
                function: "panic".into(),
                file: Some("crates\\engine\\src\\group.rs".into()),
                line: Some(88),
            },
            Frame::Module {
                module: "C:\\Program Files\\AutoCrop\\AutoCrop.exe".into(),
                offset: 4660,
            },
        ];
        let r = Report::build([0xab; 16], &sys(), crash(frames));
        let v: serde_json::Value = serde_json::from_slice(&r.to_json()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "schema": 1,
                "id": "abababababababababababababababab",
                "app": "autocrop",
                "version": "0.0.10",
                "os": "Windows 11 (26300)",
                "arch": "x64",
                "gpu": "NVIDIA GeForce RTX 4070, 32.0.15.9144",
                "kind": "rust",
                "fatal": true,
                "what": "panic",
                "message": "called `Option::unwrap()` on a `None` value",
                "ran": 12,
                "doing": ["startup", "open", "analyse"],
                "frames": [
                    { "function": "panic", "file": "autocrop/crates/engine/src/group.rs", "line": 88 },
                    { "module": "AutoCrop.exe", "offset": 4660 }
                ]
            })
        );
        // A saved report reads back and sanitises to itself.
        let back: Report = serde_json::from_slice(&r.to_json()).unwrap();
        assert_eq!(back.clone().sanitised(), r);
    }

    #[test]
    fn optional_fields_are_left_out_when_unknown() {
        let mut c = crash(Vec::new());
        c.message = None;
        c.ran = None;
        c.doing.clear();
        let mut s = sys();
        s.gpu = None;
        let v: serde_json::Value =
            serde_json::from_slice(&Report::build([1; 16], &s, c).to_json()).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        for k in ["gpu", "message", "ran", "doing"] {
            assert!(!keys.contains(&k), "{k} should be left out: {v}");
        }
        assert_eq!(v["frames"], serde_json::json!([]));
    }

    #[test]
    fn paths_that_could_name_a_folder_on_the_pc_are_dropped() {
        let root = build_root();
        let cases = [
            (format!("{root}crates/cli/src/lib.rs"), Some("autocrop/crates/cli/src/lib.rs")),
            ("crates/sandbox/src/pool.rs".to_owned(), Some("autocrop/crates/sandbox/src/pool.rs")),
            (
                "C:\\Users\\someone\\.cargo\\registry\\src\\index.crates.io-1949cf8c6b5b557f\\image-0.25.6\\src\\lib.rs".to_owned(),
                Some("cargo/registry/image-0.25.6/src/lib.rs"),
            ),
            (
                "/rustc/17067e9ac6d7e98f18d4a6b4b6d2e1d5f6a7b8c9/library/core/src/option.rs".to_owned(),
                Some("rust/library/core/src/option.rs"),
            ),
            ("C:\\Users\\someone\\Pictures\\receipt.jpg".to_owned(), None),
            ("D:\\work\\other\\src\\main.rs".to_owned(), None),
            ("src/main.rs".to_owned(), None),
            ("crates/../../secret".to_owned(), None),
            ("/home/someone/x.rs".to_owned(), None),
        ];
        for (raw, want) in cases {
            assert_eq!(repo_path(&raw).as_deref(), want, "{raw}");
        }
        // A frame whose file is dropped keeps its function but loses the line.
        let f = Frame::Code {
            function: "x".into(),
            file: Some("C:\\Users\\someone\\a.rs".into()),
            line: Some(3),
        }
        .sanitised()
        .unwrap();
        assert_eq!(
            f,
            Frame::Code {
                function: "x".into(),
                file: None,
                line: None
            }
        );
        // A module keeps only its file name.
        let m = Frame::Module {
            module: "C:\\Users\\someone\\AppData\\Local\\AutoCrop\\heif.dll".into(),
            offset: 7,
        }
        .sanitised()
        .unwrap();
        assert_eq!(
            m,
            Frame::Module {
                module: "heif.dll".into(),
                offset: 7
            }
        );
    }

    #[test]
    fn every_limit_is_applied() {
        let mut c = crash(
            (0..500)
                .map(|i| Frame::Code {
                    function: format!("f{i}").repeat(60),
                    file: Some("crates/engine/src/engine.rs".into()),
                    line: Some(i),
                })
                .collect(),
        );
        c.what = format!("a/b\\c@d{}", "x".repeat(300));
        c.doing = (0..30)
            .map(|_| "open")
            .chain(["Bad Word", "last.one"])
            .collect();
        let mut s = sys();
        s.os = "o".repeat(200);
        s.arch = "a".repeat(200);
        s.gpu = Some("g\n".repeat(200));
        s.version = "0.0.10-beta+x".into();
        let r = Report::build([2; 16], &s, c);
        assert!(r.to_json().len() <= MAX_BYTES);
        assert!(r.frames.len() <= MAX_FRAMES);
        assert_eq!(r.what.chars().count(), MAX_WHAT);
        assert!(r.what.starts_with("a_b_c_d"));
        assert_eq!(r.doing.len(), MAX_DOING);
        assert_eq!(r.doing.last().map(String::as_str), Some("last.one"));
        assert!(!r.doing.iter().any(|w| w == "Bad Word"));
        assert_eq!(r.os.len(), MAX_OS);
        assert_eq!(r.arch.len(), MAX_ARCH);
        assert!(
            r.gpu.as_ref().unwrap().len() <= MAX_GPU && !r.gpu.as_ref().unwrap().contains('\n')
        );
        assert_eq!(r.version, "0.0.10");
        // Frames are cut until the request fits in 32 KB.
        let mut big = crash(
            (0..64)
                .map(|_| Frame::Code {
                    function: "y".repeat(MAX_FUNCTION),
                    file: Some(format!("crates/{}", "z".repeat(380))),
                    line: Some(1),
                })
                .collect(),
        );
        big.what = "panic".into();
        let r = Report::build([3; 16], &sys(), big);
        assert!(r.to_json().len() <= MAX_BYTES, "{}", r.to_json().len());
        assert!(r.frames.len() < 64);
    }

    #[test]
    fn a_worker_panic_gives_only_its_location() {
        let err = "thread 'main' panicked at crates\\codecs\\src\\heif\\mod.rs:412:9:\nC:\\Users\\someone\\Pictures\\x.heic is bad\nnote: run with `RUST_BACKTRACE=1`";
        assert_eq!(
            panic_location(err),
            Some(("crates\\codecs\\src\\heif\\mod.rs".into(), 412))
        );
        assert_eq!(panic_location("decoder refused the file"), None);
    }

    #[test]
    fn javascript_stacks_keep_only_the_apps_own_files() {
        let stack = "TypeError: Cannot read properties of undefined (reading 'C:\\\\Users\\\\x')\n    at Grid.render (http://tauri.localhost/assets/index-Dk3a.js:812:17)\n    at async load (http://tauri.localhost/assets/index-Dk3a.js?v=1:90:3)\n    at http://localhost:5173/src/lib/store.svelte.ts:40:9\n    at evil (https://example.com/x.js:1:1)\n    at weird name! (file:///C:/Users/x/y.js:1:1)";
        assert_eq!(
            js_frames(stack),
            vec![
                Frame::Code {
                    function: "Grid.render".into(),
                    file: Some("autocrop/ui/dist/assets/index-Dk3a.js".into()),
                    line: Some(812)
                },
                Frame::Code {
                    function: "load".into(),
                    file: Some("autocrop/ui/dist/assets/index-Dk3a.js".into()),
                    line: Some(90)
                },
                Frame::Code {
                    function: "<anonymous>".into(),
                    file: Some("autocrop/ui/src/lib/store.svelte.ts".into()),
                    line: Some(40)
                },
                Frame::Code {
                    function: "evil".into(),
                    file: None,
                    line: None
                },
                Frame::Code {
                    function: "<anonymous>".into(),
                    file: None,
                    line: None
                },
            ]
        );
    }

    #[test]
    fn ids_are_32_lower_case_hex_digits() {
        assert!(is_id(&hex(&[0xff; 16])));
        assert!(!is_id("ABABABABABABABABABABABABABABABAB"));
        let mut r = Report::build([4; 16], &sys(), crash(Vec::new()));
        r.id = "not-an-id".into();
        assert!(is_id(&r.sanitised().id));
        assert_eq!(code_name(0xC000_0005), "0xc0000005");
    }
}
