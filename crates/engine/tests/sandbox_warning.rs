// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! Owner decision B25: a file decoded with less than the full sandbox is still opened and saved,
//! and the save's result carries the warning (`sandbox.reduced`, `sandbox.none`), which the app
//! and the command line show. A stand-in remote decoder plays the weak worker (its own test
//! binary: the remote decoder is one per process).

use auto_crop_codecs::{
    CodecError, DecodeLimits, Decoded, Format, RemoteDecoder, RemoteRequest, fixtures,
};
use auto_crop_core::Pt;
use auto_crop_engine::{AppPaths, Edit, Engine, NoSplit, SaveTarget};
use std::fs;
use std::sync::Arc;

/// Decodes PNG files in this process, as a worker below the full sandbox would report them.
struct WeakWorker;

impl RemoteDecoder for WeakWorker {
    fn handles(&self, format: Format) -> bool {
        format == Format::Png
    }

    fn decode(&self, req: RemoteRequest<'_>) -> Result<Decoded, CodecError> {
        let mut d = auto_crop_codecs::decode_in_process(
            req.bytes,
            req.limits,
            req.apply_orientation,
            req.flatten_alpha,
        )?;
        d.notices.push(auto_crop_sandbox::NOTICE_SANDBOX_REDUCED);
        Ok(d)
    }
}

#[test]
fn a_file_decoded_by_a_weak_worker_is_saved_and_its_result_says_so() {
    auto_crop_codecs::set_remote_decoder(Some(Arc::new(WeakWorker)));
    let root = tempfile::tempdir().unwrap();
    let engine = Engine::new(AppPaths::under(root.path()));
    engine.set_item_detector(Arc::new(NoSplit));
    let dir = root.path().join("photos");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.png");
    fs::write(&path, fixtures::png_rgb(80, 60)).unwrap();
    let id = engine.open_paths(&[path.clone()], false).ids[0];
    let v = engine.analyse(id).unwrap();
    assert!(v.error.is_none(), "{:?}", v.error);
    let edit = Edit {
        quad: [
            Pt::new(0.1, 0.1),
            Pt::new(0.9, 0.1),
            Pt::new(0.9, 0.9),
            Pt::new(0.1, 0.9),
        ],
        quarter_turns: 0,
        fine_deg: 0.0,
    };
    engine.set_edit(id, &edit, false, "test crop").unwrap();
    let out = engine.save_items(&[id], SaveTarget::Replace, "r", &|_| {});
    auto_crop_codecs::set_remote_decoder(None);
    assert!(
        out[0].ok,
        "the warning does not stop the save: {:?}",
        out[0]
    );
    assert!(
        out[0].notices.iter().any(|n| n == "sandbox.reduced"),
        "{:?}",
        out[0].notices
    );
    let saved = auto_crop_codecs::decode(&fs::read(&path).unwrap()).unwrap();
    assert_eq!((saved.raster.width, saved.raster.height), (64, 48));
}
