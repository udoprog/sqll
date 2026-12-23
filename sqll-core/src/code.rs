use core::ffi::c_int;
use core::fmt;

/// Error code.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Code {
    raw: c_int,
}

impl Code {
    /// Construct a code from its raw representation.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Code;
    ///
    /// assert_eq!(Code::from_raw(5), Code::BUSY);
    /// assert_eq!(Code::BUSY.raw(), 5);
    /// ```
    #[inline]
    pub const fn from_raw(raw: c_int) -> Self {
        Self { raw }
    }

    /// Get the raw representation of the code.
    #[inline]
    pub const fn raw(self) -> c_int {
        self.raw
    }

    /// Get the base code this error code belongs to.
    ///
    /// If this is an extended error code, this returns the family the code
    /// belongs to.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Code;
    ///
    /// let code = Code::IOERR_READ;
    /// assert_eq!(code.base(), Code::IOERR);
    ///
    /// let code = Code::IOERR;
    /// assert_eq!(code.base(), Code::IOERR);
    /// ```
    #[inline]
    pub fn base(self) -> Self {
        Self::from_raw(self.raw & 0xff)
    }

    /// Test if this code is in the [`Code::BUSY`] or [`Code::LOCKED`] family.
    ///
    /// Both mean that a lock the operation needed was held elsewhere, so the
    /// operation can be tried again later. `BUSY` is a lock held by another
    /// connection to the database file, and `LOCKED` one held inside the same
    /// connection or shared cache.
    ///
    /// This looks at the [base] code, so it gives the same answer whether or
    /// not [extended result codes] are enabled.
    ///
    /// [base]: Code::base
    /// [extended result codes]: https://docs.rs/sqll/latest/sqll/struct.OpenOptions.html#method.extended_result_codes
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Code;
    ///
    /// assert!(Code::BUSY.is_busy());
    /// assert!(Code::BUSY_SNAPSHOT.is_busy());
    /// assert!(Code::LOCKED_SHAREDCACHE.is_busy());
    /// assert!(!Code::CONSTRAINT.is_busy());
    /// ```
    #[inline]
    pub fn is_busy(self) -> bool {
        matches!(self.base(), Self::BUSY | Self::LOCKED)
    }

    /// Test if this code is in the [`Code::CONSTRAINT`] family, such as a
    /// violated `UNIQUE`, `NOT NULL`, `CHECK` or foreign key constraint.
    ///
    /// This looks at the [base] code, so it gives the same answer whether or
    /// not [extended result codes] are enabled.
    ///
    /// [base]: Code::base
    /// [extended result codes]: https://docs.rs/sqll/latest/sqll/struct.OpenOptions.html#method.extended_result_codes
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Code;
    ///
    /// assert!(Code::CONSTRAINT.is_constraint());
    /// assert!(Code::CONSTRAINT_UNIQUE.is_constraint());
    /// assert!(!Code::BUSY.is_constraint());
    /// ```
    #[inline]
    pub fn is_constraint(self) -> bool {
        self.base() == Self::CONSTRAINT
    }

    /// Test if this code is [`Code::FULL`], meaning the database or a
    /// temporary file could not grow, such as when the disk is full.
    ///
    /// This looks at the [base] code, so it gives the same answer whether or
    /// not [extended result codes] are enabled.
    ///
    /// [base]: Code::base
    /// [extended result codes]: https://docs.rs/sqll/latest/sqll/struct.OpenOptions.html#method.extended_result_codes
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Code;
    ///
    /// assert!(Code::FULL.is_full());
    /// assert!(!Code::IOERR.is_full());
    /// ```
    #[inline]
    pub fn is_full(self) -> bool {
        self.base() == Self::FULL
    }

