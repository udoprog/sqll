//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/sqll-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/sqll)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/sqll.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/sqll)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-sqll-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/sqll)
//!
//! Efficient interface to [SQLite] that doesn't get in your way.
//!
//! <br>
//!
//! ## Usage
//!
//! The two primary methods to interact with an SQLite database through this
//! crate are [`execute`] and [`prepare`].
//!
//! The [`execute`] function is used for batch statements, and allows for
//! multiple queries to be specified. [`prepare`] only allows for a single
//! statement to be specified, but in turn permits [reading rows] and [binding
//! query parameters].
//!
//! Special consideration needs to be taken about the thread safety of
//! connections. You can read more about that in the [`OpenOptions`]
//! documentation.
//!
//! You can find simple examples of this below.
//!
//! <br>
//!
//! #### Examples
//!
//! * [`examples/persons.rs`] - A simple table with users, a primary key,
//!   inserting and querying.
//! * [`examples/axum.rs`] - Create an in-memory database connection and serve
//!   it using [`axum`]. This showcases how to properly handle external
//!   synchronization for the best performance in a real-world scenario.
//! * [`examples/tokio_async.rs`] - Using `sqll` in an asynchronous context with
//!   `tokio`.
//! * [`examples/pool.rs`] - Using the high-level [`Pool`] to share read-only
//!   connections and serialize writes from asynchronous tasks.
//!
//! <br>
//!
//! #### Connecting and querying
//!
//! Here is a simple example of setting up an in-memory connection, creating a
//! table, inserting and querying back some rows:
//!
//! ```
//! use sqll::{Connection, Result};
//!
//! let c = Connection::open_in_memory()?;
//!
//! c.execute(r#"
//!     CREATE TABLE users (name TEXT, age INTEGER);
//!
//!     INSERT INTO users VALUES ('Alice', 42);
//!     INSERT INTO users VALUES ('Bob', 52);
//! "#)?;
//!
//! let results = c.prepare("SELECT name, age FROM users ORDER BY age")?
//!     .iter::<(String, u32)>()
//!     .collect::<Result<Vec<_>>>()?;
//!
//! assert_eq!(results, [("Alice".to_string(), 42), ("Bob".to_string(), 52)]);
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### The [`Row`] trait.
//!
//! The [`Row`] trait can be used to conveniently read rows from a statement
//! using [`next`]. It can be conveniently implemented using the [`Row`
//! derive].
//!
//! ```
//! use sqll::{Connection, Row};
//!
//! #[derive(Row)]
//! struct Person<'stmt> {
//!     name: &'stmt str,
//!     age: u32,
//! }
//!
//! let mut c = Connection::open_in_memory()?;
//!
//! c.execute(r#"
//!     CREATE TABLE users (name TEXT, age INTEGER);
//!
//!     INSERT INTO users VALUES ('Alice', 42);
//!     INSERT INTO users VALUES ('Bob', 52);
//! "#)?;
//!
//! let mut results = c.prepare("SELECT name, age FROM users ORDER BY age")?;
//!
//! while let Some(person) = results.next::<Person<'_>>()? {
//!     println!("{} is {} years old", person.name, person.age);
//! }
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### The [`Bind`] trait.
//!
//! The [`Bind`] trait can be used to conveniently [`bind`](Statement::bind) parameters to
//! prepared statements, and it can conveniently be implemented for structs
//! using the [`Bind` derive].
//!
//! ```
//! use sqll::{Bind, Connection, Row};
//!
//! #[derive(Bind, Row, PartialEq, Debug)]
//! #[sql(named)]
//! struct Person<'stmt> {
//!     name: &'stmt str,
//!     age: u32,
//! }
//!
//! let c = Connection::open_in_memory()?;
//!
//! c.execute(r#"
//!    CREATE TABLE persons (name TEXT, age INTEGER);
//! "#)?;
//!
//! let mut stmt = c.prepare("INSERT INTO persons (name, age) VALUES (:name, :age)")?;
//!
//! stmt.execute(Person { name: "Alice", age: 30 })?;
//!
//! stmt.execute(Person { name: "Bob", age: 40 })?;
//!
//! let mut query = c.prepare("SELECT name, age FROM persons ORDER BY age")?;
//!
//! let p = query.next::<Person<'_>>()?;
//! assert_eq!(p, Some(Person { name: "Alice", age: 30 }));
//!
//! let p = query.next::<Person<'_>>()?;
//! assert_eq!(p, Some(Person { name: "Bob", age: 40 }));
//!
//! query.reset()?;
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### Efficient use of prepared Statements
//!
//! Correct handling of prepared statements is crucial to get good performance
//! out of sqlite. They contain all the state associated with a query and are
//! expensive to construct so they should be re-used.
//!
//! Using a [`PrepareWith::persistent`] prepared statement to perform multiple
//! queries:
//!
//! ```
//! use sqll::Connection;
//!
//! let c = Connection::open_in_memory()?;
//!
//! c.execute(r#"
//!     CREATE TABLE users (name TEXT, age INTEGER);
//!
//!     INSERT INTO users VALUES ('Alice', 42);
//!     INSERT INTO users VALUES ('Bob', 52);
//! "#)?;
//!
//! let mut stmt = c.prepare_with("SELECT * FROM users WHERE age > ?")
//!     .persistent()
//!     .build()?;
//!
//! let mut rows = Vec::new();
//!
//! for age in [40, 50] {
//!     stmt.bind(age)?;
//!
//!     while let Some(row) = stmt.next::<(String, i64)>()? {
//!         rows.push(row);
//!     }
//!
//!     stmt.reset()?;
//! }
//!
//! let expected = vec![
//!     (String::from("Alice"), 42),
//!     (String::from("Bob"), 52),
//!     (String::from("Bob"), 52),
//! ];
//!
//! assert_eq!(rows, expected);
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### Transactions
//!
//! [`Connection::transaction`] runs a closure inside of a transaction, committing
//! it if the closure returns `Ok` and rolling it back if it returns `Err` or
//! panics. It uses `BEGIN IMMEDIATE`, which takes the write lock up front where
//! the busy timeout applies, see [`TransactionBehavior`] for why that is the right
//! default for writers. [`ExclusiveGuard::transaction`] does the same for the write
//! side of a [`Pool`].
//!
//! Transactions do not nest, so code running inside of one must not `BEGIN` its own.
//! [`Connection::savepoint`] gives it a nested scope instead, rolled back on its own
//! if it fails while the enclosing transaction carries on.
//!
//! ```
//! use sqll::{Connection, Error};
//!
//! let c = Connection::open_in_memory()?;
//! c.execute("CREATE TABLE users (name TEXT, age INTEGER)")?;
//!
//! let result = c.transaction(|c| {
//!     c.execute("INSERT INTO users VALUES ('Alice', 42)")?;
//!     Err::<(), _>(Error::custom("changed my mind"))
//! });
//!
//! assert!(result.is_err());
//!
//! let mut stmt = c.prepare("SELECT COUNT(*) FROM users")?;
//! assert_eq!(stmt.first::<i64>(())?, Some(0));
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### Migrations and schema checks
//!
//! [`Migrations`] applies ordered SQL migrations once each, recording them in a
//! table. [`Schema`] describes the resulting schema so a test can check that the
//! migrations produce the same tables, columns, indexes and foreign keys as a
//! reference schema, with a readable list of what differs when they do not.
//!
//! ```
//! use sqll::{Connection, Migrations, Schema};
//!
//! const MIGRATIONS: &[(&str, &str)] = &[
//!     ("0001_users", "CREATE TABLE users (name TEXT)"),
//!     ("0002_email", "ALTER TABLE users ADD COLUMN email TEXT"),
//! ];
//!
//! const SCHEMA: &str = "CREATE TABLE users (name TEXT, email TEXT)";
//!
//! let c = Connection::open_in_memory()?;
//! Migrations::new().run(&c, MIGRATIONS.iter().copied())?;
//!
//! let diff = Schema::describe(&c)?.diff(&Schema::from_sql(SCHEMA)?);
//! assert!(diff.is_empty(), "schema differs:\n{diff}");
//! # Ok::<_, sqll::Error>(())
//! ```
//!
//! <br>
//!
//! #### Use in asynchronous contexts
//!
//! Since sqlite is a synchronous library, any work has to be deferred to a
//! thread pool such as the one provided by [`tokio::task::spawn_blocking`]. The
//! [`Pool`] takes care of this: [`Pool::read`] and [`Pool::write`] run a closure
//! with one of its connections on a blocking thread, without any `unsafe`. See
//! [`examples/pool.rs`] for a complete example.
//!
//! Without a pool, the [`Statement`] object has to be `Send` and accesses to it
//! synchronized. [`Statement::into_send`] makes it `Send`, but is `unsafe` since
//! correct behavior depends on the build and runtime configuration of the
//! sqlite library in use. See the [`tokio_async` example] for how to do this.
//!
//! <br>
//!
//! ## Integrating with `sqll`
//!
//! A library which wants its types to work with this crate should depend on
//! [`sqll-core`] instead, which is a stable interface that does not depend on
//! SQLite:
//!
//! ```toml
//! [dependencies]
//! sqll-core = "1.0"
//! ```
//!
//! It has the [`Bind`], [`BindValue`], [`FromColumn`] and [`Row`] traits and their
//! derives:
//!
//! ```rust
//! use sqll_core::{BindValue, FromColumn};
//!
//! #[derive(BindValue, FromColumn)]
//! pub struct UserId {
//!     value: i64,
//! }
//! ```
//!
//! These are the same traits as the ones exported here, so an application only
//! needs `sqll` to use such types, and can update it without waiting for the
//! library.
//!
//! Implementing the traits through `sqll` works too, but ties the library to that
//! version of it. Only one version of `sqll` can be part of a program since it
//! links to SQLite, so an application could then not update until the library
//! does.
//!
//! <br>
//!
//! ## Features
//!
//! The default features are `std`, `derive`, `threadsafe`, `pool` and `typed`.
//! Each item which needs a feature is marked with it in the documentation.
//!
//! * `std` - Enable usage of the Rust standard library. Enabled by default.
//!   Needed by the functions which open a database from a [`Path`], such as
//!   [`Connection::open`], [`OpenOptions::open`], [`PoolBuilder::open`],
//!   [`Pool::new`] and [`Prepared::open`]. Without it, open databases by a C
//!   string through [`Connection::open_c_str`], [`OpenOptions::open_c_str`],
//!   [`PoolBuilder::open_c_str`], [`Pool::new_c_str`] and
//!   [`Prepared::open_c_str`], or in memory.
//! * `alloc` - Enable usage of the Rust alloc library. Enabled by default
//!   through `std`, and also enabled by `pool`. The crate builds without it,
//!   but APIs which need to allocate are then unavailable, such as
//!   [`OwnedBytes`], [`OwnedValue`], [`Migrations`], [`Schema`], [`Error::get_ref`],
//!   [`Connection::serialize`], [`Connection::deserialize`],
//!   [`Connection::busy_handler`] and reading or binding `String`, `Vec<u8>`
//!   and `Box<T>`. Errors then keep only their [`Code`], and drop their message,
//!   source and column context.
//! * `derive` - Add a dependency to and re-export of the [`Row` derive],
//!   [`Bind` derive], [`FromColumn` derive] and [`BindValue` derive] macros, and
//!   with `pool` the [`Statements` derive]. Enabled by default.
//! * `bundled` - Use a bundled version of sqlite. The bundle is provided by the
//!   [`sqll-sys`] crate and the sqlite version used is part of the build
//!   metadata of that crate[^sqll-sys].
//! * `threadsafe` - Enable usage of sqlite with the threadsafe option set. We
//!   assume any system level libraries have this build option enabled, and
//!   opening a connection fails if they do not. Enabled by default. With it
//!   `Connection` implements `Send`, and every connection is opened in the
//!   "serialized" threading mode, so [`OpenOptions::no_mutex`] has no effect and
//!   is deprecated, and the unsafe [`OpenOptions::no_mutex_unchecked`] is needed
//!   to avoid the per-connection mutex. It also enables the methods of the
//!   [`Pool`] guards which hand out their [`Connection`], such as
//!   [`ExclusiveGuard::transaction`]. If `threadsafe` is disabled, `Connection`
//!   does not implement `Send`. But it is also important to understand that if
//!   this option is not set together with `bundled`, sqlite is built without
//!   thread safety and **may not be used by multiple threads at all** even if
//!   threads have distinct connections[^sqll-sys]. A system library is linked
//!   as it is either way.
//! * `strict` - Enable usage of sqlite with the strict compiler options
//!   enabled[^sqll-sys].
//! * `pool` - Enable the high-level connection [`Pool`], [`Pool::read`] and
//!   [`Pool::write`] which run a closure on a blocking thread, and [`Prepared`]
//!   for using a collection of statements without a pool. With `derive` it also
//!   enables the [`Statements` derive] for declaring such reusable collections
//!   of prepared statements. Implies `alloc`, and pulls in a dependency on the
//!   `sync` and `rt` features of [`tokio`]. Enabled by default.
//! * `typed` - Enable [`TypedStatement`] and the [`typed`] module, wrappers
//!   around statements which encode their bind parameter and column counts in
//!   the type system and reset themselves between uses. Rows can borrow from
//!   the statement by declaring columns as [`Ref`]. Used by the [`Statements`
//!   derive]. Enabled by default.
//!
//! The rest of the crate needs no feature of its own, including
//! [`Connection::transaction`], [`JournalMode`] and [`Synchronous`], and the
//! [`FromColumn`], [`BindValue`], [`Bind`] and [`Row`] traits. A crate which only
//! implements those traits should depend on [`sqll-core`], see
//! [Integrating with `sqll`](#integrating-with-sqll).
//!
//! [^sqll-sys]: This is a forwarded sqll-sys option, see [`sqll_sys`].
//!
//! <br>
//!
//! ## License
//!
//! This is a rewrite of the [`sqlite` crate], and components used from there
//! have been copied under the MIT license.
//!
//! [`axum`]: https://docs.rs/axum
//! [`Bind` derive]: derive@Bind
//! [`BindValue`]: trait@BindValue
//! [`BindValue` derive]: derive@BindValue
//! [`Bind`]: trait@Bind
//! [`Code`]: Code
//! [`Connection`]: Connection
//! [`Connection::busy_handler`]: Connection::busy_handler
//! [`Connection::open`]: Connection::open
//! [`Connection::open_c_str`]: Connection::open_c_str
//! [`Connection::transaction`]: Connection::transaction
//! [`Connection::savepoint`]: Connection::savepoint
//! [`Connection::deserialize`]: Connection::deserialize
//! [`Connection::serialize`]: Connection::serialize
//! [`Error::get_ref`]: Error::get_ref
//! [`ExclusiveGuard::transaction`]: ExclusiveGuard::transaction
//! [`examples/axum.rs`]: https://github.com/udoprog/sqll/blob/main/examples/axum.rs
//! [`examples/persons.rs`]: https://github.com/udoprog/sqll/blob/main/examples/persons.rs
//! [`examples/pool.rs`]: https://github.com/udoprog/sqll/blob/main/examples/pool.rs
//! [`examples/tokio_async.rs`]: https://github.com/udoprog/sqll/blob/main/examples/tokio_async.rs
//! [`execute`]: Connection::execute
//! [`FromColumn`]: trait@FromColumn
//! [`FromColumn` derive]: derive@FromColumn
//! [`JournalMode`]: JournalMode
//! [`Migrations`]: Migrations
//! [`next`]: Statement::next
//! [`OpenOptions`]: OpenOptions#thread-safety
//! [`OpenOptions::no_mutex`]: OpenOptions::no_mutex
//! [`OpenOptions::no_mutex_unchecked`]: OpenOptions::no_mutex_unchecked
//! [`OpenOptions::open`]: OpenOptions::open
//! [`OpenOptions::open_c_str`]: OpenOptions::open_c_str
//! [`OwnedBytes`]: OwnedBytes
//! [`OwnedValue`]: OwnedValue
//! [`Path`]: std::path::Path
//! [`Pool`]: Pool
//! [`Prepared`]: Prepared
//! [`Prepared::open`]: Prepared::open
//! [`Prepared::open_c_str`]: Prepared::open_c_str
//! [`Pool::new`]: Pool::new
//! [`Pool::new_c_str`]: Pool::new_c_str
//! [`Pool::read`]: Pool::read
//! [`Pool::write`]: Pool::write
//! [`PoolBuilder::open`]: PoolBuilder::open
//! [`PoolBuilder::open_c_str`]: PoolBuilder::open_c_str
//! [`Statements` derive]: derive@Statements
//! [`Synchronous`]: Synchronous
//! [`tokio`]: tokio
//! [`prepare`]: Connection::prepare
//! [`PrepareWith::persistent`]: PrepareWith::persistent
//! [`Ref`]: Ref
//! [`Row` derive]: derive@Row
//! [`Row`]: trait@Row
//! [`Schema`]: Schema
//! [`sqlite` crate]: https://github.com/stainless-steel/sqlite
//! [`sqll-core`]: sqll_core
//! [`sqll-sys`]: https://crates.io/crates/sqll-sys
//! [`Statement::into_send`]: Statement::into_send
//! [`Statement`]: Statement
//! [`TransactionBehavior`]: TransactionBehavior
//! [`tokio_async` example]: https://github.com/udoprog/sqll/blob/main/examples/tokio_async.rs
//! [`tokio::task::spawn_blocking`]: tokio::task::spawn_blocking
//! [`TypedStatement`]: TypedStatement
//! [`typed`]: crate::typed
//! [binding query parameters]: Statement::bind
//! [reading rows]: Statement::next
//! [SQLite]: https://www.sqlite.org

