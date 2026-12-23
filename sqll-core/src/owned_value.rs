use core::fmt;

use alloc::string::String;
use alloc::vec::Vec;

use crate::ty;
use crate::value::Kind;
use crate::{
    Bind, BindValue, Columns, Error, FromColumn, Index, Null, Parameters, Result, Text, Value,
    ValueType,
};

/// An owned dynamic value, which unlike [`Value`] can also be `NULL`.
///
/// This implements [`BindValue`] and [`FromColumn`], so it can be used to
/// collect parameters of different types while composing SQL at runtime and
/// bind them with [`Statement::bind_iter`](https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.bind_iter), or to read a column of any type
/// including `NULL`.
///
/// Text is stored as a [`String`], so reading text which is not valid UTF-8
/// into an `OwnedValue` errors, like reading it into a [`String`] does.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, OwnedValue};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE test (value);
/// "#)?;
///
/// let values = [
///     OwnedValue::null(),
///     OwnedValue::integer(42),
///     OwnedValue::float(3.14),
///     OwnedValue::text("Hello, world!"),
///     OwnedValue::blob(vec![0xDE, 0xAD, 0xBE, 0xEF]),
/// ];
///
/// let mut insert = c.prepare("INSERT INTO test (value) VALUES (?)")?;
///
/// for value in &values {
///     insert.execute(value)?;
/// }
///
/// let mut select = c.prepare("SELECT value FROM test ORDER BY rowid")?;
/// let read = select.iter::<OwnedValue>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(read, values);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// New kinds of values can be added, so look at one through its methods, such as
/// [`as_integer`], and expect that none of them match.
///
/// [`as_integer`]: Self::as_integer
#[derive(Clone, PartialEq)]
pub struct OwnedValue {
    kind: OwnedKind,
}

