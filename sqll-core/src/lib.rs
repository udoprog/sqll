//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/sqll-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/sqll)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/sqll-core.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/sqll-core)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-sqll--core-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/sqll-core)
//!
//! Stable traits for converting types to and from [SQLite] values.
//!
//! This is what a library depends on to make its types usable with the [`sqll`
//! crate]. The version of `sqll` follows the SQLite library it is built against,
//! while this crate has no dependency on SQLite and stays compatible.
//!
//! * **Derive or implement** `Bind`, `BindValue`, `FromColumn` and `Row`.
//! * **No C library.** Nothing here builds or links SQLite.
//! * **Works without `std`,** and without an allocator.
//!
//! Applications should use `sqll` directly. It exports everything in this crate.
//! Version 0.17 or later is needed for that.
//!
//! <br>
//!
//! ## Usage
//!
//! ```rust
//! use sqll_core::{BindValue, FromColumn, Row};
//!
//! #[derive(Debug, PartialEq, FromColumn, BindValue)]
//! pub struct UserId {
//!     value: i64,
//! }
//!
//! #[derive(Debug, PartialEq, Row)]
//! pub struct User {
//!     pub id: UserId,
//!     pub name: String,
//! }
//! ```
//!
//! Anyone using `sqll` can then use these types with a statement:
//!
//! ```rust
//! # use sqll_core::{BindValue, FromColumn, Row};
//! # #[derive(Debug, PartialEq, FromColumn, BindValue)]
//! # pub struct UserId {
//! #     value: i64,
//! # }
//! # #[derive(Debug, PartialEq, Row)]
//! # pub struct User { pub id: UserId, pub name: String }
//! use sqll::Connection;
//!
//! let c = Connection::open_in_memory()?;
//!
//! c.execute(r#"
//!     CREATE TABLE users (id INTEGER, name TEXT);
//!     INSERT INTO users VALUES (1, 'Alice'), (2, 'Bob');
//! "#)?;
//!
//! let mut stmt = c.prepare("SELECT id, name FROM users WHERE id = ?")?;
//! let user = stmt.first::<User>(UserId { value: 2 })?;
//! assert_eq!(user, Some(User { id: UserId { value: 2 }, name: String::from("Bob") }));
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! The [`Bind`][derive-bind], [`BindValue`][derive-bind-value],
//! [`FromColumn`][derive-from-column] and [`Row`][derive-row] derives list the
//! attributes they support, and link to examples of all of them.
//!
//! <br>
//!
//! ## Features
//!
//! * `std` - Enables `alloc`. Enabled by default.
//! * `alloc` - Implements the traits for owned types such as `String`, and gives
//!   errors a message. Enabled by default.
//! * `derive` - Enables the derives. Enabled by default.
//!
//! A library which supports `no_std` has to use `default-features = false`.
//!
//! <br>
//!
//! ## Compatibility
//!
//! This crate follows [semantic versioning]. A library which uses it has it as a
//! public dependency, so going to a new major version is a breaking change for
//! the library too.
//!
//! These can happen in a minor version:
//!
//! * New constants in [`Code`], when SQLite adds one.
//! * New kinds of [`Value`] and [`OwnedValue`], so expect that no method matches.
//! * New methods in [`Bind`], [`BindValue`], [`FromColumn`], [`Row`],
//!   [`Parameters`] and [`Columns`], which always have a default implementation.
//!   The last two can always be used as trait objects.
//! * New types which implement the traits.
//! * A newer version of Rust being needed.
//!
//! These are not covered at all, so don't depend on them:
//!
//! * Items which are hidden from the documentation.
//! * The text of errors, and what `Debug` prints.
//!
//! [semantic versioning]: https://semver.org
//! [`Bind`]: trait@Bind
//! [`BindValue`]: trait@BindValue
//! [`FromColumn`]: trait@FromColumn
//! [`Row`]: trait@Row
//! [`OwnedValue`]: OwnedValue
//! [SQLite]: https://www.sqlite.org
//! [`sqll` crate]: https://docs.rs/sqll
//! [derive-bind]: derive@Bind
//! [derive-bind-value]: derive@BindValue
//! [derive-from-column]: derive@FromColumn
//! [derive-row]: derive@Row