#![no_std]
#![allow(clippy::module_inception)]
#![allow(clippy::new_without_default)]
#![allow(clippy::should_implement_trait)]
#![warn(rustdoc::broken_intra_doc_links)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(test)]
mod tests;

#[cfg(feature = "pool")]
#[doc(hidden)]
pub mod __private;
#[cfg(feature = "alloc")]
mod busy;
mod bytes;
mod connection;
mod error;
mod ffi;
#[cfg(feature = "alloc")]
mod migrations;
mod open_options;
#[cfg(feature = "alloc")]
mod owned_bytes;
#[cfg(feature = "pool")]
mod pool;
#[cfg(feature = "pool")]
mod prepared;
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
pub mod schema;
mod statement;
mod transaction;
#[cfg(feature = "typed")]
#[cfg_attr(docsrs, doc(cfg(feature = "typed")))]
pub mod typed;
mod utils;
mod version;

#[cfg(feature = "pool")]
#[cfg_attr(docsrs, doc(cfg(feature = "pool")))]
#[doc(inline)]
pub use self::pool::{
    ConnectionSetup, EmptySetup, ExclusiveGuard, IsReadOnly, Pool, PoolBuilder, PoolError,
    SharedGuard, Statements,
};

#[cfg(feature = "pool")]
#[cfg_attr(docsrs, doc(cfg(feature = "pool")))]
#[doc(inline)]
pub use self::prepared::Prepared;

