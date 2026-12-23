use core::ffi::c_int;

use crate::{Code, Column, Columns, Error, Null, Result, ValueType};

use super::NotNull;

mod sealed {
    use super::{Any, Blob, Float, Integer, NotNull, Null, Nullable, Text};

    pub trait Sealed
    where
        Self: Sized,
    {
    }

    impl Sealed for Any {}
    impl Sealed for Null {}
    impl Sealed for Float {}
    impl Sealed for Integer {}
    impl Sealed for Blob {}
    impl Sealed for Text {}
    impl<T> Sealed for Nullable<T> where T: NotNull {}
}

/// A trait which defines the underlying static column type that is supported by
/// a value that implements [`FromColumn`] or [`FromUnsizedColumn`].
///
/// The runtime value contains sufficient data which allows [`FromColumn`] and
/// [`FromUnsizedColumn`] to safely load values from a particular column.
///
/// This type exists in contrast to [`ValueType`], which is a runtime value
/// defining a particular value.
///
/// This is sealed, the types which implement it are the ones in this module and
/// [`Null`].
///
/// # Background
///
/// In SQLite, any column can hold a value of any type. If the type being
/// requested is not the type of the value then SQLite converts it, which can
/// invalidate pointers that have already been loaded from the column.
///
/// Loading a column is therefore done in two steps. The first is [`check`], which
/// is strict about the type of the value, and loads it so that its text encoding
/// has been converted. Whichever type implements this trait is then passed to
/// [`from_column`], which can borrow from the statement since nothing is
/// converted anymore.
///
/// Memory safety does not depend on this. An implementation of [`Columns`] has to
/// check the type by itself when it gives out a reference.
///
/// [`FromColumn`]: crate::FromColumn
/// [`FromUnsizedColumn`]: crate::FromUnsizedColumn
/// [`check`]: Self::check
/// [`from_column`]: crate::FromColumn::from_column
pub trait Type
where
    Self: self::sealed::Sealed + Sized,
{
    /// Check the type of a column, and load it if it is text or a blob.
    ///
    /// # Errors
    ///
    /// Errors with [`Code::MISMATCH`] if the column has another type, and with
    /// [`Code::RANGE`] if it does not exist.
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns;
}

/// [`Type`] implementation for any non-null value.
///
/// To make a type nullable, wrap it in [`Nullable`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns, Value};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq)]
/// struct MyValue<'stmt> {
///     value: Value<'stmt>,
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyValue<'stmt> {
///     type Type = ty::Any;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Any) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyValue { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value);
///
///     INSERT INTO test (value) VALUES ('Hello, world!'), (42), (3.14), (X'DEADBEEF');
/// "#)?;
///
/// let mut select = c.prepare("SELECT value FROM test")?;
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::text("Hello, world!") }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::integer(42) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::float(3.14) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::blob(&[0xDE, 0xAD, 0xBE, 0xEF]) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Any {
    kind: AnyKind,
}

impl Any {
    /// Returns the underlying kind of the dynamic column.
    #[inline]
    pub(crate) const fn into_kind(self) -> AnyKind {
        self.kind
    }
}

pub(crate) enum AnyKind {
    Blob(Blob),
    Text(Text),
    Float(Float),
    Integer(Integer),
}

