use core::convert::Infallible;
use core::marker::PhantomData;

#[cfg(feature = "alloc")]
use alloc::boxed::Box;
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

#[cfg(feature = "alloc")]
use crate::OwnedValue;
use crate::ty::{self, NotNull};
use crate::utils::repeat;
use crate::{
    Bind, BindValue, Error, FixedBlob, FixedText, FromColumn, Index, Null, Parameters, Row, Value,
};

/// The declaration of a row, such as the one in a [`TypedStatement`].
///
/// A declaration can't name the lifetime of the rows it describes, since each
/// row borrows from the statement only until the next one is read. This trait
/// maps the declaration to the type of a row for any such lifetime.
///
/// Rows which do not borrow declare themselves. Anything that borrows is
/// declared through a marker:
///
/// | Declaration | Row |
/// |-|-|
/// | `()` | `()` |
/// | any [`TypedColumn`], like `i64` or [`Ref<str>`] | its column |
/// | a tuple of [`TypedColumn`], like `(Ref<str>, i64)` | a tuple of its columns, like `(&str, i64)` |
/// | a struct using the [`Row` derive] without a lifetime | itself |
/// | the [`#[sql(marker = ..)]`][marker] of a struct with a lifetime | the struct |
///
/// [`Ref<str>`]: Ref
/// [`Row` derive]: derive@crate::Row
/// [`TypedStatement`]: https://docs.rs/sqll/latest/sqll/struct.TypedStatement.html
/// [marker]: https://docs.rs/sqll/latest/sqll/derive.Row.html#sqlmarker--
///
/// This can only be implemented through the [`Row` derive], so types which
/// implement [`Row`] by hand can't be used in a declaration.
///
/// # Examples
///
/// ```
/// use sqll::{Ref, Row, TypedRow};
///
/// #[derive(Row)]
/// struct Owned {
///     name: String,
/// }
///
/// #[derive(Row)]
/// #[sql(marker = BorrowedRow)]
/// struct Borrowed<'stmt> {
///     name: &'stmt str,
/// }
///
/// fn assert_row<T: TypedRow>() {}
///
/// assert_row::<i64>();
/// assert_row::<(Ref<str>, Option<i64>)>();
/// assert_row::<Owned>();
/// assert_row::<BorrowedRow>();
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be used to declare a row",
    note = "columns which borrow are declared with `Ref`, such as `Ref<str>` for `&str`",
    note = "structs which borrow are declared with the marker from `#[sql(marker = ..)]`",
    note = "types which implement `FromColumn` by hand have to be wrapped in a struct which derives it"
)]
pub trait TypedRow {
    /// The type of a row which is valid for `'stmt`.
    type Row<'stmt>: Row<'stmt>;

    /// Only the derives are allowed to implement this trait.
    #[doc(hidden)]
    fn __only_implemented_by_derives();
}

/// The declaration of a single column in a [`TypedRow`].
///
/// Columns which do not borrow declare themselves. Anything that borrows is
/// declared through a marker:
///
/// | Declaration | Column |
/// |-|-|
/// | an owned type, like `i64` or `String` | itself |
/// | [`Ref<T>`][Ref], like `Ref<str>` | `&T` |
/// | [`ty::Any`] | [`Value`] |
/// | a type using the [`FromColumn` derive] without a lifetime | itself |
/// | the [`#[sql(marker = ..)]`][marker] of a struct with a lifetime | the struct |
/// | `Option<T>` of any of the above | an [`Option`] of its column |
///
/// [`FromColumn` derive]: derive@crate::FromColumn
/// [marker]: https://docs.rs/sqll/latest/sqll/derive.FromColumn.html#sqlmarker--
///
/// This can only be implemented through the [`FromColumn` derive]. Types which
/// implement [`FromColumn`] by hand can be used in a declaration by wrapping
/// them in a struct which derives it.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, FromColumn, Result, Columns, Statements, TypedStatement, ty};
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
/// #[derive(FromColumn)]
/// struct Created {
///     value: Timestamp,
/// }
///
/// #[derive(Statements)]
/// struct Read {
///     #[sql = "SELECT 1767675413"]
///     created: TypedStatement<(), Created>,
/// }
///
/// let mut c = Connection::open_in_memory()?;
/// let mut read = Read::build(&mut c)?;
///
/// let Created { value: timestamp } = read.created.query()?.first()?.expect("missing row");
/// assert_eq!(timestamp.seconds, 1767675413);
/// # Ok::<_, Box<dyn core::error::Error>>(())
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be used to declare a column",
    note = "columns which borrow are declared with `Ref`, such as `Ref<str>` for `&str`",
    note = "structs which borrow are declared with the marker from `#[sql(marker = ..)]`",
    note = "types which implement `FromColumn` by hand have to be wrapped in a struct which derives it"
)]
pub trait TypedColumn {
    /// The type of a column which is valid for `'stmt`.
    type Column<'stmt>: FromColumn<'stmt>;

    /// Only the derives are allowed to implement this trait.
    #[doc(hidden)]
    fn __only_implemented_by_derives();
}