#[cfg(feature = "typed")]
#[cfg_attr(docsrs, doc(cfg(feature = "typed")))]
#[doc(inline)]
pub use self::typed::{BoundStatement, TryFromSendStatementError, TypedStatement};

#[doc(hidden)]
pub use sqll_core::__derive;
#[doc(inline)]
pub use sqll_core::__private::{Bind, BindValue, FromColumn, Row};
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
#[doc(inline)]
pub use sqll_core::OwnedValue;
#[doc(inline)]
pub use sqll_core::{
    CapacityError, Code, Column, Columns, Error, FixedBlob, FixedText, FromUnsizedColumn, Index,
    Null, Parameters, Ref, Result, Text, TypedColumn, TypedRow, Value, ValueType, ty,
};

#[doc(inline)]
pub use self::connection::{Connection, Prepare, PrepareWith, SendConnection};
#[doc(inline)]
pub use self::error::{DatabaseNotFound, NotThreadSafe};
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
#[doc(inline)]
pub use self::migrations::Migrations;
#[doc(inline)]
pub use self::open_options::{JournalMode, OpenOptions, Synchronous};
#[doc(inline)]
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
pub use self::owned_bytes::OwnedBytes;
#[cfg(feature = "alloc")]
#[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
#[doc(inline)]
pub use self::schema::Schema;
#[doc(inline)]
pub use self::statement::{SendStatement, State, Statement};
#[doc(inline)]
pub use self::transaction::{Transaction, TransactionBehavior};
#[doc(inline)]
pub use self::version::{lib_version, lib_version_number};

