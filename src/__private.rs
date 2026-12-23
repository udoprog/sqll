//! Implementation details of the derives, which are not part of the public API.

use core::marker::PhantomData;

#[cfg(all(feature = "typed", feature = "pool"))]
use crate::Connection;
#[cfg(feature = "typed")]
use crate::{Bind, TypedRow, TypedStatement};
#[cfg(feature = "pool")]
use crate::{PoolError, SendStatement};

/// Checks the type of a field in the `Statements` derive.
///
/// Fields are built through [`TryFrom`], which also has a blanket
/// implementation. So the compiler only reports that `TryFrom` is not
/// implemented, and not which part of a `TypedStatement` is the cause.
///
/// The inherent `check` takes precedence over the one in [`AnyField`], so only
/// a `TypedStatement` has additional bounds.
pub struct Field<T> {
    _marker: PhantomData<T>,
}

#[cfg(feature = "typed")]
impl<I, O> Field<TypedStatement<I, O>> {
    #[inline]
    pub fn check()
    where
        I: Bind,
        O: TypedRow,
    {
    }

    /// Prepare a field of a `#[sql(lazy)]` collection now.
    #[cfg(feature = "pool")]
    #[inline]
    pub fn prepare(field: &mut TypedStatement<I, O>) -> Result<(), PoolError>
    where
        I: Bind,
        O: TypedRow,
    {
        field.prepare_now()
    }

    /// Reset the statement if it has been prepared.
    #[cfg(feature = "pool")]
    #[inline]
    pub fn reset(field: &mut TypedStatement<I, O>) {
        field.reset_now();
    }
}

#[cfg(feature = "pool")]
impl Field<SendStatement> {
    #[inline]
    pub fn reset(field: &mut SendStatement) {
        // NB: This never fails.
        _ = field.reset();
    }
}

pub trait AnyField {
    #[inline]
    fn check() {}

    /// Fields which cannot be lazy are rejected when they are built, so there
    /// is nothing to prepare.
    #[cfg(feature = "pool")]
    #[inline]
    fn prepare<T>(_: &mut T) -> Result<(), PoolError> {
        Ok(())
    }

    /// Other types do not give access to their statement.
    #[cfg(feature = "pool")]
    #[inline]
    fn reset<T>(_: &mut T) {}
}

impl<T> AnyField for Field<T> {}

/// The field of a statement collection a statement was declared on.
#[cfg(feature = "pool")]
#[derive(Clone, Copy)]
pub enum Member {
    Field(&'static str),
    Index(usize),
}

/// A field of a `#[sql(lazy)]` collection, prepared on first use.
#[cfg(all(feature = "typed", feature = "pool"))]
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be prepared lazily",
    label = "only `TypedStatement` fields are supported in a `#[sql(lazy)]` collection"
)]
pub trait LazyField: Sized {
    #[doc(hidden)]
    fn lazy(
        c: &Connection,
        query: &'static str,
        member: Member,
        read_only: bool,
    ) -> Result<Self, PoolError>;
}

#[cfg(all(feature = "typed", feature = "pool"))]
impl<I, O> LazyField for TypedStatement<I, O>
where
    I: Bind,
    O: TypedRow,
{
    #[inline]
    fn lazy(
        c: &Connection,
        query: &'static str,
        member: Member,
        read_only: bool,
    ) -> Result<Self, PoolError> {
        TypedStatement::lazy(c, query, member, read_only)
    }
}

/// Construct a field of a `#[sql(lazy)]` collection.
#[cfg(all(feature = "typed", feature = "pool"))]
#[inline]
pub fn lazy<T>(
    c: &Connection,
    query: &'static str,
    member: Member,
    read_only: bool,
) -> Result<T, PoolError>
where
    T: LazyField,
{
    T::lazy(c, query, member, read_only)
}
