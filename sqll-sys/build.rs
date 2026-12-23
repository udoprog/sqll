use core::error::Error;

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use cc::Build;
use semver::{Version, VersionReq};

/// Updated automatically. DO NOT TOUCH.
const SQLITE_VERSION: &str = "3.37.0";
const SOURCE: &str = "source/sqlite3.c";
const CLANG_ENV: &[&str] = &["SQLL_CLANG_PATH", "CLANG_PATH"];
const TARGET_ENV: &[&str] = &["SQLL_TARGET", "TARGET"];

fn main() {
    if cfg!(feature = "bundled") {
        bundled();
    } else {
        system();
    }
}

fn env(names: &[&'static str]) -> Option<OsString> {
    for &name in names {
        println!("cargo:rerun-if-env-changed={name}");

        if let Some(value) = env::var_os(name) {
            return Some(value);
        }
    }

    None
}

fn system() {
    let Ok(version_req) = SQLITE_VERSION.parse::<VersionReq>() else {
        panic!("invalid version: {SQLITE_VERSION}");
    };

    let mut errors = Vec::new();

    match pkg_config::find_library("sqlite3") {
        Ok(library) => {
            let Ok(version) = library.version.parse::<Version>() else {
                panic!("invalid sqlite3 library version: {}", library.version);
            };

            if !version_req.matches(&version) {
                panic!(
                    "system sqlite3 library version {} does not match required version {}",
                    library.version, version_req
                );
            }

            return;
        }
        Err(error) => {
            errors.push(format!("pkg-config: {error}"));
        }
    }

    match vcpkg::find_package("sqlite3") {
        Ok(..) => {
            return;
        }
        Err(error) => {
            errors.push(format!("vcpkg: {error}"));

            let mut cause = error.source();

            while let Some(inner) = cause {
                errors.push(format!("vcpkg: {inner}"));
                cause = inner.source();
            }
        }
    }

    for error in errors {
        println!("{error}");
    }

    panic!("No configuration method for system sqlite3 succeeded")
}

/// Find the names of the options which the bundled source can be built with.
fn options() -> BTreeSet<String> {
    let source = match fs::read(SOURCE) {
        Ok(source) => source,
        Err(error) => panic!("{SOURCE}: {error}"),
    };

    let mut names = BTreeSet::new();

    for line in source.split(|&b| b == b'\n') {
        if !line.trim_ascii_start().starts_with(b"#") {
            continue;
        }

        let line = String::from_utf8_lossy(line);

        if !line.contains("if") {
            continue;
        }

        let words = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        names.extend(
            words
                .filter(|w| w.starts_with("SQLITE_"))
                .map(str::to_owned),
        );
    }

    names
}

fn bundled() {
    let mut build = Build::new();

    build.file(SOURCE);

    // Also rebuild when an option which isn't set now is set later.
    let mut names = options();

    for (name, value) in env::vars_os() {
        if let Some(name) = name.to_str()
            && name.starts_with("SQLITE_")
        {
            let Some(value) = value.to_str() else {
                panic!("{name} is not valid UTF-8");
            };

            build.define(name, value);
            names.insert(name.to_owned());
        }
    }

    for name in names {
        println!("cargo:rerun-if-env-changed={name}");
    }

    if let Some(mut clang) = env(CLANG_ENV).map(PathBuf::from) {
        if clang.is_dir() {
            clang.push("bin");
            clang.push("clang");
            clang.set_extension(env::consts::EXE_EXTENSION);
        }

        if !clang.is_file() {
            panic!("Not a file: {}", clang.display());
        }

        build.compiler(clang);
    }

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_FAMILY");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");

    let mut is_wasm = false;

    if let Ok(target_family) = env::var("CARGO_CFG_TARGET_FAMILY")
        && target_family == "wasm"
    {
        is_wasm = true;
    }

    if let Some(target_env) = env(TARGET_ENV) {
        let target = format!("{}", target_env.to_string_lossy());
        build.target(&target);
    }

    if !cfg!(feature = "threadsafe") || is_wasm {
        build.define("SQLITE_THREADSAFE", "0");
    }

    if is_wasm {
        build.define("SQLITE_OMIT_LOAD_EXTENSION", "1");
    }

    // These are not flags which the compiler of MSVC takes.
    if cfg!(feature = "strict") && !build.get_compiler().is_like_msvc() {
        build.flags(["-Wall", "-Wextra", "-Werror"]);
    }

    if cfg!(not(debug_assertions)) {
        build.define("NDEBUG", "1");
    }

    build.compile("libsqlite3.a");
}