/// Derive macro for [`Bind`].
///
/// This can be used to automatically implement [`Bind`] for a struct and allows
/// the struct to be used for structured binding of multiple parameters into a
/// [`Statement`] using [`bind`].
///
/// This relies on [`BindValue`] being called for each field in the struct. By
/// default the `#[sql(index)]` used starts at 0 and is incremented for each
/// field. This behavior can be modified with attributes.
///
/// Every attribute can be given once.
///
/// This derive also supports convenient use of named parameters through
/// `#[sql(named)]` or a per-field `#[sql(name = ..)]`.
///
/// ```
/// use sqll::Bind;
///
/// #[derive(Bind)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
/// ```
///
/// [`bind`]: Statement::bind
///
/// <br>
///
/// ## Container attributes
///
/// <br>
///
/// #### `#[sql(crate)]` or `#[sql(crate = <path>)]`
///
/// The path of the crate which the generated code uses instead of `::sqll`. This
/// is useful when `sqll` is renamed.
///
/// Without a path, `#[sql(crate)]` uses the current crate.
///
/// Either has to export everything in `sqll` with `pub use sqll::*`, since the
/// generated code also uses items which are not documented.
///
/// ```
/// # extern crate sqll as my_sqll;
/// use my_sqll::Bind;
///
/// #[derive(Bind)]
/// #[sql(crate = ::my_sqll)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
/// ```
///
/// <br>
///
/// #### `#[sql(named)]`
///
/// This attribute makes bindings use field names instead of the default index.
///
/// When using `named`, the default binding names are the field names prefixed
/// with a `:`. So a field named `name` will bind to `:name`.
///
/// ```
/// use sqll::{Bind, Connection};
///
/// #[derive(Bind)]
/// #[sql(named)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///    CREATE TABLE persons (name TEXT, age INTEGER);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO persons (name, age) VALUES (:name, :age)")?;
/// let person = Person { name: "Alice", age: 30 };
/// stmt.bind(person)?;
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// <br>
///
/// ## Field attributes
///
/// <br>
///
/// #### `#[sql(index = ..)]`
///
/// This allows the index being used for a particular field to be overridden. Note
/// that the underlying binding indexes are 1-based, so this is translated to
/// that by adding 1 to the specified index in order to be compatible with other
/// derives.
///
/// Using the same index or name for more than one field is an error.
///
/// ```
/// use sqll::{Bind, Connection};
///
/// #[derive(Bind)]
/// struct Person<'stmt> {
///     #[sql(index = 1)]
///     name: &'stmt str,
///     #[sql(index = 0)]
///     age: u32,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///    CREATE TABLE persons (name TEXT, age INTEGER);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO persons (age, name) VALUES (?, ?)")?;
///
/// stmt.execute(Person { name: "Alice", age: 30 })?;
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// <br>
///
/// #### `#[sql(name = c"..")]`
///
/// This allows for specifying an explicit binding name to use, instead of the
/// default which is to bind by index or a field derived name if `#[sql(named)]`
/// is set.
///
/// Note that the names are literal references to what is expected by the SQLite
/// API, so must be prefixed with `:`. If a string literal is used, it will be
/// checked so that it doesn't contain any null bytes.
///
/// ```
/// use sqll::{Bind, Connection};
///
/// #[derive(Bind)]
/// struct Person<'stmt> {
///     #[sql(name = c":notname")]
///     name: &'stmt str,
///     #[sql(name = c":notage")]
///     age: u32,
/// }
/// # #[derive(Bind)]
/// # struct PersonStr<'stmt> {
/// #     #[sql(name = ":notname")]
/// #     name: &'stmt str,
/// #     #[sql(name = ":notage")]
/// #     age: u32,
/// # }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///    CREATE TABLE persons (name TEXT, age INTEGER);
/// "#)?;
///
/// let mut stmt = c.prepare("INSERT INTO persons (name, age) VALUES (:notname, :notage)")?;
/// stmt.execute(Person { name: "Alice", age: 30 })?;
/// # stmt.execute(PersonStr { name: "Alice", age: 30 })?;
/// # Ok::<_, sqll::Error>(())
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
pub use sqll_core::__private::derives::Bind;

