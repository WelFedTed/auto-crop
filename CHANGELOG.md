# Changelog

## Unreleased

### Added

- **Opt-in crash reports (B26), off by default.** Settings > Privacy > Send crash reports. When it is on, a crash
  of the app, of a command-line run, of the separate HEIC/AVIF reader or an error in the window is saved as a
  short report on this PC, and sent at the next start to the project's crash server. A report holds the app
  version, the Windows version, the graphics card, the kind of error and where in the code it happened; never
  names, files, folders, pictures, addresses or an id of you or the PC ([docs/privacy.md](docs/privacy.md)).
  Turning it off deletes reports not yet sent. Development builds never send.

### Changed

- **A HEIC or AVIF file read with a weaker sandbox now says so.** When the separate, locked-down reader can only
  start with weaker protection than the PC normally gives, or cannot start at all, the file is still read (the
  owner's decision, B25), and its result now carries a warning (`sandbox.reduced` or `sandbox.none`) in the app
  and in the command line's report. Before, only a line on the command line's error output said so, once.

### Dependencies

- `serde` 1.0.230 (1.0.229 was yanked).

## 0.0.10 (2026-12-07), Windows build

A tenth early build: more fixes from the same review of the recovery and decoder code. The same limits as 0.0.8
apply (see its notes), and it is built the same way: on the owner's Windows PC, unsigned, **not tried on a PC
without a developer setup.** Do not use it on irreplaceable files without a copy.

### Security

- `serde_json` 1.0.157 (was 1.0.151): RUSTSEC-2026-0649 (a raw JSON value read from a map skips validation) and
  RUSTSEC-2026-0650 (crafted input can overflow the stack past the nesting limit). Both need untrusted JSON; no way
  for a file you open to reach either has been looked for.

### Fixed

- A finished save is no longer taken back at the next start when another program held its recovery record at the
  moment it should have been removed. Before, deleting one of the saved files in between could make recovery
  remove the others and put the scan back. (0.0.9 and earlier are affected.)
- When recovery puts an original or an earlier output back, the file is now flushed to disk and verified before
  the copy it came from is discarded, so a power cut at that moment cannot leave an empty file.
- A HEIC or AVIF file waiting its turn behind slow ones could be reported as taking too long without having been
  decoded at all. The time allowance now starts when a decoder takes the file.
- A decoder process that answered without reading its file (only a broken or taken-over one would) could leave the
  app waiting on it for ever. It is now ended at the deadline.

## 0.0.9 (2026-12-07), Windows build

A ninth early build: fixes from a review of the file-reading and recovery code. The same limits as 0.0.8 apply
(see its notes), and it is built the same way: on the owner's Windows PC, unsigned, **not tried on a PC without a
developer setup.** Do not use it on irreplaceable files without a copy.

### Fixed

- **Two programs recovering after a crash could undo each other.** Recovery of an interrupted save had no lock,
  so the app and the command line starting together could both take the same save back, and one could delete the
  files the other had just restored. Recovery now holds an operating-system lock (released if the program dies);
  a second one touches nothing and leaves the save for the next start. A commit whose owner could not read its
  own start time is also treated as still running while that process exists. (Found by reading the code, then
  checked with a test; 0.0.8 and earlier are affected.)

- **A HEIC or AVIF file could keep the app busy for minutes.** A file whose `iloc` box declared many items
  with up to 65535 extents each, all of zero size, made the header reader loop without ever reaching the end of
  the file (77 ms for a 16 KB box, growing with its size). It runs before the sandboxed decoder is involved. Such
  a box is now refused as damaged. (Found in a review of the decoder code; 0.0.8 and earlier are affected.)
- **A TIFF could make the app allocate gigabytes.** A tag repeated in the first directory (up to 4096 times,
  each pointing at the same 1 MiB) was copied every time, so a file of about 1.1 MB could ask for 4 GiB. A repeated
  tag is now carried once (the first copy). (0.0.8 and earlier are affected.)
- After a crash or a failed save, recovery no longer calls a set "taken back" while one of its outputs is held
  open by another program and cannot be read: it keeps the backup and the recovery record and finishes at the next
  start. Before, it could leave part of a set in the folder with no record of it. No original was at risk.

## 0.0.8 (2026-12-03), Windows build

An eighth early build, mostly security and packaging fixes on top of 0.0.7. It is still **not** the CLI-only
v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2, and the same limits as 0.0.7 apply (see its notes). Do not use
it on irreplaceable files without a copy.

This build was made on the owner's Windows PC, not in GitHub Actions (decision B24: the project no longer uses
them). It is unsigned, has no build attestation, and **has not been tried on a PC without a developer setup.**

