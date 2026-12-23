#[cfg(feature = "alloc")]
use core::cell::UnsafeCell;
use core::ffi::CStr;
use core::ffi::{c_int, c_uint};
use core::fmt;
#[cfg(feature = "alloc")]
use core::mem::ManuallyDrop;
use core::mem::MaybeUninit;
use core::ops::{BitOr, Deref, DerefMut};
#[cfg(feature = "alloc")]
use core::ptr::null;
use core::ptr::{NonNull, null_mut};
use core::slice;

#[cfg(feature = "std")]
use std::path::Path;

#[cfg(feature = "alloc")]
use alloc::ffi::CString;
#[cfg(feature = "alloc")]
use alloc::string::{String, ToString};
#[cfg(feature = "alloc")]
use alloc::sync::Arc;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

#[cfg(feature = "alloc")]
use crate::OwnedBytes;
#[cfg(feature = "alloc")]
use crate::busy::{self, BusyHandler};
use crate::ffi;
#[cfg(feature = "alloc")]
use crate::utils::c_to_text;
use crate::utils::{DatabaseLock, sqlite3_try};
use crate::{
    Code, DatabaseNotFound, Error, NotThreadSafe, OpenOptions, Result, Statement, Transaction,
    TransactionBehavior,
};

/// A collection of flags used to prepare a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prepare {
    flags: c_uint,
}

impl Prepare {
    /// No flags.
    ///
    /// This provides the default behavior when preparing a statement.
    pub const EMPTY: Self = Self { flags: 0 };

    /// The PERSISTENT flag is a hint to the query planner that the prepared
    /// statement will be retained for a long time and probably reused many
    /// times. Without this flag, [`Connection::prepare`] assume that the
    /// prepared statement will be used just once or at most a few times and
    /// then destroyed relatively soon.
    ///
    /// The current implementation acts on this hint by avoiding the use of
    /// lookaside memory so as not to deplete the limited store of lookaside
    /// memory. Future versions of SQLite may act on this hint differently.
    pub const PERSISTENT: Self = Self {
        flags: ffi::SQLITE_PREPARE_PERSISTENT as c_uint,
    };

    /// The NORMALIZE flag is a no-op. This flag used to be required for any
    /// prepared statement that wanted to use the normalized sql interface.
    /// However, the normalized sql interface is now available to all prepared
    /// statements, regardless of whether or not they use this flag.
    pub const NORMALIZE: Self = Self {
        flags: ffi::SQLITE_PREPARE_NORMALIZE as c_uint,
    };

    /// The NO_VTAB flag causes the SQL compiler to return an error if the
    /// statement uses any virtual tables.
    pub const NO_VTAB: Self = Self {
        flags: ffi::SQLITE_PREPARE_NO_VTAB as c_uint,
    };
}

impl BitOr for Prepare {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self {
            flags: self.flags | rhs.flags,
        }
    }
}

/// Convert a count of rows, which is never negative.
#[inline]
pub(crate) fn saturating_count(count: ffi::sqlite3_int64) -> usize {
    usize::try_from(count.max(0)).unwrap_or(usize::MAX)
}

/// A SQLite database connection.
///
/// For detailed information on how to safetly use a connection, including
/// complex topics such as *Thread Safety* and asynchronous use, see
/// [`OpenOptions`].
///
/// # Examples
///
/// Opening a connection to a filesystem path:
///
/// ```no_run
/// use sqll::Connection;
///
/// let c = Connection::open("database.db")?;
///
/// c.execute(r#"
///     CREATE TABLE test (id INTEGER);
/// "#)?;
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Opening an in-memory database:
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (id INTEGER);
/// "#)?;
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Connection {
    /// A copy of `handle.raw`, valid for as long as `handle` is alive.
    raw: NonNull<ffi::sqlite3>,
    /// The owner of the underlying `sqlite3` handle. With the `alloc` feature
    /// this is shared with every [`Statement`] prepared from this connection.
    /// Without it, this is only held to close the handle when dropped.
    #[cfg_attr(not(feature = "alloc"), allow(dead_code))]
    handle: HandleRef,
    is_thread_safe: bool,
}

/// How a [`Connection`] and its statements hold on to a [`Handle`].
///
/// With `alloc` it is reference-counted, so the handle is closed once the last
/// of the connection and its statements is dropped. Without `alloc` only the
/// connection owns it, and statements must be dropped before it (or SQLite
/// keeps the connection around as a zombie, see [`Handle`]).
#[cfg(feature = "alloc")]
pub(crate) type HandleRef = Arc<Handle>;
#[cfg(not(feature = "alloc"))]
pub(crate) type HandleRef = Handle;

/// The owner of a `sqlite3` connection handle, which closes it when dropped.
///
/// # Drop order
///
/// With the `alloc` feature, the [`Connection`] and every [`Statement`]
/// prepared from it each hold an `Arc<Handle>`. A statement finalizes its
/// `sqlite3_stmt` in `Drop::drop`, and only then releases its `Arc`, since
/// fields are dropped after `Drop::drop` has run. So when the last `Arc` is
/// released, which is what drops the `Handle`, every statement on the
/// connection has already been finalized, and `sqlite3_close_v2` closes the
/// connection for real instead of leaving a zombie behind. Before this, a
/// connection dropped ahead of its statements became a zombie, and any
/// statement that had to re-prepare against it (a bare `LIMIT ?` or `LIKE ?`
/// whose plan depends on the bound value) failed with `SQLITE_MISUSE`.
///
/// The busy handler closure installed by [`Connection::busy_handler`] lives
/// here too, and is freed after `sqlite3_close_v2` returns (again because
/// fields drop after `Drop::drop`). Since the connection is truly closed at
/// that point, SQLite can no longer call it.
///
/// Without `alloc`, statements do not hold the handle and the connection is
/// its only owner. Dropping the connection before its statements then leaves a
/// zombie as described above; `sqlite3_close_v2` (rather than
/// `sqlite3_close`) keeps that from being undefined behaviour, and there is no
/// busy handler closure to free since it needs `alloc`.
///
/// # Thread safety
///
/// `Handle` is `Send` and `Sync` (see the impls below), so that `Arc<Handle>`
/// is too. That grants nothing on its own: `Handle` exposes no safe operation
/// through `&Handle`, and the types holding it keep their own raw pointers,
/// which are neither `Send` nor `Sync`. They opt in by hand, [`Connection`]
/// under the `threadsafe` feature, and [`SendConnection`] and
/// [`SendStatement`] through their unsafe constructors, which already require
/// the caller to uphold the connection's threading mode (serialized, or no
/// concurrent use under `no_mutex_unchecked`, dropping included). Sharing the
/// handle adds nothing those contracts don't cover:
///
/// * Releasing an `Arc` that is not the last one only decrements an atomic
///   counter. It touches neither the `sqlite3` handle nor `busy_callback`, so
///   it can happen on any thread, concurrently with anything.
/// * Releasing the last `Arc` runs `sqlite3_close_v2` and frees the busy
///   handler closure. `Arc`'s drop synchronizes (release/acquire) with every
///   earlier release, so every `sqlite3_finalize` and other use of the handle
///   by the other owners happens-before the close, and no owner is left that
///   could use it concurrently. Closing on whichever thread that is is fine in
///   every threading mode, since nothing else is using the connection. The
///   closure is `Send` (required by [`Connection::busy_handler`]), so freeing
///   it on another thread is sound.
/// * [`prepare_persistent`] prepares a statement through a shared handle. It
///   is unsafe with the same contract as [`Statement::into_send`], since it
///   uses the connection like any statement on it does.
/// * `busy_callback` is only accessed through `&mut Connection` and by `Drop`.
///   A `Connection` is not `Clone`, so there is exactly one per `Handle`, and
///   `&mut Connection` is exclusive access to the field. Statements never touch
///   it, and `Drop` runs once the connection is gone.
///
/// [`SendStatement`]: crate::SendStatement
pub(crate) struct Handle {
    raw: NonNull<ffi::sqlite3>,
    /// The Rust closure backing a busy handler installed through
    /// [`Connection::busy_handler`]. Only accessed through `&mut Connection`
    /// and in `Drop`, see the thread safety section above.
    #[cfg(feature = "alloc")]
    busy_callback: UnsafeCell<Option<BusyHandler>>,
}

