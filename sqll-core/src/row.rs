use crate::ty::Type;
use crate::utils::repeat;
use crate::{Column, Columns, Error, FromColumn};

/// This allows a type to be constructed from a [`Statement`](https://docs.rs/sqll/latest/sqll/struct.Statement.html) using [`next`],
/// [`iter`], or [`row`].
///
/// This is typically implemented with the [`Row` derive].
///
/// [`iter`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.iter
/// [`next`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.next
/// [`row`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.row
/// [`Row` derive]: derive@crate::Row
///
/// # Safety
///
/// The caller must ensure that the implementation of `from_row` only reads
/// distinct rows. Attempting to read the same row multiple times may lead to
/// invalidation of the column value leading to undefined behavior.
///
/// This is guaranteed by the [`Row` derive] and any internal implementations.
///
/// [`Row` derive]: derive@crate::Row
///
/// Tuples of up to 32 elements implement [`Row`]. For wider rows, use the
/// [`Row` derive] on a struct instead, which has no such limit.
///
/// A hand-written implementation can't be used in a `TypedStatement`, see
/// [`TypedRow`](crate::TypedRow).
///
/// # Examples
///
/// The simplest implementation for [`Row`] is provided by tuples.
///
/// ```
/// use sqll::{Connection, Row};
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
/// let mut results = c.prepare("SELECT name, age FROM users ORDER BY age")?;
///
/// while let Some((name, age)) = results.next::<(&str, u32)>()? {
///     println!("{name} is {age} years old");
/// }
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// It can also be derived on a custom struct:
///
/// ```
/// use sqll::{Connection, Row};
///
/// #[derive(Row)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
///
/// #[derive(Row)]
/// struct PersonTuple<'stmt>(&'stmt str, u32);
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
/// let mut results = c.prepare("SELECT name, age FROM users ORDER BY age")?;
///
/// while let Some(person) = results.next::<Person<'_>>()? {
///     println!("{} is {} years old", person.name, person.age);
/// }
///
/// results.reset()?;
///
/// while let Some(PersonTuple(name, age)) = results.next::<PersonTuple<'_>>()? {
///     println!("{name} is {age} years old");
/// }
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Convert into an owned type:
///
/// ```
/// use sqll::{Connection, Row};
///
/// #[derive(Row)]
/// struct Person {
///     name: String,
///     age: u32,
/// }
///
/// #[derive(Row)]
/// struct PersonTuple(String, u32);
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
/// let mut stmt = c.prepare("SELECT name, age FROM users ORDER BY age")?;
///
/// while stmt.step()?.is_row() {
///     let person = stmt.row::<Person>()?;
///     println!("{} is {} years old", person.name, person.age);
///
///     let PersonTuple(name, age) = stmt.row::<PersonTuple>()?;
///     println!("{name} is {age} years old");
/// }
/// # Ok::<_, sqll::Error>(())
/// ```
pub unsafe trait Row<'stmt>
where
    Self: Sized,
{
    /// The number of columns that this row reads.
    const COUNT: usize;

    /// Constructs an instance of `Self` from the given row.
    fn from_row<S>(stmt: &'stmt mut S) -> Result<Self, Error>
    where
        S: ?Sized + Columns;
}

unsafe impl<'stmt, T> Row<'stmt> for T
where
    T: FromColumn<'stmt>,
{
    const COUNT: usize = 1;

    #[inline]
    fn from_row<S>(stmt: &'stmt mut S) -> Result<Self, Error>
    where
        S: ?Sized + Columns,
    {
        crate::ty::read_column(stmt, Column::FIRST)
    }
}

macro_rules! ignore {
    ($var:ident) => {
        ""
    };
}

/// [`Row`] implementation for the unit type.
///
/// This is useful for queries that do not return any columns, such as `INSERT`
/// or `UPDATE`.
///
/// # Examples
/// ```
/// use sqll::{Connection, Row};
///
/// let mut c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO users VALUES ('Alice', 42)")?;
///
/// assert_eq!(stmt.next::<()>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
unsafe impl Row<'_> for () {
    const COUNT: usize = 0;

    #[inline]
    fn from_row<S>(_stmt: &mut S) -> Result<Self, Error>
    where
        S: ?Sized + Columns,
    {
        Ok(())
    }
}

macro_rules! implement_tuple {
    ($count:literal, $ty0:ident $var0:ident $value0:literal $value1:literal $(, $ty:ident $var:ident $value0n:literal $value1n:literal)* $(,)? ) => {
        /// [`Row`] implementation for a tuple.
        ///
        /// A tuple reads elements one after another, starting at the first
        /// index.
        ///
        /// [`Statement::column`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.column
        ///
        /// # Examples
        ///
        /// ```
        /// use sqll::Connection;
        ///
        /// let c = Connection::open_in_memory()?;
        #[doc = concat!("c.execute(\"CREATE TABLE users (", stringify!($var0), " INTEGER" $(, ", ", stringify!($var), " INTEGER")*, ")\")?;")]
        #[doc = concat!("c.execute(\"INSERT INTO users VALUES (", stringify!($value0) $(, ", ", stringify!($value0n))*, ")\")?;")]
        ///
        /// let mut stmt = c.prepare("SELECT * FROM users")?;
        ///
        #[doc = concat!("while let Some((", stringify!($var0), "," $(, " ", stringify!($var), ",")*, ")) = stmt.next::<(", ignore!($var0), "i64," $(, " ", ignore!($var), "i64,")*, ")>()? {")]
        #[doc = concat!("    assert_eq!(", stringify!($var0), ", ", stringify!($value0), ");")]
        $(
            #[doc = concat!("    assert_eq!(", stringify!($var), ", ", stringify!($value0n), ");")]
        )*
        /// }
        /// # Ok::<_, sqll::Error>(())
        /// ```
        unsafe impl<'stmt, $ty0, $($ty,)*> Row<'stmt> for ($ty0, $($ty,)*)
        where
            $ty0: FromColumn<'stmt>,
            $($ty: FromColumn<'stmt>,)*
        {
            const COUNT: usize = $count;

            #[inline]
            fn from_row<Stmt>(stmt: &'stmt mut Stmt) -> Result<Self, Error>
            where
                Stmt: ?Sized + Columns,
            {
                let $var0 = <$ty0>::Type::check(stmt, $crate::Column::from($value0))?;
                $(let $var = <$ty>::Type::check(stmt, $crate::Column::from($value0n))?;)*
                let stmt: &'stmt Stmt = stmt;
                let $var0 = <$ty0>::from_column(stmt, $var0)
                    .map_err(|e| e.with_column(stmt, $crate::Column::from($value0)))?;
                $(let $var = <$ty>::from_column(stmt, $var)
                    .map_err(|e| e.with_column(stmt, $crate::Column::from($value0n)))?;)*
                Ok(($var0, $($var,)*))
            }
        }
    };
}

repeat!(implement_tuple);
