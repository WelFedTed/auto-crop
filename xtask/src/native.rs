// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! `cargo xtask build-native [--only a,b] [--static] [--target <triple>]` (ROADMAP M0.39).
//!
//! `--static` builds libde265 (linked into libheif, no plugin), dav1d and libheif as static
//! archives into `target/native/prefix-static`, for the single-file application (decision B22:
//! the libraries are linked into the executable). Without it the shared libraries of
//! `target/native/prefix` are built, as before (development, the sanitizer jobs, the tests).
//!
//! Reads `native-deps.toml`, fetches every archive with `curl`, **refuses any
//! download whose SHA-256 differs from the pin**, extracts it with `tar` and builds
//! the `build = "cmake"` entries (and the `build = "meson"` entry, dav1d) into
//! `target/native/prefix`. Build order follows the dependency order: libde265,
//! libjpeg-turbo, dav1d, libheif (which links dav1d for AVIF).

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

const MANIFEST: &str = "native-deps.toml";
const BANNED: &[&str] = &["x265", "x264", "kvazaar", "libx265", "libx264"];
/// Build order for the entries this command knows how to build.
const ORDER: &[&str] = &["libde265", "libjpeg-turbo", "dav1d", "libheif"];

#[derive(Debug, Clone, Deserialize)]
pub struct Lib {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub min_version: String,
    pub url: String,
    pub sha256: String,
    pub license: String,
    pub kind: String,
    pub build: String,
    #[serde(default)]
    pub flags: Vec<String>,
    /// Upstream GitHub repository (`owner/name`) checked by `native-watch`.
    #[serde(default)]
    pub watch: String,
    /// Restrict `native-watch` to one release line such as `1.28`.
    #[serde(default)]
    pub watch_line: String,
    /// `releases` (default) or `tags` for upstreams whose GitHub mirror has no real releases.
    #[serde(default)]
    pub watch_source: String,
}

#[derive(Deserialize)]
struct Manifest {
    lib: Vec<Lib>,
}

pub fn parse(text: &str) -> Result<Vec<Lib>, String> {
    toml::from_str::<Manifest>(text)
        .map(|m| m.lib)
        .map_err(|e| format!("{MANIFEST}: {e}"))
}

fn ver_parts(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// True if version `a` >= `b` (numeric, dot separated).
pub fn version_ge(a: &str, b: &str) -> bool {
    let (mut x, mut y) = (ver_parts(a), ver_parts(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x >= y
}

/// Policy checks on the manifest; returns violations.
pub fn validate(libs: &[Lib]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for l in libs {
        if !seen.insert(l.name.clone()) {
            out.push(format!("duplicate entry `{}`", l.name));
        }
        if l.sha256.len() != 64 || !l.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            out.push(format!("{}: sha256 must be 64 hex characters", l.name));
        }
        if !l.url.starts_with("https://") {
            out.push(format!("{}: url must be https", l.name));
        }
        if !l.min_version.is_empty() && !version_ge(&l.version, &l.min_version) {
            out.push(format!(
                "{}: version {} is below the floor {}",
                l.name, l.version, l.min_version
            ));
        }
        if BANNED.iter().any(|b| l.name.to_lowercase().contains(b)) {
            out.push(format!(
                "{}: banned (GPL encoder libraries must never be linked, B12)",
                l.name
            ));
        }
        if l.license.contains("GPL") && !l.license.contains("LGPL") {
            out.push(format!(
                "{}: licence `{}` is not allowed",
                l.name, l.license
            ));
        }
        if !["source", "binary"].contains(&l.kind.as_str())
            || !["cmake", "meson", "none"].contains(&l.build.as_str())
        {
            out.push(format!("{}: bad kind or build", l.name));
        }
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Refuses (Err) when the file's SHA-256 differs from `expected`.
pub fn verify(path: &Path, expected: &str) -> Result<(), String> {
    let got = sha256_file(path)?;
    if got.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!(
            "REFUSED {}: sha256 {got} does not match the pin {expected}",
            path.display()
        ))
    }
}

/// `canonicalize` returns verbatim `\\?\` paths on Windows, which CMake and MSVC mishandle
/// (include directories silently go missing); strip the prefix.
pub fn plain_path(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy().into_owned();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

fn run_cmd(cmd: &mut Command, what: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{what}: cannot run: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed with {status}"))
    }
}

pub(crate) fn download(url: &str, dest: &Path) -> Result<(), String> {
    run_cmd(
        Command::new("curl")
            .args(["-fsSL", "--retry", "3", "-o"])
            .arg(dest)
            .arg(url),
        &format!("curl {url}"),
    )
}

/// The `tar` that unpacks `archive`. A `.zip` needs bsdtar, which Windows 11 ships in `System32`;
/// the GNU `tar` of the bash shell, often first on `PATH`, cannot read zip files.
fn tar_program(archive: &Path) -> PathBuf {
    let zip = archive.extension().is_some_and(|e| e == "zip");
    if cfg!(windows)
        && zip
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        let bsd = Path::new(&root).join("System32").join("tar.exe");
        if bsd.is_file() {
            return bsd;
        }
    }
    PathBuf::from("tar")
}

pub(crate) fn extract(archive: &Path, into: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    run_cmd(
        Command::new(tar_program(archive))
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(into),
        "tar",
    )?;
    let mut dirs: Vec<_> = fs::read_dir(into)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|d| d.path().is_dir())
        .collect();
    if dirs.len() == 1 {
        Ok(dirs.remove(0).path())
    } else {
        Err(format!(
            "expected one top-level directory in {}",
            archive.display()
        ))
    }
}

