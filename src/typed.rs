//! Typed wrapper around [`SendStatement`] that encodes the expected bind
//! parameter and column counts in the type system. This allows for ahead of
//! time checking of bind and column counts, and provides a more ergonomic API
//! for executing statements and retrieving rows.

use core::fmt;
use core::iter::FusedIterator;
use core::marker::PhantomData;
use core::mem::ManuallyDrop;

use crate::{Bind, Error, Row, SendStatement, TypedRow};

/// A typed wrapper around [`SendStatement`] that encodes the expected bind
/// parameter and column counts in the type system. This allows for ahead of
/// time checking of bind and column counts, and provides a more ergonomic API
/// for executing statements and retrieving rows.
///
/// The typical use case for this is in combination with the [`Statements`]
/// derive macro, which generates a struct of typed statements.
///
/// This encodes invariants of the low level API which makes it more
/// abuse-resistant. For example, it ensures that a statement is appropriately
/// reset between uses which ensures that write transactions are actually
/// persisted.
///
/// [`Statements`]: derive@crate::Statements
///
/// # Examples
///
/// ```
/// use sqll::{Statements, TypedStatement};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: TypedStatement<(), (String, i32)>,
/// }
///
/// #[derive(Statements)]
/// struct Write {
///     // Reuse every statement in `Read`, accessible as `write.read.all_users`.
///     #[sql(statements)]
///     read: Read,
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert_user: TypedStatement<(String, i32), ()>,
/// }
/// ```
///
/// # Borrowing
///
/// Rows can borrow from the statement instead of being copied out of it. Such
/// columns are declared as [`Ref`], so that `Ref<str>` is read as `&str`.
/// Structs which borrow are declared through a [marker]. See [`TypedRow`] for
/// everything that can be declared.
///
/// Each row is only valid until the next one is read, so they are read with
/// [`BoundStatement::next_row`] rather than through [`Iterator`].
///
/// ```
/// use sqll::{OpenOptions, Ref, Statements, TypedStatement};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: TypedStatement<(), (Ref<str>, i32)>,
/// }
///
/// let mut c = OpenOptions::new().read_write().create().open_in_memory()?;
///
/// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
/// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35)")?;
///
/// let mut read = Read::build(&mut c)?;
/// let mut all_users = read.all_users.query()?;
///
/// while let Some((name, age)) = all_users.next_row()? {
///     println!("{name} is {age} years old");
/// }
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
///
/// Bind parameters can always be borrowed regardless of how they are declared,
/// since only their count is checked.
///
/// [`Ref`]: crate::Ref
/// [marker]: derive@crate::Row#sqlmarker--
pub struct TypedStatement<I, O> {
    inner: SendStatement,
    _marker: PhantomData<(I, O)>,
}

impl<O> TypedStatement<(), O> {
    /// Return a bound statement that is used only to retrieve rows without any
    /// bind parameters.
    ///
    /// This is the same as calling [`TypedStatement::bind`] with an empty
    /// tuple.
    ///
    /// See [`TypedStatement::bind`] for more details and examples.
    pub fn query(&mut self) -> Result<BoundStatement<'_, (), O>, Error> {
        self.bind(())
    }
}