/// Declares a column which is borrowed from the statement as `&T`, or a bind
/// parameter which is borrowed.
///
/// This is used where a type has to be declared ahead of time, like in
/// [`TypedStatement`]. There `Ref<str>` stands for a `&str` which is valid
/// until the next row is read. Use `Option<Ref<str>>` if the column can be
/// `NULL`.
///
/// It can be used with any `T` which implements [`FromUnsizedColumn`], such as
/// `str`, `[u8]` and [`Text`](crate::Text).
///
/// [`FromUnsizedColumn`]: crate::FromUnsizedColumn
///
/// This is only ever used as a type, it has no values.
///
/// # Examples
///
/// ```
/// use sqll::{Connection, Ref, Statements, TypedStatement};
///
/// #[derive(Statements)]
/// struct Read {
///     #[sql = "SELECT ?1, upper(?1), NULL"]
///     upper: TypedStatement<Ref<str>, (Ref<str>, Ref<str>, Option<Ref<str>>)>,
/// }
///
/// let mut c = Connection::open_in_memory()?;
/// let mut read = Read::build(&mut c)?;
///
/// let mut stmt = read.upper.bind("alice")?;
/// assert_eq!(stmt.next_row()?, Some(("alice", "ALICE", None)));
/// # Ok::<_, Box<dyn core::error::Error>>(())
/// ```
///
/// [`TypedStatement`]: https://docs.rs/sqll/latest/sqll/struct.TypedStatement.html
pub struct Ref<T>
where
    T: ?Sized,
{
    never: Infallible,
    _marker: PhantomData<T>,
}

impl<T> TypedColumn for Ref<T>
where
    T: ?Sized + 'static,
    for<'stmt> &'stmt T: FromColumn<'stmt>,
{
    type Column<'stmt> = &'stmt T;

    #[inline]
    fn __only_implemented_by_derives() {}
}

impl<T> TypedColumn for Option<T>
where
    T: TypedColumn,
    for<'stmt> T::Column<'stmt>: FromColumn<'stmt, Type: NotNull>,
{
    type Column<'stmt> = Option<T::Column<'stmt>>;

    #[inline]
    fn __only_implemented_by_derives() {}
}

#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
impl<T> TypedColumn for Box<T>
where
    T: TypedColumn,
{
    type Column<'stmt> = Box<T::Column<'stmt>>;

    #[inline]
    fn __only_implemented_by_derives() {}
}

/// Declares a dynamically typed column, which is read as a [`Value`].
impl TypedColumn for ty::Any {
    type Column<'stmt> = Value<'stmt>;

    #[inline]
    fn __only_implemented_by_derives() {}
}

macro_rules! implement_owned {
    ($($(#[$meta:meta])* $({$($generics:tt)*})? $ty:ty),* $(,)?) => {
        $(
            $(#[$meta])*
            impl $(<$($generics)*>)? TypedColumn for $ty {
                type Column<'stmt> = Self;

                #[inline]
                fn __only_implemented_by_derives() {}
            }
        )*
    };
}

implement_owned! {
    i8,
    i16,
    i32,
    i64,
    i128,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    isize,
    f32,
    f64,
    bool,
    Null,
    {const N: usize} [u8; N],
    {const N: usize} FixedBlob<N>,
    {const N: usize} FixedText<N>,
    #[cfg(feature = "alloc")]
    String,
    #[cfg(feature = "alloc")]
    Vec<u8>,
    #[cfg(feature = "alloc")]
    Box<str>,
    #[cfg(feature = "alloc")]
    Box<[u8]>,
    #[cfg(feature = "alloc")]
    OwnedValue,
}

impl<T> TypedRow for T
where
    T: TypedColumn,
{
    type Row<'stmt> = T::Column<'stmt>;

    #[inline]
    fn __only_implemented_by_derives() {}
}

impl TypedRow for () {
    type Row<'stmt> = ();

    #[inline]
    fn __only_implemented_by_derives() {}
}

macro_rules! implement_tuple {
    ($count:literal $(, $ty:ident $var:ident $value0:literal $value1:literal)* $(,)?) => {
        impl<$($ty,)*> TypedRow for ($($ty,)*)
        where
            $($ty: TypedColumn,)*
        {
            type Row<'stmt> = ($($ty::Column<'stmt>,)*);

            #[inline]
            fn __only_implemented_by_derives() {}
        }
    };
}

repeat!(implement_tuple);

/// Allows [`Ref`] to declare a bind parameter.
impl<T> BindValue for Ref<T>
where
    T: ?Sized,
{
    #[inline]
    fn bind_value<S>(&self, _: &mut S, _: Index) -> Result<(), Error>
    where
        S: ?Sized + Parameters,
    {
        match self.never {}
    }
}

/// Allows [`Ref`] to declare a single bind parameter.
impl<T> Bind for Ref<T>
where
    T: ?Sized,
{
    const COUNT: usize = 1;

    #[inline]
    fn bind<S>(&self, _: &mut S) -> Result<(), Error>
    where
        S: ?Sized + Parameters,
    {
        match self.never {}
    }
}