// SAFETY: Dropping the handle, the only thing it does by value, may happen on
// any thread since it is the last reference to the connection, and the busy
// handler closure it frees is `Send`. See "Thread safety" on `Handle`.
unsafe impl Send for Handle {}

// SAFETY: There is no safe operation on `&Handle`: its fields are private to
// this module and only read through `&mut Connection`, in `Drop` or by the
// unsafe `prepare_persistent`. See "Thread safety" on `Handle`.
unsafe impl Sync for Handle {}

impl Drop for Handle {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: We own the handle, and with `alloc` this is the last
        // reference to it, so every statement prepared on it has been
        // finalized and nothing else can be using it (see the type's docs).
        // Without `alloc` outstanding statements keep the connection alive as
        // a zombie, since this is `close_v2`.
        let code = unsafe { ffi::sqlite3_close_v2(self.raw.as_ptr()) };
        debug_assert_eq!(code, ffi::SQLITE_OK);
        // `busy_callback` is dropped after this, once SQLite can no longer
        // call it.
    }
}

/// Prepare a persistent statement on the connection `handle` owns, for a
/// statement which outlives the borrow of its [`Connection`].
///
/// # Safety
///
/// The caller must use the connection according to its threading mode, as
/// [`Statement::into_send`] requires: unless the connection is thread safe, the
/// statement is not prepared concurrently with any other use of the connection.
#[cfg(all(feature = "pool", feature = "typed"))]
pub(crate) unsafe fn prepare_persistent(
    handle: &HandleRef,
    stmt: &str,
    is_thread_safe: bool,
) -> Result<Statement> {
    // SAFETY: The handle keeps the connection open, and the caller upholds its
    // threading mode.
    unsafe {
        prepare_on(handle.raw, stmt.as_bytes(), Prepare::PERSISTENT, |raw| {
            Statement::from_handle(raw, handle.clone(), is_thread_safe)
        })
    }
}

/// Test if a single statement begins or ends a transaction.
///
/// `ROLLBACK TO` a savepoint does not.
#[cfg(feature = "alloc")]
fn controls_transaction(sql: &[u8]) -> bool {
    let (first, rest) = next_word(sql);

    if first.eq_ignore_ascii_case(b"ROLLBACK") {
        let (mut word, rest) = next_word(rest);

        if word.eq_ignore_ascii_case(b"TRANSACTION") {
            (word, _) = next_word(rest);
        }

        return !word.eq_ignore_ascii_case(b"TO");
    }

    [&b"BEGIN"[..], b"COMMIT", b"END"]
        .iter()
        .any(|word| first.eq_ignore_ascii_case(word))
}

/// Split off the first word of a statement, which is empty if it starts with
/// something else. Whitespace, comments and semicolons before it are skipped.
#[cfg(feature = "alloc")]
fn next_word(mut sql: &[u8]) -> (&[u8], &[u8]) {
    loop {
        sql = match sql {
            [b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b';', rest @ ..] => rest,
            // The byte order mark, which SQLite skips.
            [0xef, 0xbb, 0xbf, rest @ ..] => rest,
            [b'-', b'-', rest @ ..] => {
                let end = rest.iter().position(|&b| b == b'\n');
                end.and_then(|n| rest.get(n..)).unwrap_or_default()
            }
            [b'/', b'*', rest @ ..] => {
                let end = rest.windows(2).position(|w| w == b"*/");
                end.and_then(|n| rest.get(n + 2..)).unwrap_or_default()
            }
            _ => break,
        };
    }

    let end = sql.iter().position(|b| !b.is_ascii_alphabetic());
    sql.split_at_checked(end.unwrap_or(sql.len()))
        .unwrap_or_default()
}

/// Remove trailing NUL bytes from SQL.
///
/// SQLite stops at the first NUL, so anything else after it is an error instead
/// of being ignored.
fn trim_nul(sql: &[u8]) -> Result<&[u8]> {
    let mut parts = sql.splitn(2, |&b| b == 0);
    let sql = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default();

    if rest.iter().any(|&b| b != 0) {
        return Err(Error::new(Code::MISUSE, "SQL contains a NUL byte"));
    }

    Ok(sql)
}

/// Copy SQL and terminate it with a NUL.
#[cfg(feature = "alloc")]
fn nul_terminated(sql: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();

    if out.try_reserve_exact(sql.len().saturating_add(1)).is_err() {
        return Err(Error::new(Code::NOMEM, "allocation failed"));
    }

    out.extend_from_slice(sql);
    out.push(0);
    Ok(out)
}

/// Prepare a single statement on `db`, wrapping the raw statement with `new`.
///
/// # Safety
///
/// `db` must be an open connection, used according to its threading mode.
unsafe fn prepare_on(
    db: NonNull<ffi::sqlite3>,
    stmt: &[u8],
    flags: Prepare,
    new: impl FnOnce(NonNull<ffi::sqlite3_stmt>) -> Statement,
) -> Result<Statement> {
    let stmt = trim_nul(stmt)?;

    unsafe {
        let mut raw = MaybeUninit::uninit();
        let mut rest = MaybeUninit::uninit();

        let ptr = stmt.as_ptr().cast();
        let len = i32::try_from(stmt.len()).unwrap_or(i32::MAX);

        let lock = DatabaseLock::new(db.as_ptr());

        let code = ffi::sqlite3_prepare_v3(
            db.as_ptr(),
            ptr,
            len,
            flags.flags,
            raw.as_mut_ptr(),
            rest.as_mut_ptr(),
        );

        if code != ffi::SQLITE_OK {
            return Err(lock.error(code));
        }

        drop(lock);

        // SQLite returns a NULL statement with SQLITE_OK when the input
        // only contains whitespace or comments.
        let Some(raw) = NonNull::new(raw.assume_init()) else {
            return Err(Error::new(Code::MISUSE, "empty statement"));
        };

        // Construct the statement first so that it is finalized if we
        // return early below.
        let statement = new(raw);

        let rest = rest.assume_init();
        let o = rest.offset_from_unsigned(ptr);

        if !is_empty_tail(db, stmt.get(o..).unwrap_or_default()) {
            return Err(Error::new(
                Code::MISUSE,
                "multiple statements in a single prepare are not allowed",
            ));
        }

        Ok(statement)
    }
}

