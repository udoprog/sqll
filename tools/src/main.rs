//! Tool to fetch sqlite3 source and update bindings.
//!
//! Use with:
//!
//! ```
//! cargo run -p tools
//! ```
//!
//! This reads `sqll-sys/versions`, where `minimum` is the version whose API is
//! targeted and `bundled` is the version of sqlite3 to bundle.

mod error;

const BLOCKLIST: &[&str] = &["=3.52.0"];

use std::env;
use std::error::Error as _;
use std::fs;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use because::Context;
use bindgen::Builder;
use bindgen::callbacks::{IntKind, ParseCallbacks};
use clap::Parser;
use regex::Captures;
use regex::Regex;
use regex::RegexSet;
use relative_path::Component;
use relative_path::RelativePath;
use reqwest::Client;
use reqwest::header;
use semver::{Version, VersionReq};
use serde::Deserialize;
use zip::ZipArchive;

use self::error::{Message, Result};

const URL: &str = "https://github.com/sqlite/sqlite";
const API_TAGS: &str = "https://api.github.com/repos/sqlite/sqlite/tags";
const USER_AGENT: &str = "sqll-tools";
const HEADERS: &[&str] = &["sqlite3.h"];
const BUNDLED: &[&str] = &["sqlite3.c"];

const CONSTANTS: &[&str] = &[
    "NULL",
    "INTEGER",
    "FLOAT",
    "TEXT",
    "BLOB",
    "OK",
    "DONE",
    "ROW",
    "OPEN_READONLY",
    "OPEN_READWRITE",
    "OPEN_CREATE",
    "OPEN_URI",
    "OPEN_MEMORY",
    "OPEN_NOMUTEX",
    "OPEN_FULLMUTEX",
    "OPEN_SHAREDCACHE",
    "OPEN_PRIVATECACHE",
    "OPEN_NOFOLLOW",
    "OPEN_EXRESCODE",
];

// NB: Excluding these files causes the source file to include a massive comment
// about changed sources.
const EXCLUDE: &[&str] = &[
    // "^.fossil-settings/.*$",
    // "^art/.*$",
    // "^test/.*$",
    // "^mptest/.*$",
    // "^tsrc/.*$",
    // "^contrib/.*$",
    // "^doc/.*$",
];

#[derive(Parser)]
struct Opts {
    /// Update to the latest remote version on github.
    ///
    /// If set, this overrides the version specified in `sqll-sys/versions`.
    #[clap(long)]
    update: bool,
    /// Force updating the sqlite3 source code even if it already exists.
    #[clap(long)]
    force: bool,
    /// Generate bindings without any filtering. This can be useful when looking
    /// for what bindings are available.
    #[clap(long)]
    unfiltered: bool,
    /// Additional regex patterns to exclude files when extracting a source
    /// archive.
    #[clap(long)]
    exclude: Vec<String>,
}

macro_rules! cmd {
    (in $path:expr, $cmd:expr $(, $arg:expr)* $(,)?) => {{
        let name = vec![Display::to_string($cmd), $(Display::to_string($arg),)*];
        let name = name.join(" ");

        println!("{name}");

        let mut c = Command::new($cmd);
        $(c.arg($arg);)*
        c.current_dir(&$path);
        let status = c.status().with_context(|| Message::Running(name.clone()))?;

        if !status.success() {
            return Err(Message::CommandFailed { name, status }.into());
        }
    }};
}