/// Derive macro for [`Row`].
///
/// This can be used to automatically implement [`Row`] for a struct and allows
/// the struct to be constructed from a [`Statement`] using [`next`] or
/// [`iter`].
///
/// This relies on [`FromColumn`] being called to construct each field in the
/// struct. By default the `#[sql(index)]` used starts at `0` and is incremented
/// for each field. This behavior can be modified with attributes.
///
/// ```
/// use sqll::{Connection, Row};
///
/// #[derive(Row)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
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
/// let mut results = c.prepare("SELECT name, age FROM users ORDER BY age")?;
///
/// while let Some(person) = results.next::<Person<'_>>()? {
///     println!("{} is {} years old", person.name, person.age);
/// }
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// [`iter`]: Statement::iter
/// [`next`]: Statement::next
///
/// <br>
///
/// ## Container attributes
///
/// <br>
///
/// #### `#[sql(crate)]` or `#[sql(crate = <path>)]`
///
/// The path of the crate which the generated code uses instead of `::sqll`. This
/// is useful when `sqll` is renamed.
///
/// Without a path, `#[sql(crate)]` uses the current crate.
///
/// Either has to export everything in `sqll` with `pub use sqll::*`, since the
/// generated code also uses items which are not documented.
///
/// ```
/// # extern crate sqll as my_sqll;
/// use my_sqll::Row;
///
/// #[derive(Row)]
/// #[sql(crate = ::my_sqll)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
/// ```
///
/// <br>
///
/// #### `#[sql(marker = ..)]`
///
/// Generates a marker type with the given name, which declares this row in a
/// [`TypedStatement`]. This is needed for structs with a lifetime, since it
/// can't be named in the declaration. Structs without one declare themselves.
///
/// The marker has the same visibility as the struct. The struct must have
/// exactly one lifetime and no other generics.
///
/// ```
/// use sqll::{Connection, Row, Statements, TypedStatement};
///
/// #[derive(Row)]
/// #[sql(marker = PersonRow)]
/// struct Person<'stmt> {
///     name: &'stmt str,
///     age: u32,
/// }
///
/// #[derive(Statements)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: TypedStatement<(), PersonRow>,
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
/// let mut read = Read::build(&mut c)?;
/// let mut all_users = read.all_users.query()?;
///
/// while let Some(person) = all_users.next_row()? {
///     println!("{} is {} years old", person.name, person.age);
/// }
/// # Ok::<_, Box<dyn core::error::Error>>(())
/// ```
///
/// <br>
///
/// ## Field attributes
///
/// <br>
///
/// #### `#[sql(index = ..)]`
///
/// This allows the index being used for a particular field to be overridden.
///
/// Columns can be skipped. A [`TypedStatement`] still requires the query to
/// return every column up to the last one which is read, and none after it.
///
/// ```
/// use sqll::Row;
///
/// #[derive(Row)]
/// struct Person<'stmt> {
///     #[sql(index = 1)]
///     name: &'stmt str,
///     #[sql(index = 0)]
///     age: u32,
/// }
/// ```
///
/// <br>
///
/// #### Missing `#[sql(name)]`?
///
/// Columns are always read by their position. The `#[sql(name = ..)]` and
/// `#[sql(named)]` attributes of the `Bind` derive are accepted, so that both can
/// be derived for the same struct, but do not change how it is read. This is due to the underlying API not efficiently supporting
/// this, and implementing it in `sqll` would either require additional
/// allocations or inefficient per-row lookups.
///
/// Note that it's also not uncommon for column names to simply *not* have a
/// name, such as when computing expressions like `COUNT(*)` or `column + 1`.
///
/// # Errors
///
/// Trying to use the same index multiple times results in an error.
///
/// ```compile_fail
/// use sqll::Row;
///
/// #[derive(Row)]
/// struct InvalidRow {
///     #[sql(index = 0)]
///     a: u32,
///     #[sql(index = 0)]
///     b: u32,
/// }
/// ```
///
/// [`TypedStatement`]: https://docs.rs/sqll/latest/sqll/struct.TypedStatement.html
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
pub use sqll_core::__private::derives::Row;

/// Derive macro for [`FromColumn`].
///
/// This reads a single column into a struct with exactly one field, or into a
/// fieldless enum. It is usually derived together with the [`BindValue`
/// derive], which writes the same representation back, and accepts the same
/// attributes.
///
/// A struct with a single field delegates to that field, so the column is read
/// with the field's own [`FromColumn`] implementation. This is convenient for
/// newtypes over a column type, such as identifiers and timestamps.
///
/// ```
/// use sqll::{BindValue, Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn, BindValue)]
/// struct UserId {
///     value: i64,
/// }
///
/// #[derive(Debug, PartialEq, FromColumn, BindValue)]
/// struct Name<'stmt> {
///     value: &'stmt str,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER, name TEXT);
///
///     INSERT INTO users VALUES (1, 'Alice'), (2, 'Bob');
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT id, name FROM users WHERE id = ?")?;
/// stmt.bind(UserId { value: 2 })?;
///
/// assert_eq!(stmt.next::<(UserId, Name<'_>)>()?, Some((UserId { value: 2 }, Name { value: "Bob" })));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// A fieldless enum is stored either as an integer or as text, which has to be
/// picked with `#[sql(integer)]` or `#[sql(text)]`. A value which matches no
/// variant is an error with the code [`Code::MISMATCH`], unless a variant is
/// marked `#[sql(other)]`.
///
/// ```
/// use sqll::{BindValue, Code, Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn, BindValue)]
/// #[sql(integer)]
/// enum Direction {
///     Input = 1,
///     Output = 2,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE ports (direction INTEGER);
///
///     INSERT INTO ports VALUES (2), (7);
/// "#)?;
///
/// let mut stmt = c.prepare("SELECT direction FROM ports")?;
///
/// assert_eq!(stmt.next::<Direction>()?, Some(Direction::Output));
/// assert_eq!(stmt.next::<Direction>().unwrap_err().code(), Code::MISMATCH);
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// [`BindValue` derive]: derive@crate::BindValue
///
/// <br>
///
/// ## Container attributes
///
/// <br>
///
/// #### `#[sql(crate)]` or `#[sql(crate = <path>)]`
///
/// The path of the crate which the generated code uses instead of `::sqll`. This
/// is useful when `sqll` is renamed.
///
/// Without a path, `#[sql(crate)]` uses the current crate.
///
/// Either has to export everything in `sqll` with `pub use sqll::*`, since the
/// generated code also uses items which are not documented.
///
/// ```
/// # extern crate sqll as my_sqll;
/// use my_sqll::{BindValue, FromColumn};
///
/// #[derive(FromColumn, BindValue)]
/// #[sql(crate = ::my_sqll)]
/// struct UserId {
///     value: i64,
/// }
/// ```
///
/// <br>
///
/// #### `#[sql(marker = ..)]`
///
/// Generates a marker type with the given name, which declares this column in a
/// [`TypedStatement`]. This is needed for structs with a lifetime, since it
/// can't be named in the declaration. Types without one declare themselves.
///
/// The marker has the same visibility as the struct. The struct must have
/// exactly one lifetime and no other generics.
///
/// ```
/// use sqll::{Connection, FromColumn, Statements, TypedStatement};
///
/// #[derive(Debug, PartialEq, FromColumn)]
/// #[sql(marker = NameColumn)]
/// struct Name<'stmt> {
///     value: &'stmt str,
/// }
///
/// #[derive(Statements)]
/// struct Read {
///     #[sql = "SELECT 'Alice', NULL"]
///     names: TypedStatement<(), (NameColumn, Option<NameColumn>)>,
/// }
///
/// let mut c = Connection::open_in_memory()?;
/// let mut read = Read::build(&mut c)?;
///
/// assert_eq!(read.names.query()?.next_row()?, Some((Name { value: "Alice" }, None)));
/// # Ok::<_, Box<dyn core::error::Error>>(())
/// ```
///
/// [`TypedStatement`]: https://docs.rs/sqll/latest/sqll/struct.TypedStatement.html
///
/// <br>
///
/// #### `#[sql(transparent)]`
///
/// Accepted on a single-field struct for clarity. Delegating to the field is
/// what a struct always does, so it has no other effect.
///
/// ```
/// use sqll::FromColumn;
///
/// #[derive(FromColumn)]
/// #[sql(transparent)]
/// struct Checksum {
///     value: [u8; 32],
/// }
/// ```
///
/// <br>
///
/// #### `#[sql(integer)]`
///
/// Store a fieldless enum as an integer. Each variant is stored as its
/// `#[sql(value = ..)]` if it has one, otherwise as its discriminant. As in
/// Rust, a variant without either is the value of the variant before it plus
/// one, starting at `0`. Discriminants have to be integer literals, use
/// `#[sql(value = ..)]` when they are not.
///
/// ```
/// use sqll::{BindValue, Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn, BindValue)]
/// #[sql(integer)]
/// enum Field {
///     Name,
///     Age,
///     #[sql(value = -1)]
///     Unknown,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// let mut stmt = c.prepare("SELECT ?")?;
/// stmt.bind(Field::Unknown)?;
/// assert_eq!(stmt.next::<i64>()?, Some(-1));
///
/// let mut stmt = c.prepare("SELECT 1")?;
/// assert_eq!(stmt.next::<Field>()?, Some(Field::Age));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// <br>
///
/// #### `#[sql(text)]`
///
/// Store a fieldless enum as text. Each variant is stored as its
/// `#[sql(rename = "..")]` if it has one, otherwise as its name after applying
/// `#[sql(rename_all = "..")]`, otherwise as its name as written.
///
/// ```
/// use sqll::{BindValue, Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn, BindValue)]
/// #[sql(text)]
/// enum Locale {
///     #[sql(rename = "en")]
///     English,
///     #[sql(rename = "sv")]
///     Swedish,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// let mut stmt = c.prepare("SELECT ?")?;
/// stmt.bind(Locale::Swedish)?;
/// assert_eq!(stmt.next::<String>()?.as_deref(), Some("sv"));
///
/// let mut stmt = c.prepare("SELECT 'en'")?;
/// assert_eq!(stmt.next::<Locale>()?, Some(Locale::English));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// <br>
///
/// #### `#[sql(rename_all = "..")]`
///
/// With `#[sql(text)]`, store each variant as its name converted to
/// `"lowercase"`, `"UPPERCASE"`, `"snake_case"`, `"SCREAMING_SNAKE_CASE"` or
/// `"kebab-case"`, unless it is renamed itself.
///
/// Every uppercase letter starts a new word, and underscores are kept. So
/// `HTTPServer` is `h_t_t_p_server` and `Foo_Bar` is `foo__bar` in
/// `"snake_case"`. Use `#[sql(rename = "..")]` for names where this is not what
/// is wanted.
///
/// ```
/// use sqll::{Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn)]
/// #[sql(text, rename_all = "snake_case")]
/// enum Status {
///     Todo,
///     InProgress,
///     #[sql(rename = "finished")]
///     Done,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// let mut stmt = c.prepare("SELECT 'in_progress' UNION ALL SELECT 'finished'")?;
/// assert_eq!(stmt.next::<Status>()?, Some(Status::InProgress));
/// assert_eq!(stmt.next::<Status>()?, Some(Status::Done));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// <br>
///
/// ## Variant attributes
///
/// <br>
///
/// #### `#[sql(value = ..)]`
///
/// With `#[sql(integer)]`, the integer to store the variant as, see
/// [`#[sql(integer)]`](#sqlinteger).
///
/// <br>
///
/// #### `#[sql(rename = "..")]`
///
/// With `#[sql(text)]`, the text to store the variant as, see
/// [`#[sql(text)]`](#sqltext).
///
/// <br>
///
/// #### `#[sql(other)]`
///
/// Read any value which matches no other variant as this one, instead of
/// failing. The variant is still written as its own value. Only one variant
/// can be marked `other`.
///
/// ```
/// use sqll::{Connection, FromColumn};
///
/// #[derive(Debug, PartialEq, FromColumn)]
/// #[sql(integer)]
/// enum Kind {
///     #[sql(other)]
///     Unknown = 0,
///     File = 1,
///     Directory = 2,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// let mut stmt = c.prepare("SELECT 2 UNION ALL SELECT 42")?;
/// assert_eq!(stmt.next::<Kind>()?, Some(Kind::Directory));
/// assert_eq!(stmt.next::<Kind>()?, Some(Kind::Unknown));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// # Errors
///
/// A value which is used by two variants is an error.
///
/// ```compile_fail
/// use sqll::FromColumn;
///
/// #[derive(FromColumn)]
/// #[sql(text)]
/// enum Locale {
///     English,
///     #[sql(rename = "English")]
///     British,
/// }
/// ```
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
pub use sqll_core::__private::derives::FromColumn;