    /// Get the message SQLite has for this code.
    ///
    /// These are the messages of `sqlite3_errstr`.
    #[cfg(any(test, not(feature = "alloc")))]
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::ABORT_ROLLBACK => return "abort due to ROLLBACK",
            Self::ROW => return "another row available",
            Self::DONE => return "no more rows available",
            _ => {}
        }

        match self.base() {
            Self::OK => "not an error",
            Self::ERROR => "SQL logic error",
            Self::PERM => "access permission denied",
            Self::ABORT => "query aborted",
            Self::BUSY => "database is locked",
            Self::LOCKED => "database table is locked",
            Self::NOMEM => "out of memory",
            Self::READONLY => "attempt to write a readonly database",
            Self::INTERRUPT => "interrupted",
            Self::IOERR => "disk I/O error",
            Self::CORRUPT => "database disk image is malformed",
            Self::NOTFOUND => "unknown operation",
            Self::FULL => "database or disk is full",
            Self::CANTOPEN => "unable to open database file",
            Self::PROTOCOL => "locking protocol",
            Self::SCHEMA => "database schema has changed",
            Self::TOOBIG => "string or blob too big",
            Self::CONSTRAINT => "constraint failed",
            Self::MISMATCH => "datatype mismatch",
            Self::MISUSE => "bad parameter or other API misuse",
            Self::AUTH => "authorization denied",
            Self::RANGE => "column index out of range",
            Self::NOTADB => "file is not a database",
            Self::NOTICE => "notification message",
            Self::WARNING => "warning message",
            _ => "unknown error",
        }
    }
}

macro_rules! codes {
    ($(
        $(#[doc = $doc:literal])*
        $vis:vis const $name:ident = $value:expr;
    )*) => {
        impl Code {
            $(
                $(#[doc = $doc])*
                $vis const $name: Code = Code::from_raw($value);
            )*
        }

        impl fmt::Display for Code {
            #[inline]
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match *self {
                    $(Code::$name => write!(f, stringify!($name)),)*
                    Code { raw } => write!(f, "UNKNOWN({raw})"),
                }
            }
        }

        impl fmt::Debug for Code {
            #[inline]
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match *self {
                    $(Code::$name => write!(f, stringify!($name)),)*
                    Code { raw } => write!(f, "UNKNOWN({raw})"),
                }
            }
        }
    };
}

