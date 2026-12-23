use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::ty;
use crate::{Columns, FromUnsizedColumn, Result};

use super::FromColumn;

/// [`FromColumn`] implementation which returns a newly allocated [`String`].
///
/// For a more memory-efficient way of reading bytes, consider using the
/// [`FromColumn`] implementation for [`str`].
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT);
///
///     INSERT INTO users (name) VALUES ('Alice'), ('Bob');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users")?;
///
/// assert_eq!(stmt.next::<String>()?, Some(String::from("Alice")));
/// assert_eq!(stmt.next::<String>()?, Some(String::from("Bob")));
/// assert_eq!(stmt.next::<String>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Automatic conversion being denied:
///
/// ```
/// use sqll::{Connection, Code};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER);
///
///     INSERT INTO users (id) VALUES (1), (2);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM users")?;
///
/// let e = stmt.next::<String>().unwrap_err();
/// assert_eq!(e.code(), Code::MISMATCH);
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl FromColumn<'_> for String {
    type Type = ty::Text;

    #[inline]
    fn from_column<S>(stmt: &S, index: ty::Text) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let s = <str>::from_unsized_column(stmt, index)?;
        Ok(String::from(s))
    }
}

/// [`FromColumn`] implementation which returns a newly allocated [`Vec`].
///
/// For a more memory-efficient way of reading bytes, consider using the
/// [`FromColumn`] implementation for a byte slice.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (blob BLOB);
///
///     INSERT INTO users (blob) VALUES (X'aabb'), (X'bbcc');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT blob FROM users")?;
///
/// assert_eq!(stmt.next::<Vec<u8>>()?, Some(vec![0xaa, 0xbb]));
/// assert_eq!(stmt.next::<Vec<u8>>()?, Some(vec![0xbb, 0xcc]));
/// assert_eq!(stmt.next::<Vec<u8>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Automatic conversion being denied:
///
/// ```
/// use sqll::{Connection, Code};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER);
///
///     INSERT INTO users (id) VALUES (1), (2);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM users")?;
///
/// let e = stmt.next::<Vec::<u8>>().unwrap_err();
/// assert_eq!(e.code(), Code::MISMATCH);
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl FromColumn<'_> for Vec<u8> {
    type Type = ty::Blob;

    #[inline]
    fn from_column<S>(stmt: &S, index: ty::Blob) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let buf = <[u8]>::from_unsized_column(stmt, index)?;
        Ok(Vec::from(buf))
    }
}

/// [`FromColumn`] implementation which returns a newly allocated boxed
/// [`str`].
///
/// For a more memory-efficient way of reading text, consider using the
/// [`FromColumn`] implementation for [`str`].
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (name TEXT);
///
///     INSERT INTO users (name) VALUES ('Alice'), ('Bob');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT name FROM users")?;
///
/// assert_eq!(stmt.next::<Box<str>>()?, Some(Box::from("Alice")));
/// assert_eq!(stmt.next::<Box<str>>()?, Some(Box::from("Bob")));
/// assert_eq!(stmt.next::<Box<str>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Automatic conversion being denied:
///
/// ```
/// use sqll::{Connection, Code};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER);
///
///     INSERT INTO users (id) VALUES (1), (2);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM users")?;
///
/// let e = stmt.next::<Box<str>>().unwrap_err();
/// assert_eq!(e.code(), Code::MISMATCH);
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl FromColumn<'_> for Box<str> {
    type Type = ty::Text;

    #[inline]
    fn from_column<S>(stmt: &S, index: ty::Text) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let s = <str>::from_unsized_column(stmt, index)?;
        Ok(Box::from(s))
    }
}

/// [`FromColumn`] implementation which returns a newly allocated boxed byte
/// slice.
///
/// For a more memory-efficient way of reading bytes, consider using the
/// [`FromColumn`] implementation for a byte slice.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (blob BLOB);
///
///     INSERT INTO users (blob) VALUES (X'aabb'), (X'bbcc');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT blob FROM users")?;
///
/// assert_eq!(stmt.next::<Box<[u8]>>()?, Some(Box::from([0xaa, 0xbb])));
/// assert_eq!(stmt.next::<Box<[u8]>>()?, Some(Box::from([0xbb, 0xcc])));
/// assert_eq!(stmt.next::<Box<[u8]>>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// Automatic conversion being denied:
///
/// ```
/// use sqll::{Connection, Code};
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER);
///
///     INSERT INTO users (id) VALUES (1), (2);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id FROM users")?;
///
/// let e = stmt.next::<Box<[u8]>>().unwrap_err();
/// assert_eq!(e.code(), Code::MISMATCH);
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl FromColumn<'_> for Box<[u8]> {
    type Type = ty::Blob;

    #[inline]
    fn from_column<S>(stmt: &S, index: ty::Blob) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let buf = <[u8]>::from_unsized_column(stmt, index)?;
        Ok(Box::from(buf))
    }
}

/// [`FromColumn`] implementation for a boxed value.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
/// let mut stmt = c.prepare("SELECT 42")?;
/// assert_eq!(stmt.next::<Box<i64>>()?, Some(Box::new(42)));
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl<'stmt, T> FromColumn<'stmt> for Box<T>
where
    T: FromColumn<'stmt>,
{
    type Type = T::Type;

    #[inline]
    fn from_column<S>(stmt: &'stmt S, index: Self::Type) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        Ok(Box::new(T::from_column(stmt, index)?))
    }
}