/// [`Type`] implementation for any non-null value.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns, Value};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq)]
/// struct MyValue<'stmt> {
///     value: Value<'stmt>,
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyValue<'stmt> {
///     type Type = ty::Any;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Any) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyValue { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value);
///
///     INSERT INTO test (value) VALUES ('Hello, world!'), (42), (3.14), (X'DEADBEEF');
/// "#)?;
///
/// let mut select = c.prepare("SELECT value FROM test")?;
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::text("Hello, world!") }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::integer(42) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::float(3.14) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, Some(MyValue { value: Value::blob(&[0xDE, 0xAD, 0xBE, 0xEF]) }));
/// assert_eq!(select.next::<MyValue<'_>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Type for Any {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let kind = match stmt.column_type(column) {
            ValueType::BLOB => AnyKind::Blob(Blob::check(stmt, column)?),
            ValueType::TEXT => AnyKind::Text(Text::check(stmt, column)?),
            ValueType::FLOAT => AnyKind::Float(Float::check(stmt, column)?),
            ValueType::INTEGER => AnyKind::Integer(Integer::check(stmt, column)?),
            ty => {
                column_exists(stmt, column)?;

                return Err(Error::mismatch(format_args!(
                    "dynamic value has unsupported column type {ty}"
                ))
                .with_column(stmt, column));
            }
        };

        Ok(Any { kind })
    }
}

/// [`Type`] implementation for [`Null`].
///
/// This must be used when implementing custom types that can be read from
/// column and a [`Null`] value is expected.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns, Null};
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
impl Type for Null {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        type_check(stmt, column, ValueType::NULL)?;
        column_exists(stmt, column)?;
        Ok(Self)
    }
}

/// [`Type`] implementation for an integer column.
///
/// This is represented in rust by the [`i64`] value and corresponds to the
/// [`INTEGER`] runtime-time type.
///
/// This must be used when implementing custom types that can be read from
/// column and a [`i64`] value is expected.
///
/// This type is [`NotNull`], use [`Nullable<Integer>`] to make it nullable.
///
/// [`INTEGER`]: crate::ValueType::INTEGER
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyInteger {
///     value: i64,
/// }
///
/// impl FromColumn<'_> for MyInteger {
///     type Type = ty::Integer;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Integer) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyInteger { value: i64::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value INTEGER);
///
///     INSERT INTO test (value) VALUES (42);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyInteger>()?, Some(MyInteger { value: 42 }));
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Integer {
    pub(crate) column: Column,
}

/// [`Type`] implementation for [`i64`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyInteger {
///     value: i64,
/// }
///
/// impl FromColumn<'_> for MyInteger {
///     type Type = ty::Integer;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Integer) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyInteger { value: i64::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value INTEGER);
///
///     INSERT INTO test (value) VALUES (42);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyInteger>()?, Some(MyInteger { value: 42 }));
/// # Ok::<_, sqll::Error>(())
/// ```
impl Type for Integer {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        type_check(stmt, column, ValueType::INTEGER)?;
        Ok(Self { column })
    }
}

/// [`Type`] implementation for a float column.
///
/// This is represented in rust by the [`f64`] value and corresponds to the
/// [`FLOAT`] runtime-time type.
///
/// This must be used when implementing custom types that can be read from
/// column and a [`f64`] value is expected.
///
/// This type is [`NotNull`], use [`Nullable<Float>`] to make it nullable.
///
/// [`FLOAT`]: crate::ValueType::FLOAT
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// struct MyFloat {
///     value: f64,
/// }
///
/// impl FromColumn<'_> for MyFloat {
///     type Type = ty::Float;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Float) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyFloat { value: f64::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value FLOAT);
///
///     INSERT INTO test (value) VALUES (4.42);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert!(matches!(stmt.next::<MyFloat>()?, Some(MyFloat { value: 4.4..4.5 })));
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Float {
    pub(crate) column: Column,
}

/// [`Type`] implementation for float.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// struct MyFloat {
///     value: f64,
/// }
///
/// impl FromColumn<'_> for MyFloat {
///     type Type = ty::Float;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Float) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyFloat { value: f64::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value FLOAT);
///
///     INSERT INTO test (value) VALUES (4.42);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert!(matches!(stmt.next::<MyFloat>()?, Some(MyFloat { value: 4.4..4.5 })));
/// # Ok::<_, sqll::Error>(())
/// ```
impl Type for Float {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        type_check(stmt, column, ValueType::FLOAT)?;
        Ok(Self { column })
    }
}