/// Whitespace-separated `AUTOCROP_CMAKE_ARGS`, appended after the manifest flags.
fn extra_cmake_args() -> Vec<String> {
    split_args(&std::env::var("AUTOCROP_CMAKE_ARGS").unwrap_or_default())
}

pub fn split_args(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// What a static build adds to the CMake arguments: archives, libde265 inside libheif (no plugin),
/// position-independent code (a PIE executable or a shared object can link them).
const STATIC_CMAKE_ARGS: &[&str] = &[
    "-DBUILD_SHARED_LIBS=OFF",
    "-DWITH_LIBDE265_PLUGIN=OFF",
    "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
];

/// On Windows a static build also compiles against the STATIC C and C++ runtime (`/MT`). With the
/// default (`/MD`) the C++ code in libheif and libde265 makes the single-file application import
/// `msvcp140.dll`, which Windows does not include (it comes with the Visual C++ Redistributable).
/// The Universal CRT, part of Windows, stays dynamic: the application's link settings (Tauri's
/// static VC runtime) choose it. `build` is the manifest's build system.
fn static_runtime_arg(build: &str, windows: bool) -> Option<&'static str> {
    match build {
        "cmake" if windows => Some("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded"),
        "meson" if windows => Some("-Db_vscrt=mt"),
        _ => None,
    }
}

