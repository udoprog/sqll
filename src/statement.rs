use core::ffi::{CStr, c_int};
use core::fmt;
use core::iter::FusedIterator;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut, Range};
use core::ptr::NonNull;
use core::slice;

use sqll_core::__private::read_column;

use crate::bytes;
#[cfg(feature = "alloc")]
use crate::connection::HandleRef;
use crate::connection::saturating_count;
use crate::ffi;
use crate::ty::Type;
use crate::utils::{DatabaseLock, c_to_text};
use crate::{
    Bind, BindValue, Code, Column, Columns as ColumnsTrait, Connection, Error, FromColumn,
    FromUnsizedColumn, Index, NotThreadSafe, Parameters, Result, Row, Text, ValueType,
};

/// The state after stepping a statement.
///
/// See [`Statement::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum State {
    /// There is a row available for reading.
    Row,
    /// The statement has been entirely evaluated.
    Done,
}

impl State {
    /// Return `true` if the state is [`State::Done`].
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
    /// let mut stmt = c.prepare("INSERT INTO test (id) VALUES (1)")?;
    /// assert!(stmt.step()?.is_done());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn is_done(&self) -> bool {
        matches!(self, State::Done)
    }

    /// Return `true` if the state is a [`State::Row`].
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
    /// let mut stmt = c.prepare("INSERT INTO test (id) VALUES (1)")?;
    /// assert!(stmt.step()?.is_done());
    ///
    /// let mut stmt = c.prepare("SELECT id FROM test")?;
    /// assert!(stmt.step()?.is_row());
    /// assert!(stmt.step()?.is_done());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn is_row(&self) -> bool {
        matches!(self, State::Row)
    }
}

/// A prepared statement.
///
/// Prepared statements are compiled from a [`Connection`] using [`prepare`] or
/// [`prepare_with`]. The [`Connection`] which constructed the prepared
/// statement will remain alive for as long as the statement is alive, even if
/// the connection is closed.
///
/// Statements can be re-used, but once one has been stepped [`reset`] has to be
/// called before binding to it again. Until then binding errors with
/// [`Code::MISUSE`], even if there are no more rows.
///
/// Low level APIs are the following:
/// * [`reset`] - Resets the statement allowing any pending operations to be
///   flushed to the database. This should be called before read and write
///   transactions, and must be called after write transactions.
/// * [`step`] - Steps the statement over the query.
/// * [`bind_value`] - Binds a single value to a specific index in a statement.
/// * [`column`] - Reads a single column from the current row.
/// * [`unsized_column`] - Reads a single unsized column from the current row.
///
/// Higher level APIs are the following and are generally preferred to use since
/// they are less prone to errors:
/// * [`bind`] - Binds values to the statement using the [`Bind`] trait allowing
///   for multiple values to be bound.
/// * [`execute`] - Executes the statement to completion. Can take a binding
///   using the [`Bind`] trait.
/// * [`next`] - Reads the entire next row from the statement using the [`Row`]
///   trait.
/// * [`iter`] - Coerces the statement into an iterator over rows using the
///   [`Row`] trait.
/// * [`into_iter`] - Coerces the statement into an owned iterator over rows
///   using the [`Row`] trait.
///
/// For durable prepared statements it is recommended that
/// [`prepare_with`] is used with [`PrepareWith::persistent`] set.
///
/// [`bind_value`]: Self::bind_value
/// [`bind`]: Self::bind
/// [`column`]: Self::column
/// [`Connection`]: crate::Connection
/// [`execute`]: Self::execute
/// [`into_iter`]: Self::into_iter
/// [`iter`]: Self::iter
/// [`next`]: Self::next
/// [`prepare_with`]: crate::Connection::prepare_with
/// [`prepare`]: crate::Connection::prepare
/// [`PrepareWith::persistent`]: crate::PrepareWith::persistent
/// [`reset`]: Self::reset
/// [`row`]: Self::row
/// [`step`]: Self::step
/// [`unsized_column`]: Self::unsized_column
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
/// let mut insert_stmt = c.prepare_with("INSERT INTO test (id) VALUES (?);")
///     .persistent()
///     .build()?;
///
/// let mut query = c.prepare_with("SELECT id FROM test;")
///     .persistent()
///     .build()?;
///
/// drop(c);
///
/// /* .. */
///
/// insert_stmt.execute(42)?;
///
/// query.bind(())?;
/// assert_eq!(query.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Statement {
    raw: NonNull<ffi::sqlite3_stmt>,
    /// Keeps the connection the statement was prepared on open for as long as
    /// the statement lives, so that it can always re-prepare.
    ///
    /// SAFETY: This must be released only after `raw` has been finalized,
    /// which holds since fields are dropped after `Drop::drop`. If it is the
    /// last reference, releasing it closes the connection, and SQLite only
    /// closes a connection outright (instead of keeping a zombie) once all of
    /// its statements are finalized. See `Handle` for the full drop order and
    /// thread safety argument.
    #[cfg(feature = "alloc")]
    _handle: HandleRef,
    is_thread_safe: bool,
}

impl fmt::Debug for Statement {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Statement")
            .field("is_thread_safe", &self.is_thread_safe)
            .finish_non_exhaustive()
    }
}

impl Statement {
    /// Construct a statement from a raw pointer prepared on `connection`.
    ///
    /// With the `alloc` feature the statement holds a reference to the
    /// connection handle, which keeps the connection open until the statement
    /// is dropped, even if `connection` is dropped first.
    #[inline]
    pub(crate) fn from_raw(raw: NonNull<ffi::sqlite3_stmt>, connection: &Connection) -> Statement {
        Statement {
            raw,
            #[cfg(feature = "alloc")]
            _handle: connection.handle(),
            is_thread_safe: connection.is_thread_safe(),
        }
    }

    /// Construct a statement from a raw pointer prepared on the connection
    /// `handle` owns.
    #[cfg(all(feature = "pool", feature = "typed"))]
    #[inline]
    pub(crate) fn from_handle(
        raw: NonNull<ffi::sqlite3_stmt>,
        handle: HandleRef,
        is_thread_safe: bool,
    ) -> Statement {
        Statement {
            raw,
            _handle: handle,
            is_thread_safe,
        }
    }

    /// Return the raw pointer.
    #[inline]
    pub(super) fn as_ptr(&self) -> *mut ffi::sqlite3_stmt {
        self.raw.as_ptr()
    }

    /// Return the raw mutable pointer.
    #[inline]
    pub(super) fn as_ptr_mut(&mut self) -> *mut ffi::sqlite3_stmt {
        self.raw.as_ptr()
    }

