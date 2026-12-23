use core::ffi::{CStr, c_int};

use crate::{Column, Index, Result, Text, ValueType};

/// A prepared statement which parameters can be bound to.
///
/// This is what [`Bind`] and [`BindValue`] write to. It is implemented by
/// [`Statement`], and is what allows them to be implemented without depending
/// on SQLite.
///
/// [`Bind`]: crate::Bind
/// [`BindValue`]: crate::BindValue
/// [`Statement`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html
///
/// # Compatibility
///
/// New methods are only added to this trait with a default implementation, so
/// that existing implementations keep working. It can always be used as a trait
/// object.
///
/// # Examples
///
/// ```
/// use sqll::{BindValue, Connection, Index, Parameters, Result};
///
/// struct Timestamp {
///     seconds: i64,
/// }
///
/// impl BindValue for Timestamp {
///     fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
///     where
///         S: ?Sized + Parameters,
///     {
///         stmt.bind_integer(index, self.seconds)
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
/// let mut stmt = c.prepare("SELECT ?")?;
/// stmt.bind_value(Index::BIND, Timestamp { seconds: 1767675413 })?;
/// assert_eq!(stmt.next::<i64>()?, Some(1767675413));
/// # Ok::<_, sqll::Error>(())
/// ```
pub trait Parameters {
    /// Return the index of a named parameter if it exists.
    fn bind_parameter_index(&self, parameter: &CStr) -> Option<Index>;

    /// Bind `NULL` to a parameter.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if there is no such parameter.
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn bind_null(&mut self, index: Index) -> Result<()>;

    /// Bind an integer to a parameter.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if there is no such parameter.
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn bind_integer(&mut self, index: Index, value: i64) -> Result<()>;

    /// Bind a floating-point value to a parameter.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if there is no such parameter.
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn bind_float(&mut self, index: Index, value: f64) -> Result<()>;

    /// Bind text to a parameter.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if there is no such parameter.
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn bind_text(&mut self, index: Index, value: &Text) -> Result<()>;

    /// Bind a blob to a parameter.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::RANGE`] if there is no such parameter.
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn bind_blob(&mut self, index: Index, value: &[u8]) -> Result<()>;
}

/// The current row of a prepared statement, which columns can be read from.
///
/// This is what [`Row`], [`FromColumn`] and [`FromUnsizedColumn`] read from. It
/// is implemented by [`Statement`], and is what allows them to be implemented
/// without depending on SQLite.
///
/// Values borrowed from a column stay valid for as long as the row is borrowed,
/// no matter which other methods are called. Use the implementations of
/// [`FromColumn`] to read a column with its type checked.
///
/// [`Row`]: crate::Row
/// [`FromColumn`]: crate::FromColumn
/// [`FromUnsizedColumn`]: crate::FromUnsizedColumn
/// [`Statement`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html
///
/// # Compatibility
///
/// New methods are only added to this trait with a default implementation, so
/// that existing implementations keep working. It can always be used as a trait
/// object.
///
/// # Examples
///
/// ```
/// use sqll::{Columns, Connection, FromColumn, Result, ty};
///
/// struct Timestamp {
///     seconds: i64,
/// }
///
/// impl FromColumn<'_> for Timestamp {
///     type Type = ty::Integer;
///
///     fn from_column<S>(stmt: &S, index: ty::Integer) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(Self {
///             seconds: i64::from_column(stmt, index)?,
///         })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
/// let mut stmt = c.prepare("SELECT 1767675413")?;
/// let timestamp = stmt.next::<Timestamp>()?.expect("missing row");
/// assert_eq!(timestamp.seconds, 1767675413);
/// # Ok::<_, sqll::Error>(())
/// ```
pub trait Columns {
    /// Return the number of columns in the row.
    ///
    /// Reading a column past the last one is an error with [`Code::RANGE`].
    ///
    /// [`Code::RANGE`]: crate::Code::RANGE
    fn column_count(&self) -> c_int;

    /// Return the type of a column.
    ///
    /// A column which does not exist is [`ValueType::NULL`].
    fn column_type(&self, column: Column) -> ValueType;

    /// Return the name of a column if it exists.
    fn column_name(&self, column: Column) -> Option<&Text>;

    /// Load a text or blob column and return its size in bytes.
    ///
    /// This takes `&mut self` since loading the column may have to convert its
    /// encoding, which would invalidate values borrowed from it.
    ///
    /// # Errors
    ///
    /// Errors if the column can't be loaded, such as when out of memory.
    fn column_len(&mut self, column: Column) -> Result<usize>;

    /// Read an integer column.
    ///
    /// Check that the column is an integer first, which [`FromColumn`] does. For
    /// any other column it is up to the implementation if this is an error or
    /// gives some other value. SQLite converts the column.
    ///
    /// # Errors
    ///
    /// Can error if the column is not an integer.
    ///
    /// [`FromColumn`]: crate::FromColumn
    fn column_integer(&self, column: Column) -> Result<i64>;

    /// Read a floating-point column.
    ///
    /// Check that the column is a floating-point number first, which
    /// [`FromColumn`] does. For any other column it is up to the implementation if
    /// this is an error or gives some other value. SQLite converts the column.
    ///
    /// # Errors
    ///
    /// Can error if the column is not a floating-point number.
    ///
    /// [`FromColumn`]: crate::FromColumn
    fn column_float(&self, column: Column) -> Result<f64>;

    /// Borrow a text column.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::MISMATCH`] if the column is not text.
    ///
    /// [`Code::MISMATCH`]: crate::Code::MISMATCH
    fn column_text(&self, column: Column) -> Result<&Text>;

    /// Borrow a blob column.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::MISMATCH`] if the column is not a blob.
    ///
    /// [`Code::MISMATCH`]: crate::Code::MISMATCH
    fn column_blob(&self, column: Column) -> Result<&[u8]>;
}