impl<I> TypedStatement<I, ()>
where
    I: Bind,
{
    /// Execute the statement with the specified bind parameters, this is not
    /// expected to return any rows.
    ///
    /// The statement is reset first and the number of rows inserted, updated
    /// or deleted by it is returned, as with [`Statement::execute`].
    ///
    /// [`Statement::execute`]: crate::Statement::execute
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OpenOptions, Statements, TypedStatement};
    ///
    /// #[derive(Statements)]
    /// struct Write {
    ///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
    ///     insert_user: TypedStatement<(String, i32), ()>,
    /// }
    ///
    /// let mut c = OpenOptions::new()
    ///     .read_write()
    ///     .create()
    ///     .open_in_memory()?;
    ///
    /// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    ///
    /// let mut write = Write::build(&mut c)?;
    /// assert_eq!(write.insert_user.execute(("Alice", 25))?, 1);
    /// assert_eq!(write.insert_user.execute(("Bob", 30))?, 1);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    ///
    /// Binding the wrong number of parameters is rejected:
    ///
    /// ```compile_fail,E0080
    /// # use sqll::{Connection, Ref, Statements, TypedStatement};
    /// #[derive(Statements)]
    /// struct Write {
    ///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
    ///     insert_user: TypedStatement<(Ref<str>, i32), ()>,
    /// }
    ///
    /// # let mut c = Connection::open_in_memory()?;
    /// # c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    /// let mut write = Write::build(&mut c)?;
    /// write.insert_user.execute("Alice")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    #[track_caller]
    pub fn execute<B>(&mut self, bind: B) -> Result<usize, Error>
    where
        B: Bind,
    {
        const {
            assert!(
                I::COUNT == B::COUNT,
                "unexpected bind parameter count for statement",
            );
        }

        self.inner.execute(bind)
    }
}

impl<I, O> TypedStatement<I, O>
where
    I: Bind,
{
    /// Bind the given parameters to the statement, returning a [`BoundStatement`]
    /// that can be used to execute the statement or retrieve rows. The bind
    /// parameter count is checked at compile time, so if the provided bind
    /// parameters do not match the expected count, this will result in a
    /// compile time error.
    ///
    /// The statement is reset before binding, and the returned
    /// [`BoundStatement`] resets it again when it is dropped. So there is no
    /// need to call [`BoundStatement::reset`] after reading rows: let the bound
    /// statement go out of scope, or consume it by collecting its rows.
    ///
    /// [`BoundStatement`] is an [`Iterator`] over `Result<O>`, so all rows can
    /// be collected with `collect::<Result<Vec<_>>>()`.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OpenOptions, Statements, TypedStatement};
    ///
    /// #[derive(Statements)]
    /// #[sql(read_only)]
    /// struct Read {
    ///     #[sql = "SELECT name, age FROM users WHERE age > ? ORDER BY age"]
    ///     users_older_than: TypedStatement<(i32,), (String, i32)>,
    /// }
    ///
    /// let mut c = OpenOptions::new()
    ///     .read_write()
    ///     .create()
    ///     .open_in_memory()?;
    ///
    /// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    /// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35), ('Charlie', 30)")?;
    ///
    /// let mut read = Read::build(&mut c)?;
    ///
    /// let out = read
    ///     .users_older_than
    ///     .bind((29,))?
    ///     .collect::<Result<Vec<_>, _>>()?;
    ///
    /// assert_eq!(out, [("Charlie".to_string(), 30), ("Bob".to_string(), 35)]);
    ///
    /// // No reset is needed: the bound statement was dropped by `collect`, which
    /// // reset it, so it can be bound again right away.
    /// let out = read
    ///     .users_older_than
    ///     .bind((30,))?
    ///     .collect::<Result<Vec<_>, _>>()?;
    ///
    /// assert_eq!(out, [("Bob".to_string(), 35)]);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    ///
    /// Binding the wrong number of parameters is rejected:
    ///
    /// ```compile_fail,E0080
    /// # use sqll::{Connection, Ref, Statements, TypedStatement};
    /// #[derive(Statements)]
    /// struct Read {
    ///     #[sql = "SELECT name FROM users WHERE name = ? AND age = ?"]
    ///     users: TypedStatement<(Ref<str>, i32), Ref<str>>,
    /// }
    ///
    /// # let mut c = Connection::open_in_memory()?;
    /// # c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    /// let mut read = Read::build(&mut c)?;
    /// read.users.bind(("Alice",))?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    #[track_caller]
    pub fn bind<B>(&mut self, bind: B) -> Result<BoundStatement<'_, I, O>, Error>
    where
        B: Bind,
    {
        const {
            assert!(
                I::COUNT == B::COUNT,
                "unexpected bind parameter count for statement",
            );
        }

        self.inner.reset()?;
        self.inner.bind(bind)?;
        Ok(BoundStatement {
            stmt: &mut self.inner,
            done: false,
            _marker: PhantomData,
        })
    }
}