    /// Coerce this statement into a [`SendStatement`] which can be sent across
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
    /// let mut s = c.prepare("SELECT 1")?;
    ///
    /// // SAFETY: The connection is serialized.
    /// let s = unsafe { s.into_send()? };
    /// # Ok::<_, Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [`OpenOptions`]: crate::OpenOptions
    /// [`full_mutex`]: crate::OpenOptions::full_mutex
    /// [`no_mutex_unchecked`]: crate::OpenOptions::no_mutex_unchecked
    /// [thread safety]: crate::OpenOptions#thread-safety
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
    /// ```
    /// use std::sync::Arc;
    /// use sqll::{OpenOptions, SendStatement};
    /// use anyhow::Result;
    /// use tokio::task;
    /// use tokio::sync::Mutex;
    ///
    /// struct Statements {
    ///     select: SendStatement,
    ///     update: SendStatement,
    /// }
    ///
    /// #[derive(Clone)]
    /// struct Database {
    ///     stmts: Arc<Mutex<Statements>>,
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
    ///     let select = c.prepare_with("SELECT age FROM users ORDER BY age")
    ///         .persistent()
    ///         .build()?;
    ///
    ///     let update = c.prepare_with("UPDATE users SET age = age + ?")
    ///         .persistent()
    ///         .build()?;
    ///
    ///     // SAFETY: We serialize all accesses to the statements behind a mutex.
    ///     let inner = unsafe {
    ///         Statements {
    ///             select: select.into_send()?,
    ///             update: update.into_send()?,
    ///         }
    ///     };
    ///
    ///     Ok(Database {
    ///         stmts: Arc::new(Mutex::new(inner)),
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
    ///                 let mut stmts = db.stmts.lock_owned().await;
    ///                 let task = task::spawn_blocking(move || stmts.update.execute(2));
    ///                 Ok::<_, anyhow::Error>(task.await??)
    ///             }
    ///         });
    ///
    ///         let t = task::spawn({
    ///             let db = db.clone();
    ///
    ///             async move {
    ///                 let mut stmts = db.stmts.lock_owned().await;
    ///
    ///                 let task = task::spawn_blocking(move || -> Result<Option<i64>> {
    ///                     Ok(stmts.select.first::<i64>(())?)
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
    pub unsafe fn into_send(self) -> Result<SendStatement, NotThreadSafe> {
        if !self.is_thread_safe {
            return Err(NotThreadSafe::statement());
        }

        Ok(SendStatement { inner: self })
    }