/// [`Type`] implementation for a text column.
///
/// This is represented in rust by the [`Text`] value and corresponds to the
/// [`TEXT`] runtime-time type.
///
/// This type is [`NotNull`], use [`Nullable<Text>`] to make it nullable.
///
/// [`TEXT`]: crate::ValueType::TEXT
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyString<'stmt> {
///     value: &'stmt str,
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyString<'stmt> {
///     type Type = ty::Text;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Text) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyString { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value TEXT);
///
///     INSERT INTO test (value) VALUES ('Hello, world!');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyString>()?, Some(MyString { value: "Hello, world!" }));
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Text {
    column: Column,
    len: usize,
}

impl Text {
    /// Returns the length in bytes of the text column.
    ///
    /// This is the length at the time the column was checked. Reading the
    /// column loads its current length, so this is only a hint.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns if the text column is empty.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the column index.
    #[inline]
    pub(crate) fn column(&self) -> Column {
        self.column
    }
}

/// [`Type`] implementation for a text column.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyString<'stmt> {
///     value: &'stmt str,
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyString<'stmt> {
///     type Type = ty::Text;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Text) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyString { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value TEXT);
///
///     INSERT INTO test (value) VALUES ('Hello, world!');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyString>()?, Some(MyString { value: "Hello, world!" }));
/// # Ok::<_, sqll::Error>(())
/// ```
impl Type for Text {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        // Note that this type check is important, because it locks the type
        // of conversion we permit for a string column.
        type_check(stmt, column, ValueType::TEXT)?;
        let len = stmt.column_len(column)?;
        Ok(Self { column, len })
    }
}

/// [`Type`] implementation for a blob.
///
/// This is represented in rust by the `[u8]` slice and corresponds to the
/// [`BLOB`] runtime-time type.
///
/// This type is [`NotNull`], use [`Nullable<Blob>`] to make it nullable.
///
/// [`BLOB`]: crate::ValueType::BLOB
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyBytes<'stmt> {
///     value: &'stmt [u8],
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyBytes<'stmt> {
///     type Type = ty::Blob;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Blob) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyBytes { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value BLOB);
///
///     INSERT INTO test (value) VALUES (X'2A2B2C');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyBytes>()?, Some(MyBytes { value: &[0x2A, 0x2B, 0x2C] }));
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Blob {
    column: Column,
    len: usize,
}

impl Blob {
    /// Returns the length in bytes of the blob column.
    ///
    /// This is the length at the time the column was checked. Reading the
    /// column loads its current length, so this is only a hint.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns if the blob column is empty.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the column index.
    #[inline]
    pub(crate) const fn column(&self) -> Column {
        self.column
    }
}

/// [`Type`] implementation for a blob.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyBytes<'stmt> {
///     value: &'stmt [u8],
/// }
///
/// impl<'stmt> FromColumn<'stmt> for MyBytes<'stmt> {
///     type Type = ty::Blob;
///
///     #[inline]
///     fn from_column<S>(stmt: &'stmt S, index: ty::Blob) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyBytes { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value BLOB);
///
///     INSERT INTO test (value) VALUES (X'2A2B2C');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyBytes>()?, Some(MyBytes { value: &[0x2A, 0x2B, 0x2C] }));
/// # Ok::<_, sqll::Error>(())
/// ```
impl Type for Blob {
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        // Note that this type check is important, because it locks the type
        // of conversion we permit for a blob column.
        type_check(stmt, column, ValueType::BLOB)?;
        let len = stmt.column_len(column)?;
        Ok(Self { column, len })
    }
}