### Security

- **libheif 1.23.7** (was 1.23.5; 1.23.6 and 1.23.7 fix several high-rated decoder bugs: memory and CPU
  exhaustion, a heap use-after-free and out-of-bounds reads) and **dav1d 1.5.5** (an x86 out-of-bounds read).
  Both are linked into `auto-crop.exe`; **0.0.7 and earlier contain the old versions**. 1.23.7 is now the
  lowest version the build accepts.
- `url` 2.5.9 (RUSTSEC-2026-0592, a stack overflow on nested `blob:` URLs) and `cookie` 0.18.3
  (RUSTSEC-2026-0594), both used through Tauri.

### Fixed

- Windows: the Visual C++ runtime is now inside `auto-crop.exe`. **0.0.7** imports `msvcp140.dll`, so on a PC
  without the Microsoft Visual C++ Redistributable (x64) it is expected not to start (not tried on a clean PC).
- Recovery after a crash or a failed save no longer forgets a leftover temporary file that another program
  (a virus scanner, for example) is holding: the recovery record is kept until the file can be removed, so the
  next start tries again. Before, the file stayed in your folder (`.autocrop-….tmp`) until a later clean-up
  removed it; no original or output was ever at risk.
- A damaged lossless WebP could panic debug builds of the WebP decoder (found by fuzzing; the released
  builds already reported such a file as damaged).

## 0.0.7 (2026-11-20), Windows build

A seventh early build. It is still **not** the CLI-only v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2, the
accuracy gates have not been measured on a proper real-photo set, and the confidence score is an uncalibrated
heuristic. Do not use it on irreplaceable files without a copy.

### What changed

- **One stand-alone file.** `auto-crop.exe` replaces the zip of earlier releases (the macOS and Linux
  packages are frozen for now and have no files in this release: decision B23, Windows first). The file is the desktop app (no arguments), the command-line tool (any arguments) and the
  sandboxed decode worker (the app starts itself with `--decode-worker`). libheif, libde265 and dav1d are linked
  into it, so HEIC, HEIF and AVIF need no extra DLLs or plugin folder. This amends decision B12 (recorded as B22
  in [the decision log](docs/plan/00-decision-log.md)): the LGPL libraries are no longer separate shared
  libraries; the rebuild recipe is `cargo xtask build-native --static` ([docs/packaging.md](docs/packaging.md)).
  On Windows, run the command-line mode from `cmd` as `start /wait auto-crop.exe ...`.
- **Scan to PDF.** A custom page size next to A4, A5 and Letter: `--page-size 100x150mm` (also `cm` and `in`) on
  the command line, "Custom size" with width and height in the PDF sheet of the app.
- **Releases are no longer marked pre-release** on GitHub (the versions are still 0.0.x).
- Dependency updates: toml 1.1, sysinfo 0.39, sha2 0.11, getrandom 0.4, fax 0.3, svelte 5.57, vite 8.3.6.

### Packages and checksums

`auto-crop.exe`, `THIRD_PARTY_NOTICES.md` and `SHA256SUMS`. Check the download against `SHA256SUMS`.

### Known limits

- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM.
- The sandboxed worker is the application's own executable; on Windows it runs from a staged copy under
  `%LOCALAPPDATA%\AutoCrop\worker-stage`.
- Real touch input, screen readers, the native file dialog and drag-and-drop were not tested.
- The classical detector fails about 40% of the time on a second, independent set of synthetic scenes and gets
  hand-held receipts wrong (held, not written). A learned detector is **not** in this build.
- No lossy WebP, no JPEG XL output, no `--preset`, English only.

## 0.0.6 (2026-11-16), pre-release, Windows, macOS and Linux test builds

A sixth early test build. It is still **not** the CLI-only v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2, the
accuracy gates have not been measured on a proper real-photo set, and the confidence score is an uncalibrated
heuristic. Treat it as a preview, not as something to trust with irreplaceable files.