    /// Get and read the next row from the statement using the [`Row`]
    /// trait.
    ///
    /// The [`Row`] trait is a convenience trait which is usually implemented
    /// using the [`Row` derive].
    ///
    /// Returns `None` when there are no more rows, which is when [`step`]
    /// returns [`State::Done`]. Calling this again after that starts over from
    /// the first row. Call [`reset`] before binding new values.
    ///
    /// This is a higher level API than `step` and is less prone to misuse.
    /// Misuse never leads to corrupted data or undefined behavior.
    ///
    /// Note that since this borrows from a mutable reference, it is *not*
    /// possible to decode multiple rows that borrow from the statement
    /// simultaneously. This is intentional since the state of the row is stored
    /// in the [`Statement`] from which it is returned.
    ///
    /// [`reset`]: Self::reset
    /// [`step`]: Self::step
    ///
    /// ```compile_fail,E0499
    /// use sqll::{Connection, Row};
    ///
    /// #[derive(Row)]
    /// struct Person<'stmt> {
    ///     name: &'stmt str,
    ///     age: i64,
    /// }
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users")?;
    ///
    /// let a = stmt.next::<Person<'_>>()?;
    /// let b = stmt.next::<Person<'_>>()?;
    /// drop((a, b));
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// [`Row` derive]: derive@crate::Row
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Row};
    ///
    /// #[derive(Row)]
    /// struct Person {
    ///     name: String,
    ///     age: i64,
    /// }
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > ?")?;
    ///
    /// let mut results = Vec::new();
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while let Some(person) = stmt.next::<Person>()? {
    ///         results.push((person.name, person.age));
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    ///
    /// let expected = [
    ///     (String::from("Alice"), 72),
    ///     (String::from("Bob"), 40),
    ///     (String::from("Alice"), 72),
    /// ];
    ///
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn next<'stmt, T>(&'stmt mut self) -> Result<Option<T>>
    where
        T: Row<'stmt>,
    {
        match self.step()? {
            State::Row => Ok(Some(T::from_row(self)?)),
            State::Done => Ok(None),
        }
    }

    /// Step the statement.
    ///
    /// This is necessary in order to produce rows from a statement. It must be
    /// called once before the first row is returned in order for results to be
    /// meaningful.
    ///
    /// When step returns [`State::Row`] it indicates that a row is ready to
    /// read from the statement. When step returns [`State::Done`] no more rows
    /// are available.
    ///
    /// Note that you must call `step` until completion for write operations to
    /// be persisted with the guarantees provided by the current configured
    /// persistence mode. For read operations this is not necessary.
    ///
    /// For a less error-prone alternative, consider using [`next`].
    ///
    /// Trying to read data from a statement which has not been stepped will
    /// always result in a NULL value being read which will always result in an
    /// error.
    ///
    /// [`next`]: Self::next
    ///
    /// ```
    /// use sqll::{Connection, Code};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (id INTEGER, name TEXT);
    ///
    ///     INSERT INTO users (id, name) VALUES (0, 'Alice'), (1, 'Bob');
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT id, name FROM users;")?;
    /// assert_eq!(stmt.column::<i64>(0).unwrap_err().code(), Code::MISMATCH);
    /// assert_eq!(stmt.column::<String>(1).unwrap_err().code(), Code::MISMATCH);
    ///
    /// assert!(stmt.step()?.is_row());
    /// assert_eq!(stmt.column::<i64>(0)?, 0);
    /// assert_eq!(stmt.unsized_column::<str>(1)?, "Alice");
    ///
    /// assert!(stmt.step()?.is_row());
    /// assert_eq!(stmt.column::<i64>(0)?, 1);
    /// assert_eq!(stmt.unsized_column::<str>(1)?, "Bob");
    ///
    /// assert!(stmt.step()?.is_done());
    /// assert_eq!(stmt.column::<i64>(0).unwrap_err().code(), Code::MISMATCH);
    /// assert_eq!(stmt.column::<String>(1).unwrap_err().code(), Code::MISMATCH);
    /// # Ok::<_, sqll::Error>(())
    /// ```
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > ?")?;
    ///
    /// let mut results = Vec::new();
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while let Some(row) = stmt.next::<(String, i64)>()? {
    ///         results.push(row);
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    ///
    /// let expected = [
    ///     (String::from("Alice"), 72),
    ///     (String::from("Bob"), 40),
    ///     (String::from("Alice"), 72),
    /// ];
    ///
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn step(&mut self) -> Result<State> {
        // SAFETY: We own the raw handle to this statement.
        unsafe {
            let lock = DatabaseLock::new(ffi::sqlite3_db_handle(self.raw.as_ptr()));

            match ffi::sqlite3_step(self.raw.as_ptr()) {
                ffi::SQLITE_ROW => Ok(State::Row),
                ffi::SQLITE_DONE => Ok(State::Done),
                code => Err(lock.error(code)),
            }
        }
    }

    /// In one call [`reset`] the statement, [`bind`] the specified values, and
    /// [`step`] until the statement reports [`State::is_done`], returning the
    /// number of rows inserted, updated or deleted by it.
    ///
    /// Since the statement is reset first, the same statement can be executed
    /// any number of times in a row without resetting it manually. Bindings
    /// are replaced by the ones passed in. To not bind anything, use `()` as
    /// the argument, which keeps any previous bindings.
    ///
    /// The returned count is that of [`Connection::changes`] for this
    /// statement: only rows directly changed by an `INSERT`, `UPDATE` or
    /// `DELETE` are counted, not those changed by triggers or foreign key
    /// actions. Statements which change no rows, such as `SELECT` or `CREATE
    /// TABLE`, return `0`.
    ///
    /// [`reset`]: Self::reset
    /// [`bind`]: Self::bind
    /// [`step`]: Self::step
    /// [`Connection::changes`]: crate::Connection::changes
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
    ///     INSERT INTO users VALUES ('Bob', 69);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("UPDATE users SET age = age + 1")?;
    ///
    /// assert_eq!(stmt.execute(())?, 2);
    /// assert_eq!(stmt.execute(())?, 2);
    ///
    /// let mut stmt = c.prepare("DELETE FROM users WHERE name = ?")?;
    /// assert_eq!(stmt.execute("Alice")?, 1);
    /// assert_eq!(stmt.execute("Alice")?, 0);
    ///
    /// let mut query = c.prepare("SELECT age FROM users ORDER BY name")?;
    /// let results = query.iter::<i64>().collect::<Result<Vec<_>>>()?;
    /// assert_eq!(results, [71]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn execute(&mut self, bind: impl Bind) -> Result<usize> {
        self.reset()?;
        self.bind(bind)?;

        // SAFETY: We own the raw handle to this statement, and the connection
        // it belongs to stays allocated until the statement is finalized: with
        // `alloc` the statement holds it open, and without it `close_v2` keeps
        // it as a zombie.
        let db = unsafe { ffi::sqlite3_db_handle(self.as_ptr()) };
        let before = unsafe { ffi::sqlite3_total_changes64(db) };

        while !self.step()?.is_done() {}

        // `sqlite3_changes` reports the most recently completed INSERT, UPDATE
        // or DELETE on the connection, which is not this statement if it
        // changed nothing (a SELECT or DDL). The total changes only move when a
        // row was changed, so use them to tell the two apart.
        let changes = unsafe {
            if ffi::sqlite3_total_changes64(db) == before {
                0
            } else {
                ffi::sqlite3_changes64(db)
            }
        };

        Ok(saturating_count(changes))
    }

    /// In one call [`reset`] the statement, [`bind`] the specified values, and
    /// return the first row produced, if any, resetting the statement again
    /// afterwards.
    ///
    /// This is a convenient way to run a query that is expected to return at
    /// most one row. Any further rows are discarded, and since the statement
    /// is reset before returning it is never left active, so it does not hold
    /// a read lock or prevent other statements such as `DROP TABLE` from
    /// running. To not bind anything, use `()` as the argument.
    ///
    /// Like [`iter`], the row has to be owned, so columns have to use owned
    /// variants such as [`String`] or [`FixedBlob`].
    ///
    /// [`reset`]: Self::reset
    /// [`bind`]: Self::bind
    /// [`iter`]: Self::iter
    /// [`String`]: alloc::string::String
    /// [`FixedBlob`]: crate::FixedBlob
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT name, age FROM users WHERE age > ? ORDER BY age")?;
    ///
    /// // Two rows match, but only the first is returned.
    /// assert_eq!(stmt.first::<(String, i64)>(30)?, Some((String::from("Bob"), 40)));
    /// assert_eq!(stmt.first::<(String, i64)>(50)?, Some((String::from("Alice"), 72)));
    /// assert_eq!(stmt.first::<(String, i64)>(100)?, None);
    ///
    /// // The statement is not left active, so the table can be dropped.
    /// c.execute("DROP TABLE users")?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn first<T>(&mut self, bind: impl Bind) -> Result<Option<T>>
    where
        for<'stmt> T: Row<'stmt>,
    {
        self.reset()?;
        self.bind(bind)?;
        let value = self.next::<T>();
        self.reset()?;
        value
    }

    /// Coerce a statement into a typed iterator over the rows produced by this
    /// statement through the [`Row`] trait.
    ///
    /// Unlike [`next`], this does not support borrowing from the columns of the
    /// row because in order to allow multiple items to be accessed from the
    /// iterator each row has to be owned. Columns therefore have to use owned
    /// variants such as [`String`] or [`FixedBlob`].
    ///
    /// [`next`]: Self::next
    /// [`String`]: alloc::string::String
    /// [`FixedBlob`]: crate::FixedBlob
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Row, Result};
    ///
    /// #[derive(Row, Debug, PartialEq)]
    /// struct Person {
    ///     name: String,
    ///     age: i64,
    /// }
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > 40")?;
    ///
    /// let results = stmt.iter::<(String, i64)>().collect::<Result<Vec<_>>>()?;
    /// stmt.reset()?;
    ///
    /// let expected = [(String::from("Alice"), 72)];
    /// assert_eq!(results, expected);
    ///
    /// let results = stmt.iter::<Person>().collect::<Result<Vec<_>>>()?;
    /// stmt.reset()?;
    ///
    /// let expected = [Person { name: String::from("Alice"), age: 72 }];
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn iter<T>(&mut self) -> Iter<'_, T>
    where
        for<'stmt> T: Row<'stmt>,
    {
        Iter {
            stmt: self,
            done: false,
            _marker: PhantomData,
        }
    }

    /// Coerce a statement into an owned typed iterator over the rows produced
    /// by this statement through the [`Row`] trait.
    ///
    /// Unlike [`next`], this does not support borrowing from the columns of the
    /// row because in order to allow multiple items to be accessed from the
    /// iterator each row has to be owned. Columns therefore have to use owned
    /// variants such as [`String`] or [`FixedBlob`].
    ///
    /// [`next`]: Self::next
    /// [`String`]: alloc::string::String
    /// [`FixedBlob`]: crate::FixedBlob
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Row, Result};
    ///
    /// #[derive(Row, Debug, PartialEq)]
    /// struct Person {
    ///     name: String,
    ///     age: i64,
    /// }
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > 40")?;
    ///
    /// let results = c.prepare("SELECT * FROM users WHERE age > 40")?
    ///     .into_iter::<(String, i64)>().collect::<Result<Vec<_>>>()?;
    /// let expected = [(String::from("Alice"), 72)];
    /// assert_eq!(results, expected);
    ///
    /// let results = c.prepare("SELECT * FROM users WHERE age > 40")?
    ///     .into_iter::<Person>().collect::<Result<Vec<_>>>()?;
    /// let expected = [Person { name: String::from("Alice"), age: 72 }];
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn into_iter<T>(self) -> IntoIter<T>
    where
        for<'stmt> T: Row<'stmt>,
    {
        IntoIter {
            stmt: self,
            done: false,
            _marker: PhantomData,
        }
    }

    /// Reset the statement allowing it to be re-executed.
    ///
    /// The next call to [`Statement::step`] will start over from the first
    /// resulting row again.
    ///
    /// Note that resetting a statement doesn't unset bindings set by
    /// [`Statement::bind_value`]. To do this, use
    /// [`Statement::clear_bindings`].
    ///
    /// # Errors
    ///
    /// This currently always returns `Ok(())`. The return code of
    /// `sqlite3_reset` is ignored on purpose: it does not report a failure of
    /// the reset itself, which always takes place, but repeats the error of the
    /// most recent failed [`Statement::step`], which has already been returned
    /// from that call. Surfacing it again would make a reset after a failed
    /// step fail with that same stale error. The `Result` is kept so that
    /// errors can be reported here in the future without breaking callers.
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > ?")?;
    ///
    /// let mut results = Vec::new();
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while let Some(row) = stmt.next::<(String, i64)>()? {
    ///         results.push(row);
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    ///
    /// let expected = [
    ///     (String::from("Alice"), 72),
    ///     (String::from("Bob"), 40),
    ///     (String::from("Alice"), 72),
    /// ];
    ///
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn reset(&mut self) -> Result<()> {
        unsafe { ffi::sqlite3_reset(self.raw.as_ptr()) };
        Ok(())
    }

    /// Contrary to the intuition of many, [`Statement::reset`] does not reset
    /// the bindings on a [`Statement`].
    ///
    /// Use this routine to reset all host parameters to NULL.
    ///
    /// # Errors
    ///
    /// This currently always returns `Ok(())`, since `sqlite3_clear_bindings`
    /// cannot fail on a valid statement. The `Result` is kept so that errors
    /// can be reported here in the future without breaking callers.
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > ?")?;
    ///
    /// let mut results = Vec::new();
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while let Some(row) = stmt.next::<(String, i64)>()? {
    ///         results.push(row);
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    ///
    /// let expected = [
    ///     (String::from("Alice"), 72),
    ///     (String::from("Bob"), 40),
    ///     (String::from("Alice"), 72),
    /// ];
    ///
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn clear_bindings(&mut self) -> Result<()> {
        unsafe { ffi::sqlite3_clear_bindings(self.raw.as_ptr()) };
        Ok(())
    }

    /// Bind values to parameters.
    ///
    /// This does not reset the statement. If the statement has already been
    /// stepped, call [`reset`] first so that the next step starts over with
    /// the new bindings, since sqlite refuses to bind to a statement that is
    /// in the middle of being executed.
    ///
    /// Note that this does not clear the bindings for any previous parameters
    /// unless they are overridden. To clear any previous bindings, use
    /// [`clear_bindings`].
    ///
    /// This always binds to the first index, to specify a custom index use
    /// [`bind_value`] or configure the [`Bind` derive] with `#[sql(index =
    /// ..)]`.
    ///
    /// If a statement is stepped without a parameter being bound, the parameter
    /// is bound by sqlite to `NULL` by default.
    ///
    /// [`reset`]: Self::reset
    /// [`clear_bindings`]: Self::clear_bindings
    /// [`Bind` derive]: derive@crate::Bind
    /// [`bind_value`]: Self::bind_value
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Bind};
    ///
    /// #[derive(Bind)]
    /// struct Binding<'a> {
    ///     name: &'a str,
    ///     age: u32,
    ///     order_by: &'a str,
    /// }
    ///
    /// let mut c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 42);
    ///     INSERT INTO users VALUES ('Bob', 72);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT name, age FROM users WHERE name = ? AND age = ? ORDER BY ?")?;
    /// stmt.bind(Binding { name: "Bob", age: 72, order_by: "age" })?;
    ///
    /// assert_eq!(stmt.next::<(String, u32)>()?, Some(("Bob".to_string(), 72)));
    /// assert_eq!(stmt.next::<(String, u32)>()?, None);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn bind(&mut self, value: impl Bind) -> Result<()> {
        value.bind(self)
    }

    /// Bind a value to a parameter by index.
    ///
    /// If a statement is stepped without a parameter being bound, the parameter
    /// is bound by sqlite to `NULL` by default.
    ///
    /// Bindings are sticky and are not cleared when the statement is [`reset`].
    /// To explicitly clear bindings you have to call [`clear_bindings`].
    ///
    /// [`reset`]: Self::reset
    /// [`clear_bindings`]: Self::clear_bindings
    ///
    /// # Errors
    ///
    /// The first bind parameter has a raw index of 1 as defined by
    /// [`Index::BIND`], attempting to bind to 0 will result in an error.
    ///
    /// ```
    /// use sqll::{Connection, Code, Index};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name STRING)
    /// "#);
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE name = ?")?;
    /// let e = stmt.bind_value(Index::from_raw(0), "Bob").unwrap_err();
    /// assert_eq!(e.code(), Code::RANGE);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Code, Index};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name STRING)
    /// "#);
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE name = ?")?;
    /// stmt.bind_value(Index::BIND, "Bob")?;
    ///
    /// assert!(stmt.step()?.is_done());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn bind_value(&mut self, index: impl Into<Index>, value: impl BindValue) -> Result<()> {
        let index = index.into();
        value.bind_value(self, index)
    }

    /// Bind a list of values whose length is only known at runtime, one after
    /// another starting at [`Index::BIND`].
    ///
    /// This is useful for statements whose SQL is composed at runtime, such as
    /// an `IN (?, ?, ...)` list or a `WHERE` clause with optional filters,
    /// where a fixed-arity [`Bind`] implementation like a tuple does not fit.
    /// To bind values of different types, collect them as [`OwnedValue`] or
    /// [`Value`].
    ///
    /// Like [`bind_value`], this does not reset the statement, so a statement
    /// that has been stepped must be [`reset`] first. The bindings are sticky,
    /// so a following [`execute`] or [`first`] with `()` runs the statement
    /// with them.
    ///
    /// [`OwnedValue`]: crate::OwnedValue
    /// [`Value`]: crate::Value
    /// [`bind_value`]: Self::bind_value
    /// [`reset`]: Self::reset
    /// [`execute`]: Self::execute
    /// [`first`]: Self::first
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if the number of values differs from
    /// [`bind_parameter_count`]. Values before the mismatch is detected may
    /// already have been bound when this happens.
    ///
    /// [`bind_parameter_count`]: Self::bind_parameter_count
    ///
    /// ```
    /// use sqll::{Code, Connection};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// let mut stmt = c.prepare("SELECT ?, ?")?;
    ///
    /// let e = stmt.bind_iter([1, 2, 3]).unwrap_err();
    /// assert_eq!(e.code(), Code::RANGE);
    ///
    /// let e = stmt.bind_iter([1]).unwrap_err();
    /// assert_eq!(e.code(), Code::RANGE);
    /// # Ok::<_, sqll::Error>(())
    /// ```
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
    ///     INSERT INTO users VALUES ('Alice', 42), ('Bob', 72), ('Carol', 35);
    /// "#)?;
    ///
    /// let names = ["Alice", "Carol"];
    /// let placeholders = vec!["?"; names.len()].join(", ");
    ///
    /// let mut stmt = c.prepare(format!("SELECT age FROM users WHERE name IN ({placeholders}) ORDER BY age"))?;
    /// stmt.bind_iter(names)?;
    ///
    /// let ages = stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?;
    /// assert_eq!(ages, [35, 42]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// Composing a query with optional filters of different types:
    ///
    /// ```
    /// use sqll::{Connection, OwnedValue};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    ///
    ///     INSERT INTO users VALUES ('Alice', 42), ('Bob', 72), ('Carol', 35);
    /// "#)?;
    ///
    /// let name: Option<&str> = None;
    /// let min_age: Option<i64> = Some(40);
    ///
    /// let mut sql = String::from("SELECT name FROM users WHERE 1");
    /// let mut params = Vec::new();
    ///
    /// if let Some(name) = name {
    ///     sql.push_str(" AND name = ?");
    ///     params.push(OwnedValue::from(name));
    /// }
    ///
    /// if let Some(min_age) = min_age {
    ///     sql.push_str(" AND age >= ?");
    ///     params.push(OwnedValue::from(min_age));
    /// }
    ///
    /// sql.push_str(" ORDER BY name");
    ///
    /// let mut stmt = c.prepare(sql)?;
    /// stmt.bind_iter(&params)?;
    ///
    /// let names = stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?;
    /// assert_eq!(names, ["Alice", "Bob"]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    pub fn bind_iter<I>(&mut self, values: I) -> Result<()>
    where
        I: IntoIterator<Item: BindValue>,
    {
        let expected = self.bind_parameter_count();
        let mut count: c_int = 0;

        for value in values {
            if count >= expected {
                return Err(Error::new(
                    Code::RANGE,
                    format_args!("more values than the {expected} parameters of the statement"),
                ));
            }

            count += 1;
            value.bind_value(self, Index::from_raw(count))?;
        }

        if count != expected {
            return Err(Error::new(
                Code::RANGE,
                format_args!("{count} values bound to a statement with {expected} parameters"),
            ));
        }

        Ok(())
    }

    /// Return the index for a named parameter if exists.
    ///
    /// Note that this takes a c-string as the parameter name since that is what
    /// the underlying API expects. To accomodate this, you can make use of the
    /// `c"string"` syntax.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Index};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name STRING)
    /// "#);
    ///
    /// let stmt = c.prepare("SELECT * FROM users WHERE name = :name")?;
    /// assert_eq!(stmt.bind_parameter_index(c":name"), Some(Index::BIND));
    /// assert_eq!(stmt.bind_parameter_index(c":asdf"), None);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn bind_parameter_index(&self, parameter: impl AsRef<CStr>) -> Option<Index> {
        let index = unsafe {
            ffi::sqlite3_bind_parameter_index(self.raw.as_ptr(), parameter.as_ref().as_ptr())
        };

        match index {
            0 => None,
            _ => Some(Index::from_raw(index)),
        }
    }

    /// Return the number of parameters that can be bound to this statement.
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
    /// "#)?;
    ///
    /// let stmt = c.prepare("SELECT * FROM users")?;
    /// assert_eq!(stmt.bind_parameter_count(), 0);
    ///
    /// let stmt = c.prepare("SELECT * FROM users WHERE name = ?")?;
    /// assert_eq!(stmt.bind_parameter_count(), 1);
    ///
    /// let stmt = c.prepare("INSERT INTO users (name, age) VALUES (?, ?)")?;
    /// assert_eq!(stmt.bind_parameter_count(), 2);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn bind_parameter_count(&self) -> c_int {
        unsafe { ffi::sqlite3_bind_parameter_count(self.raw.as_ptr()) }
    }

    /// Return the number of columns in the result set returned by the
    /// [`Statement`]. If this routine returns 0, that means the [`Statement`]
    /// returns no data (for example an `UPDATE`).
    ///
    /// However, just because this routine returns a positive number does not
    /// mean that one or more rows of data will be returned.
    ///
    /// A `SELECT` statement will always have a positive
    /// [`column_count`] but depending on the `WHERE` clause constraints
    /// and the table content, it might return no rows.
    ///
    /// [`column_count`]: Self::column_count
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
    /// "#)?;
    ///
    /// let mut select_stmt = c.prepare("SELECT * FROM users")?;
    /// assert_eq!(select_stmt.column_count(), 2);
    ///
    /// c.execute(r#"
    ///     ALTER TABLE users ADD COLUMN occupation TEXT;
    /// "#)?;
    ///
    /// assert_eq!(select_stmt.column_count(), 2);
    /// select_stmt.reset()?;
    /// assert_eq!(select_stmt.column_count(), 2);
    ///
    /// // In order to see the new column, we have to prepare a new statement.
    /// let select_stmt = c.prepare("SELECT * FROM users")?;
    /// assert_eq!(select_stmt.column_count(), 3);
    ///
    /// let mut insert_stmt = c.prepare("INSERT INTO users VALUES ('Alice', 42, 'Engineer')")?;
    /// assert_eq!(insert_stmt.column_count(), 0);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn column_count(&self) -> c_int {
        unsafe { ffi::sqlite3_column_count(self.raw.as_ptr()) }
    }

    /// Return the name of a column.
    ///
    /// Note that column names might internally undergo some normalization by
    /// SQLite, since we provide an API where we return UTF-8, if the opened
    /// database stores them in UTF-16 an internal conversion will take place.
    ///
    /// Since we are not using the UTF-16 APIs, these conversions are cached and
    /// are expected to be one way. The returned references are therefore
    /// assumed to be valid for the shared lifetime of the statement.
    ///
    /// If an invalid index is specified or some other error internal to sqlite
    /// occurs, `None` is returned.
    ///
    /// ```
    /// use sqll::{Connection, Text};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    /// "#)?;
    ///
    /// let stmt = c.prepare("SELECT * FROM users;")?;
    ///
    /// assert_eq!(stmt.column_name(0), Some(Text::new("name")));
    /// assert_eq!(stmt.column_name(1), Some(Text::new("age")));
    /// assert_eq!(stmt.column_name(2), None);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Column};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    /// "#)?;
    ///
    /// let stmt = c.prepare("SELECT name, age, age * 2, age / 2 as age_divided FROM users;")?;
    ///
    /// let cols = stmt.columns().collect::<Vec<_>>();
    /// assert_eq!(cols, [Column::from_raw(0), Column::from_raw(1), Column::from_raw(2), Column::from_raw(3)]);
    /// assert_eq!(cols.iter().flat_map(|i| stmt.column_name(*i)).collect::<Vec<_>>(), ["name", "age", "age * 2", "age_divided"]);
    ///
    /// let cols = stmt.columns().rev().collect::<Vec<_>>();
    /// assert_eq!(cols, [Column::from_raw(3), Column::from_raw(2), Column::from_raw(1), Column::from_raw(0)]);
    /// assert_eq!(cols.iter().flat_map(|i| stmt.column_name(*i)).collect::<Vec<_>>(), ["age_divided", "age * 2", "age", "name"]);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn column_name(&self, column: impl Into<Column>) -> Option<&Text> {
        let column = column.into();
        unsafe { c_to_text(ffi::sqlite3_column_name(self.raw.as_ptr(), column.raw())) }
    }

    /// Return whether the statement is read-only.
    ///
    /// A read-only statement is a statement that does not count as a write
    /// operation in the database.
    ///
    /// Multiple connections to the same database file can use read-only
    /// statements simultaneously without blocking each other.
    ///
    /// If we mix read and write statements, one is expected to block the other
    /// with a [`Code::BUSY`].
    ///
    /// Note that application-defined functions can cause database writes
    /// despite the statement being considered read-only:
    ///
    /// ```text
    /// SELECT eval('DELETE FROM t1') FROM t2;
    /// ```
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Code};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    /// "#)?;
    ///
    /// let read_only_stmt = c.prepare("SELECT * FROM users;")?;
    /// let write_stmt = c.prepare("INSERT INTO users VALUES ('Alice', 42);")?;
    ///
    /// assert!(read_only_stmt.is_read_only());
    /// assert!(!write_stmt.is_read_only());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn is_read_only(&self) -> bool {
        unsafe { ffi::sqlite3_stmt_readonly(self.raw.as_ptr()) != 0 }
    }

    /// Return an iterator of column indexes.
    ///
    /// Column names are visible even when a prepared statement has not been
    /// advanced using [`Statement::step`].
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Column};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER);
    /// "#)?;
    ///
    /// let stmt = c.prepare("SELECT * FROM users;")?;
    ///
    /// let cols = stmt.columns().collect::<Vec<_>>();
    /// assert_eq!(cols, vec![Column::from_raw(0), Column::from_raw(1)]);
    ///
    /// let cols = stmt.columns().rev().collect::<Vec<_>>();
    /// assert_eq!(cols, vec![Column::from_raw(1), Column::from_raw(0)]);
    ///
    /// let col = stmt.columns().nth(1);
    /// assert_eq!(col, Some(Column::from_raw(1)));
    ///
    /// let col = stmt.columns().rev().nth(1);
    /// assert_eq!(col, Some(Column::from_raw(0)));
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn columns(&self) -> Columns {
        Columns {
            range: 0..self.column_count().max(0),
        }
    }

    /// Return an iterator of column names.
    ///
    /// Column names are visible even when a prepared statement has not been
    /// advanced using [`Statement::step`].
    ///
    /// Note that column names might internally undergo some normalization by
    /// SQLite, since we provide an API where we return UTF-8, if the opened
    /// database stores them in UTF-16 an internal conversion will take place.
    ///
    /// Since we are not using the UTF-16 APIs, these conversions are cached and
    /// are expected to be one way. The returned references are therefore
    /// assumed to be valid for the shared lifetime of the statement.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Text};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name TEXT, age INTEGER, occupation TEXT);
    /// "#)?;
    ///
    /// let stmt = c.prepare("SELECT * FROM users;")?;
    ///
    /// let column_names = stmt.column_names().collect::<Vec<_>>();
    /// assert_eq!(column_names, vec![Text::new("name"), Text::new("age"), Text::new("occupation")]);
    ///
    /// let column_names = stmt.column_names().rev().collect::<Vec<_>>();
    /// assert_eq!(column_names, vec![Text::new("occupation"), Text::new("age"), Text::new("name")]);
    ///
    /// let name = stmt.column_names().nth(1);
    /// assert_eq!(name, Some(Text::new("age")));
    ///
    /// let name = stmt.column_names().nth(2);
    /// assert_eq!(name, Some(Text::new("occupation")));
    ///
    /// let name = stmt.column_names().rev().nth(2);
    /// assert_eq!(name, Some(Text::new("name")));
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn column_names(&self) -> ColumnNames<'_> {
        ColumnNames {
            stmt: self,
            range: 0..self.column_count().max(0),
        }
    }

    /// Return the type of a column.
    ///
    /// The first column has index 0. The type becomes available after taking a
    /// step.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, ValueType};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, age REAL, photo BLOB);
    ///
    ///     INSERT INTO users (id, name, age, photo) VALUES (1, 'Bob', 30.5, X'01020304');
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users")?;
    ///
    /// assert_eq!(stmt.column_type(0), ValueType::NULL);
    /// assert_eq!(stmt.column_type(1), ValueType::NULL);
    /// assert_eq!(stmt.column_type(2), ValueType::NULL);
    /// assert_eq!(stmt.column_type(3), ValueType::NULL);
    ///
    /// assert!(stmt.step()?.is_row());
    ///
    /// assert_eq!(stmt.column_type(0), ValueType::INTEGER);
    /// assert_eq!(stmt.column_type(1), ValueType::TEXT);
    /// assert_eq!(stmt.column_type(2), ValueType::FLOAT);
    /// assert_eq!(stmt.column_type(3), ValueType::BLOB);
    /// // Since the fifth column does not exist it is always `Null`.
    /// assert_eq!(stmt.column_type(4), ValueType::NULL);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn column_type(&self, column: impl Into<Column>) -> ValueType {
        let column = column.into();
        unsafe { ValueType::from_raw(ffi::sqlite3_column_type(self.raw.as_ptr(), column.raw())) }
    }

    /// Return the name for a bind parameter if it exists.
    ///
    /// If it does not exist, `None` is returned.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Connection, Index, Text};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// c.execute(r#"
    ///     CREATE TABLE users (name STRING)
    /// "#);
    ///
    /// let stmt = c.prepare("SELECT * FROM users WHERE name = :name")?;
    /// assert_eq!(stmt.bind_parameter_name(Index::BIND), Some(Text::new(":name")));
    /// assert_eq!(stmt.bind_parameter_name(Index::BIND + 1), None);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn bind_parameter_name(&self, index: Index) -> Option<&Text> {
        unsafe {
            c_to_text(ffi::sqlite3_bind_parameter_name(
                self.raw.as_ptr(),
                index.raw(),
            ))
        }
    }

    /// Read a value from the entire row using the [`Row`] trait.
    ///
    /// This is usually implemented using the [`Row` derive].
    ///
    /// [`Row` derive]: derive@crate::Row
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT name, age FROM users")?;
    ///
    /// assert!(stmt.step()?.is_row());
    /// assert_eq!(stmt.row::<(&str, i64)>()?, ("Alice", 72));
    ///
    /// assert!(stmt.step()?.is_row());
    /// assert_eq!(stmt.row::<(&str, i64)>()?, ("Bob", 40));
    ///
    /// assert!(stmt.step()?.is_done());
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn row<'stmt, T>(&'stmt mut self) -> Result<T>
    where
        T: Row<'stmt>,
    {
        Row::from_row(self)
    }

    /// Get a single value from a column through [`FromColumn`].
    ///
    /// The first column has index 0. The same column can be read multiple
    /// times.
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT * FROM users WHERE age > ?")?;
    ///
    /// let mut results = Vec::new();
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while stmt.step()?.is_row() {
    ///         let name = stmt.column::<String>(0)?;
    ///         let age = stmt.column::<i64>(1)?;
    ///         results.push((name, age));
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    ///
    /// let expected = [
    ///     (String::from("Alice"), 72),
    ///     (String::from("Bob"), 40),
    ///     (String::from("Alice"), 72),
    /// ];
    ///
    /// assert_eq!(results, expected);
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn column<'stmt, T>(&'stmt mut self, column: impl Into<Column>) -> Result<T>
    where
        T: FromColumn<'stmt>,
    {
        read_column(self, column.into())
    }

    /// Borrow a value from a column using the [`FromUnsizedColumn`] trait.
    ///
    /// The first column has index 0. The same column can be read multiple
    /// times.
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
    ///     INSERT INTO users VALUES ('Alice', 72);
    ///     INSERT INTO users VALUES ('Bob', 40);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("SELECT name FROM users WHERE age > ?")?;
    ///
    /// for age in [30, 50] {
    ///     stmt.bind(age)?;
    ///
    ///     while stmt.step()?.is_row() {
    ///         let name = stmt.unsized_column::<str>(0)?;
    ///         assert!(matches!(name, "Alice" | "Bob"));
    ///     }
    ///
    ///     stmt.reset()?;
    /// }
    /// # Ok::<_, sqll::Error>(())
    /// ```
    #[inline]
    pub fn unsized_column<T>(&mut self, column: impl Into<Column>) -> Result<&T>
    where
        T: ?Sized + FromUnsizedColumn,
    {
        let column = column.into();
        let index = T::Type::check(self, column)?;
        T::from_unsized_column(self, index)
    }
}