/// [`Type`] implementation for a nullable column.
///
/// The `T` parameter must be a [`NotNull`] type marker. This constraint
/// prevents asymmetric types from being defined.
///
/// So something like this is supported:
///
/// ```
/// # use sqll::ty;
/// # fn ret() ->
/// ty::Nullable<ty::Integer>
/// # { todo!() }
/// ```
///
/// While something like this is denied at compile time:
///
/// ```compile_fail
/// # use sqll::ty;
/// # fn ret() ->
/// // This will not compile because Nullable does not implement `NotNull`.
/// ty::Nullable<ty::Nullable<ty::Integer>>;
/// # { todo!() }
/// ```
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyOptional {
///     value: Option<u32>,
/// }
///
/// impl FromColumn<'_> for MyOptional {
///     type Type = ty::Nullable<ty::Integer>;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Nullable<ty::Integer>) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyOptional { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let mut c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value INTEGER);
///
///     INSERT INTO test (value) VALUES (42), (NULL);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyOptional>()?, Some(MyOptional { value: Some(42) }));
/// assert_eq!(stmt.next::<MyOptional>()?, Some(MyOptional { value: None }));
/// assert_eq!(stmt.next::<MyOptional>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
pub struct Nullable<T>
where
    T: NotNull,
{
    pub(crate) inner: Option<T>,
}

/// [`Type`] implementation for a nullable column.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns};
/// use sqll::ty;
///
/// #[derive(Debug, PartialEq, Eq)]
/// struct MyOptional {
///     value: Option<u32>,
/// }
///
/// impl FromColumn<'_> for MyOptional {
///     type Type = ty::Nullable<ty::Integer>;
///
///     #[inline]
///     fn from_column<S>(stmt: &S, index: ty::Nullable<ty::Integer>) -> Result<Self>
///     where
///         S: ?Sized + Columns,
///     {
///         Ok(MyOptional { value: <_>::from_column(stmt, index)? })
///     }
/// }
///
/// let mut c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value INTEGER);
///
///     INSERT INTO test (value) VALUES (42), (NULL);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM test")?;
///
/// assert_eq!(stmt.next::<MyOptional>()?, Some(MyOptional { value: Some(42) }));
/// assert_eq!(stmt.next::<MyOptional>()?, Some(MyOptional { value: None }));
/// assert_eq!(stmt.next::<MyOptional>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
impl<T> Type for Nullable<T>
where
    T: NotNull,
{
    #[inline]
    fn check<S>(stmt: &mut S, column: Column) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        if stmt.column_type(column) == ValueType::NULL {
            column_exists(stmt, column)?;
            return Ok(Nullable { inner: None });
        }

        Ok(Nullable {
            inner: Some(T::check(stmt, column)?),
        })
    }
}

// NB: We have to perform strict type checking to avoid auto-conversion, if we
// permit it, the pointers that have previously been fetched for a given column
// may become invalidated.
//
// See: https://sqlite.org/c3ref/column_blob.html
#[inline(always)]
fn type_check<S>(stmt: &S, column: Column, expected: ValueType) -> Result<()>
where
    S: ?Sized + Columns,
{
    let actual = stmt.column_type(column);

    if actual != expected {
        return Err(type_mismatch(stmt, column, expected, actual));
    }

    Ok(())
}

#[cold]
fn type_mismatch<S>(stmt: &S, column: Column, expected: ValueType, actual: ValueType) -> Error
where
    S: ?Sized + Columns,
{
    if let Err(error) = column_exists(stmt, column) {
        return error;
    }

    Error::mismatch(format_args!("expected {expected} but found {actual}"))
        .with_column(stmt, column)
}

/// Check that a column whose type is `NULL` exists, since that is also the type
/// of one which does not.
#[inline]
fn column_exists<S>(stmt: &S, column: Column) -> Result<()>
where
    S: ?Sized + Columns,
{
    let count = stmt.column_count();

    if (0..count).contains(&column.raw()) {
        return Ok(());
    }

    Err(column_missing(stmt, column, count))
}

#[cold]
fn column_missing<S>(stmt: &S, column: Column, count: c_int) -> Error
where
    S: ?Sized + Columns,
{
    Error::new(
        Code::RANGE,
        format_args!("no such column, the number of columns is {count}"),
    )
    .with_column(stmt, column)
}
