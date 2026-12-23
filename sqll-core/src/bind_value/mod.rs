#[cfg(feature = "alloc")]
mod alloc;

use crate::value::Kind;
use crate::{Bind, Error, FixedBlob, FixedText, Index, Null, Parameters, Result, Text, Value};

/// A type suitable for binding to a prepared statement.
///
/// This is typically used indirectly via [`bind_value`], [`bind`], or
/// [`execute`].
///
/// [`bind_value`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.bind_value
/// [`bind`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.bind
/// [`execute`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.execute
pub trait BindValue {
    /// Bind a value to the specified parameter index.
    ///
    /// Custom implementations tend to delegate to the appropriate interior
    /// column type they need.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{Bind, BindValue, Connection, Result, Parameters, Index};
    ///
    /// let c = Connection::open_in_memory()?;
    ///
    /// struct Id {
    ///     value: [u8; 8],
    /// }
    ///
    /// impl BindValue for Id {
    ///     #[inline]
    ///     fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    ///     where
    ///         S: ?Sized + Parameters,
    ///     {
    ///         self.value.bind_value(stmt, index)
    ///     }
    /// }
    ///
    /// impl Bind for Id {
    ///     const COUNT: usize = 1;
    ///
    ///     #[inline]
    ///     fn bind<S>(&self, stmt: &mut S) -> Result<()>
    ///     where
    ///         S: ?Sized + Parameters,
    ///     {
    ///         self.bind_value(stmt, Index::BIND)
    ///     }
    /// }
    ///
    /// c.execute(r#"
    ///     CREATE TABLE ids (id BLOB NOT NULL);
    /// "#)?;
    ///
    /// let mut stmt = c.prepare("INSERT INTO ids (id) VALUES (?)")?;
    ///
    /// stmt.execute(Id { value: *b"abcdabcd" })?;
    /// # Ok::<_, sqll::Error>(())
    /// ```
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters;
}

/// [`BindValue`] implementation for a reference, which binds what it refers to.
impl<T> BindValue for &T
where
    T: ?Sized + BindValue,
{
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        (**self).bind_value(stmt, index)
    }
}

/// [`BindValue`] implementation for a reference, which binds what it refers to.
impl<T> BindValue for &mut T
where
    T: ?Sized + BindValue,
{
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        (**self).bind_value(stmt, index)
    }
}

/// [`BindValue`] implementation for [`Null`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Null, Result, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', NULL), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users WHERE age IS ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, Null)?;
/// assert_eq!(stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?, [String::from("Alice")]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for Null {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_null(index)
    }
}

/// [`Bind`] implementation for [`Null`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Null, Result};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', NULL), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users WHERE age IS ?")?;
///
/// stmt.bind(Null)?;
/// assert_eq!(stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?, [String::from("Alice")]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for Null {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for a dynamic [`Value`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Value, Result, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', NULL), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users WHERE age IS ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, None::<Value<'_>>)?;
/// assert_eq!(stmt.next::<Value<'_>>()?, Some(Value::text("Alice")));
/// assert_eq!(stmt.next::<Value<'_>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for Value<'_> {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        match *self.kind() {
            Kind::Blob(value) => value.bind_value(stmt, index),
            Kind::Float(value) => value.bind_value(stmt, index),
            Kind::Integer(value) => value.bind_value(stmt, index),
            Kind::Text(value) => value.bind_value(stmt, index),
        }
    }
}

/// [`Bind`] implementation for a dynamic [`Value`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Value, Result};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', NULL), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users WHERE age IS ?")?;
/// stmt.bind(None::<Value<'_>>)?;
/// assert_eq!(stmt.next::<Value<'_>>()?, Some(Value::text("Alice")));
/// assert_eq!(stmt.next::<Value<'_>>()?, None);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for Value<'_> {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for byte slices.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind_value(Index::BIND, &b"Hello"[..])?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, &b""[..])?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for [u8] {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_blob(index, self)
    }
}