#![no_std]
#![allow(clippy::module_inception)]
#![allow(clippy::new_without_default)]
#![warn(rustdoc::broken_intra_doc_links)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "alloc")]
extern crate alloc;

#[doc(hidden)]
pub mod __derive;
#[doc(hidden)]
pub mod __private;
mod bind;
mod bind_value;
mod code;
mod column;
mod error;
mod fixed_blob;
mod fixed_text;
mod from_column;
mod from_unsized_column;
mod index;
mod null;
#[cfg(feature = "alloc")]
mod owned_value;
mod row;
mod statement;
mod text;
pub mod ty;
mod typed_row;
mod utils;
mod value;
mod value_type;

#[doc(inline)]
pub use self::bind::Bind;
#[doc(inline)]
pub use self::bind_value::BindValue;
#[doc(inline)]
pub use self::code::Code;
#[doc(inline)]
pub use self::column::Column;
#[doc(inline)]
pub use self::error::{CapacityError, Error, Result};
#[doc(inline)]
pub use self::fixed_blob::FixedBlob;
#[doc(inline)]
pub use self::fixed_text::FixedText;
#[doc(inline)]
pub use self::from_column::FromColumn;
#[doc(inline)]
pub use self::from_unsized_column::FromUnsizedColumn;
#[doc(inline)]
pub use self::index::Index;
#[doc(inline)]
pub use self::null::Null;
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
#[doc(inline)]
pub use self::owned_value::OwnedValue;
#[doc(inline)]
pub use self::row::Row;
#[doc(inline)]
pub use self::statement::{Columns, Parameters};
#[doc(inline)]
pub use self::text::Text;
#[doc(inline)]
pub use self::typed_row::{Ref, TypedColumn, TypedRow};
#[doc(inline)]
pub use self::value::Value;
#[doc(inline)]
pub use self::value_type::ValueType;

/// Derive macro for [`Bind`](trait@Bind).
///
/// Each field is bound with [`BindValue`](trait@BindValue), in order.
///
/// Attributes on the struct:
///
/// * `#[sql(crate)]` - Use the current crate instead of `::sqll_core`.
/// * `#[sql(crate = <path>)]` - Use the crate at the given path.
/// * `#[sql(named)]` - Bind each field to the parameter with its name, such as
///   `:name`.
///
/// Attributes on a field:
///
/// * `#[sql(index = <integer>)]` - Bind to the parameter with this index, starting
///   at `0`. Fields after it continue from there.
/// * `#[sql(name = c"..")]` - Bind to the parameter with this name, including its
///   prefix.
///
/// The crate which is used has to export everything in this one with
/// `pub use sqll_core::*`, since the generated code also uses items which are not
/// documented.
///
/// See [the same derive in `sqll`][sqll] for examples. That one uses `::sqll`
/// instead of `::sqll_core`.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.Bind.html
///
/// # Examples
///
/// ```
/// use sqll_core::Bind;
///
/// #[derive(Bind)]
/// struct Person<'a> {
///     name: &'a str,
///     age: u32,
/// }
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::BindCore as Bind;

/// Derive macro for [`Row`](trait@Row).
///
/// Each field is read with [`FromColumn`](trait@FromColumn), in order.
///
/// Attributes on the struct:
///
/// * `#[sql(crate)]` - Use the current crate instead of `::sqll_core`.
/// * `#[sql(crate = <path>)]` - Use the crate at the given path.
/// * `#[sql(marker = <name>)]` - Generate a type with this name which declares the
///   row, see [`TypedRow`].
/// * `#[sql(named)]` - Has no effect, it is for [`Bind`](derive@Bind).
///
/// Attributes on a field:
///
/// * `#[sql(index = <integer>)]` - Read the column with this index, starting at
///   `0`. Fields after it continue from there.
/// * `#[sql(name = c"..")]` - Has no effect, it is for [`Bind`](derive@Bind).
///
/// The crate which is used has to export everything in this one with
/// `pub use sqll_core::*`, since the generated code also uses items which are not
/// documented.
///
/// See [the same derive in `sqll`][sqll] for examples. That one uses `::sqll`
/// instead of `::sqll_core`.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.Row.html
///
/// # Examples
///
/// ```
/// use sqll_core::Row;
///
/// #[derive(Row)]
/// struct Person<'a> {
///     name: &'a str,
///     age: u32,
/// }
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::RowCore as Row;