fn build_cmake(
    lib: &Lib,
    src: &Path,
    build: &Path,
    prefix: &Path,
    static_build: bool,
) -> Result<(), String> {
    let mut cfg = Command::new("cmake");
    cfg.arg("-S").arg(src).arg("-B").arg(build);
    cfg.arg("-DCMAKE_BUILD_TYPE=Release");
    cfg.arg(format!("-DCMAKE_INSTALL_PREFIX={}", prefix.display()));
    cfg.arg(format!("-DCMAKE_PREFIX_PATH={}", prefix.display()));
    cfg.args(&lib.flags);
    // Extra CMake arguments for one-off builds (the sanitizer job builds a static, instrumented
    // libjpeg-turbo with `AUTOCROP_CMAKE_ARGS="-DENABLE_SHARED=OFF -DENABLE_STATIC=ON"`). They come
    // after the manifest flags, so they win; the pin and the hash check are unchanged.
    if static_build {
        cfg.args(STATIC_CMAKE_ARGS);
        cfg.args(static_runtime_arg("cmake", cfg!(windows)));
        if cfg!(windows) && lib.name == "libheif" {
            // libde265's header declares its functions `dllimport` unless told the library is
            // static; libheif's built-in HEVC backend includes that header. The environment (not
            // CMAKE_CXX_FLAGS) keeps CMake's own default flags such as /EHsc.
            for var in ["CFLAGS", "CXXFLAGS"] {
                let old = std::env::var(var).unwrap_or_default();
                cfg.env(var, format!("{old} /DLIBDE265_STATIC_BUILD").trim());
            }
        }
    }
    cfg.args(extra_cmake_args());
    run_cmd(&mut cfg, &format!("cmake configure {}", lib.name))?;
    let mut b = Command::new("cmake");
    b.arg("--build")
        .arg(build)
        .args(["--config", "Release", "--parallel"]);
    // Memory-limited runners (for example the Linux ARM64 CI runner) cap the job count.
    if let Ok(jobs) = std::env::var("AUTOCROP_BUILD_JOBS")
        && !jobs.is_empty()
    {
        b.arg(jobs);
    }
    run_cmd(&mut b, &format!("cmake build {}", lib.name))?;
    run_cmd(
        Command::new("cmake")
            .arg("--install")
            .arg(build)
            .args(["--config", "Release"]),
        &format!("cmake install {}", lib.name),
    )
}

/// Whitespace-separated `AUTOCROP_MESON_ARGS`, appended after the manifest flags.
fn extra_meson_args() -> Vec<String> {
    split_args(&std::env::var("AUTOCROP_MESON_ARGS").unwrap_or_default())
}

