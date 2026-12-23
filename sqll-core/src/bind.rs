use crate::utils::repeat;
use crate::{BindValue, Error, Parameters};

/// This allows a type to be used for structured binding of multiple parameters
/// into a [`Statement`](https://docs.rs/sqll/latest/sqll/struct.Statement.html) using [`bind`].
///
/// This is typically implemented through the [`Bind` derive].
///
/// [`bind`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html#method.bind
/// [`Bind` derive]: derive@crate::Bind
///
/// Tuples of up to 32 elements implement [`Bind`]. For wider rows, use the
/// [`Bind` derive] on a struct instead, which has no such limit.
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
///
/// stmt.reset()?;
/// # Ok::<_, sqll::Error>(())
/// ```
pub trait Bind {
    /// The number of parameters a statement has to have for this binding.
    ///
    /// This is more than the number of values if some indexes are skipped.
    const COUNT: usize;

    /// Bind this value into the given [`Statement`](https://docs.rs/sqll/latest/sqll/struct.Statement.html).
    fn bind<S>(&self, stmt: &mut S) -> Result<(), Error>
    where
        S: ?Sized + Parameters;
}

/// [`Bind`] implementation for references.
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
/// stmt.bind(&Binding { name: "Bob", age: 72, order_by: "age" })?;
///
/// assert_eq!(stmt.next::<(String, u32)>()?, Some(("Bob".to_string(), 72)));
/// assert_eq!(stmt.next::<(String, u32)>()?, None);
/// # Ok::<_, sqll::Error>(())
/// ```
impl<T> Bind for &T
where
    T: ?Sized + Bind,
{
    const COUNT: usize = T::COUNT;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<(), Error>
    where
        S: ?Sized + Parameters,
    {
        (*self).bind(stmt)
    }
}

/// [`Bind`] implementation for a mutable reference, which binds what it refers
/// to.
impl<T> Bind for &mut T
where
    T: ?Sized + Bind,
{
    const COUNT: usize = T::COUNT;

    #[inline]
    fn bind<S>(&self, stmt: &mut S) -> Result<(), Error>
    where
        S: ?Sized + Parameters,
    {
        (**self).bind(stmt)
    }
}

/// [`Bind`] implementation for an empty binding.
///
/// Calling something with this argument causes no parameters to be bound.
///
/// # Examples
///
/// ```
/// use sqll::Connection;
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE config (key TEXT, value TEXT);
/// "#)?;
///
/// let mut insert = c.prepare("INSERT INTO config VALUES ('version', '1.0.0')")?;
/// insert.execute(())?;
/// # Ok::<_, sqll::Error>(())
/// ```
impl Bind for () {
    const COUNT: usize = 0;

    #[inline]
    fn bind<S>(&self, _stmt: &mut S) -> Result<(), Error>
    where
        S: ?Sized + Parameters,
    {
        Ok(())
    }
}

macro_rules! ty {
    ($_:ident) => {
        "i64"
    };
}

macro_rules! implement_tuple {
    ($count:literal, $ty0:ident $var0:ident $v0:literal $v1:literal $(, $ty:ident $var:ident $v0n:literal $v1n:literal)* $(,)? ) => {
        /// [`Bind`] implementation for a tuple.
        ///
        /// A tuple binds elements one after another starting from the first index.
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
        #[doc = concat!("c.execute(\"INSERT INTO users VALUES (", stringify!($v0) $(, ", ", stringify!($v0n))*, ")\")?;")]
        ///
        #[doc = concat!("let mut stmt = c.prepare(\"SELECT * FROM users WHERE ", stringify!($var0), " = ?" $(, " AND ", stringify!($var), " = ?")*, "\")?;")]
        #[doc = concat!("stmt.bind((", stringify!($v0), "," $(, " ", stringify!($v0n), ",")*, "))?;")]
        #[doc = concat!("let v = stmt.next::<(", ty!($ty0), ",", $(" ", ty!($ty), ",",)* ")>()?.expect(\"missing\");")]
        /// assert_eq!(v.0, 0);
        $(#[doc = concat!("assert_eq!(v.", stringify!($v0n), ", ", stringify!($v0n), ");")])*
        ///
        #[doc = concat!("assert!(stmt.step()?.is_done());")]
        /// # Ok::<_, sqll::Error>(())
        /// ```
        impl<$ty0, $($ty,)*> Bind for ($ty0, $($ty,)*)
        where
            $ty0: BindValue,
            $($ty: BindValue,)*
        {
            const COUNT: usize = $count;

            #[inline]
            fn bind<Stmt>(&self, stmt: &mut Stmt) -> Result<(), Error>
            where
                Stmt: ?Sized + Parameters,
            {
                let ($var0, $($var,)*) = self;
                BindValue::bind_value($var0, stmt, $crate::Index::from_raw($v1))?;
                $(BindValue::bind_value($var, stmt, $crate::Index::from_raw($v1n))?;)*
                Ok(())
            }
        }
    };
}

repeat!(implement_tuple);