/// Convert the result of binding a parameter.
///
/// Every way in which this fails has the message of its code, so there is no
/// need to get it from the connection.
#[inline]
fn bind_result(code: c_int) -> Result<()> {
    if code == ffi::SQLITE_OK {
        return Ok(());
    }

    // SAFETY: This returns a static string for every code.
    let message = unsafe { c_to_text(ffi::sqlite3_errstr(code)) };
    Err(Error::new(
        Code::from_raw(code),
        message.unwrap_or(Text::from_bytes(b"unknown error")),
    ))
}

impl Parameters for Statement {
    #[inline]
    fn bind_parameter_index(&self, parameter: &CStr) -> Option<Index> {
        Statement::bind_parameter_index(self, parameter)
    }

    #[inline]
    fn bind_null(&mut self, index: Index) -> Result<()> {
        unsafe {
            bind_result(ffi::sqlite3_bind_null(self.as_ptr_mut(), index.raw()))?;
        }

        Ok(())
    }

    #[inline]
    fn bind_integer(&mut self, index: Index, value: i64) -> Result<()> {
        unsafe {
            bind_result(ffi::sqlite3_bind_int64(
                self.as_ptr_mut(),
                index.raw(),
                value,
            ))?;
        }

        Ok(())
    }

    #[inline]
    fn bind_float(&mut self, index: Index, value: f64) -> Result<()> {
        unsafe {
            bind_result(ffi::sqlite3_bind_double(
                self.as_ptr_mut(),
                index.raw(),
                value,
            ))?;
        }

        Ok(())
    }

