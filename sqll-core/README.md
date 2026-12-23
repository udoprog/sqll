# sqll-core

[<img alt="github" src="https://img.shields.io/badge/github-udoprog/sqll-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/sqll)
[<img alt="crates.io" src="https://img.shields.io/crates/v/sqll-core.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/sqll-core)
[<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-sqll--core-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/sqll-core)
[<img alt="build status" src="https://img.shields.io/github/actions/workflow/status/udoprog/sqll/ci.yml?branch=main&style=for-the-badge" height="20">](https://github.com/udoprog/sqll/actions?query=branch%3Amain)

Stable traits for converting types to and from [SQLite] values.

This is what a library depends on to make its types usable with the [`sqll`
crate]. The version of `sqll` follows the SQLite library it is built against,
while this crate has no dependency on SQLite and stays compatible.

* **Derive or implement** `Bind`, `BindValue`, `FromColumn` and `Row`.
* **No C library.** Nothing here builds or links SQLite.
* **Works without `std`,** and without an allocator.

Applications should use `sqll` directly. It exports everything in this crate.
Version 0.17 or later is needed for that.

<br>

## Usage

```rust
use sqll_core::{BindValue, FromColumn, Row};

#[derive(Debug, PartialEq, FromColumn, BindValue)]
pub struct UserId {
    value: i64,
}

#[derive(Debug, PartialEq, Row)]
pub struct User {
    pub id: UserId,
    pub name: String,
}
```

Anyone using `sqll` can then use these types with a statement:

```rust
use sqll::Connection;

let c = Connection::open_in_memory()?;

c.execute(r#"
    CREATE TABLE users (id INTEGER, name TEXT);
    INSERT INTO users VALUES (1, 'Alice'), (2, 'Bob');
"#)?;

let mut stmt = c.prepare("SELECT id, name FROM users WHERE id = ?")?;
let user = stmt.first::<User>(UserId { value: 2 })?;
assert_eq!(user, Some(User { id: UserId { value: 2 }, name: String::from("Bob") }));
```

The [`Bind`][derive-bind], [`BindValue`][derive-bind-value],
[`FromColumn`][derive-from-column] and [`Row`][derive-row] derives list the
attributes they support, and link to examples of all of them.

<br>

## Features

* `std` - Enables `alloc`. Enabled by default.
* `alloc` - Implements the traits for owned types such as `String`, and gives
  errors a message. Enabled by default.
* `derive` - Enables the derives. Enabled by default.

A library which supports `no_std` has to use `default-features = false`.

<br>

## Compatibility

This crate follows [semantic versioning]. A library which uses it has it as a
public dependency, so going to a new major version is a breaking change for
the library too.

These can happen in a minor version:

* New constants in [`Code`], when SQLite adds one.
* New kinds of [`Value`] and [`OwnedValue`], so expect that no method matches.
* New methods in [`Bind`], [`BindValue`], [`FromColumn`], [`Row`],
  [`Parameters`] and [`Columns`], which always have a default implementation.
  The last two can always be used as trait objects.
* New types which implement the traits.
* A newer version of Rust being needed.

These are not covered at all, so don't depend on them:

* Items which are hidden from the documentation.
* The text of errors, and what `Debug` prints.

[`Code`]: https://docs.rs/sqll-core/latest/sqll_core/struct.Code.html
[`Columns`]: https://docs.rs/sqll-core/latest/sqll_core/trait.Columns.html
[`Parameters`]: https://docs.rs/sqll-core/latest/sqll_core/trait.Parameters.html
[`Value`]: https://docs.rs/sqll-core/latest/sqll_core/struct.Value.html
[semantic versioning]: https://semver.org
[`Bind`]: https://docs.rs/sqll-core/latest/sqll_core/trait.Bind.html
[`BindValue`]: https://docs.rs/sqll-core/latest/sqll_core/trait.BindValue.html
[`FromColumn`]: https://docs.rs/sqll-core/latest/sqll_core/trait.FromColumn.html
[`Row`]: https://docs.rs/sqll-core/latest/sqll_core/trait.Row.html
[`OwnedValue`]: https://docs.rs/sqll-core/latest/sqll_core/struct.OwnedValue.html
[SQLite]: https://www.sqlite.org
[`sqll` crate]: https://docs.rs/sqll
[derive-bind]: https://docs.rs/sqll-core/latest/sqll_core/derive.Bind.html
[derive-bind-value]: https://docs.rs/sqll-core/latest/sqll_core/derive.BindValue.html
[derive-from-column]: https://docs.rs/sqll-core/latest/sqll_core/derive.FromColumn.html
[derive-row]: https://docs.rs/sqll-core/latest/sqll_core/derive.Row.html