#[derive(Clone, PartialEq)]
enum OwnedKind {
    Null,
    Integer(i64),
    Float(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl OwnedValue {
    /// Construct a `NULL` value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert!(OwnedValue::null().is_null());
    /// ```
    #[inline]
    pub const fn null() -> Self {
        Self {
            kind: OwnedKind::Null,
        }
    }

    /// Construct an integer value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::integer(42).as_integer(), Some(42));
    /// ```
    #[inline]
    pub const fn integer(value: i64) -> Self {
        Self {
            kind: OwnedKind::Integer(value),
        }
    }

    /// Construct a floating-point value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::float(4.2).as_float(), Some(4.2));
    /// ```
    #[inline]
    pub const fn float(value: f64) -> Self {
        Self {
            kind: OwnedKind::Float(value),
        }
    }

    /// Construct a text value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OwnedValue, Text};
    ///
    /// assert_eq!(OwnedValue::text("hello").as_text(), Some(Text::new("hello")));
    /// ```
    #[inline]
    pub fn text(value: impl Into<String>) -> Self {
        Self {
            kind: OwnedKind::Text(value.into()),
        }
    }

    /// Construct a blob value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::blob([1, 2, 3]).as_blob(), Some(&[1, 2, 3][..]));
    /// ```
    #[inline]
    pub fn blob(value: impl Into<Vec<u8>>) -> Self {
        Self {
            kind: OwnedKind::Blob(value.into()),
        }
    }

    /// Return the integer if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::integer(42).as_integer(), Some(42));
    /// assert_eq!(OwnedValue::float(42.0).as_integer(), None);
    /// ```
    #[inline]
    pub const fn as_integer(&self) -> Option<i64> {
        match self.kind {
            OwnedKind::Integer(value) => Some(value),
            _ => None,
        }
    }

    /// Return the floating-point number if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::float(4.2).as_float(), Some(4.2));
    /// assert_eq!(OwnedValue::integer(4).as_float(), None);
    /// ```
    #[inline]
    pub const fn as_float(&self) -> Option<f64> {
        match self.kind {
            OwnedKind::Float(value) => Some(value),
            _ => None,
        }
    }

    /// Return the text if the value is text.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OwnedValue, Text};
    ///
    /// assert_eq!(OwnedValue::text("hello").as_text(), Some(Text::new("hello")));
    /// assert_eq!(OwnedValue::null().as_text(), None);
    /// ```
    #[inline]
    pub fn as_text(&self) -> Option<&Text> {
        match &self.kind {
            OwnedKind::Text(value) => Some(Text::new(value.as_str())),
            _ => None,
        }
    }

    /// Return the bytes if the value is a blob.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::blob([1, 2]).as_blob(), Some(&[1, 2][..]));
    /// assert_eq!(OwnedValue::text("hello").as_blob(), None);
    /// ```
    #[inline]
    pub fn as_blob(&self) -> Option<&[u8]> {
        match &self.kind {
            OwnedKind::Blob(value) => Some(value),
            _ => None,
        }
    }

    /// Convert into the text if the value is text.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::text("hello").into_text(), Some(String::from("hello")));
    /// assert_eq!(OwnedValue::integer(42).into_text(), None);
    /// ```
    #[inline]
    pub fn into_text(self) -> Option<String> {
        match self.kind {
            OwnedKind::Text(value) => Some(value),
            _ => None,
        }
    }

    /// Convert into the bytes if the value is a blob.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert_eq!(OwnedValue::blob([1, 2]).into_blob(), Some(vec![1, 2]));
    /// assert_eq!(OwnedValue::text("hello").into_blob(), None);
    /// ```
    #[inline]
    pub fn into_blob(self) -> Option<Vec<u8>> {
        match self.kind {
            OwnedKind::Blob(value) => Some(value),
            _ => None,
        }
    }

    /// Test if the value is `NULL`.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::OwnedValue;
    ///
    /// assert!(OwnedValue::null().is_null());
    /// assert!(!OwnedValue::integer(42).is_null());
    /// ```
    #[inline]
    pub const fn is_null(&self) -> bool {
        matches!(self.kind, OwnedKind::Null)
    }

    /// Borrow this value as a [`Value`], or `None` if it is `NULL`.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OwnedValue, Value};
    ///
    /// let value = OwnedValue::from("hello");
    /// assert_eq!(value.as_value(), Some(Value::text("hello")));
    /// assert_eq!(OwnedValue::null().as_value(), None);
    /// ```
    #[inline]
    pub fn as_value(&self) -> Option<Value<'_>> {
        match &self.kind {
            OwnedKind::Null => None,
            OwnedKind::Integer(value) => Some(Value::integer(*value)),
            OwnedKind::Float(value) => Some(Value::float(*value)),
            OwnedKind::Text(value) => Some(Value::text(value.as_str())),
            OwnedKind::Blob(value) => Some(Value::blob(value)),
        }
    }

    /// Return the [`ValueType`] of the value.
    ///
    /// # Examples
    ///
    /// ```
    /// use sqll::{OwnedValue, ValueType};
    ///
    /// assert_eq!(OwnedValue::null().column_type(), ValueType::NULL);
    /// assert_eq!(OwnedValue::integer(42).column_type(), ValueType::INTEGER);
    /// assert_eq!(OwnedValue::float(4.2).column_type(), ValueType::FLOAT);
    /// assert_eq!(OwnedValue::from("hello").column_type(), ValueType::TEXT);
    /// assert_eq!(OwnedValue::from(&b"hello"[..]).column_type(), ValueType::BLOB);
    /// ```
    #[inline]
    pub const fn column_type(&self) -> ValueType {
        match &self.kind {
            OwnedKind::Null => ValueType::NULL,
            OwnedKind::Integer(_) => ValueType::INTEGER,
            OwnedKind::Float(_) => ValueType::FLOAT,
            OwnedKind::Text(_) => ValueType::TEXT,
            OwnedKind::Blob(_) => ValueType::BLOB,
        }
    }
}

/// Shows the value like [`Value`] does, and `NULL` if it is that.
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(format!("{:?}", OwnedValue::text("hello")), "\"hello\"");
/// assert_eq!(format!("{:?}", OwnedValue::null()), "NULL");
/// ```
impl fmt::Debug for OwnedValue {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.as_value() {
            Some(value) => value.fmt(f),
            None => f.write_str("NULL"),
        }
    }
}

/// [`BindValue`] implementation for [`OwnedValue`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Index, OwnedValue};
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
/// stmt.bind_value(Index::BIND, OwnedValue::null())?;
/// let names = stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Alice"]);
///
/// stmt.reset()?;
/// stmt.bind_value(Index::BIND, OwnedValue::integer(30))?;
/// let names = stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Bob"]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl BindValue for OwnedValue {
    #[inline]
    fn bind_value<S>(&self, stmt: &mut S, index: Index) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        match &self.kind {
            OwnedKind::Null => Null.bind_value(stmt, index),
            OwnedKind::Integer(value) => value.bind_value(stmt, index),
            OwnedKind::Float(value) => value.bind_value(stmt, index),
            OwnedKind::Text(value) => value.bind_value(stmt, index),
            OwnedKind::Blob(value) => value.bind_value(stmt, index),
        }
    }
}

/// [`Bind`] implementation for [`OwnedValue`].
///
/// # Examples
///
/// ```
/// use sqll::{Connection, OwnedValue};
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
/// stmt.bind(OwnedValue::null())?;
/// let names = stmt.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Alice"]);
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for OwnedValue {
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.bind_value(stmt, Index::BIND)
    }
}