    #[inline]
    fn bind_text(&mut self, index: Index, value: &Text) -> Result<()> {
        let (ptr, len, dealloc) = bytes::alloc(value.as_bytes())?;

        unsafe {
            bind_result(ffi::sqlite3_bind_text(
                self.as_ptr_mut(),
                index.raw(),
                ptr.cast(),
                len,
                dealloc,
            ))?;
        }

        Ok(())
    }

    #[inline]
    fn bind_blob(&mut self, index: Index, value: &[u8]) -> Result<()> {
        let (ptr, len, dealloc) = bytes::alloc(value)?;

        unsafe {
            bind_result(ffi::sqlite3_bind_blob(
                self.as_ptr_mut(),
                index.raw(),
                ptr,
                len,
                dealloc,
            ))?;
        }

        Ok(())
    }
}

impl ColumnsTrait for Statement {
    #[inline]
    fn column_count(&self) -> c_int {
        Statement::column_count(self)
    }

    #[inline]
    fn column_type(&self, column: Column) -> ValueType {
        Statement::column_type(self, column)
    }

    #[inline]
    fn column_name(&self, column: Column) -> Option<&Text> {
        Statement::column_name(self, column)
    }

    #[inline]
    fn column_len(&mut self, column: Column) -> Result<usize> {
        // NB: This will force an internal conversion to UTF-8 if the column is
        // stored in UTF-16.
        let len = unsafe { ffi::sqlite3_column_bytes(self.as_ptr(), column.raw()) };
        check_len(self, column, len)
    }