/// Derive macro for [`FromColumn`](trait@FromColumn).
///
/// The type is a struct with one field, or an enum without any fields.
///
/// Attributes on the type:
///
/// * `#[sql(crate)]` - Use the current crate instead of `::sqll_core`.
/// * `#[sql(crate = <path>)]` - Use the crate at the given path.
/// * `#[sql(marker = <name>)]` - Generate a type with this name which declares the
///   column, see [`TypedColumn`].
/// * `#[sql(transparent)]` - Has no effect on a struct, which always uses its
///   field.
/// * `#[sql(integer)]` - Store an enum as an integer.
/// * `#[sql(text)]` - Store an enum as text.
/// * `#[sql(rename_all = "..")]` - Convert the names of the variants, to
///   `"lowercase"`, `"UPPERCASE"`, `"snake_case"`, `"SCREAMING_SNAKE_CASE"` or
///   `"kebab-case"`.
///
/// Attributes on a variant:
///
/// * `#[sql(value = <integer>)]` - The integer to store instead of the
///   discriminant.
/// * `#[sql(rename = "..")]` - The text to store instead of the name.
/// * `#[sql(other)]` - Read any value which matches no variant as this one.
///
/// The crate which is used has to export everything in this one with
/// `pub use sqll_core::*`, since the generated code also uses items which are not
/// documented.
///
/// See [the same derive in `sqll`][sqll] for examples. That one uses `::sqll`
/// instead of `::sqll_core`.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.FromColumn.html
///
/// # Examples
///
/// ```
/// use sqll_core::FromColumn;
///
/// #[derive(FromColumn)]
/// struct UserId {
///     value: i64,
/// }
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::FromColumnCore as FromColumn;

/// Derive macro for [`BindValue`](trait@BindValue).
///
/// This also implements [`Bind`](trait@Bind) for binding it as the only parameter.
///
/// The type is a struct with one field, or an enum without any fields.
///
/// Attributes on the type:
///
/// * `#[sql(crate)]` - Use the current crate instead of `::sqll_core`.
/// * `#[sql(crate = <path>)]` - Use the crate at the given path.
/// * `#[sql(marker = <name>)]` - Has no effect, it is for
///   [`FromColumn`](derive@FromColumn).
/// * `#[sql(transparent)]` - Has no effect on a struct, which always uses its
///   field.
/// * `#[sql(integer)]` - Store an enum as an integer.
/// * `#[sql(text)]` - Store an enum as text.
/// * `#[sql(rename_all = "..")]` - Convert the names of the variants, to
///   `"lowercase"`, `"UPPERCASE"`, `"snake_case"`, `"SCREAMING_SNAKE_CASE"` or
///   `"kebab-case"`.
///
/// Attributes on a variant:
///
/// * `#[sql(value = <integer>)]` - The integer to store instead of the
///   discriminant.
/// * `#[sql(rename = "..")]` - The text to store instead of the name.
/// * `#[sql(other)]` - Read any value which matches no variant as this one.
///
/// The crate which is used has to export everything in this one with
/// `pub use sqll_core::*`, since the generated code also uses items which are not
/// documented.
///
/// See [the same derive in `sqll`][sqll] for examples. That one uses `::sqll`
/// instead of `::sqll_core`.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.BindValue.html
///
/// # Examples
///
/// ```
/// use sqll_core::BindValue;
///
/// #[derive(BindValue)]
/// struct UserId {
///     value: i64,
/// }
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::BindValueCore as BindValue;