/// Derive macro for [`BindValue`] and [`Bind`].
///
/// This binds a struct with exactly one field, or a fieldless enum, as a single
/// value. It is the counterpart of the [`FromColumn` derive] and takes the same
/// attributes, see it for how enums are stored.
///
/// Since a type which binds a single value can be passed directly to
/// [`bind`] or [`execute`], this also implements [`Bind`] with a
/// [`COUNT`] of `1`, binding the value to the first parameter. So `#[derive(Bind)]`
/// should not be used on the same type.
///
/// ```
/// use sqll::{BindValue, Connection};
///
/// #[derive(BindValue)]
/// struct UserId {
///     value: i64,
/// }
///
/// #[derive(BindValue)]
/// #[sql(text, rename_all = "lowercase")]
/// enum Role {
///     Admin,
///     Guest,
/// }
///
/// let c = Connection::open_in_memory()?;
///
/// c.execute(r#"
///     CREATE TABLE users (id INTEGER, role TEXT);
/// "#)?;
///
/// let mut insert = c.prepare("INSERT INTO users (id, role) VALUES (?, ?)")?;
/// insert.execute((UserId { value: 1 }, Role::Admin))?;
/// insert.execute((UserId { value: 2 }, Role::Guest))?;
///
/// let mut delete = c.prepare("DELETE FROM users WHERE id = ?")?;
/// assert_eq!(delete.execute(UserId { value: 2 })?, 1);
///
/// let mut select = c.prepare("SELECT id FROM users WHERE role = ?")?;
/// select.bind(Role::Admin)?;
/// assert_eq!(select.next::<i64>()?, Some(1));
/// # Ok::<_, sqll::Error>(())
/// ```
///
/// [`FromColumn` derive]: derive@crate::FromColumn
/// [`bind`]: Statement::bind
/// [`execute`]: Statement::execute
/// [`COUNT`]: Bind::COUNT
#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
pub use sqll_core::__private::derives::BindValue;