    #[inline]
    fn column_integer(&self, column: Column) -> Result<i64> {
        Ok(unsafe { ffi::sqlite3_column_int64(self.as_ptr(), column.raw()) })
    }

    #[inline]
    fn column_float(&self, column: Column) -> Result<f64> {
        Ok(unsafe { ffi::sqlite3_column_double(self.as_ptr(), column.raw()) })
    }

    #[inline]
    fn column_text(&self, column: Column) -> Result<&Text> {
        // SAFETY: `TEXT` is one of the supported types.
        let text = unsafe { column_bytes(self, column, ValueType::TEXT)? };
        Ok(Text::from_bytes(text))
    }

    #[inline]
    fn column_blob(&self, column: Column) -> Result<&[u8]> {
        // SAFETY: `BLOB` is one of the supported types.
        unsafe { column_bytes(self, column, ValueType::BLOB) }
    }
}

/// Load the bytes of a `TEXT` or `BLOB` column.
///
/// This does not trust that the column has been checked, since type tokens can
/// be held onto past a call to [`Statement::step`] or used with a different
/// statement than the one they were checked against. Instead the column type is
/// checked again and the length is read from the current row.
///
/// The type check is what prevents auto-conversion, which could otherwise
/// invalidate references previously borrowed from the same column. For a
/// column which has already been checked with [`Type::check`] on the current
/// row, no conversion takes place.
///
/// # Safety
///
/// `expected` must be either [`ValueType::TEXT`] or [`ValueType::BLOB`].
#[inline]
unsafe fn column_bytes(stmt: &Statement, column: Column, expected: ValueType) -> Result<&[u8]> {
    let actual = stmt.column_type(column);

    if actual != expected {
        return Err(
            Error::mismatch(format_args!("expected {expected} but found {actual}"))
                .with_column(stmt, column),
        );
    }

    unsafe {
        // NB: Per documentation, the pointer must be loaded before the
        // length, since loading text might cause a conversion of the
        // underlying representation, like from UTF-16 to UTF-8.
        let ptr = if expected == ValueType::TEXT {
            ffi::sqlite3_column_text(stmt.as_ptr(), column.raw())
        } else {
            ffi::sqlite3_column_blob(stmt.as_ptr(), column.raw()).cast::<u8>()
        };

        let len = ffi::sqlite3_column_bytes(stmt.as_ptr(), column.raw());
        let len = check_len(stmt, column, len)?;

        if ptr.is_null() {
            // NB: Per documentation, an empty blob is returned as a null
            // pointer. A null pointer with a non-zero length would be an
            // allocation failure.
            if len == 0 {
                return Ok(&[]);
            }

            return Err(Error::new(
                Code::NOMEM,
                "failed to load column, out of memory",
            ));
        }

        Ok(slice::from_raw_parts(ptr, len))
    }
}