/// [`Bind`] implementation for byte slices.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind(&b"Hello"[..])?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind(&b""[..])?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for [u8] {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`FixedBlob`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FixedBlob, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind_value(Index::BIND, FixedBlob::from(b"Hello"))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, FixedBlob::from(b""))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl<const N: usize> BindValue for FixedBlob<N> {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.as_slice().bind_value(stmt, index)
    }
}

/// [`Bind`] implementation for [`FixedBlob`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FixedBlob};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind(FixedBlob::from(b"Hello"))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind(FixedBlob::from(b""))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl<const N: usize> Bind for FixedBlob<N> {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for byte arrays.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind_value(Index::BIND, b"Hello")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, b"")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl<const N: usize> BindValue for [u8; N] {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.as_slice().bind_value(stmt, index)
    }
}

/// [`Bind`] implementation for byte arrays.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE files (id INTEGER, data BLOB);
///
///     INSERT INTO files (id, data) VALUES (0, X'48656C6C6F20576F726C6421');
///     INSERT INTO files (id, data) VALUES (1, X'48656C6C6F');
///     INSERT INTO files (id, data) VALUES (2, X'');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM files WHERE data = ?")?;
///
/// stmt.bind(b"Hello")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// stmt.reset()?;
///
/// stmt.bind(b"")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl<const N: usize> Bind for [u8; N] {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`f64`].
///
/// This corresponds exactly with the internal SQLite [`FLOAT`][value-type] or
/// [`Float`][type] types.
///
/// [value-type]: crate::ValueType::FLOAT
/// [type]: crate::ty::Float
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value REAL);
///
///     INSERT INTO measurements (value) VALUES (3.14), (2.71), (1.61);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, 2.0f64)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for f64 {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_float(index, *self)
    }
}

/// [`Bind`] implementation for [`f64`].
///
/// This corresponds exactly with the internal SQLite [`FLOAT`][value-type] or
/// [`Float`][type] types.
///
/// [value-type]: crate::ValueType::FLOAT
/// [type]: crate::ty::Float
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value REAL);
///
///     INSERT INTO measurements (value) VALUES (3.14), (2.71), (1.61);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.bind(2.0f64)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for f64 {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`f32`].
///
/// Binding this type requires conversion and might be subject to precision
/// loss. To avoid this, consider using [`f64`] instead.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value REAL);
///
///     INSERT INTO measurements (value) VALUES (3.14), (2.71), (1.61);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, 2.0f32)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for f32 {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_float(index, f64::from(*self))
    }
}

/// [`Bind`] implementation for [`f32`].
///
/// Binding this type requires conversion and might be subject to precision
/// loss. To avoid this, consider using [`f64`] instead.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value REAL);
///
///     INSERT INTO measurements (value) VALUES (3.14), (2.71), (1.61);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.bind(2.0f32)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [2]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for f32 {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`i64`].
///
/// This corresponds exactly with the internal SQLite [`INTEGER`][value-type] or
/// [`Integer`][type] types.
///
/// [value-type]: crate::ValueType::INTEGER
/// [type]: crate::ty::Integer
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value INTEGER);
///
///     INSERT INTO measurements (value) VALUES (3), (2), (1);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, 2i64)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for i64 {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_integer(index, *self)
    }
}

/// [`Bind`] implementation for [`i64`].
///
/// This corresponds exactly with the internal SQLite [`INTEGER`][value-type] or
/// [`Integer`][type] types.
///
/// [value-type]: crate::ValueType::INTEGER
/// [type]: crate::ty::Integer
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE measurements (value INTEGER);
///
///     INSERT INTO measurements (value) VALUES (3), (2), (1);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
///
/// stmt.bind(2i64)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for i64 {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`bool`].
///
/// This corresponds exactly with the internal SQLite [`INTEGER`][value-type] or
/// [`Integer`][type] types where `0` is false and any non-zero value is true.
/// It is supported by SQLite as the `BOOLEAN` data type.
///
/// [value-type]: crate::ValueType::INTEGER
/// [type]: crate::ty::Integer
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE booleans (value BOOLEAN);
///
///     INSERT INTO booleans (value) VALUES (TRUE), (FALSE), (FALSE);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM booleans WHERE value != ?")?;
///
/// stmt.bind_value(Index::BIND, true)?;
/// assert_eq!(stmt.iter::<bool>().collect::<Result<Vec<_>, _>>()?, [false, false]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, false)?;
/// assert_eq!(stmt.iter::<bool>().collect::<Result<Vec<_>, _>>()?, [true]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for bool {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        i64::from(*self).bind_value(stmt, index)
    }
}

