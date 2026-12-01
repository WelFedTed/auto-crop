// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! Build script of `auto-crop-codecs`. Without the `turbojpeg` and `heif` features it does
//! nothing, so the default build needs no C toolchain and no native library (ROADMAP M1.18).
//!
//! With `turbojpeg` it links the libjpeg-turbo that `cargo xtask build-native` built from the pin
//! in `native-deps.toml` (default prefix `target/native/prefix`, or `AUTOCROP_NATIVE_PREFIX`) and
//! **refuses to build against anything older than 3.1.4**. With `heif` it links the libheif of the
//! same prefix (which has dav1d linked in and finds the libde265 plugin at run time) and **refuses
//! anything older than 1.23.7**. It never searches the system, never uses pkg-config or vcpkg,
//! and never falls back to a vendored copy (ADR-0004, ADR-0008, ADR-0009).

#[path = "native_header.rs"]
#[allow(dead_code)] // the enum and #define readers are for the tests
mod native_header;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    process::exit(1);
}

fn read(include: &Path, name: &str, what: &str) -> String {
    let p = include.join(name);
    println!("cargo:rerun-if-changed={}", p.display());
    fs::read_to_string(&p).unwrap_or_else(|e| {
        fail(&format!(
            "cannot read {}: {e} (run `cargo xtask build-native{what}` first, or set AUTOCROP_NATIVE_PREFIX)",
            p.display()
        ))
    })
}

/// Link search path, and on Unix an rpath so test and bench binaries find the shared library
/// without `LD_LIBRARY_PATH`.
fn link_dir(lib: &Path) {
    println!("cargo:rustc-link-search=native={}", lib.display());
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os == "linux" || os == "macos" {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib.display());
    }
}

fn turbojpeg(prefix: &Path) {
    let include = prefix.join("include");
    let (jconfig, turbojpeg_h) = (
        read(&include, "jconfig.h", " --only libjpeg-turbo"),
        read(&include, "turbojpeg.h", " --only libjpeg-turbo"),
    );
    let version =
        native_header::check_versions(&jconfig, &turbojpeg_h).unwrap_or_else(|e| fail(&e));
    println!("cargo:rustc-env=AUTOCROP_TURBOJPEG_VERSION={version}");
    // 3.2 exports `tj3InitVersion` (and makes `tj3Init` a macro over it); 3.1.x exports `tj3Init`.
    if native_header::declares_init_version(&turbojpeg_h) {
        println!("cargo:rustc-cfg=tj3_init_version");
    }
    println!(
        "cargo:rustc-env=AUTOCROP_TURBOJPEG_INCLUDE={}",
        include.display()
    );

    let lib = prefix.join("lib");
    if env::var_os("AUTOCROP_TURBOJPEG_STATIC").is_some() {
        // For the sanitizer job: a static libjpeg-turbo compiled with -fsanitize=address links
        // against the sanitizer runtime that rustc puts into the executable.
        println!("cargo:rustc-link-search=native={}", lib.display());
        println!("cargo:rustc-link-lib=static=turbojpeg");
    } else {
        link_dir(&lib);
        println!("cargo:rustc-link-lib=dylib=turbojpeg");
    }
}

/// The name to give `rustc-link-lib=static=` for the archive of `name` in `lib`. Unix archives are
/// `lib<name>.a` and need nothing; MSVC wants `<name>.lib` (CMake writes that, or `lib<name>.lib`),
/// and an archive that Meson named `lib<name>.a` is copied to `<name>.lib` in `OUT_DIR`.
fn static_name(lib: &Path, name: &str) -> String {
    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return name.to_owned();
    }
    if lib.join(format!("{name}.lib")).is_file() {
        return name.to_owned();
    }
    let prefixed = format!("lib{name}");
    if lib.join(format!("{prefixed}.lib")).is_file() {
        return prefixed;
    }
    let archive = lib.join(format!("lib{name}.a"));
    if archive.is_file() {
        let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        fs::copy(&archive, out.join(format!("{name}.lib")))
            .unwrap_or_else(|e| fail(&format!("cannot copy {}: {e}", archive.display())));
        println!("cargo:rustc-link-search=native={}", out.display());
        return name.to_owned();
    }
    fail(&format!(
        "no static archive for `{name}` in {} (run `cargo xtask build-native --static`)",
        lib.display()
    ))
}

/// libde265's x86 code asks the compiler runtime which CPU features exist (`__cpu_model`,
/// `__cpu_indicator_init`); rustc links with `-nodefaultlibs`, so on Intel macOS the clang runtime
/// archive is named explicitly.
fn clang_runtime() {
    let out = process::Command::new("clang")
        .arg("--print-file-name=libclang_rt.osx.a")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| PathBuf::from(s.trim()));
    match out {
        Some(p) if p.is_file() => {
            println!(
                "cargo:rustc-link-search=native={}",
                p.parent().unwrap().display()
            );
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        }
        _ => fail(
            "libclang_rt.osx.a not found (`clang --print-file-name=libclang_rt.osx.a`); libde265 needs it on Intel macOS",
        ),
    }
}

fn heif(prefix: &Path) {
    let include = prefix.join("include");
    let heif_dir = include.join("libheif");
    let version_h = read(&heif_dir, "heif_version.h", "");
    let version = native_header::check_heif_version(&version_h).unwrap_or_else(|e| fail(&e));
    // The security-limits API (heif_security.h) is what bounds a hostile file; a library without
    // it is not usable.
    let _ = read(&heif_dir, "heif_security.h", "");
    println!("cargo:rustc-env=AUTOCROP_HEIF_VERSION={version}");
    println!(
        "cargo:rustc-env=AUTOCROP_HEIF_INCLUDE={}",
        heif_dir.display()
    );
    let lib = prefix.join("lib");
    if env::var_os("AUTOCROP_HEIF_STATIC").is_some() {
        // For the sanitizer job: libheif, libde265 (linked in, no plugin) and dav1d built as static
        // archives with -fsanitize=address, so overruns inside the C code are caught too.
        println!("cargo:rustc-link-search=native={}", lib.display());
        // The archives are copied into this crate when it is compiled, so a rebuilt archive must
        // compile it again even when no header changed.
        println!("cargo:rerun-if-changed={}", lib.display());
        for l in ["heif", "de265", "dav1d"] {
            println!("cargo:rustc-link-lib=static={}", static_name(&lib, l));
        }
        match env::var("CARGO_CFG_TARGET_OS").unwrap_or_default().as_str() {
            "macos" => {
                println!("cargo:rustc-link-lib=dylib=c++");
                if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
                    clang_runtime();
                }
            }
            "windows" => {}
            _ => println!("cargo:rustc-link-lib=dylib=stdc++"),
        }
    } else {
        link_dir(&lib);
        println!("cargo:rustc-link-lib=dylib=heif");
    }
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(tj3_init_version)");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=native_header.rs");
    println!("cargo:rerun-if-env-changed=AUTOCROP_NATIVE_PREFIX");
    println!("cargo:rerun-if-env-changed=AUTOCROP_TURBOJPEG_STATIC");
    println!("cargo:rerun-if-env-changed=AUTOCROP_HEIF_STATIC");
    let want_turbo = env::var_os("CARGO_FEATURE_TURBOJPEG").is_some();
    let want_heif = env::var_os("CARGO_FEATURE_HEIF").is_some();
    if !want_turbo && !want_heif {
        return;
    }
    let prefix = env::var("AUTOCROP_NATIVE_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
                .join("../../target/native/prefix")
        });
    if want_turbo {
        turbojpeg(&prefix);
    }
    if want_heif {
        heif(&prefix);
    }
}
