//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/sqll-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/sqll)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/sqll-core.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/sqll-core)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-sqll--core-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/sqll-core)
//!
//! Stable traits for converting types to and from [SQLite] values.
//!
//! This is what a library depends on to make its types usable with the [`sqll`
//! crate]. The version of `sqll` follows the SQLite library it is built against,
//! while this crate has no dependency on SQLite and only changes when the traits
//! do.
//!
//! * **Derive or implement** `Bind`, `BindValue`, `FromColumn` and `Row`.
//! * **No C library.** Nothing here builds or links SQLite.
//! * **Works without `std`,** and without an allocator.
//!
//! Applications should use `sqll` directly. It exports everything in this crate.
//!
//! <br>
//!
//! ## Usage
//!
//! ```rust
//! use sqll_core::{BindValue, FromColumn, Row};
//!
//! #[derive(Debug, PartialEq, FromColumn, BindValue)]
//! pub struct UserId(i64);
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
//! # pub struct UserId(i64);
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
//! let user = stmt.first::<User>(UserId(2))?;
//! assert_eq!(user, Some(User { id: UserId(2), name: String::from("Bob") }));
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! The attributes of the derives are documented in [`sqll`][derives].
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
//! [SQLite]: https://www.sqlite.org
//! [`sqll` crate]: https://docs.rs/sqll
//! [derives]: https://docs.rs/sqll/latest/sqll/derive.Row.html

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
/// This is the same as [the derive in `sqll`][sqll], which documents the
/// attributes it supports. The only difference is that the generated code uses
/// the `sqll_core` crate by default:
///
/// * `#[sql(crate)]` uses the current crate, for one which exports the items of
///   this crate from its root.
/// * `#[sql(crate = <path>)]` uses the crate at the given path.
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
/// This is the same as [the derive in `sqll`][sqll], which documents the
/// attributes it supports. The only difference is that the generated code uses
/// the `sqll_core` crate by default:
///
/// * `#[sql(crate)]` uses the current crate, for one which exports the items of
///   this crate from its root.
/// * `#[sql(crate = <path>)]` uses the crate at the given path.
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
/// This is the same as [the derive in `sqll`][sqll], which documents the
/// attributes it supports. The only difference is that the generated code uses
/// the `sqll_core` crate by default:
///
/// * `#[sql(crate)]` uses the current crate, for one which exports the items of
///   this crate from its root.
/// * `#[sql(crate = <path>)]` uses the crate at the given path.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.FromColumn.html
///
/// # Examples
///
/// ```
/// use sqll_core::FromColumn;
///
/// #[derive(FromColumn)]
/// struct UserId(i64);
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::FromColumnCore as FromColumn;

/// Derive macro for [`BindValue`](trait@BindValue).
///
/// This is the same as [the derive in `sqll`][sqll], which documents the
/// attributes it supports. The only difference is that the generated code uses
/// the `sqll_core` crate by default:
///
/// * `#[sql(crate)]` uses the current crate, for one which exports the items of
///   this crate from its root.
/// * `#[sql(crate = <path>)]` uses the crate at the given path.
///
/// [sqll]: https://docs.rs/sqll/latest/sqll/derive.BindValue.html
///
/// # Examples
///
/// ```
/// use sqll_core::BindValue;
///
/// #[derive(BindValue)]
/// struct UserId(i64);
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
#[doc(inline)]
pub use sqll_core_macros::BindValueCore as BindValue;