### What changed

- **Sandboxed decoding.** Pictures from outside (HEIC, HEIF, AVIF and the other formats) are now decoded by a
  separate helper process, `auto-crop-worker`, that ships beside the app and the command-line tool. On Windows
  it runs in an AppContainer with a job object, on Linux with resource limits, Landlock and seccomp, and on
  macOS under the Seatbelt sandbox with a watchdog. A damaged or hostile file that crashes, hangs or eats memory
  in the decoder takes down the helper, not the app; the helper is replaced and the file is reported as
  damaged. `auto-crop doctor` prints which level was reached; `AUTOCROP_DECODE=inproc|worker|auto` chooses (the
  default, `auto`, falls back to decoding inside the app when the helper cannot start). The escape tests and
  the latency numbers (about 9 to 47 ms more per 12-megapixel AVIF) are in
  [docs/testing/sandbox-worker.md](docs/testing/sandbox-worker.md) and
  [docs/perf/sandbox-worker.md](docs/perf/sandbox-worker.md). The macOS and Linux levels were measured on CI
  runners only.
- **AVIF output.** Convert, "Save as" and `process` can write **AVIF** (`convert --to avif`,
  `process --format avif`, `--avif-speed`, `--avif-chroma`). The encoder is pure Rust, so no
  new native library is needed. The files were read back with Pillow, `avifdec`, ImageMagick and libheif in CI.
  An AVIF source stays open-only for crops, like HEIC: use Save as copy.
- **Scan to PDF.** "Save as one PDF" in the review grid writes the selected crops as one multi-page PDF (page
  order is the grid order), with progress, cancel and "Show in folder". On the command line:
  `auto-crop process --pdf FILE` (`--order name|given`, `--dpi`).
- **Smaller things.** An AVIF quality label, PDF progress before the Save dialog is answered, and one calm line
  when a name was already taken. Dependency updates: `rustix` 1.1.6 (RUSTSEC-2026-0486), vite 8.3.3.

### Packages and checksums

`AutoCrop-0.0.6-windows-x64.zip`, `AutoCrop-0.0.6-macos-arm64.zip` and `.dmg`, `AutoCrop-0.0.6-macos-x86_64.zip`
and `.dmg`, `AutoCrop-0.0.6-linux-x86_64.tar.gz`, `.AppImage` and `.deb`, and `SHA256SUMS` for all of them.
Check every download against `SHA256SUMS`.

### Known limits

- The sandbox levels on macOS and Linux were verified on CI runners, not on real machines. If the helper cannot
  start, `auto` mode decodes inside the app; `AUTOCROP_DECODE=worker` refuses instead.
- Real touch input, screen readers, the native file dialog and drag-and-drop were not tested for the new
  screens; the window was driven through WebView2 remote debugging on synthetic images only.
- The classical detector fails about 40% of the time on a second, independent set of synthetic scenes and gets
  hand-held receipts wrong (held, not written). On the owner's 17 single-item real photos the mean IoU is 0.69.
  A learned detector is **not** in this build.
- No lossy WebP, no JPEG XL output, no `--preset`, English only.

### Verification

- Automated tests run on Windows, macOS and Ubuntu CI (core, kernels, detector, codecs, engine save and restore
  invariants including fault injection and the kill loop, the worker escape tests, curved-page and enhancement
  oracles, the writers checked with independent tools on Linux, 262 UI tests, fuzz regressions, a build of the
  shell with the GUI on all three OSes).
- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM.

## 0.0.5 (2026-10-15), pre-release, Windows, macOS and Linux test builds

A fifth early test build, and the first with **macOS and Linux downloads**. It is still **not** the CLI-only
v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2, the accuracy gates have not been measured on a proper
real-photo set, and the confidence score is an uncalibrated heuristic. Treat it as a preview, not as something
to trust with irreplaceable files.

### What changed

