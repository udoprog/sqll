use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

use reqwest::StatusCode;

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(because::Error)]
pub(crate) struct Error {
    message: Message,
    source: Option<Box<Source>>,
}

#[derive(because::Message)]
pub(crate) enum Message {
    #[message("CARGO_MANIFEST_DIR environment variable not set")]
    MissingManifestDir,
    #[message("parsing blocklist requirement {0}")]
    ParsingBlocklist(&'static str),
    #[message("building exclude patterns")]
    BuildingExclude,
    #[message("{0}")]
    VersionsFile(PathBuf),
    #[message("parsing versions file")]
    ParsingVersionsFile,
    #[message("missing ':' separator")]
    MissingSeparator,
    #[message("unknown key {0}")]
    UnknownKey(String),
    #[message("missing minimum version")]
    MissingMinimumVersion,
    #[message("missing bundled version")]
    MissingBundledVersion,
    #[message("invalid minimum version {0}")]
    InvalidMinimumVersion(String),
    #[message("invalid bundled version {0}")]
    InvalidBundledVersion(String),
    #[message("building http client")]
    BuildingClient,
    #[message("downloading latest release")]
    DownloadingRelease,
    #[message("failed to download latest release: {status}: {body}")]
    ReleaseStatus { status: StatusCode, body: String },
    #[message("parsing latest release")]
    ParsingRelease,
    #[message("downloading sqlite3 source")]
    DownloadingSource,
    #[message("failed to download sqlite3 source: {0}")]
    SourceStatus(StatusCode),
    #[message("no remote version found")]
    NoRemoteVersion,
    #[message("reading sqlite3 source")]
    ReadingSource,
    #[message("removing existing work directory")]
    RemovingWorkDirectory,
    #[message("creating work directory")]
    CreatingWorkDirectory,
    #[message("removing existing sqlite3 source")]
    RemovingSource,
    #[message("renaming sqlite3 source directory")]
    RenamingSource,
    #[message("creating source directory")]
    CreatingSourceDirectory,
    #[message("copying {0}")]
    Copying(String),
    #[message("running {0}")]
    Running(String),
    #[message("{name}: {status}")]
    CommandFailed { name: String, status: ExitStatus },
    #[message("reading sqlite3 zip archive")]
    ReadingArchive,
    #[message("creating {0}")]
    Creating(PathBuf),
    #[message("setting permissions on {0}")]
    SettingPermissions(PathBuf),
    #[message("parsing pattern {0}")]
    ParsingPattern(String),
    #[message("parsing version pattern")]
    ParsingVersionPattern,
    #[message("reading {0}")]
    Reading(PathBuf),
    #[message("writing {0}")]
    Writing(PathBuf),
    #[message("generating bindings")]
    GeneratingBindings,
    #[message("updating {0}")]
    Updating(PathBuf),
}

#[derive(Debug, because::Source)]
pub(crate) enum Source {
    Error(Error),
    Io(io::Error),
    Bindgen(bindgen::BindgenError),
    Regex(regex::Error),
    Reqwest(reqwest::Error),
    Semver(semver::Error),
    Zip(zip::result::ZipError),
}
