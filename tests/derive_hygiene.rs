//! The derives work whatever else is in scope.

#![no_implicit_prelude]
#![allow(non_upper_case_globals, non_camel_case_types, dead_code)]

const v0: () = ();
const __stmt0: () = ();
const e: () = ();
const s: () = ();
static value: () = ();
static stmt: () = ();
static index: () = ();

struct Sized;
struct Option;
struct Result;
struct Error;
struct Ok;
struct Err;
struct Some;
struct None;
struct i64;
struct usize;
struct str;

mod core {}
mod sqll {}

#[derive(::sqll::FromColumn, ::sqll::BindValue)]
struct Id {
    id: ::core::primitive::i64,
}

#[derive(::sqll::FromColumn, ::sqll::BindValue)]
#[sql(marker = NameColumn)]
struct Name<'stmt> {
    name: &'stmt ::core::primitive::str,
}

#[derive(::sqll::FromColumn, ::sqll::BindValue)]
#[sql(integer)]
enum Integer {
    A,
    #[sql(other)]
    B,
}

#[derive(::sqll::FromColumn, ::sqll::BindValue)]
#[sql(text)]
enum Text {
    A,
    B,
}

#[derive(::sqll::Row, ::sqll::Bind)]
#[sql(marker = AllRow, named)]
struct All<'stmt> {
    id: Id,
    name: Name<'stmt>,
    integer: Integer,
    text: Text,
}

#[derive(::sqll_core::Row, ::sqll_core::Bind)]
struct Core {
    id: ::core::primitive::i64,
}

#[::core::prelude::v1::test]
fn round_trip() {
    let c = ::sqll::Connection::open_in_memory().unwrap();
    let mut query = c.prepare("SELECT :id, :name, :integer, :text").unwrap();

    query
        .bind(All {
            id: Id { id: 1 },
            name: Name { name: "Alice" },
            integer: Integer::A,
            text: Text::B,
        })
        .unwrap();

    let row = query.next::<All<'_>>().unwrap().unwrap();
    ::std::assert_eq!(row.id.id, 1);
    ::std::assert_eq!(row.name.name, "Alice");
    ::std::assert!(::std::matches!(row.integer, Integer::A));
    ::std::assert!(::std::matches!(row.text, Text::B));
}
