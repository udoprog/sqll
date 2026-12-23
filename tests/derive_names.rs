//! Raw identifiers, skipped indexes and names which are shadowed where a derive
//! is used.

#![cfg(feature = "typed")]
#![allow(non_camel_case_types)]

use sqll::{
    Bind, BindValue, Connection, FromColumn, Row, SendStatement, Statements, TypedStatement,
};

/// The derives must not pick this up.
#[allow(dead_code)]
type Result<T> = core::result::Result<T, ()>;

#[derive(Debug, PartialEq, BindValue, FromColumn)]
#[sql(text)]
enum Kind {
    r#type,
    Other,
}

#[derive(Debug, PartialEq, BindValue, FromColumn)]
#[sql(text, rename_all = "UPPERCASE")]
enum Upper {
    r#type,
}

#[derive(Bind)]
#[sql(named)]
struct Named {
    r#type: i64,
}

#[derive(BindValue, FromColumn)]
#[sql(text)]
enum EmptyText {}

#[derive(BindValue, FromColumn)]
#[sql(integer)]
enum EmptyInteger {}

#[derive(Debug, PartialEq, Row)]
struct Third {
    #[sql(index = 2)]
    value: i64,
}

#[derive(Bind)]
struct BindThird {
    #[sql(index = 2)]
    value: i64,
}

#[derive(Bind)]
struct Mixed {
    a: i64,
    #[sql(name = ":b")]
    b: i64,
}

#[derive(Statements)]
struct Broken {
    #[sql = "SELECT 1, 2"]
    #[allow(dead_code)]
    r#type: TypedStatement<(), i64>,
}

fn send(c: &Connection, sql: &str) -> SendStatement {
    // SAFETY: The connection is only used by a single thread.
    unsafe { c.prepare(sql).unwrap().into_send().unwrap() }
}

#[test]
fn raw_identifiers() {
    let c = Connection::open_in_memory().unwrap();

    let mut stmt = c.prepare("SELECT :type").unwrap();
    assert_eq!(stmt.first::<i64>(Named { r#type: 42 }).unwrap(), Some(42));

    let mut stmt = c.prepare("SELECT ?").unwrap();
    assert_eq!(stmt.first::<String>(Kind::r#type).unwrap().unwrap(), "type");
    assert_eq!(stmt.first::<Kind>("type").unwrap(), Some(Kind::r#type));
    assert_eq!(stmt.first::<Kind>("Other").unwrap(), Some(Kind::Other));
    assert_eq!(
        stmt.first::<String>(Upper::r#type).unwrap().unwrap(),
        "TYPE"
    );
    assert_eq!(stmt.first::<Upper>("TYPE").unwrap(), Some(Upper::r#type));

    let mut c = Connection::open_in_memory().unwrap();
    let error = Broken::build(&mut c).err().unwrap().to_string();
    assert!(error.contains("field type "), "{error}");
}

#[test]
fn empty_enums() {
    let c = Connection::open_in_memory().unwrap();
    let mut stmt = c.prepare("SELECT ?").unwrap();
    assert!(stmt.first::<EmptyText>("a").is_err());
    assert!(stmt.first::<EmptyInteger>(1).is_err());
}

#[test]
fn skipped_indexes_are_counted() {
    assert_eq!(<Third as Row<'_>>::COUNT, 3);
    assert_eq!(BindThird::COUNT, 3);
    assert_eq!(Mixed::COUNT, 2);

    let c = Connection::open_in_memory().unwrap();

    let stmt = send(&c, "SELECT 1, 2, 3");
    let mut stmt = TypedStatement::<(), Third>::try_from(stmt).unwrap();
    assert_eq!(
        stmt.query().unwrap().first().unwrap(),
        Some(Third { value: 3 })
    );

    let stmt = send(&c, "SELECT 1");
    assert!(TypedStatement::<(), Third>::try_from(stmt).is_err());

    let stmt = send(&c, "SELECT ?1, ?2, ?3");
    assert!(TypedStatement::<BindThird, (Option<i64>, Option<i64>, i64)>::try_from(stmt).is_ok());

    let stmt = send(&c, "SELECT ?1 + :b");
    let mut stmt = TypedStatement::<Mixed, i64>::try_from(stmt).unwrap();
    let rows = stmt.bind(Mixed { a: 1, b: 2 }).unwrap();
    assert_eq!(rows.first().unwrap(), Some(3));
}