#[tokio::main]
async fn main() -> ExitCode {
    let opts = Opts::parse();

    if let Err(e) = entry(&opts).await {
        eprintln!("Error: {e}");

        let mut cause = e.source();

        while let Some(c) = cause {
            eprintln!("Caused by: {c}");
            cause = c.source();
        }

        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

async fn entry(opts: &Opts) -> Result<()> {
    let mut exclude = Vec::new();
    let mut blocklist = Vec::new();

    for req in BLOCKLIST {
        blocklist.push(VersionReq::parse(req).context(Message::ParsingBlocklist(req))?);
    }

    for &e in EXCLUDE {
        exclude.push(e.to_owned());
    }

    for e in &opts.exclude {
        exclude.push(e.to_owned());
    }

    let exclude = RegexSet::new(exclude).context(Message::BuildingExclude)?;

    let mut root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").context(Message::MissingManifestDir)?);

    root.pop();

    let sys_root = root.join("sqll-sys");
    let sqlite_root = root.join("sqlite3");
    let versions_file = sys_root.join("versions");

    let version = fs::read_to_string(&versions_file)
        .with_context(|| Message::VersionsFile(versions_file.clone()))?;

    let (minimum, mut bundled) = parse_versions(&version).context(Message::ParsingVersionsFile)?;

    if opts.update {
        let Some(version) = download_latest_version(3, &blocklist).await? else {
            return Err(Message::NoRemoteVersion.into());
        };

        if bundled != version {
            println!("Changing bundled version {bundled} -> {version}");
            bundled = version;
        }
    }

    let build = async |version: &Version, files: &[&str]| -> Result<()> {
        let version_dir = sqlite_root.join(version.to_string());
        let work_dir = sqlite_root.join(format!(".work-{version}"));

        if version_dir.is_dir() && !opts.force {
            return Ok(());
        }

        let url = format!("{URL}/archive/refs/tags/version-{version}.zip");

        println!("Downloading sqlite3 from {url}");

        let resp = reqwest::get(&url)
            .await
            .context(Message::DownloadingSource)?;

        if !resp.status().is_success() {
            return Err(Message::SourceStatus(resp.status()).into());
        }

        let bytes = resp.bytes().await.context(Message::ReadingSource)?;

        if work_dir.is_dir() {
            fs::remove_dir_all(&work_dir).context(Message::RemovingWorkDirectory)?;
        }

        fs::create_dir_all(&work_dir).context(Message::CreatingWorkDirectory)?;
        extract_archive(&work_dir, &bytes, &exclude)?;

        cmd!(in work_dir, Path::new("./configure"));
        cmd!(in work_dir, "make", "clean");
        cmd!(in work_dir, "make", "sqlite3.c");

        let source_dir = sys_root.join("source");

        if !source_dir.is_dir() {
            fs::create_dir(&source_dir).context(Message::CreatingSourceDirectory)?;
        }

        for name in files {
            println!("Copying {name}");

            fs::copy(work_dir.join(name), source_dir.join(name))
                .with_context(|| Message::Copying((*name).to_owned()))?;
        }

        // The directory marks the version as done, so it comes last.
        if version_dir.is_dir() {
            fs::remove_dir_all(&version_dir).context(Message::RemovingSource)?;
        }

        fs::rename(&work_dir, &version_dir).context(Message::RenamingSource)?;

        Ok(())
    };

    build(&minimum, HEADERS).await?;
    build(&bundled, BUNDLED).await?;

    if opts.update {
        replace_in_path(
            &versions_file,
            r#"(?m)^bundled:.+$"#,
            format!("bundled: {bundled}"),
        )?;
    }

    println!("Generating bindings");

    let constants = CONSTANTS.join("|");

    let mut builder = Builder::default()
        .header(sys_root.join("source/sqlite3.h").display().to_string())
        .use_core()
        .disable_header_comment()
        .derive_copy(false)
        .derive_debug(false)
        .derive_eq(false)
        .derive_hash(false)
        .derive_ord(false)
        .derive_partialeq(false)
        .derive_partialord(false)
        .parse_callbacks(Box::new(IntegerDefines));

    if !opts.unfiltered {
        builder = builder
            .allowlist_item(format!("SQLITE_({constants})"))
            .allowlist_item("SQLITE_(PREPARE_.*|DESERIALIZE_.*|SERIALIZE_.*)")
            .allowlist_item("sqlite3_(libversion_number|libversion|threadsafe)")
            .allowlist_item("sqlite3_(reset|step|open_v2|close_v2|prepare_v3|finalize|serialize|deserialize)")
            .allowlist_item("sqlite3_db_(readonly|handle|mutex)")
            .allowlist_item("sqlite3_mutex_(enter|leave)")
            .allowlist_item("sqlite3_(errstr|errmsg|extended_result_codes)")
            .allowlist_item("sqlite3_(clear_bindings|busy_handler|busy_timeout|changes|changes64|total_changes|total_changes64|last_insert_rowid)")
            .allowlist_item("sqlite3_bind_parameter_(index|name)")
            .allowlist_item("sqlite3_column_(name|type|count|bytes|text|double|int64|null|blob)")
            .allowlist_item("sqlite3_bind_(bytes|text|double|int64|null|blob|parameter_count)")
            .allowlist_item("sqlite3_(malloc|free|realloc)")
            .allowlist_item("sqlite3_table_column_metadata")
            .allowlist_item("sqlite3_(stmt_readonly|get_autocommit)");
    }

    builder
        .generate()
        .context(Message::GeneratingBindings)?
        .write_to_file(sys_root.join("src/base.rs"))
        .context(Message::GeneratingBindings)?;

    let build_rs = sys_root.join("build.rs");
    let cargo_toml = sys_root.join("Cargo.toml");

    replace_in_path(
        &build_rs,
        r#"///[^\n]*\nconst SQLITE_VERSION: &str = "[^"]+";"#,
        format!(
            "/// Updated automatically. DO NOT TOUCH.\nconst SQLITE_VERSION: &str = \"{minimum}\";"
        ),
    )
    .with_context(|| Message::Updating(build_rs.clone()))?;

    println!("Updating Cargo.toml metadata version to {bundled}");
    replace_version_in(&cargo_toml, &bundled)
        .with_context(|| Message::Updating(cargo_toml.clone()))?;

    cmd!(in ".", "cargo", "check", "-p", "sqll", "--features", "bundled");
    Ok(())
}

/// Download the latest version using Github's public API.
async fn download_latest_version(
    major_version: u64,
    blocklist: &[VersionReq],
) -> Result<Option<Version>> {
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }

    let client = Client::builder().build().context(Message::BuildingClient)?;

    let resp = client
        .get(API_TAGS)
        .header(header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .context(Message::DownloadingRelease)?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(Message::ReleaseStatus { status, body }.into());
    }

    let tags: Vec<Tag> = resp.json().await.context(Message::ParsingRelease)?;

    let mut versions = Vec::new();

    for tag in &tags {
        if let Some(stripped) = tag.name.strip_prefix("version-")
            && let Ok(version) = Version::parse(stripped)
            && version.major == major_version
            && !blocklist.iter().any(|req| req.matches(&version))
        {
            versions.push(version);
        }
    }

    versions.sort();
    Ok(versions.into_iter().next_back())
}

fn parse_versions(versions: &str) -> Result<(Version, Version)> {
    let mut minimum = None;
    let mut bundled = None;

    for line in versions.lines() {
        let line = line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let Some((key, value)) = line.split_once(":") else {
            return Err(Message::MissingSeparator.into());
        };

        let key = key.trim();
        let value = value.trim();

        let out = match key {
            "minimum" => &mut minimum,
            "bundled" => &mut bundled,
            _ => return Err(Message::UnknownKey(key.to_owned()).into()),
        };

        *out = Some(value);
    }

    let minimum = minimum.context(Message::MissingMinimumVersion)?;
    let bundled = bundled.context(Message::MissingBundledVersion)?;

    let minimum = Version::parse(minimum)
        .with_context(|| Message::InvalidMinimumVersion(minimum.to_owned()))?;

    let bundled = Version::parse(bundled)
        .with_context(|| Message::InvalidBundledVersion(bundled.to_owned()))?;

    Ok((minimum, bundled))
}

fn extract_archive(out: &Path, data: &[u8], exclude: &RegexSet) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(data)).context(Message::ReadingArchive)?;
    let mut contents = Vec::new();

    'outer: for i in 0..archive.len() {
        let mut file = archive.by_index(i).context(Message::ReadingArchive)?;

        let name = file.name().context(Message::ReadingArchive)?.into_owned();
        let name = RelativePath::new(&name);
        let mut it = name.components();
        it.next();
        let name = it.as_relative_path();

        if name.components().next().is_none() {
            continue;
        }

        // Exported archives have a top-level directory we need to skip.
        let mut out_path = out.to_path_buf();

        for c in name.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    continue 'outer;
                }
                Component::Normal(c) => {
                    out_path.push(c);
                }
            }
        }

        if !exclude.is_empty() && exclude.is_match(name.as_str()) {
            continue;
        }

        if file.is_dir() {
            if !out_path.is_dir() {
                fs::create_dir_all(&out_path)
                    .with_context(|| Message::Creating(out_path.clone()))?;
            }

            continue;
        }

        contents.clear();
        file.read_to_end(&mut contents)
            .context(Message::ReadingArchive)?;

        let f = File::create_new(&out_path).with_context(|| Message::Creating(out_path.clone()))?;

        #[cfg(unix)]
        if let Some(m) = file.unix_mode() {
            use std::fs::Permissions;
            use std::os::unix::fs::PermissionsExt;

            let p = Permissions::from_mode(m);

            f.set_permissions(p)
                .with_context(|| Message::SettingPermissions(out_path.clone()))?;
        }

        fs::write(&out_path, &contents).with_context(|| Message::Writing(out_path.clone()))?;
    }

    Ok(())
}

