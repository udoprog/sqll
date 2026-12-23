#[cfg(doc)]
use crate::ty::Type;
#[cfg(doc)]
use crate::{BindValue, FromColumn};

/// A marker type representing NULL.
///
/// This is both a value and type marker through [`Type`] representing NULL.
///
/// This can be used in [`BindValue`] and [`FromColumn`] when a NULL value is
/// expected.
///
/// To optionally support NULL values, consider using `Option<T>` instead.
///
/// See [`Statement::bind_value`](https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.bind_value) and [`Statement::column`](https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.column).
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Null};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value);
///
///     INSERT INTO test (value) VALUES (NULL);
/// "#)?;
///
/// let mut select = c.prepare("SELECT value FROM test")?;
/// assert_eq!(select.iter::<Null>().collect::<Result<Vec<_>, _>>()?, [Null]);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Using as a type in a [`FromColumn`] implementation:
///
/// ```
/// use sqll::{Connection, FromColumn, Columns, Result, Null};
///
/// struct MyNull {
///     value: Null,
/// }
///
/// impl FromColumn<'_> for MyNull {
///     type Type = Null;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, _: Self::Type) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyNull { value: Null })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value INTEGER);
///
///     INSERT INTO test (value) VALUES (NULL);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert!(matches!(stmt.next::<MyNull>()?, Some(MyNull { .. })));
/// # Ok::<_, sqll::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Null;