#[derive(Debug)]
enum TryFromSendStatementErrorKind {
    BindParameterCount { expected: i32, actual: i32 },
    ColumnCount { expected: i32, actual: i32 },
}

/// An error that can occur when trying to convert a [`SendStatement`] into a
/// [`TypedStatement`], if the bind parameter count or column count does not
/// match the expected counts encoded in the type parameters of the
/// [`TypedStatement`].
pub struct TryFromSendStatementError {
    kind: TryFromSendStatementErrorKind,
}

impl fmt::Debug for TryFromSendStatementError {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)
    }
}

impl fmt::Display for TryFromSendStatementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            TryFromSendStatementErrorKind::BindParameterCount { expected, actual } => write!(
                f,
                "unexpected bind parameter count for statement: expected {expected}, got {actual}",
            ),
            TryFromSendStatementErrorKind::ColumnCount { expected, actual } => write!(
                f,
                "unexpected column count for statement: expected {expected}, got {actual}",
            ),
        }
    }
}

impl core::error::Error for TryFromSendStatementError {}

impl<I, O> TryFrom<SendStatement> for TypedStatement<I, O>
where
    I: Bind,
    O: TypedRow,
{
    type Error = TryFromSendStatementError;

    fn try_from(inner: SendStatement) -> Result<Self, TryFromSendStatementError> {
        if inner.bind_parameter_count() != I::COUNT as i32 {
            return Err(TryFromSendStatementError {
                kind: TryFromSendStatementErrorKind::BindParameterCount {
                    expected: I::COUNT as i32,
                    actual: inner.bind_parameter_count(),
                },
            });
        }

        let column_count = <O::Row<'_> as Row<'_>>::COUNT as i32;

        if inner.column_count() != column_count {
            return Err(TryFromSendStatementError {
                kind: TryFromSendStatementErrorKind::ColumnCount {
                    expected: column_count,
                    actual: inner.column_count(),
                },
            });
        }

        Ok(Self {
            inner,
            _marker: PhantomData,
        })
    }
}

/// A [`TypedStatement`] that has been bound with parameters, ready to execute
/// or retrieve rows.
///
/// A `BoundStatement` is an [`Iterator`] over the rows of the statement, each
/// item being a `Result<O>`. Once it has returned `None` or an error it is
/// fused and keeps returning `None`.
///
/// Rows which borrow from the statement can't be iterated over, use
/// [`next_row`] to read them instead.
///
/// When a `BoundStatement` is dropped it resets the underlying statement (any
/// reset error is ignored), so the statement can be bound again even if it was
/// only partially read. There is therefore no need to reset it explicitly
/// after reading rows. Use [`reset`] only when you need to observe a reset
/// error.
///
/// See [`TypedStatement::bind`] for more details and examples.
///
/// # Examples
///
/// Dropping a bound statement mid-iteration resets it, so the next bind replays
/// from the top:
///
/// ```
/// use sqll::{OpenOptions, Statements, TypedStatement};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all: TypedStatement<(), (String, i32)>,
/// }
///
/// let mut c = OpenOptions::new()
///     .read_write()
///     .create()
///     .open_in_memory()?;
///
/// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
/// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35)")?;
///
/// let mut read = Read::build(&mut c)?;
///
/// // Read a single row, then drop the bound statement mid-iteration.
/// let mut stmt = read.all.query()?;
/// assert_eq!(stmt.next().transpose()?, Some(("Alice".to_string(), 25)));
/// drop(stmt);
///
/// assert_eq!(read.all.query()?.first()?, Some(("Alice".to_string(), 25)));
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
///
/// [`next_row`]: BoundStatement::next_row
/// [`reset`]: BoundStatement::reset
pub struct BoundStatement<'stmt, I, O> {
    stmt: &'stmt mut SendStatement,
    /// Set once the statement has returned its last row or an error, so that
    /// iteration is fused. Stepping a finished statement would otherwise
    /// restart it from the top.
    done: bool,
    _marker: PhantomData<(I, O)>,
}