/// Test if the remaining tail of a prepared statement only consists of empty
/// statements, like whitespace, comments and semicolons.
///
/// # Safety
///
/// `db` must be an open connection, used according to its threading mode.
unsafe fn is_empty_tail(db: NonNull<ffi::sqlite3>, tail: &[u8]) -> bool {
    unsafe {
        let mut ptr = tail.as_ptr().cast();
        let mut len = tail.len();

        while len > 0 {
            let mut raw = MaybeUninit::uninit();
            let mut rest = MaybeUninit::uninit();

            let l = i32::try_from(len).unwrap_or(i32::MAX);

            let code = ffi::sqlite3_prepare_v3(
                db.as_ptr(),
                ptr,
                l,
                0,
                raw.as_mut_ptr(),
                rest.as_mut_ptr(),
            );

            // Anything which fails to prepare is not empty.
            if code != ffi::SQLITE_OK {
                return false;
            }

            if let Some(raw) = NonNull::new(raw.assume_init()) {
                ffi::sqlite3_finalize(raw.as_ptr());
                return false;
            }

            let rest = rest.assume_init();
            let o = rest.offset_from_unsigned(ptr);

            // Guard against making no progress.
            if o == 0 {
                return false;
            }

            len -= o.min(len);
            ptr = rest;
        }

        true
    }
}

/// Connection is `Send` when the `threadsafe` feature is enabled.
///
/// Statements do not borrow the connection they were prepared from, so a
/// connection and its statements can be used from different threads at the
/// same time. This is sound because [`OpenOptions`] always opens connections in
/// the "serialized" threading mode under this feature, unless the caller opted
/// out with the unsafe [`OpenOptions::no_mutex_unchecked`].
///
/// [`OpenOptions`]: crate::OpenOptions
/// [`OpenOptions::no_mutex_unchecked`]: crate::OpenOptions::no_mutex_unchecked
#[cfg(feature = "threadsafe")]
unsafe impl Send for Connection {}

impl Connection {
    /// Construct a connection from a raw pointer.
    #[inline]
    ///
    /// Takes ownership of `raw`, which is closed once the connection and every
    /// statement prepared from it have been dropped.
    pub(crate) fn from_raw(raw: NonNull<ffi::sqlite3>, is_thread_safe: bool) -> Self {
        let handle = Handle {
            raw,
            #[cfg(feature = "alloc")]
            busy_callback: UnsafeCell::new(None),
        };

        Self {
            raw,
            #[cfg(feature = "alloc")]
            handle: Arc::new(handle),
            #[cfg(not(feature = "alloc"))]
            handle,
            is_thread_safe,
        }
    }

    /// Whether the connection was opened in a mode which allows it to be used
    /// from multiple threads.
    #[inline]
    pub(crate) fn is_thread_safe(&self) -> bool {
        self.is_thread_safe
    }

    /// A new reference to the connection handle, for a statement prepared on
    /// it to keep it alive.
    #[cfg(feature = "alloc")]
    #[inline]
    pub(crate) fn handle(&self) -> HandleRef {
        self.handle.clone()
    }

    /// Store the closure backing the current busy handler, dropping the
    /// previous one.
    #[cfg(feature = "alloc")]
    #[inline]
    fn set_busy_callback(&mut self, callback: Option<BusyHandler>) {
        // SAFETY: `busy_callback` is only accessed here and when the handle is
        // dropped. There is one `Connection` per handle and we hold `&mut` to
        // it, so this is the only access. Statements sharing the handle never
        // touch the field.
        unsafe {
            // NB: Dropping the old callback runs code which is not ours, so the
            // new one has to be in place already.
            let old = core::mem::replace(&mut *self.handle.busy_callback.get(), callback);
            drop(old);
        }
    }

    /// Coerce this connection into a [`SendConnection`] which can be sent across
    /// threads.
    ///
    /// # Errors
    ///
    /// This returns an error if neither [`full_mutex`] nor `no_mutex` are in
    /// effect, or if the sqlite library is not configured to be thread safe.
    ///
    /// When the `threadsafe` feature is enabled every connection is opened with
    /// [`full_mutex`] (or with [`no_mutex_unchecked`]), so this never fails. See
    /// the [thread safety] section of [`OpenOptions`].
    ///
    /// ```
    /// use sqll::OpenOptions;
    ///
    /// let mut c = OpenOptions::new()
    ///     .create()
    ///     .read_write()
    ///     .full_mutex()
    ///     .open_in_memory()?;
    ///
    /// // SAFETY: The connection is serialized.
    /// let c = unsafe { c.into_send()? };
    /// # Ok::<_, Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [`OpenOptions`]: crate::OpenOptions
    /// [`no_mutex_unchecked`]: crate::OpenOptions::no_mutex_unchecked
    /// [thread safety]: crate::OpenOptions#thread-safety
    ///
    /// [`full_mutex`]: crate::OpenOptions::full_mutex
    ///
    /// # Safety
    ///
    /// This is unsafe because it required that the caller ensures that any
    /// database objects are synchronized. The exact level of synchronization
    /// depends on how the connection was opened:
    /// * If the connection is serialized, no external synchronization is
    ///   necessary, but calls to the statement might block if it's busy. This
    ///   is the case if [`full_mutex`] is in effect, which it always is with
    ///   the `threadsafe` feature unless [`no_mutex_unchecked`] was used.
    /// * If `no_mutex` is in effect (without the `threadsafe` feature) or
    ///   [`no_mutex_unchecked`] was used, the caller must ensure that the
    ///   [`Statement`] is fully synchronized with respect to the connection
    ///   that constructed it. One way to achieve this is to wrap all the
    ///   statements behind a single mutex.
    ///
    /// [`full_mutex`]: crate::OpenOptions::full_mutex
    ///
    /// # Examples
    ///
    /// The following example showcases how you can share a single connection in
    /// a multi-threaded asynchronous application.
    ///
    /// > In this example, statements are compiled and executed on-the-fly. See
    /// > [`Statement::into_send`] for an example which is more idiomatic and
    /// > uses prepared statement.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use sqll::{OpenOptions, SendConnection};
    /// use anyhow::Result;
    /// use tokio::task;
    /// use tokio::sync::Mutex;
    ///
    /// #[derive(Clone)]
    /// struct Database {
    ///     c: Arc<Mutex<SendConnection>>,
    /// }
    ///
    /// fn setup_database() -> Result<Database> {
    ///     let c = OpenOptions::new()
    ///         .create()
    ///         .read_write()
    ///         .open_in_memory()?;
    ///
    ///     c.execute(
    ///         r#"
    ///         CREATE TABLE users (name TEXT PRIMARY KEY NOT NULL, age INTEGER);
    ///
    ///         INSERT INTO users VALUES ('Alice', 60), ('Bob', 70), ('Charlie', 20);
    ///         "#,
    ///     )?;
    ///
    ///     // SAFETY: We serialize all accesses to the connection behind a mutex.
    ///     let c = unsafe {
    ///         c.into_send()?
    ///     };
    ///
    ///     Ok(Database {
    ///         c: Arc::new(Mutex::new(c)),
    ///     })
    /// }
    ///
    /// #[tokio::main]
    /// async fn main() -> Result<()> {
    ///     let db = setup_database()?;
    ///
    ///     let mut tasks = Vec::new();
    ///
    ///     for _ in 0..10 {
    ///         _ = task::spawn({
    ///             let db = db.clone();
    ///
    ///             async move {
    ///                 let mut c = db.c.lock_owned().await;
    ///
    ///                 let task = task::spawn_blocking(move || {
    ///                     let mut update = c.prepare("UPDATE users SET age = age + ?")?;
    ///                     update.execute(2)
    ///                 });
    ///
    ///                 Ok::<_, anyhow::Error>(task.await??)
    ///             }
    ///         });
    ///
    ///         let t = task::spawn({
    ///             let db = db.clone();
    ///
    ///             async move {
    ///                 let mut c = db.c.lock_owned().await;
    ///
    ///                 let task = task::spawn_blocking(move || -> Result<Option<i64>> {
    ///                     let mut select = c.prepare("SELECT age FROM users ORDER BY age")?;
    ///                     Ok(select.next::<i64>()?)
    ///                 });
    ///
    ///                 task.await?
    ///             }
    ///         });
    ///
    ///         tasks.push(t);
    ///     }
    ///
    ///     for t in tasks {
    ///         let first = t.await??;
    ///         assert!(matches!(first, Some(20..=40)));
    ///     }
    ///
    ///     Ok(())
    /// }
    /// ```
    pub unsafe fn into_send(self) -> Result<SendConnection, NotThreadSafe> {
        if !self.is_thread_safe {
            return Err(NotThreadSafe::connection());
        }

        Ok(SendConnection { inner: self })
    }

