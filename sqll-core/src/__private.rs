//! Items used by the `sqll` crate, which are not part of the public API.
//!
//! An `sqll` which has already been published can be used with any later 1.x of
//! this crate, so nothing here can be removed or changed.

use crate::ty::Type;
use crate::{Column, Columns, Result};

// The traits without the derives of the same name. Those are exported next to
// the traits when the `derive` feature is enabled by any crate, and would then
// collide with the derives `sqll` exports.
pub use crate::bind::Bind;
pub use crate::bind_value::BindValue;
pub use crate::from_column::FromColumn;
pub use crate::row::Row;

/// The derives whose generated code uses `::sqll`.
///
/// They come from here so that `sqll` always gets the ones which belong to this
/// version.
#[cfg(feature = "derive")]
pub mod derives {
    pub use sqll_core_macros::{Bind, BindValue, FromColumn, Row};
}

/// Check and read a single column, attaching the column to any error raised by
/// the [`FromColumn`] implementation.
///
/// [`FromColumn`]: crate::FromColumn
#[inline]
pub fn read_column<'stmt, S, T>(stmt: &'stmt mut S, column: Column) -> Result<T>
where
    S: ?Sized + Columns,
    T: FromColumn<'stmt>,
{
    let index = T::Type::check(stmt, column)?;
    let stmt: &'stmt S = stmt;
    T::from_column(stmt, index).map_err(|e| e.with_column(stmt, column))
}