- **Trim to content.** A print on a wide white mat (or any page that holds a picture inside a border of the
  page's own colour) is still cropped at the paper edge and held for a look ("Two possible outlines"), but the
  editor now offers **Trim to content**: a button, an action in that hold message and the `T` key, shown only
  when the app sees a picture inside the border. It previews the picture (a dashed outline and the trimmed
  page), Apply is one undo step, Esc cancels. Letters, receipts and full-bleed photographs get no offer.
  `auto-crop analyze` reports it per crop (`trim_to_content`); no `process` option trims. A new sample,
  `print_on_white_mat.jpg`, is in "Try sample images". Measured on synthetic pages only: see
  [docs/perf/detector-baseline.md](docs/perf/detector-baseline.md).
- **More output formats.** Auto Crop can now write **TIFF** (uncompressed, LZW, Deflate or PackBits, 8-bit grey
  or colour, with the colour profile and the pixel density; black-and-white pages as 1-bit CCITT Group 4),
  **WebP** (lossless only; there is no lossy WebP yet) and **PDF** (one picture per page, sized from the
  density, 300 dpi when the file does not say; a colour picture is a JPG page, a grey enhanced page a lossless
  one or a 1-bit Group 4 page). Convert has the three new targets (`auto-crop convert --to tiff|webp|pdf`), the
  editor has a "Save as" format for copies, and `process --format tiff|webp|pdf`, `--tiff-compression` and
  `--one-bit` are new. A single-page 8-bit **TIFF** and a lossless **WebP** can now be replaced in place after
  the verified backup like a JPG or PNG; a lossy WebP, a 1-bit TIFF and a TIFF with Exif or GPS details stay
  copy-only and say why. See [docs/dev/output-formats.md](docs/dev/output-formats.md). AVIF and JPEG XL output
  are still missing.
- **macOS and Linux test builds.** Besides the Windows zip, this release carries `AutoCrop` for **macOS** (Apple
  silicon, and a best-effort Intel build; a zip and a DMG each) and **Linux x86_64** (a `.tar.gz`, an AppImage
  and a `.deb`), all with the command-line tool and HEIC, HEIF and AVIF input. They are **unsigned** (macOS is
  ad-hoc signed only, not notarised: right-click Open, or `xattr -dr com.apple.quarantine`, see
  [docs/packaging.md](docs/packaging.md)); the Linux AppImage and `.deb` use WebKitGTK 4.1 and GTK 3 from your
  distribution. They were built and smoke-tested **on CI runners only** (the command-line tool decodes the AVIF
  and HEIC test files from a clean folder, and the window starts and stays up for 10 seconds), and have **not
  yet run on a real Mac or Linux desktop**: expect rough edges (a placeholder icon, no file associations on
  Linux, touch input on Linux is best-effort).

### Packages and checksums

`AutoCrop-0.0.5-windows-x64.zip`, `AutoCrop-0.0.5-macos-arm64.zip` and `.dmg`, `AutoCrop-0.0.5-macos-x86_64.zip`
and `.dmg`, `AutoCrop-0.0.5-linux-x86_64.tar.gz`, `.AppImage` and `.deb`, and `SHA256SUMS` for all of them. HEIC
and AVIF files are parsed **inside the app** (the sandboxed helper process of the plan does not exist yet), so
use these builds for your own files only. HEIC and AVIF files are open-only for crops: use Save as copy, or
Convert to JPG or PNG.

### Known limits

- Real touch input, screen readers, the native file dialog and drag-and-drop were not tested for the new
  screens; the window was driven through WebView2 remote debugging on synthetic images only.
- Trim to content, the new output writers and the enhancement evidence come from synthetic pages (one real
  matted print: 0.709 to 0.993 IoU against the owner's label).
- There is no library.db (the backup manifests are the index), file identity and extended attributes are not
  carried over, and power loss is not modelled.
- The classical detector fails about 40% of the time on a second, independent set of synthetic scenes and gets
  hand-held receipts wrong (held, not written). A learned detector is **not** in this build.
- No lossy WebP, no AVIF or JPEG XL output, no `--preset`, English only.

### Verification

- Automated tests run on Windows, macOS and Ubuntu CI (core, kernels, detector, codecs, engine save and restore
  invariants including fault injection and the kill loop, curved-page and enhancement oracles, the new writers
  checked with independent tools on Linux, 254 UI tests, fuzz regressions, a build of the shell with the GUI on
  all three OSes).
- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM. Check every download against
  `SHA256SUMS`.

## 0.0.4 (2026-10-14), pre-release, Windows only

A fourth early test build. It is still **not** the CLI-only v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2,
the accuracy gates have not been measured on a proper real-photo set, and the confidence score is an
uncalibrated heuristic. Treat it as a preview, not as something to trust with irreplaceable files.

### What changed

- **Convert formats.** A new **Convert** screen on Home (and `auto-crop convert --to jpg|png` on the command
  line): drop files or folders, choose JPG or PNG, the quality and the colour handling, and choose whether the
  originals are replaced (after a verified backup, as for crops), kept, or the results go to a folder. A
  preview says what will happen to each file, then progress and a per-file result list; Restore returns the
  original and handles the converted file. Anything the build can decode converts: HEIC, HEIF and AVIF with the
  package below, plus TIFF, WebP, BMP, PNG and JPEG. A source with its own colour profile is converted to sRGB by
  default (tested with Display P3; or kept as it is on request), EXIF is kept with the orientation applied once, GPS can be removed,
  alpha is flattened on white for JPEG, and a file already in the target format is skipped. `AutoCrop.exe
  --convert <paths>` opens the app on the Convert list.
- **Enhancement for documents and receipts.** An Enhance panel in the editor with Original, Clean, Document
  (black on white) and Receipt (faded thermal paper) and a strength slider, with a live preview, a hold-to-compare
  and a split view. The app may *suggest* Clean for pages that look like documents (a gentle banner with Preview,
  Apply and Not now); nothing is ever applied on its own in the app. For multi-item scans you can set it for one
  item or the whole scan, and the grid has "Enhance all suggested" as one undo. On synthetic receipts and
  prose pages, measured with Tesseract, the average reading error fell from about 13-16% to under 0.1% (shaded
  and shadowed pages from 20-36% to about 0). Clean never read worse; the black-and-white modes can lose faint
  marks, so keep Original if unsure. **No real photograph was used for this evidence.** PNG is recommended for
  Document and Receipt output (they write a single grey channel and drop the colour profile, with a notice).
  Command line: `process --enhance original|clean|document|receipt|auto` (`auto` applies only Clean, and only
  where the page looks like a document) and `--enhance-strength`.
- **Suggest curves.** In Curved mode a **Suggest curves** button fits the four edges of a page to the visible
  paper edge, shows the result as a preview, and applies it only when you say so (one undo step; the page stays
  held for review until you accept it). On synthetic pages the fitted edges were 1.5 px from the truth on
  average against 2.0 px for the straight quad (strongly bent pages 2.1 against 4.3 px); on nearly straight
  pages it is slightly worse, and on the one real curved receipt we have, the fit looked close to the paper edge by eye
  (there is no measurement beyond that). There is no automatic "this page looks curved" badge: the flag was not reliable on real
  receipts. A first-use sheet explains what Curved mode does and does not fix.
- **A more honest page finder.** Tested against hand-drawn labels on 17 real pictures, the previous build
  accepted 4 results as Good and 3 of them were wrong. Now a small box inside a larger page of the same colour
  (a barcode on a receipt that fills the frame) is never accepted, a page that fills the whole frame comes back
  as a held full-frame candidate, a quad whose edges have the same colour on both sides gets no credit (wood
  grain), and a picture sitting inside a border of the page's own colour is held (`DETECTORS_DISAGREE`). On
  those 17 pictures: mean IoU 0.62 to 0.69, silent failures 3 to 0, held 14 of 17. This is a small sample, the
  rules were developed on synthetic reproductions, and hand-held receipts and some long receipts are still
  wrong (held, not written). A print with a white mat is held: the finder keeps the paper edge, while the
  owner's label is the picture inside.
- Edits are saved in format **v4** (v1, v2 and v3 edits migrate without loss). A build older than 0.0.4 cannot
  read edits saved by this one.

### The package with HEIC, HEIF and AVIF

`AutoCrop-0.0.4-windows-x64.zip` (the only download) contains the app, the command-line tool, three DLLs and a
`libheif` plugin folder. HEIC and AVIF files are parsed **inside the app** (the sandboxed helper process of the
plan does not exist yet), so use this build for your own files only. It is unsigned (Windows SmartScreen will
warn). HEIC and AVIF files are open-only for crops: use Save as copy, or Convert to JPG or PNG.

### Known limits

- Real touch input, screen readers, the native file dialog and drag-and-drop were not tested for the new
  screens; the window was driven through WebView2 remote debugging on synthetic images only.
- There is no library.db (the backup manifests are the index), file identity and extended attributes are not
  carried over, and power loss is not modelled.
- The classical detector fails about 40% of the time on a second, independent set of synthetic scenes and gets
  hand-held receipts wrong. A learned detector was studied (small net, GPU-trained on synthetic data) and is
  **not** in this build: it beat the classical one on synthetic data and was only slightly better, not
  significantly, on the 17 real pictures.
- Curves are bent by hand or by the on-demand suggestion; wrinkles inside a page are not flattened.
- No `--preset`, no 1-bit output, English only, Windows 10/11 x64 only.

### Verification

- Automated tests run on Windows, macOS and Ubuntu CI (core, kernels, detector, codecs, engine save and restore
  invariants including fault injection and the kill loop, curved-page and enhancement oracles, 228 UI tests,
  fuzz regressions, OCR checks for enhancement).
- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM. Check the download against
  `SHA256SUMS`.

## 0.0.3 (2026-10-11), pre-release, Windows only

A third early test build. It is still **not** the CLI-only v0.1.0 of [ROADMAP.md](ROADMAP.md) milestone M2,
the accuracy gates have not been measured on real photos, and the confidence score is an uncalibrated
heuristic. Treat it as a preview, not as something to trust with irreplaceable files.

### What changed

- **Curved pages.** A crop can be switched from Straight to **Curved**: each edge gets a handle you drag to bend it
  (double-click or press-and-hold adds a point, Delete removes one, arrow keys nudge), and the page is flattened
  from the four edge curves with one resample, with a live preview and a Flattened / Straight compare toggle. It
  fixes bowed edges and perspective; wrinkles inside the page stay. A curved page is held for review until you
  accept it (Save as copy works at once, Replace original only after Accept) and never takes the lossless JPEG
  path. "Try sample images" has a curved receipt. On synthetic pages the flattened result matched the flat
  original at SSIM 0.97 to 0.99. Corners, merge and cut are locked while a page is curved (use "Back to
  straight" first). Nothing proposes curves by itself yet.
- **Screens for scans with several photos or receipts.** An outline and an order chip for every item, a chip bar
  (merge, cut, reorder by drag, Alt+Arrow or buttons, remove and restore), "Add as item", a "found N items,
  held for review" banner with Accept split, split settings (Auto / Always / Never, Photos / Receipts, and an
  Experimental auto-save toggle), a Backups view that lists derived files with Keep / Remove on restore, and
  plain-language wording for all 34 error codes. Replace original needs the split to be accepted first; Save
  as copy writes one file per item at once.
- **Saving a single image follows the full safe-write protocol** (it was a shorter early version before). The
  save writes a journal first, backs the original up (a reflink, a hardlink or a re-checked copy), writes the new
  file beside the old one, re-reads and re-decodes it, then swaps it in (`ReplaceFileW` on Windows, retried when
  an antivirus or indexer holds the file). If the program is killed at any moment, the next start finishes the
  save or puts the original back, and removes stray temporary files. The free-space check runs before anything
  is written, a read-only file or a cloud placeholder is refused without being read or changed, and a file
  another program edited meanwhile is never overwritten. A kill-at-random-instants test (500 kills on every run,
  1,000 nightly) and a restore matrix check this. See [docs/safety-threat-model.md](docs/safety-threat-model.md).
- **A source that cannot be held whole in 8-bit RGB is never replaced in place** (16-bit, alpha, CMYK, animated
  PNG): it opens, and "Save as copy" works. Before, an in-place save could have changed such a file's content
  silently.
- **JPEG output is written by the codecs crate**, not the stand-in encoder: the quality follows the source's own
  (Balanced is the source's quality plus 5, between 80 and 95), EXIF is kept (Orientation is set to 1, the size
  updated, the thumbnail removed), the ICC profile and pixel density are kept byte for byte, and
  `strip_location` removes GPS, XMP and IPTC. A crop that falls on the JPEG block grid, and turns and flips, are
  done **without re-encoding** (safe-Rust transform; libjpeg-turbo with the `turbojpeg` feature); the picture
  then does not lose a generation, and may be up to 16 pixels larger than asked.
- **BMP files open.** The engine can replace a BMP by its PNG (a HEIC by its JPEG in the HEIC build) after a
  verified backup, but no screen or command offers that yet.
- **The `auto-crop` command line** is in the package: `process` crops and straightens images and, with no output
  option, replaces the originals after a verified backup; `--output`, `--suffix` and `--copy` write new files
  instead, `--dry-run` writes nothing, `--manifest` and `--json` give a versioned JSON run manifest. Results below
  the cut-off (`--triage strict|balanced|aggressive`, default strict), failed detections and scans with several
  items that were not accepted (`--accept-splits`) are held: not written, exit code 4. `analyze` reports the
  detection without writing, `render` writes one crop without touching the source, `restore` and `backups list |
  show | purge` use the same backup store as the app, and `doctor` checks the machine. Ctrl+C stops between files
  (exit 130). See [docs/cli.md](docs/cli.md).
- Edits are saved in format **v3** (v1 and v2 edits migrate without loss). A build older than 0.0.3 cannot read
  edits saved by this one.
- Decoding fixes found by fuzzing: a colour profile above its size limit, an unreadable saved state (an absurdly
  large angle), and a size overflow in a HEIF header.

### The package with HEIC, HEIF and AVIF

As in 0.0.2, `AutoCrop-0.0.3-windows-x64.zip` contains the app, the command-line tool, three DLLs and a
`libheif` plugin folder. HEIC and AVIF files are parsed **inside the app** (the sandboxed helper process of
the plan does not exist yet), so use this build for your own files only. It is unsigned (Windows SmartScreen
will warn). HEIC and AVIF files are open-only: Save as copy writes PNG (JPEG for HEIC).

### Known limits

- There is no library.db (the backup manifests are the index), file identity and extended attributes are not
  carried over, and power loss (data never written to disk) is not modelled.
- The classical detector still gets hand-held receipts and some long receipts wrong (they are held, not written);
  on a second, independent set of synthetic scenes it fails about 40% of the time. Real-photo accuracy has not been
  measured beyond a small indicative set. Curved edges are bent by hand.
- Real touch input, screen readers, the native file dialog and drag-and-drop were not tested for the new screens;
  the window was driven through WebView2 remote debugging on synthetic images.
- No enhancement, no Convert command, no `--preset`. Windows 10/11 x64 only. English only.

### Verification

- Automated tests run on Windows, macOS and Ubuntu CI (core, kernels, detector, codecs, engine save and restore
  invariants including fault injection and the kill loop, curved-page oracles, 147 UI tests, fuzz regressions).
- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM. Check the download against
  `SHA256SUMS`.

## 0.0.2 (2026-10-05), pre-release, Windows only

A second early test build. Like 0.0.1 it is **not** the CLI-only v0.1.0 of [ROADMAP.md](ROADMAP.md)
milestone M2, none of the accuracy gates has been measured on real photos, and the confidence score is
still an uncalibrated heuristic. Treat it as a preview, not as something to trust with irreplaceable files.

### What changed

- **A better page finder.** It now handles low-contrast pages far better and finds long, thin receipts from
  their two long edges. On synthetic test images the failure rate fell from about 30% to under 2% for the
  earlier test set, but on a second, independent set of synthetic scenes it still fails about 40% of the
  time (long and strip receipts, partial frames, white desks). On a small hand-labelled set of real photos,
  5 of 15 crops are within 0.9 IoU. Hand-held receipts and some long receipts are still held with a wrong
  crop. A wrongly confident "Good" was not seen, but that is a small sample.
- **More input formats.** WebP and TIFF open in the standard build. The separate package (below) also opens
  **HEIC, HEIF and AVIF**. These formats are never replaced in place, because there is no writer for them
  yet: use "Save as copy" (written as PNG, or JPEG for HEIC) with the colour profile kept.
- **Scans with several photos or receipts** are detected by the engine, and are **held for review**; nothing
  is written until you accept the split. Save as copy writes one file per item (`name_01`, `name_02`, ...)
  at once, because a copy destroys nothing. The screens for choosing, editing and accepting items are
  **not built yet**: the current window shows only the first item of such a scan, and an in-place save of a
  held scan is refused with a generic message. All items are written or none, with crash recovery, and
  Restore original returns the scan byte for byte.
- One error code, `NOT_REPLACEABLE`, for a source that is never replaced in place (multi-page TIFF, a format
  with no writer), with the reason in the notice.
- **Stricter, safer decoding.** Fuzzing found and fixed: a crash on a rare kind of JPEG (4:2:0 with one scan
  per colour component is now refused as unsupported), an edit state that could be written but not read
  back, a size overflow in a HEIF header and a colour profile that could exceed its size limit. Truncated
  JPEGs and files smaller than their header claims are now refused as corrupt instead of being decoded
  with grey fill.
- Saved edits use a new, versioned format (v2) that old edits migrate into without loss. A build older than
  0.0.2 cannot read edits saved by this one.

### The package with HEIC, HEIF and AVIF

`AutoCrop-0.0.2-windows-x64.zip` contains the app, the command-line tool, three DLLs and a `libheif` plugin
folder. HEIC and AVIF files are parsed **inside the app**, because the sandboxed helper process of the plan
does not exist yet: use this build for your own files only. It is unsigned (Windows SmartScreen will warn).

### Known limits

- No screens for multi-item scans, no enhancement, no Convert, no command-line batch mode, no
  touch-specific testing. Windows 10/11 x64 only; macOS and Linux are not built for this release.
- Real-photo accuracy has not been measured beyond the small indicative set above.
- Strings are English only and not yet externalised.

### Verification

- Automated tests run on Windows, macOS and Ubuntu CI (core, image kernels, detector, codecs, engine save and
  restore invariants including fault injection at every step of the multi-item save, fuzz regressions).
  Interaction budgets, real-device touch behaviour and a clean-VM install were **not** measured, and the
  window itself was only checked to start.
- Built in GitHub Actions, **unsigned**, with no build attestation or SBOM. Check the download against
  `SHA256SUMS`.

## 0.0.1 (2026-10-02), pre-release, Windows only

The first public build: an early, owner-directed test build of the desktop app. It is **not** the
CLI-only v0.1.0 that [ROADMAP.md](ROADMAP.md) milestone M2 describes (that version number is still
unused), and none of M2's gates (G1) have been measured. Treat it as a preview to try, not as
something to trust with irreplaceable files.

### What it does

- Opens JPEG and PNG files, folders (with or without subfolders) and drag-and-drop. "Try sample
  images" creates synthetic receipts and documents with a spread of difficulty.
- Finds the page or receipt with a classical detector, shows a review grid (Needs review, All, Edited,
  Skipped, Failed, Saved) with Good, Check and Failed tiers and the reason an item was held, and lets you
  adjust the crop with corner, edge and move handles, a 0.1 degree ruler, 90 degree turns, compare,
  zoom and undo/redo.
- Saves by replacing the original **after** a verified automatic backup (the default), or as a copy in an
  `AutoCrop` folder. **Backups** restores originals, per file or per run, byte for byte, including after
  closing the app. A file edited since saving asks first (restore as copy, or replace anyway, which keeps
  the edited file).
- Everything runs locally. No network access, no telemetry, no account.

### Known limits

- JPEG and PNG only: no HEIC, TIFF, WebP or other formats. EXIF other than the orientation is dropped
  when a file is saved, and JPEG output is always re-encoded (quality 92).
- The confidence score is an **uncalibrated heuristic**. The detector is a baseline checked on synthetic
  images only; no accuracy has been measured on real photos, so expect to fix some crops by hand.
- The save path follows PLAN 2.7 in outline (temp file, verify, backup, re-stat, swap) but lacks the
  journal, crash recovery, `ReplaceFileW` and a free-space check (ROADMAP M2.83). If the app is killed in
  the middle of a save, an orphan `.autocrop-*.tmp` file can be left beside the original, which stays intact.
- No enhancement, multi-item splitting, Convert, command-line tool or touch-specific testing. Windows 10/11
  x64 only; macOS and Linux are not built or tested for this release.
- Strings are English only and not yet externalised (ROADMAP M3.51).

### Verification

- 125 automated tests pass on Windows, macOS and Ubuntu CI (core, image kernels, detector, codecs, engine
  save and restore invariants including a source changed after opening, backup byte-equality and restore
  after re-save). Interaction budgets, real-device touch behaviour and a clean-VM install were **not**
  measured.
- Built on the maintainer's machine, **unsigned** (Windows SmartScreen will warn), with no build
  attestation or SBOM. Check the download against `SHA256SUMS`.
