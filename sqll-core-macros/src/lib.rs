//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/sqll-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/sqll)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/sqll-core-macros.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/sqll-core-macros)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-sqll--core--macros-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/sqll-core-macros)
//!
//! Derives for the traits of [`sqll-core`]. Use them through [`sqll-core`] or
//! [`sqll`], which also document them. This crate has no stable interface of its
//! own, and each version only works with the same version of [`sqll-core`].
//!
//! * `Bind` binds a struct to the parameters of a statement.
//! * `Row` reads a struct from the columns of a row.
//! * `BindValue` binds a type as a single value.
//! * `FromColumn` reads a type from a single column.
//!
//! ```
//! use sqll_core::{Bind, Row};
//!
//! #[derive(Bind, Row)]
//! struct User {
//!     name: String,
//! }
//! ```
//!
//! [`sqll-core`]: https://docs.rs/sqll-core
//! [`sqll`]: https://docs.rs/sqll

mod attr;
mod implement;
mod krate;
mod marker;
mod value;

use self::krate::Krate;

#[proc_macro_derive(Row, attributes(sql))]
pub fn row(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    implement::expand(input.into(), implement::What::Row, Krate::Sqll).into()
}

#[proc_macro_derive(Bind, attributes(sql))]
pub fn bind(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    implement::expand(input.into(), implement::What::Bind, Krate::Sqll).into()
}

#[proc_macro_derive(FromColumn, attributes(sql))]
pub fn from_column(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    value::expand(input.into(), value::What::FromColumn, Krate::Sqll).into()
}

#[proc_macro_derive(BindValue, attributes(sql))]
pub fn bind_value(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    value::expand(input.into(), value::What::BindValue, Krate::Sqll).into()
}

// A derive cannot tell which crate it was imported through, so `sqll` exports
// the ones above, and `sqll-core` exports these under the same names.

#[doc(hidden)]
#[proc_macro_derive(RowCore, attributes(sql))]
pub fn row_core(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    implement::expand(input.into(), implement::What::Row, Krate::Core).into()
}

#[doc(hidden)]
#[proc_macro_derive(BindCore, attributes(sql))]
pub fn bind_core(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    implement::expand(input.into(), implement::What::Bind, Krate::Core).into()
}

#[doc(hidden)]
#[proc_macro_derive(FromColumnCore, attributes(sql))]
pub fn from_column_core(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    value::expand(input.into(), value::What::FromColumn, Krate::Core).into()
}

#[doc(hidden)]
#[proc_macro_derive(BindValueCore, attributes(sql))]
pub fn bind_value_core(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    value::expand(input.into(), value::What::BindValue, Krate::Core).into()
}