impl<I, O> BoundStatement<'_, I, O> {
    /// Read the next row, which is allowed to borrow from the statement.
    ///
    /// The row has to be dropped before the next one can be read. Returns
    /// `None` once there are no more rows. Like the [`Iterator`]
    /// implementation this is fused, so after the last row or an error it
    /// keeps returning `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OpenOptions, Ref, Statements, TypedStatement};
    ///
    /// #[derive(Statements)]
    /// #[sql(read_only)]
    /// struct Read {
    ///     #[sql = "SELECT name, email FROM users WHERE name = ?"]
    ///     by_name: TypedStatement<Ref<str>, (Ref<str>, Option<Ref<str>>)>,
    /// }
    ///
    /// let mut c = OpenOptions::new().read_write().create().open_in_memory()?;
    ///
    /// c.execute("CREATE TABLE users (name TEXT, email TEXT)")?;
    /// c.execute("INSERT INTO users VALUES ('Alice', 'alice@example.com'), ('Bob', NULL)")?;
    ///
    /// let mut read = Read::build(&mut c)?;
    ///
    /// let mut stmt = read.by_name.bind("Alice")?;
    /// assert_eq!(stmt.next_row()?, Some(("Alice", Some("alice@example.com"))));
    /// assert_eq!(stmt.next_row()?, None);
    /// drop(stmt);
    ///
    /// let mut stmt = read.by_name.bind("Bob")?;
    /// assert_eq!(stmt.next_row()?, Some(("Bob", None)));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    ///
    /// Holding on to a row while reading the next one is rejected:
    ///
    /// ```compile_fail,E0499
    /// use sqll::{BoundStatement, Error, Ref};
    ///
    /// fn first_two(mut stmt: BoundStatement<'_, (), Ref<str>>) -> Result<(), Error> {
    ///     let a = stmt.next_row()?;
    ///     let b = stmt.next_row()?;
    ///     assert_ne!(a, b);
    ///     Ok(())
    /// }
    /// ```
    #[inline]
    pub fn next_row(&mut self) -> Result<Option<O::Row<'_>>, Error>
    where
        O: TypedRow,
    {
        self.read_row()
    }

    /// Read the next row as `T`, keeping track of when the statement is done.
    #[inline]
    fn read_row<'row, T>(&'row mut self) -> Result<Option<T>, Error>
    where
        T: Row<'row>,
    {
        if self.done {
            return Ok(None);
        }

        let result = self.stmt.next();
        self.done = !matches!(result, Ok(Some(..)));
        result
    }

    /// Consume the bound statement and return the first row, if any, resetting
    /// the underlying statement. This is a convenient way to execute a query
    /// that is expected to return at most one row, without needing to manually
    /// reset the statement or handle multiple rows.
    ///
    /// The row can't borrow from the statement since it has been reset, use
    /// [`next_row`] to read a single borrowed row.
    ///
    /// [`next_row`]: BoundStatement::next_row
    ///
    /// # Examples
    ///
    /// `first` returns only the first matching row, discards the rest, and
    /// resets the statement so it can be bound again immediately:
    ///
    /// ```
    /// use sqll::{OpenOptions, Statements, TypedStatement};
    ///
    /// #[derive(Statements)]
    /// #[sql(read_only)]
    /// struct Read {
    ///     #[sql = "SELECT name, age FROM users WHERE age > ? ORDER BY age"]
    ///     older_than: TypedStatement<(i32,), (String, i32)>,
    /// }
    ///
    /// let mut c = OpenOptions::new().read_write().create().open_in_memory()?;
    ///
    /// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    /// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35)")?;
    ///
    /// let mut read = Read::build(&mut c)?;
    ///
    /// // Two rows match, but only the first is returned.
    /// let first = read.older_than.bind((10,))?.first()?;
    /// assert_eq!(first, Some(("Alice".to_string(), 25)));
    ///
    /// // The statement was reset, so a fresh bind replays from the top.
    /// let again = read.older_than.bind((10,))?.first()?;
    /// assert_eq!(again, Some(("Alice".to_string(), 25)));
    ///
    /// // When nothing matches, `first` yields `None` rather than erroring.
    /// let none = read.older_than.bind((100,))?.first()?;
    /// assert_eq!(none, None);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn first(mut self) -> Result<Option<O>, Error>
    where
        O: for<'stmt> Row<'stmt>,
    {
        let value = self.next().transpose()?;
        let mut this = ManuallyDrop::new(self);
        this.stmt.reset()?;
        Ok(value)
    }

    /// Consume the bound statement and reset the underlying statement. This
    /// lets a caller release the statement between sequential uses without a
    /// scope.
    ///
    /// # Errors
    ///
    /// This forwards the result of [`Statement::reset`], which currently always
    /// succeeds. See its documentation for why.
    ///
    /// [`Statement::reset`]: crate::Statement::reset
    ///
    /// # Examples
    ///
    /// `reset` releases the statement after a partial read, leaving it ready to
    /// be bound again from the top:
    ///
    /// ```
    /// use sqll::{OpenOptions, Statements, TypedStatement};
    ///
    /// #[derive(Statements)]
    /// #[sql(read_only)]
    /// struct Read {
    ///     #[sql = "SELECT name, age FROM users ORDER BY age"]
    ///     all: TypedStatement<(), (String, i32)>,
    /// }
    ///
    /// let mut c = OpenOptions::new().read_write().create().open_in_memory()?;
    ///
    /// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
    /// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35)")?;
    ///
    /// let mut read = Read::build(&mut c)?;
    ///
    /// let mut stmt = read.all.query()?;
    /// assert_eq!(stmt.next().transpose()?, Some(("Alice".to_string(), 25)));
    /// stmt.reset()?; // stop early and observe any reset error
    ///
    /// // The statement replays from the top on the next bind.
    /// assert_eq!(read.all.query()?.first()?, Some(("Alice".to_string(), 25)));
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn reset(self) -> Result<(), Error> {
        // Skip the `Drop` reset since we reset here. `Statement::reset`
        // currently never fails, but its `Result` is forwarded in case it does.
        let mut this = ManuallyDrop::new(self);
        this.stmt.reset()?;
        Ok(())
    }
}