// This is unlikely to not be optimized out, but for the off chance we still
// keep it.
#[inline]
fn check_len(stmt: &Statement, column: Column, len: c_int) -> Result<usize> {
    usize::try_from(len).map_err(|_| {
        Error::new(
            Code::ERROR,
            format_args!("column size {len} exceeds addressable memory"),
        )
        .with_column(stmt, column)
    })
}

impl Drop for Statement {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: We own the statement. With `alloc`, `_handle` keeps the
        // connection open until after this, since fields drop after
        // `Drop::drop`.
        unsafe { ffi::sqlite3_finalize(self.raw.as_ptr()) };
    }
}

/// Get the next row for an iterator.
///
/// SQLite starts a statement over if it is stepped after it has finished or
/// failed, so that must not be done.
#[inline]
fn next_row<T>(stmt: &mut Statement, done: &mut bool) -> Option<Result<T>>
where
    for<'stmt> T: Row<'stmt>,
{
    if *done {
        return None;
    }

    match stmt.step() {
        Ok(State::Row) => Some(T::from_row(stmt)),
        Ok(State::Done) => {
            *done = true;
            None
        }
        Err(e) => {
            *done = true;
            Some(Err(e))
        }
    }
}

/// A typed iterator over the rows produced by a statement.
///
/// It ends after the last row, or once the statement fails. A row which can't
/// be converted is an error, but does not end it.
///
/// See [`Statement::iter`].
pub struct Iter<'stmt, T> {
    stmt: &'stmt mut Statement,
    done: bool,
    _marker: PhantomData<T>,
}