    /// Open a database to the given path.
    ///
    /// Note that it is possible to open an in-memory database by passing
    /// `":memory:"` here, this call might require allocating depending on the
    /// platform, so it should be avoided in favor of using [`open_in_memory`]. To avoid
    /// allocating for regular paths, you can use [`open_c_str`], however you
    /// are responsible for ensuring the c-string is a valid path.
    ///
    /// This is the same as calling:
    ///
    /// ```
    /// use sqll::OpenOptions;
    /// # let path = ":memory:";
    ///
    /// let c = OpenOptions::new()
    ///     .extended_result_codes()
    ///     .read_write()
    ///     .create()
    ///     .open(path)?;
    ///
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// [`open_in_memory`]: Self::open_in_memory
    /// [`open_c_str`]: Self::open_c_str
    #[cfg(feature = "std")]
    #[cfg_attr(docsrs, doc(cfg(feature = "std")))]
    #[inline]
    pub fn open(path: impl AsRef<Path>) -> Result<Connection> {
        OpenOptions::new()
            .extended_result_codes()
            .read_write()
            .create()
            .open(path)
    }

    /// Open a database connection with a raw c-string.
    ///
    /// This can be used to open in-memory databases by passing `c":memory:"` or
    /// a regular open call with a filesystem path like
    /// `c"/path/to/database.sql"`.
    ///
    /// This is the same as calling:
    ///
    /// ```
    /// use sqll::OpenOptions;
    /// # let name = c":memory:";
    ///
    /// let c = OpenOptions::new()
    ///     .extended_result_codes()
    ///     .read_write()
    ///     .create()
    ///     .open_c_str(name)?;
    ///
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn open_c_str(name: &CStr) -> Result<Connection> {
        OpenOptions::new()
            .extended_result_codes()
            .read_write()
            .create()
            .open_c_str(name)
    }

    /// Open an in-memory database.
    ///
    /// This is the same as calling
    ///
    /// This is the same as calling:
    ///
    /// ```
    /// use sqll::OpenOptions;
    ///
    /// let c = OpenOptions::new()
    ///     .extended_result_codes()
    ///     .read_write()
    ///     .create()
    ///     .open_in_memory()?;
    ///
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn open_in_memory() -> Result<Connection> {
        OpenOptions::new()
            .extended_result_codes()
            .read_write()
            .create()
            .open_in_memory()
    }

    /// Check if the database connection is read-only.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Code, OpenOptions, DatabaseNotFound};
    ///
    /// let c = OpenOptions::new().read_write().open_in_memory()?;
    ///
    /// assert!(!c.database_read_only(c"main")?);
    /// let e = c.database_read_only(c"not a db").unwrap_err();
    /// assert!(matches!(e, DatabaseNotFound { .. }));
    ///
    /// let c = OpenOptions::new().read_only().open_in_memory()?;
    ///
    /// assert!(c.database_read_only(c"main")?);
    /// let e = c.database_read_only(c"not a db").unwrap_err();
    /// assert!(matches!(e, DatabaseNotFound { .. }));
    /// # Ok::<_, Box<dyn std::error::Error>>(())
    /// ```
    pub fn database_read_only(&self, name: &CStr) -> Result<bool, DatabaseNotFound> {
        unsafe {
            match ffi::sqlite3_db_readonly(self.raw.as_ptr(), name.as_ptr()) {
                1 => Ok(true),
                0 => Ok(false),
                _ => Err(DatabaseNotFound),
            }
        }
    }

    /// Get the collation of a column of a table in the `main` database, and if
    /// it is an `AUTOINCREMENT` column.
    #[cfg(feature = "alloc")]
    pub(crate) fn column_metadata(&self, table: &str, column: &str) -> Result<(String, bool)> {
        let nul = |_| Error::new(Code::MISUSE, "name contains a NUL byte");
        let table = CString::new(table).map_err(nul)?;
        let column = CString::new(column).map_err(nul)?;
        let mut collation = null();
        let mut autoincrement = 0;

        // SAFETY: The connection is open and every string is null-terminated.
        // The collation belongs to the schema of the connection, so it is
        // copied while its mutex is held.
        unsafe {
            let lock = DatabaseLock::new(self.raw.as_ptr());

            let code = ffi::sqlite3_table_column_metadata(
                self.raw.as_ptr(),
                c"main".as_ptr(),
                table.as_ptr(),
                column.as_ptr(),
                null_mut(),
                &mut collation,
                null_mut(),
                null_mut(),
                &mut autoincrement,
            );

            if code != ffi::SQLITE_OK {
                return Err(lock.error(code));
            }

            let collation = c_to_text(collation).map_or_else(String::new, |c| c.to_string());
            Ok((collation, autoincrement != 0))
        }
    }