/// [`FromColumn`] implementation for [`OwnedValue`].
///
/// Reads a column of any type, including `NULL`.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, OwnedValue};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, age INTEGER);
///
///     INSERT INTO users (name, age) VALUES ('Alice', NULL), ('Bob', 30);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name, age FROM users ORDER BY name")?;
///
/// assert_eq!(
///     stmt.next::<(OwnedValue, OwnedValue)>()?,
///     Some((OwnedValue::from("Alice"), OwnedValue::null()))
/// );
///
/// assert_eq!(
///     stmt.next::<(OwnedValue, OwnedValue)>()?,
///     Some((OwnedValue::from("Bob"), OwnedValue::integer(30)))
/// );
///
/// assert_eq!(stmt.next::<(OwnedValue, OwnedValue)>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
impl<'stmt> FromColumn<'stmt> for OwnedValue {
    type Type = ty::Nullable<ty::Any>;

    #[inline]
    fn from_column<S>(stmt: &'stmt S, index: Self::Type) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let Some(value) = Option::<Value<'stmt>>::from_column(stmt, index)? else {
            return Ok(Self::null());
        };

        Ok(match *value.kind() {
            Kind::Integer(value) => Self::integer(value),
            Kind::Float(value) => Self::float(value),
            Kind::Text(value) => {
                let string = value.to_str().map_err(Error::conversion)?;
                Self::text(String::from(string))
            }
            Kind::Blob(value) => Self::blob(Vec::from(value)),
        })
    }
}

/// Convert a [`Null`] into [`OwnedValue::null`].
///
/// # Examples
///
/// ```
/// use sqll::{Null, OwnedValue};
///
/// assert_eq!(OwnedValue::from(Null), OwnedValue::null());
/// ```
impl From<Null> for OwnedValue {
    #[inline]
    fn from(_: Null) -> Self {
        Self::null()
    }
}

/// Convert an [`Option`] into an [`OwnedValue`], where `None` is
/// [`OwnedValue::null`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(Some(42i64)), OwnedValue::integer(42));
/// assert_eq!(OwnedValue::from(None::<i64>), OwnedValue::null());
/// ```
impl<T> From<Option<T>> for OwnedValue
where
    OwnedValue: From<T>,
{
    #[inline]
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => Self::from(value),
            None => Self::null(),
        }
    }
}

macro_rules! from_integer {
    ($($ty:ty),* $(,)?) => {
        $(
            #[doc = concat!("Convert an [`", stringify!($ty), "`] into [`OwnedValue::integer`].")]
            ///
            /// # Examples
            ///
            /// ```
            /// use sqll::OwnedValue;
            ///
            #[doc = concat!("assert_eq!(OwnedValue::from(42", stringify!($ty), "), OwnedValue::integer(42));")]
            /// ```
            impl From<$ty> for OwnedValue {
                #[inline]
                fn from(value: $ty) -> Self {
                    Self::integer(i64::from(value))
                }
            }
        )*
    };
}

from_integer!(i8, i16, i32, i64, u8, u16, u32);

/// Convert a [`bool`] into [`OwnedValue::integer`], `1` for `true` and `0`
/// for `false`.
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(true), OwnedValue::integer(1));
/// assert_eq!(OwnedValue::from(false), OwnedValue::integer(0));
/// ```
impl From<bool> for OwnedValue {
    #[inline]
    fn from(value: bool) -> Self {
        Self::integer(i64::from(value))
    }
}

/// Convert an [`f64`] into [`OwnedValue::float`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(4.2f64), OwnedValue::float(4.2));
/// ```
impl From<f64> for OwnedValue {
    #[inline]
    fn from(value: f64) -> Self {
        Self::float(value)
    }
}

/// Convert an [`f32`] into [`OwnedValue::float`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(0.5f32), OwnedValue::float(0.5));
/// ```
impl From<f32> for OwnedValue {
    #[inline]
    fn from(value: f32) -> Self {
        Self::float(f64::from(value))
    }
}

/// Convert a [`String`] into [`OwnedValue::text`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(String::from("hello")), OwnedValue::text("hello"));
/// ```
impl From<String> for OwnedValue {
    #[inline]
    fn from(value: String) -> Self {
        Self::text(value)
    }
}

/// Convert a [`str`] into [`OwnedValue::text`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from("hello"), OwnedValue::text("hello"));
/// ```
impl From<&str> for OwnedValue {
    #[inline]
    fn from(value: &str) -> Self {
        Self::text(String::from(value))
    }
}

/// Convert a [`Vec<u8>`] into [`OwnedValue::blob`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(vec![1u8, 2, 3]), OwnedValue::blob(vec![1, 2, 3]));
/// ```
impl From<Vec<u8>> for OwnedValue {
    #[inline]
    fn from(value: Vec<u8>) -> Self {
        Self::blob(value)
    }
}

/// Convert a byte slice into [`OwnedValue::blob`].
///
/// # Examples
///
/// ```
/// use sqll::OwnedValue;
///
/// assert_eq!(OwnedValue::from(&b"abc"[..]), OwnedValue::blob(b"abc".to_vec()));
/// ```
impl From<&[u8]> for OwnedValue {
    #[inline]
    fn from(value: &[u8]) -> Self {
        Self::blob(Vec::from(value))
    }
}