impl<T> Iterator for Iter<'_, T>
where
    for<'stmt> T: Row<'stmt>,
{
    type Item = Result<T>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        next_row(self.stmt, &mut self.done)
    }
}

impl<T> FusedIterator for Iter<'_, T> where for<'stmt> T: Row<'stmt> {}

/// An owned typed iterator over the rows produced by a statement.
///
/// It ends after the last row, or once the statement fails. A row which can't
/// be converted is an error, but does not end it.
///
/// See [`Statement::into_iter`].
pub struct IntoIter<T> {
    stmt: Statement,
    done: bool,
    _marker: PhantomData<T>,
}

impl<T> Iterator for IntoIter<T>
where
    for<'stmt> T: Row<'stmt>,
{
    type Item = Result<T>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        next_row(&mut self.stmt, &mut self.done)
    }
}

impl<T> FusedIterator for IntoIter<T> where for<'stmt> T: Row<'stmt> {}

/// An iterator over the column names of a statement.
///
/// See [`Statement::column_names`].
pub struct ColumnNames<'a> {
    stmt: &'a Statement,
    range: Range<c_int>,
}

impl<'a> Iterator for ColumnNames<'a> {
    type Item = &'a Text;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.stmt.column_name(Column::from_raw(self.range.next()?))
    }

    #[inline]
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        self.stmt.column_name(Column::from_raw(self.range.nth(n)?))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}

impl<'a> DoubleEndedIterator for ColumnNames<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.stmt
            .column_name(Column::from_raw(self.range.next_back()?))
    }

    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
        self.stmt
            .column_name(Column::from_raw(self.range.nth_back(n)?))
    }
}

impl ExactSizeIterator for ColumnNames<'_> {
    #[inline]
    fn len(&self) -> usize {
        self.range.len()
    }
}

/// An iterator over the column indexes of a statement.
///
/// See [`Statement::columns`].
pub struct Columns {
    range: Range<c_int>,
}

impl Iterator for Columns {
    type Item = Column;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        Some(Column::from_raw(self.range.next()?))
    }

    #[inline]
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        Some(Column::from_raw(self.range.nth(n)?))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}

impl DoubleEndedIterator for Columns {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        Some(Column::from_raw(self.range.next_back()?))
    }

    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
        Some(Column::from_raw(self.range.nth_back(n)?))
    }
}

/// A [`Statement`] that can be sent between threads.
///
/// Constructed using [`Statement::into_send`].
pub struct SendStatement {
    inner: Statement,
}

unsafe impl Send for SendStatement {}

impl Deref for SendStatement {
    type Target = Statement;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for SendStatement {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl fmt::Debug for SendStatement {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}