/// [`Bind`] implementation for [`bool`].
///
/// This corresponds exactly with the internal SQLite [`INTEGER`][value-type] or
/// [`Integer`][type] types where `0` is false and any non-zero value is true.
/// It is supported by SQLite as the `BOOLEAN` data type.
///
/// [value-type]: crate::ValueType::INTEGER
/// [type]: crate::ty::Integer
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE booleans (value BOOLEAN);
///
///     INSERT INTO booleans (value) VALUES (TRUE), (FALSE), (FALSE);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT value FROM booleans WHERE value != ?")?;
///
/// stmt.bind(true)?;
/// assert_eq!(stmt.iter::<bool>().collect::<Result<Vec<_>, _>>()?, [false, false]);
/// stmt.reset()?;
///
/// stmt.bind(false)?;
/// assert_eq!(stmt.iter::<bool>().collect::<Result<Vec<_>, _>>()?, [true]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for bool {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

macro_rules! lossless {
    ($ty:ty) => {
        #[doc = concat!("[`BindValue`] implementation for `", stringify!($ty), "`.")]
        ///
        /// # Examples
        ///
        /// ```
        /// use sqll::Connection;
        ///
        /// let c = Connection::open_in_memory()?;
        ///
        /// c.execute(r#"
        ///     CREATE TABLE measurements (value INTEGER);
        ///
        ///     INSERT INTO measurements (value) VALUES (3), (2), (1);
        /// "#)?;
        ///
        /// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
        ///
        #[doc = concat!("stmt.bind(2", stringify!($ty), ")?;")]
        /// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
        /// stmt.reset()?;
        /// # Ok::<_, sqll::Error>(())
        /// ```
        impl BindValue for $ty {
            #[inline]
            fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
            where
                S: ?Sized + Parameters,
            {
                let value = *self as i64;
                value.bind_value(stmt, index)
            }
        }

        impl Bind for $ty {
            const COUNT: usize = 1;

            #[inline]
            fn bind<S>(&self, stmt: &mut S) -> Result<()>
            where
                S: ?Sized + Parameters,
            {
                self.bind_value(stmt, Index::BIND)
            }
        }
    };
}

