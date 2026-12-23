//! The derives as exported by `sqll_core`, used with a statement from `sqll`.

use sqll::{Connection, Result};
use sqll_core::{Bind, BindValue, FromColumn, Row, TypedColumn, TypedRow};

#[derive(Debug, PartialEq, FromColumn, BindValue)]
struct UserId {
    value: i64,
}

#[derive(Debug, PartialEq, FromColumn, BindValue)]
#[sql(text, rename_all = "lowercase")]
enum Kind {
    Admin,
    Guest,
}

#[derive(Debug, PartialEq, Row)]
struct User {
    id: UserId,
    kind: Kind,
    name: String,
}

#[derive(Debug, PartialEq, Row)]
#[sql(marker = BorrowedUserRow)]
struct BorrowedUser<'stmt>(i64, &'stmt str);

#[derive(Debug, PartialEq, FromColumn)]
#[sql(marker = NameColumn)]
struct Name<'stmt> {
    value: &'stmt str,
}

#[derive(Bind)]
struct Insert<'a> {
    id: UserId,
    kind: Kind,
    name: &'a str,
}

#[derive(Bind)]
#[sql(named)]
struct ById {
    id: UserId,
}

// Both entry points can be used next to each other.
#[derive(Debug, PartialEq, sqll::Row)]
struct Count {
    value: i64,
}

#[test]
fn round_trip() -> Result<()> {
    let c = Connection::open_in_memory()?;
    c.execute("CREATE TABLE users (id INTEGER, kind TEXT, name TEXT)")?;

    let mut insert = c.prepare("INSERT INTO users VALUES (?, ?, ?)")?;

    for (id, kind, name) in [(1, Kind::Admin, "Alice"), (2, Kind::Guest, "Bob")] {
        insert.execute(Insert {
            id: UserId { value: id },
            kind,
            name,
        })?;
    }

    let mut select = c.prepare("SELECT id, kind, name FROM users WHERE id = :id")?;

    let bob = User {
        id: UserId { value: 2 },
        kind: Kind::Guest,
        name: String::from("Bob"),
    };

    assert_eq!(
        select.first::<User>(ById {
            id: UserId { value: 2 }
        })?,
        Some(bob)
    );

    let mut select = c.prepare("SELECT id, name FROM users ORDER BY id")?;
    assert_eq!(select.next()?, Some(BorrowedUser(1, "Alice")));

    let mut select = c.prepare("SELECT name FROM users ORDER BY id")?;
    assert_eq!(select.next()?, Some(Name { value: "Alice" }));

    let mut count = c.prepare("SELECT COUNT(*) FROM users")?;
    assert_eq!(count.next()?, Some(Count { value: 2 }));
    Ok(())
}

#[test]
fn declarations() {
    fn assert_row<T: TypedRow>() {}
    fn assert_column<T: TypedColumn>() {}

    assert_row::<User>();
    assert_row::<BorrowedUserRow>();
    assert_column::<UserId>();
    assert_column::<NameColumn>();
}