fn replace_in_path(
    build_rs: &Path,
    pat: impl AsRef<str>,
    replacement: impl AsRef<str>,
) -> Result<()> {
    let contents =
        fs::read_to_string(build_rs).with_context(|| Message::Reading(build_rs.to_path_buf()))?;

    let re = Regex::new(pat.as_ref())
        .with_context(|| Message::ParsingPattern(pat.as_ref().to_owned()))?;

    let new_contents = re.replace_all(&contents, replacement.as_ref());

    fs::write(build_rs, new_contents.as_bytes())
        .with_context(|| Message::Writing(build_rs.to_path_buf()))?;

    Ok(())
}

fn replace_version_in(cargo_toml: &Path, version: &Version) -> Result<()> {
    let contents = fs::read_to_string(cargo_toml)
        .with_context(|| Message::Reading(cargo_toml.to_path_buf()))?;

    let re = Regex::new(r#"(?m)^version = "([^"+]+)(\+[^\n"]*)?""#)
        .context(Message::ParsingVersionPattern)?;

    let new_contents = re.replace_all(&contents, |caps: &Captures| {
        let Some(base) = caps.get(1) else {
            return caps
                .get(0)
                .map_or_else(String::new, |m| m.as_str().to_owned());
        };

        format!("version = \"{}+sqlite{version}\"", base.as_str())
    });

    fs::write(cargo_toml, new_contents.as_bytes())
        .with_context(|| Message::Writing(cargo_toml.to_path_buf()))?;

    Ok(())
}

#[derive(Debug)]
struct IntegerDefines;

impl ParseCallbacks for IntegerDefines {
    fn int_macro(&self, _: &str, _: i64) -> Option<IntKind> {
        Some(IntKind::Int)
    }
}

trait Display {
    fn to_string(&self) -> String;
}

impl<T> Display for &T
where
    T: ?Sized + Display,
{
    #[inline]
    fn to_string(&self) -> String {
        (*self).to_string()
    }
}

impl Display for str {
    #[inline]
    fn to_string(&self) -> String {
        String::from(self)
    }
}

impl Display for String {
    #[inline]
    fn to_string(&self) -> String {
        self.clone()
    }
}

impl Display for Path {
    #[inline]
    fn to_string(&self) -> String {
        self.display().to_string()
    }
}

impl Display for PathBuf {
    #[inline]
    fn to_string(&self) -> String {
        self.display().to_string()
    }
}