macro_rules! lossy {
    ($ty:ty, $conversion:literal) => {
        #[doc = concat!("[`BindValue`] implementation for `", stringify!($ty), "`.")]
        ///
        /// # Errors
        ///
        /// Binding this type requires conversion and might fail if the value
        /// cannot be represented by a [`i64`].
        ///
        /// ```
        /// use sqll::{Connection, Code, Index};
        ///
        /// let c = Connection::open_in_memory()?;
        ///
        /// c.execute(r#"
        ///     CREATE TABLE measurements (value INTEGER);
        ///
        ///     INSERT INTO measurements (value) VALUES (3), (2), (1);
        /// "#)?;
        ///
        /// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
        #[doc = concat!("let e = stmt.bind_value(Index::BIND, ", stringify!($ty), "::MAX).unwrap_err();")]
        /// assert_eq!(e.code(), sqll::Code::MISMATCH);
        /// # Ok::<_, sqll::Error>(())
        /// ```
        ///
        /// # Examples
        ///
        /// ```
        /// use sqll::{Connection, Index};
        ///
        /// let c = Connection::open_in_memory()?;
        ///
        /// c.execute(r#"
        ///     CREATE TABLE measurements (value INTEGER);
        ///
        ///     INSERT INTO measurements (value) VALUES (3), (2), (1);
        /// "#)?;
        ///
        /// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
        ///
        #[doc = concat!("stmt.bind_value(Index::BIND, 2", stringify!($ty), ")?;")]
        /// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
        /// # Ok::<_, sqll::Error>(())
        /// ```
        impl BindValue for $ty {
            #[inline]
            fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
            where
                S: ?Sized + Parameters,
            {
                let Ok(value) = i64::try_from(*self) else {
                    return Err(Error::mismatch(format_args!($conversion, *self)));
                };

                value.bind_value(stmt, index)
            }
        }

        #[doc = concat!("[`Bind`] implementation for `", stringify!($ty), "`.")]
        ///
        /// # Errors
        ///
        /// Binding this type requires conversion and might fail if the value
        /// cannot be represented by a [`i64`].
        ///
        /// ```
        /// use sqll::{Connection, Code};
        ///
        /// let c = Connection::open_in_memory()?;
        ///
        /// c.execute(r#"
        ///     CREATE TABLE measurements (value INTEGER);
        ///
        ///     INSERT INTO measurements (value) VALUES (3), (2), (1);
        /// "#)?;
        ///
        /// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
        ///
        #[doc = concat!("let e = stmt.bind(", stringify!($ty), "::MAX).unwrap_err();")]
        /// assert_eq!(e.code(), sqll::Code::MISMATCH);
        /// stmt.reset()?;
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
        ///     CREATE TABLE measurements (value INTEGER);
        ///
        ///     INSERT INTO measurements (value) VALUES (3), (2), (1);
        /// "#)?;
        ///
        /// let mut stmt = c.prepare("SELECT COUNT(*) FROM measurements WHERE value > ?")?;
        ///
        #[doc = concat!("stmt.bind(2", stringify!($ty), ")?;")]
        /// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [1]);
        /// stmt.reset()?;
        /// # Ok::<_, sqll::Error>(())
        /// ```
        impl Bind for $ty {
            const COUNT: usize = 1;

            #[inline]
            fn bind<S>(&self, stmt: &mut S) -> Result<()>
            where
                S: ?Sized + Parameters,
            {
                self.bind_value(stmt, Index::BIND)
            }
        }
    };
}

lossless!(i8);
lossless!(i16);
lossless!(i32);
lossy!(i128, "value {} cannot be converted to sqlite integer");
lossless!(u8);
lossless!(u16);
lossless!(u32);
lossy!(u64, "value {} cannot be converted to sqlite integer");
lossy!(u128, "value {} cannot be converted to sqlite integer");
lossy!(usize, "value {} cannot be converted to sqlite integer");

cfg_select! {
    any(target_pointer_width = "32", target_pointer_width = "64") => {
        lossless!(isize);
    }
    _ => {
        lossy!(isize, "value {} cannot be converted to sqlite integer");
    }
}

/// [`BindValue`] implementation for [`str`] slices.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Text, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30), ('', 25);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, "Alice")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, "")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [25]);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Inserting an empty string:
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE strings (string TEXT);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO strings (string) VALUES (?)")?;
///
/// stmt.execute((String::new(),))?;
///
/// let mut stmt = c.prepare("SELECT string FROM strings")?;
/// assert_eq!(stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?, [String::new()]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for str {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        Text::new(self).bind_value(stmt, index)
    }
}

/// [`Bind`] implementation for [`str`] slices.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Text};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30), ('', 25);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.bind("Alice")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// stmt.reset()?;
///
/// stmt.bind("")?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [25]);
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for str {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`Text`] slices.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Text, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30), ('', 25);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.bind_value(Index::BIND, Text::new(b"Alice"))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, Text::new(b""))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [25]);
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, b"")?;
/// assert!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?.is_empty());
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for Text {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        stmt.bind_text(index, self)
    }
}

/// [`Bind`] implementation for [`Text`] slices.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Text};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30), ('', 25);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.bind(Text::new(b"Alice"))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// stmt.reset()?;
///
/// stmt.bind(Text::new(b""))?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [25]);
/// stmt.reset()?;
///
/// stmt.bind(b"")?;
/// assert!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?.is_empty());
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for Text {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`FixedText`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FixedText, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.bind_value(Index::BIND, FixedText::<5>::try_from("Alice")?)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
impl<const N: usize> BindValue for FixedText<N> {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.as_text().bind_value(stmt, index)
    }
}

