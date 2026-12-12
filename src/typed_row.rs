use core::convert::Infallible;
use core::marker::PhantomData;

#[cfg(feature = "alloc")]
use alloc::boxed::Box;
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

use crate::ty::{self, NotNull};
use crate::utils::repeat;
use crate::{
    Bind, BindValue, Error, FixedBlob, FixedText, FromColumn, Index, Null, Row, Statement, Value,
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
/// [marker]: derive@crate::Row#sqlmarker--
///
/// # Examples
///
/// A type which implements [`Row`] by hand has to implement this as well to be
/// used in a declaration. Note that the marker can be any type:
///
/// ```
/// use sqll::{Error, Row, Statement, TypedRow};
///
/// struct Name<'stmt>(&'stmt str);
///
/// // SAFETY: Only a single column is read.
/// unsafe impl<'stmt> Row<'stmt> for Name<'stmt> {
///     const COUNT: usize = 1;
///
///     fn from_row(stmt: &'stmt mut Statement) -> Result<Self, Error> {
///         Ok(Self(stmt.row::<&'stmt str>()?))
///     }
/// }
///
/// enum NameRow {}
///
/// impl TypedRow for NameRow {
///     type Row<'stmt> = Name<'stmt>;
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be used to declare a row",
    note = "columns which borrow are declared with `Ref`, such as `Ref<str>` for `&str`",
    note = "structs which borrow are declared with the marker from `#[sql(marker = ..)]`"
)]
pub trait TypedRow {
    /// The type of a row which is valid for `'stmt`.
    type Row<'stmt>: Row<'stmt>;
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
/// [marker]: derive@crate::FromColumn#sqlmarker--
///
/// # Examples
///
/// A type which implements [`FromColumn`] by hand has to implement this as well
/// to be used in a declaration:
///
/// ```
/// use sqll::{FromColumn, Result, Statement, TypedColumn, ty};
///
/// struct Timestamp {
///     seconds: i64,
/// }
///
/// impl FromColumn<'_> for Timestamp {
///     type Type = ty::Integer;
///
///     fn from_column(stmt: &Statement, index: ty::Integer) -> Result<Self> {
///         Ok(Self {
///             seconds: i64::from_column(stmt, index)?,
///         })
///     }
/// }
///
/// impl TypedColumn for Timestamp {
///     type Column<'stmt> = Self;
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be used to declare a column",
    note = "columns which borrow are declared with `Ref`, such as `Ref<str>` for `&str`",
    note = "types which implement `FromColumn` by hand also have to implement `TypedColumn`"
)]
pub trait TypedColumn {
    /// The type of a column which is valid for `'stmt`.
    type Column<'stmt>: FromColumn<'stmt>;
}

/// Declares a column which is borrowed from the statement as `&T`, or a bind
/// parameter which is borrowed.
///
/// This is used where a type has to be declared ahead of time, like in
/// [`TypedStatement`]. There `Ref<str>` stands for a `&str` which is valid
/// until the next row is read. Use `Option<Ref<str>>` if the column can be
/// `NULL`.
///
/// It can be used with any `T` for which `&T` implements [`FromColumn`], which
/// are the unsized types `str`, `[u8]` and [`Text`](crate::Text).
///
/// This is only ever used as a type, it has no values.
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
}

impl<T> TypedColumn for Option<T>
where
    T: TypedColumn,
    for<'stmt> T::Column<'stmt>: FromColumn<'stmt, Type: NotNull>,
{
    type Column<'stmt> = Option<T::Column<'stmt>>;
}

/// Declares a dynamically typed column, which is read as a [`Value`].
impl TypedColumn for ty::Any {
    type Column<'stmt> = Value<'stmt>;
}

macro_rules! implement_owned {
    ($($(#[$meta:meta])* $({$($generics:tt)*})? $ty:ty),* $(,)?) => {
        $(
            $(#[$meta])*
            impl $(<$($generics)*>)? TypedColumn for $ty {
                type Column<'stmt> = Self;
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
}

impl<T> TypedRow for T
where
    T: TypedColumn,
{
    type Row<'stmt> = T::Column<'stmt>;
}

impl TypedRow for () {
    type Row<'stmt> = ();
}

macro_rules! implement_tuple {
    ($count:literal $(, $ty:ident $var:ident $value0:literal $value1:literal)* $(,)?) => {
        impl<$($ty,)*> TypedRow for ($($ty,)*)
        where
            $($ty: TypedColumn,)*
        {
            type Row<'stmt> = ($($ty::Column<'stmt>,)*);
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
    fn bind_value(&self, _: &mut Statement, _: Index) -> Result<(), Error> {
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
    fn bind(&self, _: &mut Statement) -> Result<(), Error> {
        match self.never {}
    }
}