/// Builds a `build = "meson"` entry (dav1d). `meson` and `ninja` must be on `PATH`; on Windows
/// meson activates the Visual Studio environment itself when `cl` is not already on `PATH`; on x86
/// dav1d's assembly needs NASM (`nasm` on `PATH`).
fn build_meson(
    lib: &Lib,
    src: &Path,
    build: &Path,
    prefix: &Path,
    static_build: bool,
) -> Result<(), String> {
    let mut cfg = Command::new("meson");
    cfg.arg("setup").arg(build).arg(src);
    cfg.arg(format!("--prefix={}", prefix.display()));
    // `lib`, not the multiarch directory Debian-style systems would pick, so every OS has the
    // same layout and `prefix/lib` is the one search path.
    cfg.args(["--libdir=lib", "--buildtype=release"]);
    // The CMake builds use MSVC on Windows and libheif links against an MSVC import library
    // (`dav1d.lib`), so dav1d must be built with MSVC too. A runner with MinGW on `PATH` would make
    // meson pick gcc (`libdav1d.dll` plus a `.dll.a`, which libheif's CMake does not find);
    // `--vsenv` activates the Visual Studio environment regardless.
    if cfg!(windows) {
        cfg.arg("--vsenv");
        // dav1d 1.5.4's `include/compat/msvc/stdatomic.h` tests `defined(__clang__) &&
        // __has_include_next(<stdatomic.h>)`; MSVC 19.52 (Visual Studio 2026 18.x, runner image of
        // 2026-11-16 and later) no longer short-circuits the unknown macro and stops with C7780.
        // (`/D` cannot define a function-like macro, so a header that does is force-included.) The
        // macro is always 0, which restores the old behaviour: the header's own atomics are used,
        // as with every earlier MSVC.
        let compat = build
            .parent()
            .unwrap_or(Path::new("."))
            .join("msvc-compat.h");
        fs::create_dir_all(build.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        fs::write(
            &compat,
            "#ifndef __has_include_next
#define __has_include_next(x) 0
#endif
",
        )
        .map_err(|e| e.to_string())?;
        cfg.arg(format!(
            "-Dc_args=/FI{}",
            plain_path(fs::canonicalize(&compat).map_err(|e| e.to_string())?).display()
        ));
    }
    cfg.args(&lib.flags);
    if static_build {
        cfg.arg("-Ddefault_library=static");
        cfg.args(static_runtime_arg("meson", cfg!(windows)));
    }
    // One-off builds (a sanitizer job: `AUTOCROP_MESON_ARGS="-Db_sanitize=address"`); they come
    // after the manifest flags, so they win; the pin and the hash check are unchanged.
    cfg.args(extra_meson_args());
    run_cmd(
        &mut cfg,
        &format!(
            "meson setup {} (are meson and ninja on PATH? `pip install meson ninja`)",
            lib.name
        ),
    )?;
    run_cmd(
        Command::new("meson").arg("compile").arg("-C").arg(build),
        &format!("meson compile {}", lib.name),
    )?;
    run_cmd(
        Command::new("meson").arg("install").arg("-C").arg(build),
        &format!("meson install {}", lib.name),
    )?;
    if static_build && cfg!(windows) {
        msvc_static_name(prefix)?;
    }
    Ok(())
}

/// Meson names a static archive `libdav1d.a` even with MSVC; MSVC link lines and libheif's CMake
/// look for `dav1d.lib`, so the archive gets that name too. The copy ALWAYS replaces an older one:
/// a rebuilt dav1d (a security update, in a prefix that is already there) must be the one linked.
fn msvc_static_name(prefix: &Path) -> Result<(), String> {
    let (a, lib) = (prefix.join("lib/libdav1d.a"), prefix.join("lib/dav1d.lib"));
    if a.is_file() {
        fs::copy(&a, &lib).map_err(|e| format!("{}: {e}", lib.display()))?;
    }
    Ok(())
}

/// True when a libheif `CMakeCache.txt` holds a real `DAV1D_LIBRARY` (not empty, not `-NOTFOUND`).
pub fn dav1d_found(cache: &str) -> bool {
    cache.lines().any(|l| {
        l.strip_prefix("DAV1D_LIBRARY:")
            .and_then(|r| r.split_once('='))
            .is_some_and(|(_, v)| !v.trim().is_empty() && !v.contains("NOTFOUND"))
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let only: Option<Vec<String>> = args
        .iter()
        .position(|a| a == "--only")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.split(',').map(str::to_owned).collect());
    if let Some(t) = args
        .iter()
        .position(|a| a == "--target")
        .and_then(|i| args.get(i + 1))
    {
        println!(
            "build-native: --target {t} noted; cross builds are added with the arm64 jobs (host build only for now)"
        );
    }
    let text = fs::read_to_string(MANIFEST).map_err(|e| format!("{MANIFEST}: {e}"))?;
    let libs = parse(&text)?;
    let problems = validate(&libs);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let static_build = args.iter().any(|a| a == "--static");
    let prefix_name = if static_build {
        "prefix-static"
    } else {
        "prefix"
    };
    let root = PathBuf::from("target/native");
    let prefix = plain_path(
        fs::canonicalize({
            fs::create_dir_all(root.join(prefix_name)).map_err(|e| e.to_string())?;
            root.join(prefix_name)
        })
        .map_err(|e| e.to_string())?,
    );
    for name in ORDER {
        if only.as_ref().is_some_and(|o| !o.iter().any(|n| n == name)) {
            continue;
        }
        // The single-file application has no use for libjpeg-turbo (the pure-Rust JPEG path).
        if static_build && *name == "libjpeg-turbo" && only.is_none() {
            continue;
        }
        let lib = libs
            .iter()
            .find(|l| l.name == *name)
            .ok_or(format!("{name} missing from {MANIFEST}"))?;
        let work = root.join(format!("{}-{}", lib.name, lib.version));
        let archive = work.join("source-archive");
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        println!("== {} {}: fetching", lib.name, lib.version);
        if !archive.exists() || verify(&archive, &lib.sha256).is_err() {
            download(&lib.url, &archive)?;
        }
        verify(&archive, &lib.sha256)?; // a wrong hash is refused
        let src_parent = work.join("src");
        let _ = fs::remove_dir_all(&src_parent);
        let src = extract(&archive, &src_parent)?;
        println!("== {}: building ({})", lib.name, lib.build);
        let build_dir = work.join(if static_build {
            "build-static"
        } else {
            "build"
        });
        match lib.build.as_str() {
            "cmake" => {
                build_cmake(lib, &src, &build_dir, &prefix, static_build)?;
                if lib.flags.iter().any(|f| f == "-DWITH_DAV1D=ON") {
                    // libheif's CMake carries on without dav1d when it finds none; a libheif that
                    // cannot read AVIF must fail the build here, not at the first AVIF.
                    let cache = fs::read_to_string(build_dir.join("CMakeCache.txt"))
                        .map_err(|e| format!("{}: CMakeCache.txt: {e}", lib.name))?;
                    if !dav1d_found(&cache) {
                        return Err(format!(
                            "{}: WITH_DAV1D=ON but CMake found no dav1d library in {} (was dav1d built with the same compiler?)",
                            lib.name,
                            prefix.display()
                        ));
                    }
                }
            }
            "meson" => build_meson(lib, &src, &build_dir, &prefix, static_build)?,
            other => {
                return Err(format!(
                    "{}: build system `{other}` cannot be built here",
                    lib.name
                ));
            }
        }
    }
    println!("build-native: done; prefix {}", prefix.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(name: &str, version: &str, min: &str, sha: &str) -> Lib {
        Lib {
            name: name.into(),
            version: version.into(),
            min_version: min.into(),
            url: "https://example.org/x.tar.gz".into(),
            sha256: sha.into(),
            license: "MIT".into(),
            kind: "source".into(),
            build: "cmake".into(),
            flags: vec![],
            watch: String::new(),
            watch_line: String::new(),
            watch_source: String::new(),
        }
    }

    const GOOD: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn version_floor_compares_numerically() {
        assert!(version_ge("3.2.0", "3.1.4"));
        assert!(version_ge("1.23.5", "1.23.5"));
        assert!(!version_ge("3.1.0", "3.1.4"));
        assert!(version_ge("1.10.0", "1.9.9"));
    }

    #[test]
    fn validation_catches_bad_entries() {
        assert!(validate(&[lib("a", "1.0.0", "1.0.0", GOOD)]).is_empty());
        assert_eq!(validate(&[lib("a", "1.0.0", "1.0.0", "short")]).len(), 1);
        assert_eq!(validate(&[lib("a", "3.1.0", "3.1.4", GOOD)]).len(), 1);
        assert_eq!(validate(&[lib("x265", "1.0.0", "", GOOD)]).len(), 1);
        let mut gpl = lib("b", "1.0.0", "", GOOD);
        gpl.license = "GPL-3.0-only".into();
        assert_eq!(validate(&[gpl]).len(), 1);
        assert_eq!(
            validate(&[lib("a", "1.0.0", "", GOOD), lib("a", "1.0.0", "", GOOD)]).len(),
            1
        );
    }

    #[test]
    fn a_libheif_configured_without_dav1d_is_detected() {
        let ok = "DAV1D_INCLUDE_DIR:PATH=/p/include\nDAV1D_LIBRARY:FILEPATH=/p/lib/libdav1d.so\n";
        assert!(dav1d_found(ok));
        assert!(dav1d_found("DAV1D_LIBRARY:FILEPATH=C:/p/lib/dav1d.lib\r\n"));
        assert!(!dav1d_found(
            "DAV1D_LIBRARY:FILEPATH=DAV1D_LIBRARY-NOTFOUND\n"
        ));
        assert!(!dav1d_found("DAV1D_LIBRARY:FILEPATH=\n"));
        assert!(!dav1d_found("WITH_DAV1D:BOOL=ON\n"));
        assert!(!dav1d_found(""));
    }

    #[test]
    fn extra_cmake_arguments_split_on_whitespace() {
        assert_eq!(
            split_args(" -DENABLE_SHARED=OFF  -DENABLE_STATIC=ON "),
            vec!["-DENABLE_SHARED=OFF", "-DENABLE_STATIC=ON"]
        );
        assert!(split_args("").is_empty());
    }

    #[test]
    fn verbatim_windows_prefix_is_stripped() {
        assert_eq!(
            plain_path(PathBuf::from(r"\\?\D:\a\b")),
            PathBuf::from(r"D:\a\b")
        );
        assert_eq!(
            plain_path(PathBuf::from("/home/x")),
            PathBuf::from("/home/x")
        );
    }

    #[test]
    fn a_wrong_hash_is_refused() {
        let p = std::env::temp_dir().join("auto-crop-native-test.bin");
        fs::write(&p, b"hello").unwrap();
        // sha256("hello")
        let ok = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(verify(&p, ok).is_ok());
        let err = verify(&p, GOOD).unwrap_err();
        assert!(err.starts_with("REFUSED"), "{err}");
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn the_real_manifest_is_valid_and_has_the_security_floors() {
        let libs = parse(&fs::read_to_string("../native-deps.toml").unwrap()).unwrap();
        assert!(validate(&libs).is_empty(), "{:?}", validate(&libs));
        for (name, floor) in [
            ("libheif", "1.23.7"),
            ("libde265", "1.1.3"),
            ("libjpeg-turbo", "3.1.4"),
        ] {
            let l = libs.iter().find(|l| l.name == name).expect(name);
            assert!(
                version_ge(&l.version, floor) && l.min_version == floor,
                "{name}"
            );
        }
        for name in ["dav1d", "libjxl", "libwebp"] {
            assert!(libs.iter().any(|l| l.name == name), "{name}");
        }
        // AVIF: libheif links dav1d (BSD-2); no other AV1 decoder and no AV1 or HEVC encoder.
        let heif = libs.iter().find(|l| l.name == "libheif").unwrap();
        for want in [
            "-DWITH_DAV1D=ON",
            "-DWITH_AOM_DECODER=OFF",
            "-DWITH_AOM_ENCODER=OFF",
            "-DWITH_RAV1E=OFF",
            "-DWITH_SvtEnc=OFF",
            "-DWITH_X265=OFF",
            "-DWITH_X264=OFF",
            "-DWITH_LIBDE265_PLUGIN=ON",
        ] {
            assert!(heif.flags.iter().any(|f| f == want), "libheif flag {want}");
        }
        let dav1d = libs.iter().find(|l| l.name == "dav1d").unwrap();
        assert_eq!(
            (dav1d.build.as_str(), dav1d.version.as_str()),
            ("meson", "1.5.5")
        );
        assert!(dav1d.flags.iter().any(|f| f == "-Ddefault_library=shared"));
        // dav1d has to be installed before libheif is configured, or WITH_DAV1D=ON finds nothing.
        let pos = |n: &str| ORDER.iter().position(|x| *x == n).unwrap();
        assert!(pos("dav1d") < pos("libheif"));
        assert!(libs.iter().any(|l| l.name.starts_with("onnxruntime")));
    }

    #[test]
    fn a_windows_static_build_asks_for_the_static_c_runtime() {
        assert_eq!(
            static_runtime_arg("cmake", true),
            Some("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded")
        );
        assert_eq!(static_runtime_arg("meson", true), Some("-Db_vscrt=mt"));
        for build in ["cmake", "meson"] {
            assert_eq!(static_runtime_arg(build, false), None);
        }
        assert_eq!(static_runtime_arg("none", true), None);
    }

    #[test]
    fn a_rebuilt_dav1d_replaces_the_older_msvc_copy() {
        let prefix =
            std::env::temp_dir().join(format!("auto-crop-xtask-dav1d-{}", std::process::id()));
        let lib = prefix.join("lib");
        fs::create_dir_all(&lib).unwrap();
        fs::write(lib.join("dav1d.lib"), b"old").unwrap();
        fs::write(lib.join("libdav1d.a"), b"new").unwrap();
        msvc_static_name(&prefix).unwrap();
        let copied = fs::read(lib.join("dav1d.lib")).unwrap();
        fs::remove_dir_all(&prefix).unwrap();
        assert_eq!(copied, b"new");
    }
}