/// [`Bind`] implementation for [`FixedText`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FixedText};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', 42), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT age FROM users WHERE name = ?")?;
///
/// stmt.bind(FixedText::<5>::try_from("Alice")?)?;
/// assert_eq!(stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?, [42]);
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
impl<const N: usize> Bind for FixedText<N> {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`BindValue`] implementation for [`Option`].
///
/// If the option is `None`, binds a [`Null`] value. If it is `Some(..)` binds a
/// value of the expected type.
///
/// # Examples
///
/// Inserting values:
///
/// ```
/// use sqll::{Connection, Index};
///
/// let mut c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER, name TEXT, age REAL, photo BLOB, email TEXT);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO users VALUES (?, ?, ?, ?, ?)")?;
///
/// stmt.bind_value(Index::BIND, None::<i64>)?;
/// stmt.bind_value(Index::BIND + 1, None::<&str>)?;
/// stmt.bind_value(Index::BIND + 2, None::<f64>)?;
/// stmt.bind_value(Index::BIND + 3, None::<&[u8]>)?;
/// stmt.bind_value(Index::BIND + 4, None::<&str>)?;
/// assert!(stmt.step()?.is_done());
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, Some(2i64))?;
/// stmt.bind_value(Index::BIND + 1, Some(b"Bob"))?;
/// stmt.bind_value(Index::BIND + 2, Some(69.42))?;
/// stmt.bind_value(Index::BIND + 3, Some(&[0x69u8, 0x42u8][..]))?;
/// stmt.bind_value(Index::BIND + 4, Some("Bob"))?;
/// assert!(stmt.step()?.is_done());
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Reading back values:
///
/// ```
/// use sqll::{Connection, Index};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO users (name, age) VALUES (?, ?)")?;
///
/// stmt.bind_value(Index::BIND, "Alice")?;
/// stmt.bind_value(Index::BIND + 1, None::<i64>)?;
/// assert!(stmt.step()?.is_done());
/// stmt.reset()?;
///
/// stmt.bind_value(Index::BIND, "Bob")?;
/// stmt.bind_value(Index::BIND + 1, Some(30i64))?;
/// assert!(stmt.step()?.is_done());
/// stmt.reset()?;
///
/// let mut it = c.prepare("SELECT name, age FROM users")?.into_iter::<(String, Option<i64>)>();
/// assert_eq!(it.collect::<Result<Vec<_>, _>>()?, [(String::from("Alice"), None), (String::from("Bob"), Some(30))]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl<T> BindValue for Option<T>
where
    T: BindValue,
{
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        match self {
            Some(inner) => inner.bind_value(stmt, index),
            None => Null.bind_value(stmt, index),
        }
    }
}

/// [`Bind`] implementation for [`Option`].
///
/// If the option is `None`, binds a [`Null`] value. If it is `Some(..)` binds a
/// value of the expected type.
///
/// # Examples
///
/// Inserting values:
///
/// ```
/// use sqll::Connection;
///
/// let mut c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER, name TEXT, age REAL, photo BLOB, email TEXT);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO users VALUES (?, ?, ?, ?, ?)")?;
///
/// stmt.execute((None::<i64>, None::<&str>, None::<f64>, None::<&[u8]>, None::<&str>))?;
///
/// stmt.execute((Some(2i64), Some(b"Bob"), Some(69.42), Some(&[0x69u8, 0x42u8][..]), Some("Bob")))?;
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Reading back values:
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
/// let mut stmt = c.prepare("INSERT INTO users (name, age) VALUES (?, ?)")?;
///
/// stmt.execute(("Alice", None::<i64>))?;
///
/// stmt.execute(("Bob", Some(30i64)))?;
///
/// let mut it = c.prepare("SELECT name, age FROM users")?.into_iter::<(String, Option<i64>)>();
/// assert_eq!(it.collect::<Result<Vec<_>, _>>()?, [(String::from("Alice"), None), (String::from("Bob"), Some(30))]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl<T> Bind for Option<T>
where
    T: BindValue,
{
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}
