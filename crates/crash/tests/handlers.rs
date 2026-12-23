// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! The handlers in a real process (B26): a panic on a thread, a crashed worker and an error in the
//! window each save one report when the setting is on, and nothing when it is off. No network:
//! nothing here sends. One test, because the handlers are process-wide.

use auto_crop_crash::{Frame, Report, store};
use std::path::Path;

fn saved(dir: &Path) -> Vec<Report> {
    store::waiting(dir)
        .iter()
        .map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap())
        .collect()
}

#[test]
fn each_handler_saves_a_report_only_when_the_setting_is_on() {
    let d = tempfile::tempdir().unwrap();
    let dir = auto_crop_crash::reports_dir(d.path());
    auto_crop_crash::install(dir.clone(), false);

    // Off: nothing is saved.
    std::thread::spawn(|| panic!("off")).join().unwrap_err();
    auto_crop_crash::worker_crashed(Some(0xC000_0005), "");
    auto_crop_crash::ui_error(
        "TypeError",
        "TypeError: x\n    at f (http://tauri.localhost/assets/a.js:3:4)",
    );
    assert!(saved(&dir).is_empty());

    auto_crop_crash::set_enabled(true);
    auto_crop_crash::doing("startup");
    auto_crop_crash::doing("open");

    // A panic on a background thread: fatal is false, the first frame is the panic's own place.
    let line = line!() + 1;
    std::thread::spawn(|| panic!("a fixed message"))
        .join()
        .unwrap_err();
    let r = saved(&dir);
    assert_eq!(r.len(), 1);
    let p = &r[0];
    assert_eq!(
        (p.kind.as_str(), p.what.as_str(), p.fatal),
        ("rust", "panic", false)
    );
    assert_eq!(p.message.as_deref(), Some("a fixed message"));
    assert_eq!(
        p.frames[0],
        Frame::Code {
            function: "panic".into(),
            file: Some("autocrop/crates/crash/tests/handlers.rs".into()),
            line: Some(line),
        }
    );
    assert_eq!(p.doing, ["startup", "open"]);
    assert_eq!(p.app, "autocrop");
    // Windows: the rest of the stack is module + offset, file names only.
    if cfg!(windows) {
        assert!(p.frames.len() > 1, "{:?}", p.frames);
        for f in &p.frames[1..] {
            if let Frame::Module { module, .. } = f {
                assert!(!module.contains(['\\', '/']), "{module}");
            }
        }
    }

    // A message with anything filled in is never sent.
    let secret = d.path().display().to_string();
    std::thread::spawn(move || panic!("cannot open {secret}"))
        .join()
        .unwrap_err();
    // A crashed worker: its panic location, never its message; and a system code.
    auto_crop_crash::worker_crashed(
        Some(101),
        "thread 'main' panicked at crates\\codecs\\src\\heif\\mod.rs:41:9:\nC:\\Users\\x\\y.heic\n",
    );
    auto_crop_crash::worker_crashed(Some(0xC000_0005), "");
    // Not a crash: an ordinary exit code of the worker.
    auto_crop_crash::worker_crashed(Some(3), "");
    // An error in the window.
    auto_crop_crash::ui_error(
        "TypeError",
        "TypeError: Cannot read 'C:\\Users\\x'\n    at Grid.render (http://tauri.localhost/assets/index-a.js:812:17)",
    );
    let all = saved(&dir);
    assert_eq!(all.len(), 5, "{all:#?}");
    let text: String = all
        .iter()
        .map(|r| String::from_utf8(r.to_json()).unwrap())
        .collect();
    assert!(!text.contains("cannot open"), "{text}");
    assert!(!text.contains("Users"), "{text}");
    assert!(!text.contains(&d.path().display().to_string().replace('\\', "\\\\")));
    let by = |k: &str, w: &str| all.iter().filter(|r| r.kind == k && r.what == w).count();
    assert_eq!(by("rust", "panic"), 3);
    assert_eq!(by("native", "0xc0000005"), 1);
    assert_eq!(by("javascript", "TypeError"), 1);
    let worker = all
        .iter()
        .find(|r| r.doing.last().map(String::as_str) == Some("worker") && r.kind == "rust")
        .unwrap();
    assert_eq!(
        worker.frames,
        [Frame::Code {
            function: "panic".into(),
            file: Some("autocrop/crates/codecs/src/heif/mod.rs".into()),
            line: Some(41),
        }]
    );

    // Turning the setting off deletes what waits.
    auto_crop_crash::set_enabled(false);
    assert!(saved(&dir).is_empty());
}