/// Iterate over the rows of a bound statement.
///
/// The iterator is fused: after the last row or after an error it keeps
/// returning `None` rather than restarting the statement. Dropping it resets
/// the underlying statement.
///
/// # Examples
///
/// ```
/// use sqll::{OpenOptions, Statements, TypedStatement};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all: TypedStatement<(), (String, i32)>,
/// }
///
/// let mut c = OpenOptions::new().read_write().create().open_in_memory()?;
///
/// c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
/// c.execute("INSERT INTO users (name, age) VALUES ('Alice', 25), ('Bob', 35)")?;
///
/// let mut read = Read::build(&mut c)?;
///
/// let mut stmt = read.all.query()?;
/// assert_eq!(stmt.next().transpose()?, Some(("Alice".to_string(), 25)));
/// assert_eq!(stmt.next().transpose()?, Some(("Bob".to_string(), 35)));
/// assert!(stmt.next().is_none());
/// // Fused: the statement does not start over.
/// assert!(stmt.next().is_none());
/// drop(stmt);
///
/// // Or collect every row at once.
/// let all = read.all.query()?.collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(all, [("Alice".to_string(), 25), ("Bob".to_string(), 35)]);
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
impl<I, O> Iterator for BoundStatement<'_, I, O>
where
    O: for<'stmt> Row<'stmt>,
{
    type Item = Result<O, Error>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.read_row().transpose()
    }
}

impl<I, O> FusedIterator for BoundStatement<'_, I, O> where O: for<'stmt> Row<'stmt> {}

impl<I, O> Drop for BoundStatement<'_, I, O> {
    fn drop(&mut self) {
        // Ensure the statement is reset when the bound statement goes out of
        // scope, so that the underlying statement can be reused.
        let _ = self.stmt.reset();
    }
}