/// Derive macro for the [`Statements`] trait.
///
/// This implements [`Statements`] for a struct whose fields are the prepared
/// statements you want to re-use. Each statement is prepared as [persistent]
/// and converted into a [`SendStatement`] when the collection is built from a
/// [`Connection`], which makes it suitable for use with the high-level
/// [`Pool`].
///
/// Both named structs and tuple structs are supported, and so are generic
/// structs, including ones with defaulted type parameters. Their generics and
/// where-clauses are carried onto the generated implementations, see
/// [below](#generic-queries).
///
/// # Attributes
///
/// * `#[sql = "..."]` (field) - the SQL of the statement to prepare for this
///   field. The attribute may be repeated on a single field, in which case the
///   fragments are trimmed and joined with a single space. This is convenient
///   for splitting a long query over multiple lines.
/// * `#[sql(query = ..)]` (field) - the SQL of the statement as a constant
///   expression of type `&'static str`, such as a `const` item or an
///   associated constant like `Q::USER_BY_EMAIL`. Rust only accepts literals in
///   `#[sql = ..]`, which is why an expression goes here. An expression cannot
///   be combined with other queries on the same field. Like any other query,
///   it is prepared, and checked by `read_only`, when the collection is built
///   (or on first use with `lazy`).
/// * `#[sql(skip)]` (field) - the field is not a statement and is initialized
///   with [`Default::default`]. This is what a [`PhantomData`] marker for a
///   type parameter that is only used in queries needs.
/// * `#[sql(read_only)]` (container) - assert that every statement in the
///   collection is read-only. Building the collection fails with a
///   [`PoolError`] if any statement turns out to mutate the database, and
///   the type additionally implements [`IsReadOnly`] so that it can be used as
///   the read side `R` of a [`Pool`].
/// * `#[sql(lazy)]` (container) - prepare each statement the first time it is
///   used rather than when the collection is built, see
///   [below](#lazy-preparation). Every statement field must be a
///   [`TypedStatement`].
/// * `#[sql(statements)]` (field) - the field is itself a nested [`Statements`]
///   collection that is built recursively rather than prepared from a query
///   string. This lets you compose larger collections out of smaller, reusable
///   ones. The field type must implement [`Statements`], and a `statements`
///   field cannot also carry a `#[sql = "..."]` query. If the containing struct
///   is `#[sql(read_only)]`, the nested type must also implement [`IsReadOnly`]
///   (i.e. be `#[sql(read_only)]` itself), otherwise the read-only guarantee
///   would be unsound.
/// * `#[sql(crate = <path>)]` (container) - an alternative path to the `sqll`
///   crate, used for every item the derive refers to. This is useful when the
///   crate is renamed from the default `::sqll`, see [below](#renamed-crate).
///   Without a path, `#[sql(crate)]` uses the current crate.
///   It may be combined with `read_only`, as in `#[sql(read_only, crate =
///   ..)]`.
///
/// # Examples
///
/// ```no_run
/// use sqll::{SendStatement, Statements, PoolBuilder, OpenOptions};
///
/// // The read side only contains statements that do not mutate the database,
/// // so it can be marked `read_only` and used concurrently.
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age"]
///     #[sql = "FROM users"]
///     #[sql = "ORDER BY age"]
///     all_users: SendStatement,
/// }
///
/// #[derive(Statements)]
/// struct Write {
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert_user: SendStatement,
/// }
///
/// let mut options = OpenOptions::new();
/// options.create();
/// let pool = PoolBuilder::new(options, 4).open::<Read, Write>("example.db")?;
/// # Ok::<_, sqll::PoolError>(())
/// ```
///
/// ## Nested statements
///
/// A field marked `#[sql(statements)]` is itself a [`Statements`] collection,
/// letting you share a common set of queries across the read and write sides
/// instead of repeating them. Here the write side reuses the read collection so
/// it can both query and mutate through a single value:
///
/// ```no_run
/// use sqll::{SendStatement, Statements, PoolBuilder, OpenOptions};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: SendStatement,
/// }
///
/// #[derive(Statements)]
/// struct Write {
///     // Reuse every statement in `Read`, accessible as `write.read.all_users`.
///     #[sql(statements)]
///     read: Read,
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert_user: SendStatement,
/// }
///
/// let mut options = OpenOptions::new();
/// options.create();
/// let pool = PoolBuilder::new(options, 4).open::<Read, Write>("example.db")?;
/// # Ok::<_, sqll::PoolError>(())
/// ```
///
/// A `read_only` collection may only nest other `read_only` collections, since
/// embedding a mutating collection would make its [`IsReadOnly`] implementation
/// unsound. The following therefore fails to compile:
///
/// ```compile_fail
/// use sqll::{SendStatement, Statements};
///
/// #[derive(Statements)]
/// struct Write {
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert_user: SendStatement,
/// }
///
/// // error: the trait bound `Write: IsReadOnly` is not satisfied
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql(statements)]
///     write: Write,
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: SendStatement,
/// }
/// ```
///
/// ## Generic queries
///
/// A library can let its users customise its SQL by taking it from a trait of
/// associated constants with defaults, and making its collections generic over
/// that trait. Users override what they need, and nest the collections into
/// their own like any other:
///
/// ```
/// use core::marker::PhantomData;
///
/// use sqll::{OpenOptions, Prepared, SendStatement, Statements};
///
/// pub trait Queries: 'static {
///     const USER_BY_NAME: &'static str = "SELECT age FROM users WHERE name = ?";
/// }
///
/// pub struct Defaults;
///
/// impl Queries for Defaults {}
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// pub struct Read<Q: Queries = Defaults> {
///     #[sql(query = Q::USER_BY_NAME)]
///     user_by_name: SendStatement,
///     #[sql(skip)]
///     _queries: PhantomData<Q>,
/// }
///
/// // An application overriding the query, and embedding the collection.
/// struct MyQueries;
///
/// impl Queries for MyQueries {
///     const USER_BY_NAME: &'static str = "SELECT age FROM people WHERE name = ?";
/// }
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct AppRead {
///     #[sql(statements)]
///     users: Read<MyQueries>,
/// }
///
/// let c = OpenOptions::new().create().read_write().open_in_memory()?;
/// c.execute("CREATE TABLE people (name TEXT, age INTEGER)")?;
/// c.execute("INSERT INTO people VALUES ('Alice', 42)")?;
///
/// let mut read = Prepared::<AppRead>::new(c)?;
/// read.users.user_by_name.bind("Alice")?;
/// let ages = read.users.user_by_name.iter::<i64>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(ages, [42]);
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
///
/// ## Optional filters
///
/// Queries only take literals or constant expressions, so a filter that only
/// applies sometimes cannot be appended to the query text when it is set.
/// Instead the query handles both cases itself: compare against a numbered
/// parameter that is allowed to be `NULL`, as in `(?1 IS NULL OR col = ?1)`.
/// Binding [`None`] turns the filter off and binding [`Some`] turns it on, all
/// with one statement prepared once:
///
/// ```
/// use sqll::{OpenOptions, Prepared, SendStatement, Statements};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     // `?1` is the optional role, `?2` the optional minimum age.
///     #[sql = "SELECT name FROM users"]
///     #[sql = "WHERE (?1 IS NULL OR role = ?1)"]
///     #[sql = "AND (?2 IS NULL OR age >= ?2)"]
///     #[sql = "ORDER BY name"]
///     users: SendStatement,
/// }
///
/// let c = OpenOptions::new().create().read_write().open_in_memory()?;
/// c.execute(r#"
///     CREATE TABLE users (name TEXT, role TEXT, age INTEGER);
///     INSERT INTO users VALUES ('Alice', 'admin', 42), ('Bob', 'guest', 72), ('Carol', 'admin', 21);
/// "#)?;
///
/// let mut read = Prepared::<Read>::new(c)?;
///
/// read.users.bind((None::<&str>, None::<i64>))?;
/// let names = read.users.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Alice", "Bob", "Carol"]);
///
/// read.users.reset()?;
/// read.users.bind((Some("admin"), None::<i64>))?;
/// let names = read.users.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Alice", "Carol"]);
///
/// read.users.reset()?;
/// read.users.bind((Some("admin"), Some(30)))?;
/// let names = read.users.iter::<String>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(names, ["Alice"]);
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
///
/// ## SQL composed at runtime
///
/// SQL which truly has to be put together at runtime, such as an `IN` list of
/// a length only known at runtime or an ordering picked by the caller, does not
/// belong in a collection. Prepare it on the connection of the guard you hold,
/// through [`SharedGuard::connection`] or [`ExclusiveGuard::connection`] (or
/// [`Prepared::connection`] without a pool), and bind every value as a
/// parameter, with [`Statement::bind_iter`] when their number is only known at
/// runtime. Never splice values into the query text: that is how SQL
/// injection happens. Only fragments your own code chooses, like a column
/// name picked from a fixed list, may go into the text.
///
/// ```
/// use std::sync::Arc;
///
/// use sqll::{OpenOptions, PoolBuilder, SendStatement, Statements};
///
/// #[derive(Statements)]
/// #[sql(read_only)]
/// struct Read {
///     #[sql = "SELECT COUNT(*) FROM users"]
///     count: SendStatement,
/// }
///
/// #[derive(Statements)]
/// struct Write {
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert: SendStatement,
/// }
///
/// # let dir = tempfile::tempdir()?;
/// # let path = dir.path().join("example.db");
/// let mut options = OpenOptions::new();
/// options.create();
///
/// let pool = PoolBuilder::new(options, 4)
///     .with_write_setup(|c| {
///         c.execute(r#"
///             CREATE TABLE users (name TEXT, age INTEGER);
///             INSERT INTO users VALUES ('Alice', 42), ('Bob', 72), ('Carol', 21);
///         "#)
///     })
///     .open::<Read, Write>(&path)?;
///
/// let pool = Arc::new(pool);
///
/// # tokio::runtime::Runtime::new()?.block_on(async move {
/// // A list of names only known at runtime.
/// let names = ["Alice", "Carol"];
///
/// // The text only grows by one placeholder per name, the names themselves
/// // are bound.
/// let placeholders = vec!["?"; names.len()].join(", ");
///
/// let guard = pool.shared().await?;
///
/// let mut stmt = guard.connection().prepare(format!(
///     "SELECT age FROM users WHERE name IN ({placeholders}) ORDER BY age"
/// ))?;
///
/// stmt.bind_iter(names)?;
///
/// let ages = stmt.iter::<i64>().collect::<Result<Vec<_>, _>>()?;
/// assert_eq!(ages, [21, 42]);
/// # Ok::<_, anyhow::Error>(())
/// # })?;
/// # Ok::<_, anyhow::Error>(())
/// ```
///
/// ## Lazy preparation
///
/// Building a collection prepares every statement in it, on every connection
/// of a [`Pool`]. For a large collection of which only a few statements are
/// used, that is most of the cost of opening it. With `#[sql(lazy)]` each
/// statement is instead prepared the first time it is used, and kept prepared
/// after that.
///
/// The checks are the same, but an error in a statement, such as a syntax
/// error, a missing table or a mutating statement in a `read_only` collection,
/// is only reported when the statement is first used. It names the field, and
/// the statement is prepared again on its next use. To check every statement up
/// front, for example in a test, use [`Prepared::prepare_all`] or
/// [`Pool::prepare_all`].
///
/// A nested `#[sql(statements)]` collection is lazy only if it is marked lazy
/// itself.
///
/// ```
/// use sqll::{OpenOptions, Prepared, Statements, TypedStatement};
///
/// #[derive(Statements)]
/// #[sql(lazy)]
/// struct Users {
///     #[sql = "INSERT INTO users (name) VALUES (?)"]
///     insert: TypedStatement<String, ()>,
///     #[sql = "SELECT name FROM users ORDER BY name"]
///     names: TypedStatement<(), String>,
/// }
///
/// let c = OpenOptions::new().create().read_write().open_in_memory()?;
///
/// // Nothing is prepared yet, so the table can be created afterwards.
/// let mut users = Prepared::<Users>::new(c)?;
/// users.connection().execute("CREATE TABLE users (name TEXT)")?;
///
/// users.insert.execute("Alice")?;
/// assert_eq!(users.names.query()?.first()?.as_deref(), Some("Alice"));
///
/// // Every statement prepares.
/// users.prepare_all()?;
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
///
/// ## Renamed crate
///
/// When `sqll` is depended on under another name, `#[sql(crate = ..)]` points
/// the derive at it:
///
/// ```
/// # extern crate sqll as my_sqll;
/// use my_sqll::{SendStatement, Statements};
///
/// #[derive(Statements)]
/// #[sql(read_only, crate = ::my_sqll)]
/// struct Read {
///     #[sql = "SELECT name, age FROM users ORDER BY age"]
///     all_users: SendStatement,
/// }
///
/// #[derive(Statements)]
/// #[sql(crate = ::my_sqll)]
/// struct Write {
///     #[sql(statements)]
///     read: Read,
///     #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
///     insert_user: SendStatement,
/// }
/// ```
///
/// [persistent]: crate::PrepareWith::persistent
/// [`Connection`]: crate::Connection
/// [`SharedGuard::connection`]: crate::SharedGuard::connection
/// [`ExclusiveGuard::connection`]: crate::ExclusiveGuard::connection
/// [`Prepared::connection`]: crate::Prepared::connection
/// [`Prepared::prepare_all`]: crate::Prepared::prepare_all
/// [`Pool::prepare_all`]: crate::Pool::prepare_all
/// [`TypedStatement`]: crate::TypedStatement
/// [`Statement::bind_iter`]: crate::Statement::bind_iter
/// [`PhantomData`]: core::marker::PhantomData
/// [`PoolError`]: crate::PoolError
/// [`IsReadOnly`]: crate::IsReadOnly
/// [`Pool`]: crate::Pool
/// [`SendStatement`]: crate::SendStatement
/// [`Statements`]: crate::Statements
#[cfg(all(feature = "derive", feature = "pool"))]
#[cfg_attr(docsrs, doc(cfg(all(feature = "derive", feature = "pool"))))]
pub use sqll_macros::Statements;
