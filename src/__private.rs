//! Implementation details of the derives, which are not part of the public API.

use core::marker::PhantomData;

#[cfg(feature = "typed")]
use crate::{Bind, TypedRow, TypedStatement};

/// Checks the type of a field in the `Statements` derive.
///
/// Fields are built through [`TryFrom`], which also has a blanket
/// implementation. So the compiler only reports that `TryFrom` is not
/// implemented, and not which part of a `TypedStatement` is the cause.
///
/// The inherent `check` takes precedence over the one in [`AnyField`], so only
/// a `TypedStatement` has additional bounds.
pub struct Field<T>(PhantomData<T>);

#[cfg(feature = "typed")]
impl<I, O> Field<TypedStatement<I, O>> {
    #[inline]
    pub fn check()
    where
        I: Bind,
        O: TypedRow,
    {
    }
}

pub trait AnyField {
    #[inline]
    fn check() {}
}

impl<T> AnyField for Field<T> {}