    /// Execute a batch of statements.
    ///
    /// Unlike [`prepare`], this can be used to execute multiple statements
    /// separated by a semi-colon `;` and is internally optimized for one-off
    /// queries.
    ///
    /// [`prepare`]: Self::prepare
    ///
    /// # Errors
    ///
    /// If any of the statements fail, an error is returned. Nothing is executed if
    /// the SQL contains a NUL byte, unless it is at the end.
    ///
    /// ```
    /// use sqll::{Code, Connection};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// let e = c.execute(":)").unwrap_err();
    /// assert_eq!(e.code(), Code::ERROR);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Result};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// let results = c.prepare("SELECT name, age FROM users")?
    ///     .iter::<(String, u32)>()
    ///     .collect::<Result<Vec<_>>>()?;
    ///
    /// assert_eq!(results, [("Alice".to_string(), 42), ("Bob".to_string(), 72)]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn execute(&self, stmt: impl AsRef<[u8]>) -> Result<()> {
        self.execute_raw(stmt.as_ref(), |_| Ok(()))
    }

    /// Execute statements inside of a transaction, none of which may end it or
    /// begin another.
    ///
    /// The ones before it have been executed when this fails.
    #[cfg(feature = "alloc")]
    pub(crate) fn execute_in_transaction(&self, stmt: &str) -> Result<()> {
        self.execute_raw(stmt.as_bytes(), |sql| {
            if controls_transaction(sql) {
                return Err(Error::new(
                    Code::MISUSE,
                    "statements which begin or end a transaction are not allowed",
                ));
            }

            Ok(())
        })
    }

    /// Execute every statement, calling `check` with the SQL of each one before
    /// it is executed.
    fn execute_raw(&self, stmt: &[u8], check: impl Fn(&[u8]) -> Result<()>) -> Result<()> {
        let sql = trim_nul(stmt)?;

        // SQLite copies everything it is given unless it ends with a NUL, which
        // would copy the rest of the script for each of its statements.
        #[cfg(feature = "alloc")]
        let copy;

        #[cfg(feature = "alloc")]
        let stmt = if sql.len() == stmt.len() {
            copy = nul_terminated(sql)?;
            copy.as_slice()
        } else {
            stmt
        };

        // The number of NUL bytes to include after the SQL.
        let nul = usize::from(sql.len() < stmt.len());

        unsafe {
            let mut ptr = stmt.as_ptr().cast();
            let mut len = sql.len();

            while len > 0 {
                let mut raw = MaybeUninit::uninit();
                let mut rest = MaybeUninit::uninit();

                let l = i32::try_from(len.saturating_add(nul)).unwrap_or(i32::MAX);

                sqlite3_try!(
                    self.raw.as_ptr(),
                    ffi::sqlite3_prepare_v3(
                        self.raw.as_ptr(),
                        ptr,
                        l,
                        0,
                        raw.as_mut_ptr(),
                        rest.as_mut_ptr(),
                    )
                );

                let rest = rest.assume_init();
                let o = rest.offset_from_unsigned(ptr);

                // If statement is null then it's simply empty, so we can safely
                // skip it, otherwise iterate over all rows.
                if let Some(raw) = NonNull::new(raw.assume_init()) {
                    let mut statement = Statement::from_raw(raw, self);
                    check(slice::from_raw_parts(ptr.cast(), o.min(len)))?;
                    while statement.step()?.is_row() {}
                    statement.reset()?;
                }

                // Guard against making no progress.
                if o == 0 {
                    break;
                }

                len = len.saturating_sub(o);
                ptr = rest;
            }

            Ok(())
        }
    }

    /// Enable or disable extended result codes.
    ///
    /// This can also be set during construction with
    /// [`OpenOptions::extended_result_codes`].
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OpenOptions, Code};
    ///
    /// let mut c = OpenOptions::new().create().read_write().open_in_memory()?;
    ///
    /// let e = c.execute("
    ///     CREATE TABLE users (name TEXT);
    ///     CREATE UNIQUE INDEX idx_users_name ON users (name);
    ///
    ///     INSERT INTO users VALUES ('Bob');
    /// ");
    ///
    /// let e = c.execute("INSERT INTO users VALUES ('Bob')").unwrap_err();
    /// assert_eq!(e.code(), Code::CONSTRAINT_UNIQUE);
    /// assert_eq!(c.error_message(), "UNIQUE constraint failed: users.name");
    ///
    /// c.extended_result_codes(false)?;
    /// let e = c.execute("INSERT INTO users VALUES ('Bob')").unwrap_err();
    /// assert_eq!(e.code(), Code::CONSTRAINT);
    /// assert_eq!(c.error_message(), "UNIQUE constraint failed: users.name");
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn extended_result_codes(&mut self, enabled: bool) -> Result<()> {
        unsafe {
            let onoff = i32::from(enabled);
            sqlite3_try!(
                self.raw.as_ptr(),
                ffi::sqlite3_extended_result_codes(self.raw.as_ptr(), onoff)
            );
        }

        Ok(())
    }

    /// Test if a transaction is open.
    #[cfg(feature = "pool")]
    #[inline]
    pub(crate) fn in_transaction(&self) -> bool {
        // SAFETY: The connection is open for as long as `self` is.
        unsafe { ffi::sqlite3_get_autocommit(self.raw.as_ptr()) == 0 }
    }

    /// Get the last error message for this connection.
    ///
    /// If statements of this connection are used by other threads, this might be
    /// the message of one of their errors. An [`Error`] always has the message
    /// of the call it was returned from.
    ///
    /// This is only meaningful if an error has occurred. If no errors have
    /// occurred, this returns a non-erroneous message like `"not an error"`
    /// (default for sqlite3).
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Code};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// let e = c.execute("
    ///     CREATE TABLE users (name TEXT);
    ///     CREATE UNIQUE INDEX idx_users_name ON users (name);
    ///
    ///     INSERT INTO users VALUES ('Bob');
    /// ");
    ///
    /// let e = c.execute("INSERT INTO users VALUES ('Bob')").unwrap_err();
    /// assert_eq!(e.code(), Code::CONSTRAINT_UNIQUE);
    /// assert_eq!(c.error_message(), "UNIQUE constraint failed: users.name");
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn error_message(&self) -> String {
        // SAFETY: The connection is open for as long as `self` is.
        unsafe { DatabaseLock::new(self.raw.as_ptr()).message() }
    }

    /// Build a prepared statement with default options.
    ///
    /// This is the same as calling `prepare_with` without setting any
    /// options.
    ///
    /// The database connection will be kept open for the lifetime of this
    /// statement.
    ///
    /// # Errors
    ///
    /// If the prepare call contains multiple statements, it will error. To
    /// execute multiple statements, use [`execute`] instead. Trailing
    /// whitespace, comments and semicolons after a single statement are
    /// allowed.
    ///
    /// If the prepare call contains no statement, such as an empty string or
    /// only comments, it will error with [`Code::MISUSE`].
    ///
    /// ```
    /// use sqll::{Connection, Code};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// let e = c.prepare("CREATE TABLE test (id INTEGER) /* test */; INSERT INTO test (id) VALUES (1);").unwrap_err();
    ///
    /// assert_eq!(e.code(), Code::MISUSE);
    ///
    /// let e = c.prepare("-- only a comment").unwrap_err();
    /// assert_eq!(e.code(), Code::MISUSE);
    ///
    /// c.prepare("SELECT 1; -- trailing comment\n")?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// [`execute`]: Self::execute
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE test (id INTEGER);
    /// "#)?;
    ///
    /// let mut insert = c.prepare("INSERT INTO test (id) VALUES (?);")?;
    /// let mut query = c.prepare("SELECT id FROM test;")?;
    ///
    /// drop(c);
    ///
    /// insert.execute(42)?;
    ///
    /// query.bind(())?;
    /// assert_eq!(query.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
    /// query.reset()?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn prepare(&self, stmt: impl AsRef<[u8]>) -> Result<Statement> {
        self.prepare_raw(stmt.as_ref(), Prepare::EMPTY)
    }

    /// Build a prepared statement with custom flags.
    ///
    /// For long-running statements it is recommended that they have the
    /// [`Prepare::PERSISTENT`] flag set.
    ///
    /// The database connection will be kept open for the lifetime of this
    /// statement.
    ///
    /// # Errors
    ///
    /// If the prepare call contains multiple statements, it will error. To
    /// execute multiple statements, use [`execute`] instead. Trailing
    /// whitespace, comments and semicolons after a single statement are
    /// allowed.
    ///
    /// If the prepare call contains no statement, such as an empty string or
    /// only comments, it will error with [`Code::MISUSE`].
    ///
    /// ```
    /// use sqll::{Connection, Code};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// let e = c.prepare_with("CREATE TABLE test (id INTEGER); INSERT INTO test (id) VALUES (1);")
    ///     .persistent()
    ///     .build()
    ///     .unwrap_err();
    ///
    /// assert_eq!(e.code(), Code::MISUSE);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// [`execute`]: Self::execute
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE test (id INTEGER);
    /// "#)?;
    ///
    /// let mut insert = c.prepare_with("INSERT INTO test (id) VALUES (?)")
    ///     .persistent()
    ///     .build()?;
    ///
    /// let mut query_stmt = c.prepare_with("SELECT id FROM test")
    ///     .persistent()
    ///     .build()?;
    ///
    /// drop(c);
    ///
    /// /* .. */
    ///
    /// insert.bind(42)?;
    /// assert!(insert.step()?.is_done());
    ///
    /// query_stmt.bind(())?;
    /// assert_eq!(query_stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn prepare_with<S>(&self, stmt: S) -> PrepareWith<'_, S>
    where
        S: AsRef<[u8]>,
    {
        PrepareWith {
            conn: self,
            stmt,
            flags: Prepare::EMPTY,
        }
    }

    fn prepare_raw(&self, stmt: &[u8], flags: Prepare) -> Result<Statement> {
        // SAFETY: `self.raw` is live for as long as `self` is, and the
        // statement is wrapped so that it holds on to the connection.
        unsafe { prepare_on(self.raw, stmt, flags, |raw| Statement::from_raw(raw, self)) }
    }

    /// Return the number of rows inserted, updated, or deleted by the most
    /// recent INSERT, UPDATE, or DELETE statement.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// assert_eq!(c.changes(), 1);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn changes(&self) -> usize {
        saturating_count(unsafe { ffi::sqlite3_changes64(self.raw.as_ptr()) })
    }

    /// Return the total number of rows inserted, updated, and deleted by all
    /// INSERT, UPDATE, and DELETE statements since the connection was opened.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// assert_eq!(c.total_changes(), 2);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn total_changes(&self) -> usize {
        saturating_count(unsafe { ffi::sqlite3_total_changes64(self.raw.as_ptr()) })
    }

    /// Return the rowid of the most recent successful INSERT into a rowid table
    /// or virtual table.
    ///
    /// # Examples
    ///
    /// If there is no primary key, the last inserted row id is an internal
    /// identifier for the row:
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT);
    ///
    ///     INSERT INTO users VALUES ('Alice');
    ///     INSERT INTO users VALUES ('Bob');
    /// "#)?;
    /// assert_eq!(c.last_insert_rowid(), 2);
    ///
    /// c.execute(r#"
    ///     INSERT INTO users VALUES ('Charlie');
    /// "#)?;
    /// assert_eq!(c.last_insert_rowid(), 3);
    ///
    /// let mut stmt = c.prepare("INSERT INTO users VALUES (?)")?;
    /// stmt.execute("Dave")?;
    ///
    /// assert_eq!(c.last_insert_rowid(), 4);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// If there is a primary key, the last inserted row id corresponds to it:
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT);
    ///
    ///     INSERT INTO users (name) VALUES ('Alice');
    ///     INSERT INTO users (name) VALUES ('Bob');
    /// "#)?;
    /// assert_eq!(c.last_insert_rowid(), 2);
    ///
    /// c.execute("INSERT INTO users (name) VALUES ('Charlie')")?;
    /// assert_eq!(c.last_insert_rowid(), 3);
    ///
    /// c.execute("INSERT INTO users (name) VALUES ('Dave')")?;
    /// assert_eq!(c.last_insert_rowid(), 4);
    ///
    /// let mut select = c.prepare("SELECT id FROM users WHERE name = ?")?;
    /// select.bind("Dave")?;
    ///
    /// for id in select.iter::<i64>() {
    ///     assert_eq!(id?, 4);
    /// }
    ///
    /// select.reset()?;
    ///
    /// c.execute("DELETE FROM users WHERE id = 3")?;
    /// assert_eq!(c.last_insert_rowid(), 4);
    ///
    /// c.execute("INSERT INTO users (name) VALUES ('Charlie')")?;
    /// assert_eq!(c.last_insert_rowid(), 5);
    ///
    /// select.bind("Charlie")?;
    ///
    /// while let Some(id) = select.next::<i64>()? {
    ///     assert_eq!(id, 5);
    /// }
    ///
    /// select.reset()?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn last_insert_rowid(&self) -> i64 {
        unsafe { ffi::sqlite3_last_insert_rowid(self.raw.as_ptr()) }
    }

    /// Run `f` inside of an [`Immediate`] transaction.
    ///
    /// The transaction is committed if `f` returns `Ok`, and rolled back if it
    /// returns `Err` or panics. If the commit itself fails, the transaction is
    /// rolled back and the commit error is returned.
    ///
    /// [`Immediate`] is the right behavior for a transaction that writes, see
    /// [`TransactionBehavior`] for why. Use [`transaction_with`] to pick
    /// another one, or [`begin`] for a guard instead of a closure.
    ///
    /// Transactions do not nest. Starting one while another is open on the
    /// same connection fails, so code inside of `f` must not start its own
    /// transaction, whether through this method or with `BEGIN`. Use
    /// [`savepoint`] for a nested scope which rolls back on its own.
    ///
    /// [`Immediate`]: TransactionBehavior::Immediate
    /// [`transaction_with`]: Self::transaction_with
    /// [`begin`]: Self::begin
    /// [`savepoint`]: Self::savepoint
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Error};
    ///
    /// let c = Connection::open_in_memory()?;
    /// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    ///
    /// let rowid = c.transaction(|c| {
    ///     let mut insert = c.prepare("INSERT INTO users VALUES (?, ?)")?;
    ///     insert.execute(("Alice", 42))?;
    ///     insert.execute(("Bob", 72))?;
    ///     Ok::<_, Error>(c.last_insert_rowid())
    /// })?;
    ///
    /// assert_eq!(rowid, 2);
    ///
    /// // An error rolls back everything the closure did.
    /// let result = c.transaction(|c| {
    ///     c.execute("INSERT INTO users VALUES ('Charlie', 15)")?;
    ///     c.execute("INSERT INTO missing VALUES (1)")
    /// });
    ///
    /// assert!(result.is_err());
    ///
    /// let mut count = c.prepare("SELECT COUNT(*) FROM users")?;
    /// assert_eq!(count.iter::<i64>().collect::<sqll::Result<Vec<_>>>()?, [2]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn transaction<T, E>(&self, f: impl FnOnce(&Connection) -> Result<T, E>) -> Result<T, E>
    where
        E: From<Error>,
    {
        self.transaction_with(TransactionBehavior::Immediate, f)
    }

    /// Run `f` inside of a transaction with the given [`TransactionBehavior`].
    ///
    /// This is the same as [`transaction`] apart from the behavior.
    ///
    /// [`transaction`]: Self::transaction
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, TransactionBehavior};
    ///
    /// let c = Connection::open_in_memory()?;
    /// c.execute("CREATE TABLE users (name TEXT)")?;
    ///
    /// c.transaction_with(TransactionBehavior::Exclusive, |c| {
    ///     c.execute("INSERT INTO users VALUES ('Alice')")
    /// })?;
    ///
    /// let mut count = c.prepare("SELECT COUNT(*) FROM users")?;
    /// assert_eq!(count.iter::<i64>().collect::<sqll::Result<Vec<_>>>()?, [1]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn transaction_with<T, E>(
        &self,
        behavior: TransactionBehavior,
        f: impl FnOnce(&Connection) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<Error>,
    {
        crate::transaction::run(self, behavior, || f(self))
    }

    /// Run `f` inside of a savepoint, a nested scope which can be undone on
    /// its own.
    ///
    /// The savepoint is released if `f` returns `Ok`, keeping its changes as
    /// part of the enclosing transaction. If `f` returns `Err` or panics, the
    /// changes `f` made are rolled back and the savepoint is released, while
    /// the enclosing transaction stays open and keeps everything done before
    /// it.
    ///
    /// Unlike [`transaction`], this nests: it can be called inside of a
    /// transaction, such as the one run by [`transaction`] or
    /// [`ExclusiveGuard::transaction`], and inside of another savepoint. Code
    /// which was written to run as its own transaction can use it to keep
    /// that all-or-nothing behavior once it is called from inside of one.
    ///
    /// Outside of a transaction, the savepoint starts one as `BEGIN DEFERRED`
    /// would, and releasing it commits. If that commit fails, the changes are
    /// rolled back and the commit error is returned.
    ///
    /// [`transaction`]: Self::transaction
    /// [`ExclusiveGuard::transaction`]: https://docs.rs/sqll/latest/sqll/struct.ExclusiveGuard.html#method.transaction
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Error};
    ///
    /// let c = Connection::open_in_memory()?;
    /// c.execute("CREATE TABLE users (name TEXT UNIQUE)")?;
    ///
    /// c.transaction(|c| {
    ///     c.execute("INSERT INTO users VALUES ('Alice')")?;
    ///
    ///     // The inner failure only undoes what the savepoint did.
    ///     let result = c.savepoint(|c| {
    ///         c.execute("INSERT INTO users VALUES ('Bob')")?;
    ///         c.execute("INSERT INTO users VALUES ('Alice')")
    ///     });
    ///
    ///     assert!(result.is_err());
    ///
    ///     c.savepoint(|c| c.execute("INSERT INTO users VALUES ('Charlie')"))?;
    ///     Ok::<_, Error>(())
    /// })?;
    ///
    /// let mut stmt = c.prepare("SELECT name FROM users ORDER BY name")?;
    /// let names = stmt.iter::<String>().collect::<sqll::Result<Vec<_>>>()?;
    /// assert_eq!(names, ["Alice", "Charlie"]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn savepoint<T, E>(&self, f: impl FnOnce(&Connection) -> Result<T, E>) -> Result<T, E>
    where
        E: From<Error>,
    {
        crate::transaction::savepoint(self, || f(self))
    }

    /// Begin a transaction with the given [`TransactionBehavior`], returning a
    /// guard which rolls it back unless [`Transaction::commit`] is called.
    ///
    /// Prefer [`transaction`] where a closure fits, since it cannot forget to
    /// commit.
    ///
    /// [`transaction`]: Self::transaction
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, TransactionBehavior};
    ///
    /// let c = Connection::open_in_memory()?;
    /// c.execute("CREATE TABLE users (name TEXT)")?;
    ///
    /// let tx = c.begin(TransactionBehavior::Immediate)?;
    /// tx.execute("INSERT INTO users VALUES ('Alice')")?;
    /// tx.commit()?;
    ///
    /// let mut count = c.prepare("SELECT COUNT(*) FROM users")?;
    /// assert_eq!(count.iter::<i64>().collect::<sqll::Result<Vec<_>>>()?, [1]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn begin(&self, behavior: TransactionBehavior) -> Result<Transaction<'_>> {
        Transaction::begin(self, behavior)
    }

    /// Set a callback for handling busy events.
    ///
    /// The callback is triggered when the database cannot perform an operation
    /// due to processing of some other request. If the callback returns `true`,
    /// the operation will be repeated.
    ///
    /// The callback should not use the connection that invoked it, nor its
    /// statements. The callback is not reentrant, so an operation which is busy
    /// while it runs fails with [`Code::BUSY`] instead of calling it again. If
    /// the handler is replaced or cleared, the callback is dropped once it
    /// returns.
    ///
    /// # Aborts
    ///
    /// A panic in the callback aborts the process, since it can't unwind through
    /// SQLite.
    ///
    /// Since this needs to allocate space to store the closure the `alloc`
    /// feature has to be enabled.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let mut c = Connection::open_in_memory()?;
    ///
    /// c.busy_handler(|attempts| {
    ///     println!("busy attempt: {attempts}");
    ///     attempts < 5
    /// })?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn busy_handler<F>(&mut self, callback: F) -> Result<()>
    where
        F: FnMut(usize) -> bool + Send + 'static,
    {
        unsafe {
            let callback = BusyHandler::new(callback)?;

            let result = ffi::sqlite3_busy_handler(
                self.raw.as_ptr(),
                Some(busy::call::<F>),
                callback.as_ptr(),
            );

            // NB: The old callback is dropped when we set the new one here.
            // SQLite no longer refers to it.
            self.set_busy_callback(Some(callback));
            sqlite3_try!(self.raw.as_ptr(), result);
        }

        Ok(())
    }

    /// Clear any previously registered busy handler.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let mut c = Connection::open_in_memory()?;
    ///
    /// c.busy_handler(|attempts| {
    ///     println!("busy attempt: {attempts}");
    ///     attempts < 5
    /// })?;
    ///
    /// c.clear_busy_handler()?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn clear_busy_handler(&mut self) -> Result<()> {
        unsafe {
            sqlite3_try! {
                self.raw.as_ptr(),
                ffi::sqlite3_busy_handler(
                    self.raw.as_ptr(),
                    None,
                    null_mut()
                )
            };
        }

        #[cfg(feature = "alloc")]
        self.set_busy_callback(None);

        Ok(())
    }

    /// Set an implicit callback for handling busy events that tries to repeat
    /// rejected operations until a timeout expires.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let mut c = Connection::open_in_memory()?;
    ///
    /// c.busy_timeout(5000)?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn busy_timeout(&mut self, ms: c_int) -> Result<()> {
        unsafe {
            sqlite3_try! {
                self.raw.as_ptr(),
                ffi::sqlite3_busy_timeout(
                    self.raw.as_ptr(),
                    ms
                )
            };
        }

        // NB: The built-in handler replaced any previously installed callback,
        // so it is no longer referenced by sqlite and can be freed.
        #[cfg(feature = "alloc")]
        self.set_busy_callback(None);

        Ok(())
    }

    /// Serialize the database to a byte buffer.
    ///
    /// The returned buffer is allocated by sqlite and will be freed when
    /// dropped.
    ///
    /// The `name` parameter specifies the name of the database to serialize,
    /// which is typically `c"main"` for the main database.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::ERROR`] if there is no such database.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Result};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// let data = c.serialize(c"main")?;
    /// assert!(!data.is_empty());
    ///
    /// let c2 = Connection::open_in_memory()?;
    /// c2.deserialize(c"main", data)?;
    ///
    /// let results = c2.prepare("SELECT name, age FROM users")?
    ///     .iter::<(String, u32)>()
    ///     .collect::<Result<Vec<_>>>()?;
    ///
    /// assert_eq!(results, [("Alice".to_string(), 42), ("Bob".to_string(), 72)]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn serialize(&self, name: &CStr) -> Result<OwnedBytes, Error> {
        unsafe {
            let mut len = MaybeUninit::uninit();

            match ffi::sqlite3_serialize(self.raw.as_ptr(), name.as_ptr(), len.as_mut_ptr(), 0) {
                ptr if ptr.is_null() => match len.assume_init() {
                    // A database without any pages.
                    0 => Ok(OwnedBytes::new()),
                    // The size is only known once the database has been read.
                    1.. => Err(Error::new(Code::NOMEM, "failed to serialize database")),
                    _ if self.database_read_only(name).is_err() => {
                        Err(Error::new(Code::ERROR, DatabaseNotFound))
                    }
                    _ => Err(Error::new(Code::ERROR, "failed to read database")),
                },
                ptr => {
                    let ptr = NonNull::new_unchecked(ptr);
                    let len = len.assume_init();

                    let Ok(len) = usize::try_from(len) else {
                        ffi::sqlite3_free(ptr.as_ptr().cast());

                        return Err(Error::new(
                            Code::ERROR,
                            format_args!(
                                "failed to serialize database, returned size {len} is non-sensical"
                            ),
                        ));
                    };

                    Ok(OwnedBytes::from_raw(ptr, len))
                }
            }
        }
    }

    /// Serialize the database to a byte buffer without copying.
    ///
    /// This requires that database storage is contiguous in memory which might
    /// be difficult to satisfy. One way to do so is if the current database is
    /// [`deserialize`] from a previously serialized database (without having
    /// been modified).
    ///
    /// The `name` parameter specifies the name of the database to serialize,
    /// which is typically `c"main"` for the main database.
    ///
    /// [`deserialize`]: Self::deserialize
    ///
    /// # Safety
    ///
    /// The returned buffer is valid until the next call to `serialize` or
    /// `deserialize`, or until the connection is dropped. Modifying the
    /// database in any way might invalidate the returned buffer, so it should
    /// be used with care.
    ///
    /// For a safe variant of this method, see [`serialize`].
    ///
    /// [`serialize`]: Self::serialize
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Result};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// let data = c.serialize(c"main")?;
    /// assert!(!data.is_empty());
    ///
    /// let c2 = Connection::open_in_memory()?;
    /// c2.deserialize(c"main", data.clone())?;
    ///
    /// let results = c2.prepare("SELECT name, age FROM users")?
    ///     .iter::<(String, u32)>()
    ///     .collect::<Result<Vec<_>>>()?;
    ///
    /// assert_eq!(results, [("Alice".to_string(), 42), ("Bob".to_string(), 72)]);
    ///
    /// let data2 = unsafe { c2.serialize_no_copy(c"main")? };
    /// assert_eq!(data, *data2);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub unsafe fn serialize_no_copy(&self, name: &CStr) -> Result<&[u8], Error> {
        unsafe {
            let mut len = MaybeUninit::uninit();

            match ffi::sqlite3_serialize(
                self.raw.as_ptr(),
                name.as_ptr(),
                len.as_mut_ptr(),
                ffi::SQLITE_SERIALIZE_NOCOPY as u32,
            ) {
                ptr if ptr.is_null() => Err(Error::new(
                    Code::MISUSE,
                    "database is not contiguous and cannot be serialized without copying",
                )),
                ptr => {
                    let len = len.assume_init();

                    let Ok(len) = usize::try_from(len) else {
                        return Err(Error::new(
                            Code::ERROR,
                            format_args!(
                                "failed to serialize database, returned size {len} is non-sensical"
                            ),
                        ));
                    };

                    Ok(slice::from_raw_parts(ptr.cast(), len))
                }
            }
        }
    }

    /// Deserialize and take ownership of the specified byte buffer into the
    /// database.
    ///
    /// The `name` parameter specifies the name of the database to deserialize
    /// into, which is typically `c"main"` for the main database.
    ///
    /// The `data` parameter is the byte buffer containing the serialized
    /// database, which should be obtained from a previous call to `serialize`
    /// or read from a file.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Result};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// let data = c.serialize(c"main")?;
    /// assert!(!data.is_empty());
    ///
    /// let c2 = Connection::open_in_memory()?;
    /// c2.deserialize(c"main", data)?;
    ///
    /// let results = c2.prepare("SELECT name, age FROM users")?
    ///     .iter::<(String, u32)>()
    ///     .collect::<Result<Vec<_>>>()?;
    ///
    /// assert_eq!(results, [("Alice".to_string(), 42), ("Bob".to_string(), 72)]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn deserialize(&self, name: &CStr, mut data: OwnedBytes) -> Result<()> {
        // An empty buffer holds a dangling pointer, which sqlite would later
        // free since ownership is transferred to it.
        data.ensure_allocated()?;

        let Ok(len) = i64::try_from(data.len()) else {
            return Err(Error::new(
                Code::MISUSE,
                "length of owned buffer is too large",
            ));
        };

        let Ok(capacity) = i64::try_from(data.capacity()) else {
            return Err(Error::new(
                Code::MISUSE,
                "capacity of owned buffer is too large",
            ));
        };

        // NB: From here on sqlite owns the buffer. It is freed by sqlite even
        // if deserialization fails.
        let data = ManuallyDrop::new(data);

        unsafe {
            sqlite3_try! {
                self.raw.as_ptr(),
                ffi::sqlite3_deserialize(
                    self.raw.as_ptr(),
                    name.as_ptr(),
                    data.as_ptr().cast_mut(),
                    len,
                    capacity,
                    (ffi::SQLITE_DESERIALIZE_FREEONCLOSE | ffi::SQLITE_DESERIALIZE_RESIZEABLE) as u32,
                )
            };
        }

        Ok(())
    }
}