// NB: We define the literal values in code here because allowlisting the
// constants was too much work and they would be based on outdated sqlite3
// versions since bindgen uses the headers.
codes! {
    /// Successful result.
    pub const OK = 0;
    /// Generic error.
    pub const ERROR =  1;
    /// Internal logic error in SQLite.
    pub const INTERNAL =  2;
    /// Access permission denied.
    pub const PERM =  3;
    /// Callback routine requested an abort.
    pub const ABORT =  4;
    /// The database file is locked.
    pub const BUSY =  5;
    /// A table in the database is locked.
    pub const LOCKED =  6;
    /// A malloc() failed.
    pub const NOMEM =  7;
    /// Attempt to write a readonly database.
    pub const READONLY =  8;
    /// Operation terminated by sqlite3_interrupt().
    pub const INTERRUPT =  9;
    /// Some kind of disk I/O error occurred.
    pub const IOERR = 10;
    /// The database disk image is malformed.
    pub const CORRUPT = 11;
    /// Unknown opcode in sqlite3_file_control().
    pub const NOTFOUND = 12;
    /// Insertion failed because database is full.
    pub const FULL = 13;
    /// Unable to open the database file.
    pub const CANTOPEN = 14;
    /// Database lock protocol error.
    pub const PROTOCOL = 15;
    /// Internal use only.
    pub const EMPTY = 16;
    /// The database schema changed.
    pub const SCHEMA = 17;
    /// String or BLOB exceeds size limit.
    pub const TOOBIG = 18;
    /// Abort due to constraint violation.
    pub const CONSTRAINT = 19;
    /// Data type mismatch.
    pub const MISMATCH = 20;
    /// Library used incorrectly.
    pub const MISUSE = 21;
    /// Uses OS features not supported on host.
    pub const NOLFS = 22;
    /// Authorization denied.
    pub const AUTH = 23;
    /// Not used.
    pub const FORMAT = 24;
    /// 2nd parameter to sqlite3_bind out of range.
    pub const RANGE = 25;
    /// File opened that is not a database file.
    pub const NOTADB = 26;
    /// Notifications from SQLite log.
    pub const NOTICE = 27;
    /// Warnings from SQLite log.
    pub const WARNING = 28;
    /// [`Statement::step`] has another row ready.
    ///
    /// [`Statement::step`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.step
    pub const ROW = 100;
    /// [`Statement::step`] has finished executing.
    ///
    /// [`Statement::step`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.step
    pub const DONE = 101;
    /// A collating sequence could not be found while preparing a statement.
    pub const ERROR_MISSING_COLLSEQ = Self::ERROR.raw | (1 << 8);
    /// Internal to SQLite, used to retry preparing a statement.
    pub const ERROR_RETRY = Self::ERROR.raw | (2 << 8);
    /// A read transaction could not be started on a snapshot which is no longer available.
    pub const ERROR_SNAPSHOT = Self::ERROR.raw | (3 << 8);
    /// The reserved bytes per page do not have the size which an extension needs.
    pub const ERROR_RESERVESIZE = Self::ERROR.raw | (4 << 8);
    /// The key of an encrypted database is missing or wrong.
    pub const ERROR_KEY = Self::ERROR.raw | (5 << 8);
    /// The operation could not be performed.
    pub const ERROR_UNABLE = Self::ERROR.raw | (6 << 8);
    /// Failed to read from a file.
    pub const IOERR_READ = Self::IOERR.raw | (1 << 8);
    /// Read less from a file than expected.
    pub const IOERR_SHORT_READ = Self::IOERR.raw | (2 << 8);
    /// Failed to write to a file.
    pub const IOERR_WRITE = Self::IOERR.raw | (3 << 8);
    /// Failed to flush a file to disk.
    pub const IOERR_FSYNC = Self::IOERR.raw | (4 << 8);
    /// Failed to flush a directory to disk.
    pub const IOERR_DIR_FSYNC = Self::IOERR.raw | (5 << 8);
    /// Failed to truncate a file.
    pub const IOERR_TRUNCATE = Self::IOERR.raw | (6 << 8);
    /// Failed to read the metadata of a file.
    pub const IOERR_FSTAT = Self::IOERR.raw | (7 << 8);
    /// Failed to unlock a file.
    pub const IOERR_UNLOCK = Self::IOERR.raw | (8 << 8);
    /// Failed to get a read lock on a file.
    pub const IOERR_RDLOCK = Self::IOERR.raw | (9 << 8);
    /// Failed to delete a file.
    pub const IOERR_DELETE = Self::IOERR.raw | (10 << 8);
    /// No longer used.
    pub const IOERR_BLOCKED = Self::IOERR.raw | (11 << 8);
    /// Ran out of memory in the operating system interface.
    pub const IOERR_NOMEM = Self::IOERR.raw | (12 << 8);
    /// Failed to check the permissions or existence of a file.
    pub const IOERR_ACCESS = Self::IOERR.raw | (13 << 8);
    /// Failed to check for a reserved lock.
    pub const IOERR_CHECKRESERVEDLOCK = Self::IOERR.raw | (14 << 8);
    /// Failed to lock a file.
    pub const IOERR_LOCK = Self::IOERR.raw | (15 << 8);
    /// Failed to close a file.
    pub const IOERR_CLOSE = Self::IOERR.raw | (16 << 8);
    /// No longer used.
    pub const IOERR_DIR_CLOSE = Self::IOERR.raw | (17 << 8);
    /// Failed to open shared memory.
    pub const IOERR_SHMOPEN = Self::IOERR.raw | (18 << 8);
    /// Failed to resize shared memory.
    pub const IOERR_SHMSIZE = Self::IOERR.raw | (19 << 8);
    /// No longer used.
    pub const IOERR_SHMLOCK = Self::IOERR.raw | (20 << 8);
    /// Failed to map shared memory.
    pub const IOERR_SHMMAP = Self::IOERR.raw | (21 << 8);
    /// Failed to seek in a file.
    pub const IOERR_SEEK = Self::IOERR.raw | (22 << 8);
    /// Failed to delete a file which does not exist.
    pub const IOERR_DELETE_NOENT = Self::IOERR.raw | (23 << 8);
    /// Failed to map a file into memory.
    pub const IOERR_MMAP = Self::IOERR.raw | (24 << 8);
    /// Failed to find a directory for temporary files.
    pub const IOERR_GETTEMPPATH = Self::IOERR.raw | (25 << 8);
    /// Failed to convert a path.
    pub const IOERR_CONVPATH = Self::IOERR.raw | (26 << 8);
    /// Reserved for use by extensions.
    pub const IOERR_VNODE = Self::IOERR.raw | (27 << 8);
    /// Reserved for use by extensions.
    pub const IOERR_AUTH = Self::IOERR.raw | (28 << 8);
    /// Failed to begin an atomic write.
    pub const IOERR_BEGIN_ATOMIC = Self::IOERR.raw | (29 << 8);
    /// Failed to commit an atomic write.
    pub const IOERR_COMMIT_ATOMIC = Self::IOERR.raw | (30 << 8);
    /// Failed to roll back an atomic write.
    pub const IOERR_ROLLBACK_ATOMIC = Self::IOERR.raw | (31 << 8);
    /// The checksum of a page does not match.
    pub const IOERR_DATA = Self::IOERR.raw | (32 << 8);
    /// The file system reported that it is corrupt.
    pub const IOERR_CORRUPTFS = Self::IOERR.raw | (33 << 8);
    /// Failed to read a page of a file which is mapped into memory.
    pub const IOERR_IN_PAGE = Self::IOERR.raw | (34 << 8);
    /// The key of an encrypted database is wrong.
    pub const IOERR_BADKEY = Self::IOERR.raw | (35 << 8);
    /// Failed to encrypt or decrypt a page.
    pub const IOERR_CODEC = Self::IOERR.raw | (36 << 8);
    /// Another connection which shares the same cache holds a lock.
    pub const LOCKED_SHAREDCACHE = Self::LOCKED.raw | (1 << 8);
    /// A virtual table holds a lock.
    pub const LOCKED_VTAB = Self::LOCKED.raw | (2 << 8);
    /// Another process is recovering the write-ahead log.
    pub const BUSY_RECOVERY = Self::BUSY.raw | (1 << 8);
    /// A read transaction can't be upgraded since the database has been written to after it started.
    pub const BUSY_SNAPSHOT = Self::BUSY.raw | (2 << 8);
    /// A blocking lock timed out.
    pub const BUSY_TIMEOUT = Self::BUSY.raw | (3 << 8);
    /// No longer used.
    pub const CANTOPEN_NOTEMPDIR = Self::CANTOPEN.raw | (1 << 8);
    /// The path of the database is a directory.
    pub const CANTOPEN_ISDIR = Self::CANTOPEN.raw | (2 << 8);
    /// The full path of the database could not be determined.
    pub const CANTOPEN_FULLPATH = Self::CANTOPEN.raw | (3 << 8);
    /// Failed to convert the path of the database.
    pub const CANTOPEN_CONVPATH = Self::CANTOPEN.raw | (4 << 8);
    /// Not used.
    pub const CANTOPEN_DIRTYWAL = Self::CANTOPEN.raw | (5 << 8);
    /// The path is a symbolic link, which is not allowed by the flags used to open it.
    pub const CANTOPEN_SYMLINK = Self::CANTOPEN.raw | (6 << 8);
    /// The content of a virtual table is corrupt.
    pub const CORRUPT_VTAB = Self::CORRUPT.raw | (1 << 8);
    /// The `sqlite_sequence` table is corrupt.
    pub const CORRUPT_SEQUENCE = Self::CORRUPT.raw | (2 << 8);
    /// An entry is missing from an index.
    pub const CORRUPT_INDEX = Self::CORRUPT.raw | (3 << 8);
    /// The write-ahead log has to be recovered, but the database is read-only.
    pub const READONLY_RECOVERY = Self::READONLY.raw | (1 << 8);
    /// The shared memory of the write-ahead log is read-only, so a lock can't be taken.
    pub const READONLY_CANTLOCK = Self::READONLY.raw | (2 << 8);
    /// A journal has to be rolled back, but the database is read-only.
    pub const READONLY_ROLLBACK = Self::READONLY.raw | (3 << 8);
    /// The database file has been moved since it was opened.
    pub const READONLY_DBMOVED = Self::READONLY.raw | (4 << 8);
    /// The shared memory of the write-ahead log can't be initialized by this process.
    pub const READONLY_CANTINIT = Self::READONLY.raw | (5 << 8);
    /// A journal can't be created since the directory of the database is read-only.
    pub const READONLY_DIRECTORY = Self::READONLY.raw | (6 << 8);
    /// The transaction a statement was part of has been rolled back.
    pub const ABORT_ROLLBACK = Self::ABORT.raw | (2 << 8);
    /// A `CHECK` constraint failed.
    pub const CONSTRAINT_CHECK = Self::CONSTRAINT.raw | (1 << 8);
    /// A commit hook caused the transaction to roll back.
    pub const CONSTRAINT_COMMITHOOK = Self::CONSTRAINT.raw | (2 << 8);
    /// A foreign key constraint failed.
    pub const CONSTRAINT_FOREIGNKEY = Self::CONSTRAINT.raw | (3 << 8);
    /// Reserved for use by extension functions.
    pub const CONSTRAINT_FUNCTION = Self::CONSTRAINT.raw | (4 << 8);
    /// A `NOT NULL` constraint failed.
    pub const CONSTRAINT_NOTNULL = Self::CONSTRAINT.raw | (5 << 8);
    /// A `PRIMARY KEY` constraint failed.
    pub const CONSTRAINT_PRIMARYKEY = Self::CONSTRAINT.raw | (6 << 8);
    /// A `RAISE` function in a trigger aborted the statement.
    pub const CONSTRAINT_TRIGGER = Self::CONSTRAINT.raw | (7 << 8);
    /// A `UNIQUE` constraint failed.
    pub const CONSTRAINT_UNIQUE = Self::CONSTRAINT.raw | (8 << 8);
    /// Reserved for use by virtual tables.
    pub const CONSTRAINT_VTAB = Self::CONSTRAINT.raw | (9 << 8);
    /// A rowid is not unique.
    pub const CONSTRAINT_ROWID = Self::CONSTRAINT.raw | (10 << 8);
    /// A trigger tried to delete or change a row in the middle of an update.
    pub const CONSTRAINT_PINNED = Self::CONSTRAINT.raw | (11 << 8);
    /// A value does not have the type of its column in a `STRICT` table.
    pub const CONSTRAINT_DATATYPE = Self::CONSTRAINT.raw | (12 << 8);
    /// The write-ahead log has been recovered.
    pub const NOTICE_RECOVER_WAL = Self::NOTICE.raw | (1 << 8);
    /// A journal has been rolled back.
    pub const NOTICE_RECOVER_ROLLBACK = Self::NOTICE.raw | (2 << 8);
    /// A notification from the RBU extension.
    pub const NOTICE_RBU = Self::NOTICE.raw | (3 << 8);
    /// An automatic index has been created.
    pub const WARNING_AUTOINDEX = Self::WARNING.raw | (1 << 8);
    /// The user is not authorized.
    pub const AUTH_USER = Self::AUTH.raw | (1 << 8);
    /// An extension stays loaded after the connection is closed.
    pub const OK_LOAD_PERMANENTLY = Self::OK.raw | (1 << 8);
    /// Internal to SQLite, used when a path contains a symbolic link.
    pub const OK_SYMLINK = Self::OK.raw | (2 << 8);
}

#[cfg(test)]
mod tests {
    use core::ffi::CStr;

    use super::Code;

    #[test]
    fn messages_match_sqlite() {
        for raw in 0..0x3000 {
            let code = Code::from_raw(raw);
            // SAFETY: SQLite returns a static string for every code.
            let expected = unsafe { CStr::from_ptr(sqll_sys::sqlite3_errstr(raw)) };
            assert_eq!(code.message(), expected.to_str().unwrap(), "{code}");
        }
    }
}
