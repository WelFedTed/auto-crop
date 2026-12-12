# The `auto-crop` command line

`auto-crop` is the headless tool of Auto Crop: it crops, straightens and perspective-corrects photos
of documents, receipts and scans from a terminal or a script, using the same engine as the app.

**Status: pre-alpha (0.x).** The detector is a classical one and its confidence is an uncalibrated
heuristic: on a small hand-labelled set of real photos many crops were not within 0.9 IoU, which is
why the default is the strictest setting and a high share of images is held for review. The
command-line tool is not in a release package yet (it is part of the v0.1.0 milestone, ROADMAP M2):
build it from source with `cargo build --release -p auto-crop-cli`; the binary is
`target/release/auto-crop`. HEIC, HEIF and AVIF open only in a build with the `heif` feature
(`auto-crop --version` says which build you have). There is no enhancement, no OCR and no network
code: the tool never connects to anything.

- [Quickstart](#quickstart)
- [What happens to my originals](#what-happens-to-my-originals)
- [Reference](#reference): [inputs](#inputs), [output modes](#output-modes), [held results](#held-results-and-presets), [multi-item scans](#scans-with-several-items), [process](#process), [convert](#convert), [analyze](#analyze), [render](#render), [restore](#restore), [backups](#backups), [doctor](#doctor-and---version)
- [Exit codes](#exit-codes)
- [The run manifest](#the-run-manifest)
- [Interrupting, progress, platforms](#interrupting-progress-and-platforms)
- [What is not there yet](#what-is-not-there-yet)
- [Design notes](#design-notes)

## Quickstart

Try it on a copy of a folder first. A dry run shows what would happen and writes nothing:

```text
auto-crop process --dry-run receipts/
```

Write the results next to the originals instead of replacing them:

```text
auto-crop process --suffix _cropped receipts/          # receipts/a_cropped.jpg, ...
auto-crop process --output cleaned/ -r receipts/       # mirrors the folder tree under cleaned/
auto-crop process --copy receipts/                     # receipts/AutoCrop/a.jpg, ...
```

With no output option, `process` replaces each original **after saving a verified backup of it**, and
`restore` puts it back byte for byte:

```text
auto-crop process receipts/*.jpg                        # (PowerShell and cmd do not expand *: the tool does)
auto-crop restore receipts/a.jpg                        # one file
auto-crop restore --run 01a1103657c06520100387c0b987    # everything one run changed (the id is in the manifest)
```

Change the format (HEIC to JPG, TIFF or WebP to PNG...) with `convert`. It replaces each original
after a verified backup, like `process`, unless told otherwise:

```text
auto-crop convert --to jpg --dry-run photos/            # what would happen; nothing is decoded or written
auto-crop convert --to jpg -r photos/                   # IMG_0001.HEIC becomes IMG_0001.jpg, the HEIC goes to the backups
auto-crop convert --to png --copy scans/                # keep the TIFFs, write scans/a.png beside scans/a.tif
auto-crop convert --to jpg --output out/ --quality 85 photos/*.heic
```

A result the detector is not sure about is **held**: nothing is written for it and the run exits 4.
`analyze` says why, without writing anything:

```text
auto-crop analyze receipts/blurry.jpg
auto-crop analyze --json --emit-edit edits/ receipts/   # also writes edits/<name>.edit.json
auto-crop render --edit edits/blurry.edit.json -o fixed.jpg receipts/blurry.jpg   # your own corner edit
```

Check the machine and the build:

```text
auto-crop --version
auto-crop doctor
```

## What happens to my originals

This is the default and the reason for the rest of this page: **`auto-crop process` with no output
option overwrites your files.** It does so in a way you can undo.

1. The image is analysed and the result is rendered and encoded in memory. A JPEG crop that is exactly
   axis-aligned is made by moving the JPEG's coefficients (no re-encode, `jpeg.lossless`); everything
   else is rendered once and encoded once. EXIF orientation is written as 1, the colour profile is kept,
   and GPS is kept unless `--strip-location`.
2. The result is written to a temporary file in the same folder, made durable, read back and decoded;
   its size, format, pixel dimensions and orientation must be what was encoded. There must be room on
   the disk for it and for the backup, or nothing is written.
3. A **backup of the original** is copied into the backup store and verified against the hash taken
   when the file was read. No verified backup, no write.
4. The file is checked once more (it must still be what was read) and the temporary file replaces it
   in one atomic step (`ReplaceFileW` on Windows). The original's modification time is kept.
5. The backup is recorded as belonging to that output, so `restore` can tell an untouched result from
   one you edited afterwards.

If anything fails before step 4 the original is untouched and the item is reported as failed. A Ctrl+C
finishes the file in progress and stops, so each file is either as it was or fully replaced with its backup
in place. After a crash (a power cut, a kill) the same holds for the file itself: each save is journalled,
and the next start of `process` or `restore` (or of the app) finishes it or puts the old bytes back from the
backup; a scan that was being split into several files is written together or not at all.

**Where the backups are, and for how long.** `%LOCALAPPDATA%\AutoCrop\backups` on Windows,
`~/Library/Application Support/AutoCrop/backups` on macOS, `$XDG_DATA_HOME/auto-crop/backups` on Linux
(or under `--home DIR` / `AUTO_CROP_HOME`). They hold **full copies of your originals**, so treat the
folder like the originals. A backup is kept 30 days by default (the app's setting, which this tool
reads); `auto-crop backups purge` deletes backups on request, and a backup past its retention is
removed at the start of a later `process` run (never by `restore`, `analyze`, `render`, `backups list`,
`backups show`, `doctor` or `--dry-run`: the backup you are about to restore is not deleted first). A real
`restore` or `process` first finishes or undoes a save that a crash interrupted.

**Undoing.** `auto-crop restore <file>` puts the original back. If you have edited the result since,
it stops (exit 3) rather than overwrite your edit: `--if-modified copy` restores beside it as
`name (restored).ext`, `--if-modified backup` restores anyway and keeps your edited file inside the
backup entry. A restore is itself reversible for the same reason.

**What is never replaced.** A file is replaced in place only when this build can write its format
back without losing content: JPEG, PNG, a single-page 8-bit TIFF and a lossless still WebP, single
frame. A lossy WebP (this build's WebP writer is lossless only), a 1-bit TIFF, a 16-bit or transparent
source, a TIFF with Exif or GPS directories (the TIFF writer does not carry them), an animated or
multi-page file, a BMP, HEIC, HEIF or AVIF source is **skipped** (`NOT_REPLACEABLE`, with the reason in
the notices: `webp.lossy`, `tiff.low_depth`, `tiff.exif_not_carried`, `depth.reduced_to_8`, ...) and
stays byte-identical; use `--output`, `--suffix` or `--copy` to get a copy (the source's own format when
it can be written back, PNG otherwise, JPEG for HEIC). Replacing an original with a file in
another format is a different command, [`convert`](#convert), because there you chose the new format;
`process --format` still needs a copy mode.

**What is never written.** Results below the cut-off, failed detections and multi-item scans that were
not accepted are held: no file, no backup (see [held results](#held-results-and-presets)).

**Copies.** `--output`, `--suffix` and `--copy` never touch an original and never overwrite an existing
file (a taken name gets `(2)`, or the image is skipped with `--if-exists skip`). They need no backup.

**Dry run.** `--dry-run` decodes and analyses and prints the plan; it writes no output, temporary
file, backup, journal entry, settings or notice record, and starts no purge. (If you ask for
`--manifest FILE` that file is written: it is the answer.)

**The notice.** The first time a run is about to replace originals it prints a short note to stderr
saying so, where the backups are and how to restore. It never blocks a script and never goes to
stdout; it is recorded as shown (`cli-notice-ack` in the config folder) and not repeated. `--quiet` and
`--no-config` do not show or record it.

## Reference

Global options, accepted before or after the command: `-q, --quiet`, `-v, --verbose`, `--json`,
`--ndjson`, `--home DIR` (also the environment variable `AUTO_CROP_HOME`), `--no-config`, `-h, --help`.
`-V, --version` and `help [command]` are commands of their own. Options are `--name value` or
`--name=value`; `-x` short forms may be clustered (`-rn`) and take an attached value (`-j4`); `--` ends the
options. `stdout` carries machine output only (`--json`, `--ndjson`, the report of `analyze`, the
listings); progress, warnings and summaries go to `stderr`.

The tool reads `settings.toml` only for the backup retention (and `--no-config` ignores even that),
so a run is reproduced by its command line and a toggle in the app never changes what a script does.

### Inputs

`process` and `analyze` take any number of files, folders and patterns:

- A **folder** is searched for images; with `-r`/`--recursive` also its sub-folders, up to
  `--max-depth N` levels (default 64). `--max-files N` (default 50000) stops the search and says so.
- **Patterns** (`*`, `?`, `[abc]`, `[a-z]`, and `**` for any number of folders) are expanded by the tool,
  because `cmd.exe` and PowerShell do not. A pattern that matches nothing is a failed input
  (`NO_MATCH`). Names starting with a dot are not matched by a wildcard.
- `--include GLOB` and `--exclude GLOB` (repeatable) filter by file name.
- **Links are never followed**: symbolic links, junctions and other reparse points (OneDrive
  placeholders too) are skipped and counted, so a loop cannot hang the walk and no file is reached twice.
- A walk skips hidden and system entries, the tool's own temporary files, folders called `AutoCrop` (the
  `--copy` output) and the backup store, and counts them.
- Files in a walk that are not images this build reads (`.txt`, `.pdf`, `.gif`...) are **ignored and
  counted** (`ignored_non_image`), not reported one by one. A file *named* on the command line that is
  not a readable image type is a skipped input (`UNSUPPORTED_FORMAT`); a file that is named but missing is
  a failed one (`NOT_FOUND`). Image types are matched by extension, then the content is sniffed: a
  `.jpg` that is not an image is skipped as unsupported, a damaged one fails as `CORRUPT`.
- A file is taken once however many routes lead to it.
- Files the tool wrote in an earlier run (found by hash in the backup store) are skipped as
  `ALREADY_PROCESSED`, so running a folder twice does not crop the crops. `--reprocess` takes them again.
- Paths may be any Unicode and longer than 260 characters on Windows. A command-line argument that is not
  valid Unicode is read lossily.

### Output modes

At most one of:

| Option | What is written |
|---|---|
| (none) or `--in-place` | The original is replaced after a verified backup. Needs a writable backup folder (exit 6 before anything is touched if it is not). |
| `--output DIR` (`-o`) | `DIR/<path relative to the folder you gave>`; the tree is mirrored. Files named directly go flat into `DIR`. |
| `--suffix TEXT` | Beside the original as `<name>TEXT.<ext>`. |
| `--copy` | `<folder of the original>/AutoCrop/<name>.<ext>`. |

For the three copy modes: `--name-template T` sets the file name (`{name}`, `{n}`, `{ext}`; the extension is
added if the template has no `{ext}`), `--if-exists keep-both|skip` says what to do when a name is taken
(default `keep-both`: the stem gets `(2)`), `--format jpg|png|tiff|webp|pdf|avif|keep` sets the format (default: the source's
when this build can write it back as itself, else PNG, JPEG for HEIC). WebP is lossless; AVIF is lossy (a build with the `avif` feature; `--avif-speed 0-10`, default 8, and
`--avif-chroma 420|444`, default 420, tune it; the quality is the AVIF scale, presets 60/75/88); a PDF holds one
page (a JPEG for a colour picture, a lossless page for an enhanced grey one, a CCITT Group 4 page with
`--one-bit`), sized from the pixel density (300 dpi when the source has none). `--tiff-compression
none|lzw|deflate|packbits` picks the compression of TIFF output (default: the source TIFF's own, else `lzw`); `--one-bit` writes an
enhanced black-and-white page (`--enhance document|receipt`) as 1-bit CCITT Group 4 in a TIFF or PDF and
refuses every other output (`UNSUPPORTED_OUTPUT`), never writing an 8-bit file silently. `--quality small|balanced|best|1-100` sets the JPEG quality in every
mode: a preset is taken from the source's own quality (balanced: its estimate plus 5, kept within 80 to 95; small: minus
10, 60 to 85; best: plus 10, 90 to 97; 90, 80 and 95 when the source has no standard tables), a number is used as given
(default balanced). `--strip-location` drops GPS, XMP and IPTC metadata from every file written (the colour profile is
kept); `--max-pixels N` refuses images larger than N pixels (default 100 million, at most 500 million; `TOO_LARGE`).
Replacing an original in another format is not available (usage error). `--margin PERCENT` grows (or, negative, trims) every crop by PERCENT of its size on each
side (a scale about the crop's centre, clamped to the image); it applies in every mode.

A scan with several items is written as `name_01`, `name_02`... (zero-padded to at least two digits), in
reading order.

### Held results and presets

Only results that are good enough are written (decision B4); a held result is reported, never written,
and **no option forces it**:

- A single crop is written when its confidence is **Good** at the run's cut-off. The score is an
  *uncalibrated* heuristic from 0 to 1; a hold reason raised by the detector (partial frame, weak edge...)
  also makes it Check whatever the score. Below 0.60, or a forced failure, is Failed in every mode.
- `--triage strict|balanced|aggressive` picks the cut-off: **strict** 0.95 (the default), **balanced** 0.90
  (experimental until the accuracy gate is measured), **aggressive** 0.80. `--min-confidence SCORE`
  sets it directly (0.60 to 1.0).
- No quad found: held as `DETECTION_FAILED`. Below the cut-off: `LOW_CONFIDENCE`. The detector's own
  reasons are listed in `reasons`.
- The held share is high by design while the detector is classical and uncalibrated; `analyze` shows the
  numbers per image.

### Scans with several items

A flatbed scan holding several photos or receipts is found by the engine and becomes several files.
`--split auto|always|never` (default `auto`) says whether to look (`never` treats the scan as one item), and
`--profile photos|receipts` what the items are (default `photos`).

- **Replacing the scan** is held (`SPLIT_HELD`) unless you pass `--accept-splits` *and* every item is Good
  at the strict cut-off. Then the scan is backed up and replaced by `name_01`, `name_02`..., all written or
  none; `restore` returns the scan, and `restore --derived remove` moves the unchanged derived files into
  the backup too (changed ones are always kept).
- **Copies** (`--output`, `--suffix`, `--copy`) of a split scan are written without acceptance: they
  destroy nothing. (A held *single* image is not written in any mode.)

### `process`

```text
auto-crop process [options] <file|folder|pattern>...
```

Options: the [input](#inputs) and [output](#output-modes) options above, the detection options
(`--triage`, `--min-confidence`, `--margin`, `--split`, `--profile`, `--accept-splits`), and

| Option | Meaning |
|---|---|
| `-n`, `--dry-run` | Analyse and print the plan; write nothing. Same statuses, codes and output names as the real run. |
| `--reprocess` | Take files that are outputs of an earlier run again. |
| `-j`, `--jobs N` | Images processed at once (default: half the cores, at most 4). The result does not depend on N. |
| `--mem-limit MB` | Cap on the decoded pixels of the running jobs (default: a quarter of the RAM, at most 4 GB, at most half of the free RAM). An image larger than the cap runs alone. |
| `--manifest FILE` | Also write the [run manifest](#the-run-manifest) to FILE (atomically). |
| `--hold-exit-zero` | Exit 0 when the only problem is held items. |
| `--progress auto\|always\|never` | The progress line on stderr (default: only on a terminal). |
| `--enhance original\|clean\|document\|receipt\|auto` | [Enhance the pages](#enhancement---enhance). Default `original`: no pixel is changed. |
| `--enhance-strength N` | How much of the enhancement to apply, 0 to 100 percent (default 100). Needs `--enhance`. |
| `--json`, `--ndjson` | The manifest as one document, or one event per line, on stdout. |

Reports on stderr: failed items always; held and skipped items and a summary unless `--quiet`; every item with
`--verbose`.

#### Enhancement (`--enhance`)

Enhancement flattens uneven lighting and whitens the paper of a receipt or a document, and can turn it into
black on white. It is **never applied unless the run asks for it**: the default is `--enhance original`, a
preset never turns it on, and `analyze` only reports what it would suggest. The modes:

| `--enhance` | What it does | Output |
|---|---|---|
| `original` | Nothing. The pixels are never touched (a JPEG still takes the lossless path). | as the source |
| `clean` | Flatten the lighting, whiten the paper, set the levels; colour is kept. | colour, the source's format and colour profile |
| `document` | Flatten, then a local threshold (Sauvola) with anti-aliased edges: black on white. | one 8-bit grey channel |
| `receipt` | Flatten, stretch the contrast, then a local threshold tuned for faint thermal print (NICK). | one 8-bit grey channel |
| `auto` | **The one place an enhancement is applied automatically**, and only because this run asked for `auto`: per crop, apply *only what `analyze` reports as its suggestion* (`clean`, for a page that looks like a receipt or a document and would visibly improve); a crop the engine would leave alone (a photograph, an already clean scan) stays `original`. | as `clean`, or unchanged |

`--enhance-strength N` blends the result with the original (`0` is the original, `100` the mode itself).

- The order on a save is geometry (one resample from the full-resolution source; a straight crop, a curved
  page or a grid) -> flatten -> threshold -> encode. Estimates come from each crop's own pixels, so on a scan
  with several items they never mix.
- An enhanced crop is **re-encoded** (the lossless JPEG path is only for `original`), and its output is
  verified like every other. A JPEG keeps its quality settings, but a grey JPEG is never written below
  quality 90. **PNG is the recommended format for `document` and `receipt`** (lossless, keeps faint marks):
  use `--format png` with a copy mode, or expect the notice `enhance.png_recommended` on a JPEG.
- `document` and `receipt` write one grey channel and **drop the colour profile** (notice
  `enhance.icc_dropped`); `clean` keeps the source's colour space and profile byte for byte. EXIF and the
  rest of the metadata follow the usual rules (`--strip-location`).
- The originals are overwritten as always: after a verified backup, and `restore` brings them back byte for
  byte. A held result (low confidence, a split scan not accepted) is not enhanced and not written.
- The manifest lists what each written crop got in `items[].enhance` (`clean:100`, `document:80`, `original`)
  and the choice in `run.options.enhance`; the notices (`enhance.icc_dropped`...) are in `reasons`.
- Measured on synthetic receipts and documents under uneven light, a cast shadow, thermal fade, a dim noisy
  exposure and a warm lamp with the same Tesseract 5 everywhere ([docs/perf/enhance.md](perf/enhance.md)):
  `clean` never made a slice worse and read best; `document` made thermal-faded prose unreadable before the
  fix noted there, which is why `auto` suggests `clean` and leaves the black-and-white looks to the person.
  These are synthetic degradations, not photographs.

#### One PDF of the crops: `process --pdf`

```text
auto-crop process --pdf FILE.pdf [--order name|given] [--dpi N] [--page-size fit|a4|a5|letter|WxHmm] [--page-margin MM] [--upscale] [--title TEXT] [--enhance ...] [--quality ...] [--one-bit] <file|folder|pattern>...
```

Every crop that would be written becomes a **page of one PDF** instead of a file: the originals are only read (no backup is made or needed), an existing `FILE.pdf` is **never replaced** (the document is saved as `FILE (2).pdf` and the manifest says `renamed`), and the PDF is verified by reading it back before it gets its name (one page in memory at a time, so a large set does not need much memory). It cannot be combined with `--in-place`, `--output`, `--suffix`, `--copy`, `--format`, `--name-template` or `--if-exists` (usage error, exit 2).

| Option | Meaning |
|---|---|
| `--pdf FILE` | The document to write (a name ending in `.pdf`; the folder must exist). Run `--dry-run` to see the planned name. |
| `--order name\|given` | Page order: `name` (default) sorts by file name with numbers as numbers (`scan2` before `scan10`); `given` keeps the order of the inputs on the command line (a folder's files by name). A scan's own crops keep their reading order. |
| `--dpi N` | Sizes every page from N dpi (36 to 1200). Default: each picture's own density, 300 dpi when it has none (`pdf.dpi_assumed`). |
| `--page-size fit\|a4\|a5\|letter\|WxHmm` | `fit` (default): every page is its picture's size (pixels over the density times 72 points). `a4` (595.28 x 841.89 pt), `a5` (419.53 x 595.28 pt) or `letter` (612 x 792 pt), or your own sheet as `100x150mm`, `10x15cm` or `4x6in` (each side 20 to 1200 mm; the manifest keeps it as `page_size: custom` and `page_size_mm`): every page is that sheet, turned to landscape for a picture that is wider than tall; the picture is centred, **shrunk to fit** and **never enlarged** past its own resolution (a small crop stays its natural size in the middle of the sheet), unless `--upscale`. |
| `--page-margin MM` | Blank border on every side of a fixed page (`a4`, `a5`, `letter` or a size), in millimetres (0 to 50, default 0). A usage error with `fit`, where the page is the picture. |
| `--upscale` | Let a picture grow past its own resolution to fill the box inside the margins of a fixed page. Needs a fixed `--page-size` (not `fit`). |
| `--title TEXT` | The `Title` of the document. Default: the file name without `.pdf`; an empty `--title ""` writes no title. The information dictionary otherwise holds `Producer (Auto Crop)` only (no creation date, no author, no source path), so equal input gives equal bytes. |
| `--enhance`, `--quality`, `--one-bit` | As for `process`: an enhanced black-and-white page is a lossless page (a Group 4 page with `--one-bit`); a colour page is a JPEG page at `--quality`. An unedited JPEG crop that can be cut without re-encoding is embedded as it is (`pdf.jpeg_pass_through`). |

Held images (low confidence, a failed detection, an unaccepted split) are left out and listed, as ever (exit 4). If a page cannot be written, or the run is cancelled, **no document is written** and the pages' images are reported `failed` (or `skipped`, `CANCELLED`). The manifest has a top-level `pdf` object (`path`, `pages`, `bytes`, `renamed`, `order`, `dpi`, `page_size`, `page_size_mm`, `page_margin_mm`, `upscale`, `title`, `pass_through_pages`, `notices`), `summary.files_written` is 1, and each page's image has the document as its output. The images are analysed by the usual worker pool (`--jobs`); the pages are written one image at a time in page order.

### `convert`

```text
auto-crop convert --to jpg|png|tiff|webp|pdf|avif [options] <file|folder|pattern>...
```

Converts images to JPEG, PNG, TIFF, WebP (lossless), PDF (one page per file) or AVIF (lossy, a build with the `avif` feature): HEIC, HEIF and AVIF (a build with the `heif` feature, the HEIC package),
TIFF, WebP, BMP, PNG and JPEG. No crop, no detection, no enhancement. Options: the [input](#inputs) options
above, and

| Option | Meaning |
|---|---|
| `--to jpg\|png\|tiff\|webp\|pdf\|avif` | The format to convert to. Required. TIFF is 8-bit grey or RGB with the source's profile and density; WebP is lossless (VP8L); PDF holds the picture as a JPEG page; AVIF is lossy, 8-bit, 4:2:0 (grey pages 4:0:0) with the profile byte-exact and the EXIF carried (Orientation 1), and adds the notice `avif.lossy`. A build without the `avif` feature refuses it as a usage error (exit 2). |
| `--avif-speed 0-10` | AVIF encoder speed (default 8; about 7 s for 12 MP on a 12-thread desktop, 13 s at 6). |
| `--avif-chroma 420\|444` | AVIF chroma layout of colour pages (default 420; 444 keeps thin coloured text clean, about 40% larger). |
| `--tiff-compression none\|lzw\|deflate\|packbits` | Compression of a TIFF output (default: the source TIFF's own, else `lzw`). |
| `--one-bit` | Write enhanced black-and-white pages as 1-bit CCITT Group 4 (TIFF, PDF); see `process`. |
| `--quality small\|balanced\|best\|1-100` | JPEG quality: a preset taken from the source's own quality when it is a JPEG (default balanced), or a fixed number. PNG is lossless. |
| `--colour srgb\|preserve` | `srgb` (default) turns the colours of a source with a wide-gamut profile (Display P3 from an iPhone HEIC, Adobe RGB) into sRGB, relative colorimetric, and the file carries an sRGB profile; a profile that already is sRGB is kept byte for byte, and a source with no profile is taken to be sRGB. `preserve` leaves the pixels and the source's profile exactly as they are. A profile that cannot be read is kept with the notice `colour.profile_unusable`. |
| `--in-place` | Replace each original with the converted file after a verified backup. The default. |
| `--copy` | Keep the originals and write each converted file beside its original (`IMG_0001.heic` stays, `IMG_0001.jpg` appears). |
| `-o`, `--output DIR` | Write the converted files into DIR (the folder tree is mirrored) and keep the originals. |
| `--reencode` | Also convert files that already are in the target format (a JPEG to a new JPEG to change its quality). Without it they are skipped (`SAME_FORMAT`). A re-encoded file keeps its name and is replaced after a backup, or gets `(2)` in a copy mode. |
| `--strip-location` | Drop GPS, XMP and IPTC from the converted files. Other EXIF is kept. |
| `--max-pixels N` | Refuse images larger than N pixels (default 100 million, at most 500 million). |
| `-n`, `--dry-run` | Read the headers and print the plan (the new name of each file, the status and codes); decode and write nothing at all, no backup, no journal, no temp file. |
| `-j`, `--jobs N`, `--mem-limit MB`, `--manifest FILE`, `--progress ...`, `--json`, `--ndjson` | As for `process`. |

**What a conversion does to the picture.** The pixels are decoded once. EXIF orientation is applied once and
the output says orientation 1 (for HEIC the turn comes from the file's `irot` and `imir`; its EXIF tag is
ignored, so a rotation is never applied twice). EXIF is carried to JPEG and PNG (PNG as an `eXIf` chunk) with
the orientation reset and the sizes rewritten, `ColorSpace` set to 1 when the colours were converted to sRGB;
`--strip-location` removes GPS (and, for JPEG, XMP and IPTC). Transparency is composited over white
(`alpha.flattened`): neither output has an alpha channel. More than 8 bits per channel are reduced to 8
(`depth.reduced_to_8`). A HEIC with several images converts the first (`heic.multi_image`); a Live Photo's
still is converted and its paired `.MOV` is never read, moved or changed (`livephoto.video_untouched`).
The file's modification time is kept.

**What is never replaced.** A source with several frames (animated WebP, multi-page TIFF, a HEIC or AVIF with
several images or a sequence) and a CMYK source are **skipped** (`NOT_REPLACEABLE`, with the notice that says
why) in the default mode and stay byte-identical; with `--copy` or `--output` their first frame is converted
and the notice is on the result. A HEIC, HEIF or AVIF file in a build without the decoder is skipped as
`HEIF_UNAVAILABLE`, and `convert` says so on stderr; `auto-crop doctor` shows whether this build has it. A
file that is not an image, or an image format this build does not read (GIF, JPEG XL), is `UNSUPPORTED_FORMAT`.

**Safety.** The default replaces the original by the protocol of [What happens to my
originals](#what-happens-to-my-originals): encode and verify a temp file, back up the original (verified),
commit the new file under a name that is not taken (`IMG_0001 (2).jpg` if `IMG_0001.jpg` exists; nothing is
overwritten), then remove the original. Each step is journalled and a crash is recovered at the next start.
`auto-crop restore IMG_0001.jpg` (the converted file or the original's path) brings the original back; with
`--derived remove` the converted file moves into the backup entry too, with `--derived keep` (the default) it
stays. A file whose content is another format than its name says (a HEIC called `.jpg`) is converted under its
own name. `--copy` and `--output` change nothing that exists.

Exit codes are `process`'s; `convert` never holds anything, so it never exits 4. Skipping is by choice and
exits 0.

### `analyze`

```text
auto-crop analyze [options] <file|folder|pattern>...
```

Detection only: no image is written and no store is touched. For each image: size, the crops (corner
quad as fractions of the image, EXIF-oriented, turn, fine angle), the confidence at the cut-off and what
`process` would do (`write` or `held`). Takes the input and detection options, `--jobs`, `--mem-limit`,
`--timings` (per-stage milliseconds) and `--emit-edit DIR`, which writes `DIR/<name>.edit.json`, the
edit state `render --edit` applies. `--json` prints one document (`schema: auto-crop/analysis`),
`--ndjson` one event per image. Held results are a report, not a failure: exit 0 (3 for failed inputs, 5 for no input).

Each crop also carries `enhance_suggestion` when [enhancement](#enhancement---enhance) would visibly help it:
the mode (`clean`), the reasons (`uneven_light`, `dull_paper`, `colour_cast`, `faded_print`), the
black-and-white look that fits (`black_and_white`: `receipt` for a long thin page or faded print, else
`document`, with what it writes), and the numbers measured on the page. The key is absent for a crop to leave
alone (a photograph, a clean black-on-white scan). Nothing is applied or written by `analyze`.

A crop that holds a picture inside a border of the page's own colour (a print on a wide white mat, a
photograph with a white edge) also carries `trim_to_content`: whether **Trim to content** is available in the
editor, the picture's outline (`quad`, same convention as the crop's), the proposal's `confidence` (0.5 to
0.95, uncalibrated) and `reason` (`mat` or `thinBorder`). The detector still answers with the paper edge
(held, `DETECTORS_DISAGREE`); the key is absent for every other page, and there is no `process` option that
trims: it is an editor action a person chooses.

### `render`

```text
auto-crop render [options] --output <file> <image>
```

Writes the crop of one image to a file you choose, without touching the source and without the backup
store. The crop is the detector's, or the edit state of `--edit FILE` (an `analyze --emit-edit` file,
possibly corner-edited by hand). For the same format and quality the bytes equal `process`'s. `render`
writes what it is asked to even when `process` would hold the result (it says so on stderr, and `--json` has
`would_hold`); it refuses only what cannot be done: no crop (exit 3), an output that exists (`--force`
replaces it), an output that is the source (exit 2). A scan with several items writes `name_01`,
`name_02`... beside the given name. The format is `--format`, else the output's extension (`.jpg`, `.png`, `.tif`, `.webp`, `.pdf`),
else the source's. Prints the output paths on stdout (or `--json`).

### `restore`

```text
auto-crop restore [options] <file|backup-id>...
auto-crop restore [options] --run <run-id>
```

Puts originals back. A file argument finds the latest saved backup whose original path, or (for a split scan)
one of whose outputs, is that file; an id (28 hexadecimal digits) names a backup; `--run` restores every
saved backup of a run, oldest first. `--if-modified fail|backup|copy` (default `fail`) says what to do when the
file changed since it was saved; `--derived keep|remove` what to do with the files of a split scan.
`--dry-run` reports what would happen (`would_restore`, and whether the file is `as_saved`, `modified`,
`missing` or already the `original`) and changes nothing. A backup that was already restored is skipped
(`ALREADY_RESTORED`); one that does not exist is `NO_BACKUP`. Exit 3 if anything failed.

### `backups`

```text
auto-crop backups list [--json]
auto-crop backups show <id> [--json]
auto-crop backups purge (--expired | --older-than DAYS | --id ID... | --all) [--yes] [--dry-run]
```

`list` and `show` never purge and never write. `purge` is the only command that destroys stored
originals: choose exactly one selection, and confirm with `--yes` (or answer at a terminal; without a
terminal and without `--yes` it refuses, exit 2). It never deletes a backup that is still being committed, nor (except
by an explicit `--id`) one that is pinned in the app. `--dry-run` lists what would go.

### `doctor` and `--version`

`auto-crop --version` prints the version and commit, the target, the features of this build, the formats
it decodes and writes, and that no network code is linked. `auto-crop doctor` (`--json` too) reports the CPU
and the **AVX2 floor** (Auto Crop is built and tested for CPUs with AVX2; `process`, `analyze` and `render` exit 6
on one without it), RAM and the memory cap, the backup store (path, entries, bytes, interrupted saves that the next
start will finish), the settings file, the decoders, the HEIF libraries when built in, the **sandbox level**
(HEIC and AVIF decode in the `auto-crop-worker` beside the executable; `doctor` starts one worker and prints
the level the worker itself reports, what it saw when it tried to open a file, connect and spawn from inside,
and the confinement attempt that worked; `AUTOCROP_DECODE=inproc|worker|auto` switches it, default `auto`;
without a worker the level is `none` and the text says so) and that no webview is needed. It never creates
or writes anything of yours (on Windows the first worker start copies the worker and its DLLs into
`%LOCALAPPDATA%\AutoCrop\worker-stage`, a private folder, so the AppContainer can run them).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | All written, or skipped by choice (already processed, a format that is never replaced, `--if-exists skip`). |
| 1 | An internal error: a bug. |
| 2 | A usage error: the command line was wrong. Nothing was touched. |
| 3 | Some items failed (corrupt file, missing path, disk full...); the others may have succeeded. |
| 4 | No failures, but items were held for review (or the detection failed). Nothing was written for them. `--hold-exit-zero` makes it 0. |
| 5 | No supported input was found. |
| 6 | A precondition failed before anything was written: no AVX2, an unwritable backup folder or manifest path. |
| 130 | Interrupted (Ctrl+C or a termination signal) after a clean stop. |

When several apply: 130, then 1, then 3, then 4, then 5. `analyze` never exits 4. `restore` and `backups`
use 0, 2 and 3 (and 130).

## The run manifest

`process --json` prints, and `--manifest FILE` writes, one JSON document. `--ndjson` prints the same data as a
stream of events, each one line, each with `"v": 1`:
`{"t":"start", "tool", "run_id", "items", "dry_run"}`, then one `{"t":"item", ...}` per image (in completion order;
the fields are those of an entry of `items` below), then `{"t":"end", "summary", "exit_code", "exit_name", "cancelled"}`.

The schema is [schema/run-manifest.v1.schema.json](schema/run-manifest.v1.schema.json) (JSON Schema, checked
in CI against real runs). **Version 1 only ever gains fields**: ignore the ones you do not know. A
breaking change would be version 2 with a different `schema` value or `v`.

```json
{
  "schema": "auto-crop/run-manifest", "v": 1,
  "tool": { "name": "auto-crop", "version": "0.0.2" },
  "run": { "id": "...", "started": "2026-10-06T07:55:59Z", "finished": "...", "dry_run": false,
           "cancelled": false, "exit_code": 4, "exit_name": "held", "options": { "mode": "in_place", "triage": "strict", "cutoff": 0.95, "..." : "..." } },
  "summary": { "items": 3, "saved": 1, "held": 1, "failed": 0, "skipped": 1, "files_written": 1,
               "ignored_non_image": 0, "links_skipped": 0, "hidden_skipped": 0, "filtered_out": 0, "truncated": false },
  "items": [ { "index": 0, "input": "C:\\photos\\a.jpg", "status": "saved", "code": null, "reasons": [], "detail": null,
               "confidence": { "score": 0.983, "band": "good", "reasons": [] },
               "crops": 1, "split": false, "written": true,
               "outputs": [ { "path": "C:\\photos\\a.jpg", "bytes": 101866, "width": 744, "height": 705, "format": "jpeg" } ],
               "backup_id": "01a1103659a2f0e82835be2ed711",
               "ms": { "read": 0.4, "analyse": 412.6, "write": 85.6, "total": 498.9 } } ],
  "warnings": []
}
```

- `status` is one of `saved`, `held`, `failed`, `skipped`. In a dry run the statuses and output paths are those
  of the real run and `written` is `false` (`run.dry_run` is `true`).
- `code` is **one registry code** for a held, failed or skipped item; it is never English. `reasons` are further
  codes: the detector's hold reasons (`PARTIAL_FRAME`, `WEAK_EDGE`, `NO_QUAD`...) and notices such as
  `tiff.multi_page` or `format.write_unavailable`. They never hold anything on their own. `detail` is text for
  people and may change.
- `index` is the item's position (inputs that gave nothing come first, then the files in the order found); it is
  stable whatever `--jobs` is. `input` is the path as given (or walked); `outputs[].path` is absolute. Paths are
  UTF-8 (a path that is not valid Unicode is written lossily).
- `run.id` is also the id of the backup run: `auto-crop restore --run <id>`. `backup_id` is the backup of this
  original (`auto-crop backups show <id>`); it is `null` for held, skipped and copied items.
- `confidence.score` is **uncalibrated**; `band` is `good`, `check` or `failed` *at this run's cut-off*.
- `run.command` is `process` or `convert` (a manifest without it is a `process` run). A `convert` manifest
  has the same shape: `run.options` is then `{ "mode": "in_place|copy|output", "to": "jpg|png", "colour":
  "srgb|preserve", "quality", "strip_location", "reencode", "max_pixels", "recursive", "jobs" }`, every item has
  `crops: 1` for a converted file, `confidence: null` and `split: false`, `reasons` hold the notices
  (`alpha.flattened`, `colour.converted_to_srgb`, `depth.reduced_to_8`, `heic.multi_image`,
  `livephoto.video_untouched`, and `sandbox.reduced` or `sandbox.none` when a HEIC or AVIF file was decoded
  with a weaker sandbox or none: it was still converted, decision B25...), `outputs[0]` is the converted file (`format` `jpeg`, `png`, `tiff`, `webp`, `pdf` or `avif`, its pixel
  size) and a `convert` object says `{ "from", "to", "bytes_in", "bytes_out", "icc": "none|srgb|other" }`
  (`icc` is what the output embeds). `backup_id` is set for a replaced original. Added to version 1 with `convert`,
  additively: a `process` manifest only gains `run.command`.

**Codes.** From the engine (`ErrKind`): `CORRUPT`, `UNSUPPORTED_FORMAT`, `TOO_LARGE`, `UNREADABLE`, `READ_ONLY`,
`DISK_FULL`, `FILE_IN_USE`, `VERIFY_FAILED`, `BACKUP_FAILED`, `SOURCE_CHANGED`, `NO_CROP`, `INTERNAL_PANIC`, and the
rest of its registry. From this tool:

| Code | Status | Meaning |
|---|---|---|
| `LOW_CONFIDENCE` | held | The score or a hold reason puts the crop below the cut-off. |
| `DETECTION_FAILED` | held | No usable page was found (or the band is Failed). |
| `SPLIT_HELD` | held | A scan with several items was not accepted for replacement. |
| `ALREADY_PROCESSED` | skipped | The file is an output of an earlier run (`--reprocess` overrides). |
| `NOT_REPLACEABLE` | skipped | The source is never replaced in place (format with no writer, multi-page). |
| `UNSUPPORTED_FORMAT` | skipped | Not an image this build reads. |
| `HEVC_DECODER_MISSING`, `UNSUPPORTED_HEIF_CODEC` | skipped | A HEIC without the HEVC decoder; a HEIF coded as AVC, JPEG, JPEG 2000 or VVC, which this build cannot decode. The file is left as it is. |
| `CANCELLED` | skipped | The run was interrupted before this file. |
| `EXISTS` | skipped | `--if-exists skip` and the name was taken. |
| `LINK` | skipped | A link or junction named directly. |
| `SAME_FORMAT` | skipped | `convert`: the file already is in the target format (`--reencode` converts it anyway). |
| `HEIF_UNAVAILABLE` | skipped | `convert`: a HEIC, HEIF or AVIF file in a build without the HEIC decoder. |
| `NOT_FOUND` | failed | The named path does not exist. |
| `NO_MATCH` | failed | A pattern matched nothing. |
| `MODIFIED_SINCE_SAVE`, `NO_BACKUP`, `ALREADY_RESTORED` | restore | See [restore](#restore). |

## Interrupting, progress and platforms

**Ctrl+C** (and SIGTERM and SIGHUP on Unix) stop the run cleanly: no new image is
started, the one in progress is finished (its write is never abandoned half way) or left untouched, the report
and the manifest are written, and the exit code is 130. A second Ctrl+C only repeats the message. The files
are either as they were or fully replaced with their backup in place, so `restore --run` always works.

**Progress** is one updating line on stderr when stderr is a terminal (or `--progress always`), erased before any
other line. `--quiet` prints only failed items; `--verbose` every item. There are no colours.

**Windows**: the output is UTF-8 and file names with accents or CJK characters round-trip through `--json`; long
paths work. The executable is a console program separate from the app's. **No network**: the binary links no
HTTP, TLS or socket code (`cargo xtask ci-guards` enforces it for this crate).

**Environment**: `AUTO_CROP_HOME` (same as `--home`). For tests only: `AUTO_CROP_FORCE_NO_AVX2` simulates a CPU
without AVX2, `AUTO_CROP_TEST_DELAY_MS` and `AUTO_CROP_TEST_CANCEL_AFTER` slow down and cancel a run the way
Ctrl+C does.

## What is not there yet

From [PLAN 2.12](plan/02-architecture.md) and ROADMAP M2, not implemented in this tool yet (each is a
roadmap item, not a promise of a date): `--preset receipt|document|photo|flatbed|convert-only` and the
`convert` command, `--content-tight`, `--deterministic`,
`--require-sandbox`, `--dpi`, `--bits`, `--colour`, `--if-exists replace`, `--follow-symlinks`, `backups
reindex`, `eval`, shell completions and man pages, and the batch scheduler shared with the app
(M5.20). Replacing an original with a file of another format is not available. The engine commit protocol
is the app's: this tool calls the engine's save and restore, it has no write path of its own for originals.
Of the numbers in this page, the default job count, the memory cap and the cut-offs
are provisional.

## Design notes

- **Argument parser.** A small hand-written parser driven by one flag table per command (the same tables
  generate `--help` and are checked against this page by a test), instead of `clap`: it adds no
  dependency (`clap_derive` would add a proc-macro stack and `clap` is not otherwise in the shipped graph),
  its behaviour is fully ours to test (a fuzz-style test feeds it 20,000 arbitrary argument lists), and the CLI
  surface is small. Recorded in [ADR 0011](adr/0011-cli-argument-parser.md); revisit if completions and man
  pages (M2.67) are easier from `clap`.
- **Output modes.** [PLAN 2.12](plan/02-architecture.md) describes `--in-place`, `--output` and `--suffix`
  and says there is no `--copy`; this tool also has `--copy` (the app's "Save as copy" folder, `AutoCrop/`),
  at the owner's request.
- **Who writes what.** Replacing an original is always the engine's save path. The copy modes and `render` use a
  small writer in this crate (temp file, verify by decoding, no-clobber placement, all files of a scan or none)
  because nothing that exists is touched; it uses the engine's naming and collision plan.
- **Held singles in copy modes.** A held single image is not written in any mode (B4: "no flag forces
  them"), while the *copies* of a split scan are (the engine's owner-confirmed rule: a copy destroys nothing).
  `render` is the explicit way to write a crop the detector is unsure about.