impl fmt::Debug for Connection {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("is_thread_safe", &self.is_thread_safe)
            .finish_non_exhaustive()
    }
}

/// A [`Connection`] that can be sent between threads.
///
/// Constructed using [`Connection::into_send`].
pub struct SendConnection {
    inner: Connection,
}

unsafe impl Send for SendConnection {}

impl Deref for SendConnection {
    type Target = Connection;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for SendConnection {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl fmt::Debug for SendConnection {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}

/// A builder for customizing a prepared [`Statement`].
///
/// See [`Connection::prepare_with`] for more details.
pub struct PrepareWith<'a, S>
where
    S: AsRef<[u8]>,
{
    conn: &'a Connection,
    stmt: S,
    flags: Prepare,
}

impl<S> PrepareWith<'_, S>
where
    S: AsRef<[u8]>,
{
    /// Set custom flags for the prepared statement.
    ///
    /// When setting [`Prepare::PERSISTENT`] it is recommended to use
    /// [`PrepareWith::persistent`] instead for improved readability.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Prepare};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE test (id INTEGER);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare_with("SELECT id FROM test")
    ///     .with_flags(Prepare::PERSISTENT | Prepare::NO_VTAB)
    ///     .build()?;
    ///
    /// stmt.bind(())?;
    /// assert!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?.is_empty());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn with_flags(mut self, flags: Prepare) -> Self {
        self.flags = flags;
        self
    }

    /// Set the [`Prepare::PERSISTENT`] flag for the built prepared
    /// [`Statement`].
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::Connection;
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE test (id INTEGER);
    /// "#)?;
    ///
    /// let mut insert = c.prepare_with("INSERT INTO test (id) VALUES (?)")
    ///     .persistent()
    ///     .build()?;
    ///
    /// let mut query_stmt = c.prepare_with("SELECT id FROM test")
    ///     .persistent()
    ///     .build()?;
    ///
    /// drop(c);
    ///
    /// /* .. */
    ///
    /// insert.bind(42)?;
    /// assert!(insert.step()?.is_done());
    ///
    /// query_stmt.bind(())?;
    /// assert_eq!(query_stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn persistent(self) -> Self {
        let flags = self.flags | Prepare::PERSISTENT;
        self.with_flags(flags)
    }

    /// Build the prepared statement.
    #[inline]
    pub fn build(self) -> Result<Statement> {
        self.conn.prepare_raw(self.stmt.as_ref(), self.flags)
    }
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use super::controls_transaction;

    #[test]
    fn transaction_control() {
        for sql in [
            "BEGIN",
            "begin immediate",
            "COMMIT;",
            "End Transaction",
            "ROLLBACK",
            "ROLLBACK TRANSACTION",
            " ;\n-- comment\n/* another * / */COMMIT",
            "/**/ROLLBACK/**/;",
            "\u{feff}COMMIT",
        ] {
            assert!(controls_transaction(sql.as_bytes()), "{sql:?}");
        }

        for sql in [
            "",
            "--",
            "/*",
            "-- COMMIT",
            "/* COMMIT */ SELECT 1",
            "SELECT 'COMMIT'",
            "SAVEPOINT a",
            "RELEASE a",
            "ROLLBACK TO a",
            "ROLLBACK /* x */ TRANSACTION TO SAVEPOINT a",
            "ENDING",
        ] {
            assert!(!controls_transaction(sql.as_bytes()), "{sql:?}");
        }
    }
}
