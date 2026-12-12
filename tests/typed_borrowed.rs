//! Integration tests for rows which borrow from a [`TypedStatement`].

#![allow(clippy::type_complexity)]

use anyhow::Result;
use sqll::{
    Bind, Connection, Error, FixedBlob, FromColumn, OpenOptions, Ref, Row, Statement, Statements,
    Text, TypedColumn, TypedStatement, ty,
};

/// Statements have to be `Send` to be used in a pool.
fn assert_send<T: Send>(_: &T) {}

fn setup() -> Result<Connection> {
    let c = OpenOptions::new().read_write().create().open_in_memory()?;

    c.execute(
        r#"
        CREATE TABLE users (name TEXT, age INTEGER, data BLOB);

        INSERT INTO users VALUES ('Alice', 25, X'0102'), ('Bob', NULL, NULL);
        "#,
    )?;

    Ok(c)
}

#[derive(Debug, PartialEq, FromColumn)]
#[sql(marker = NameColumn)]
struct Name<'stmt>(&'stmt str);

/// A column which is implemented by hand.
#[derive(Debug, PartialEq)]
struct Custom(i64);

impl FromColumn<'_> for Custom {
    type Type = ty::Integer;

    fn from_column(stmt: &Statement, index: ty::Integer) -> Result<Self, Error> {
        Ok(Self(i64::from_column(stmt, index)?))
    }
}

impl TypedColumn for Custom {
    type Column<'stmt> = Self;
}

/// Types without a lifetime declare themselves.
#[derive(Debug, PartialEq, FromColumn)]
struct Wrapper<T>(T);

#[derive(Debug, PartialEq, FromColumn)]
#[sql(text)]
enum User {
    Alice,
    Bob,
}

#[test]
fn columns() -> Result<()> {
    #[derive(Statements)]
    struct Read {
        #[sql = "SELECT name, name, data, age, name FROM users ORDER BY name"]
        borrowed: TypedStatement<
            (),
            (
                Ref<str>,
                Ref<Text>,
                Option<Ref<[u8]>>,
                Option<ty::Any>,
                Option<NameColumn>,
            ),
        >,
        #[sql = "SELECT name, name, 7, data, name, name FROM users ORDER BY name"]
        mixed: TypedStatement<
            (),
            (
                NameColumn,
                String,
                Custom,
                Option<FixedBlob<4>>,
                Wrapper<String>,
                Option<User>,
            ),
        >,
        #[sql = "SELECT name FROM users WHERE name = ?"]
        single: TypedStatement<Ref<str>, Ref<str>>,
    }

    let mut c = setup()?;
    let mut read = Read::build(&mut c)?;
    assert_send(&read);

    let mut stmt = read.borrowed.query()?;

    let (name, text, data, age, custom) = stmt.next_row()?.expect("row");
    assert_eq!(name, "Alice");
    assert_eq!(text, Text::new("Alice"));
    assert_eq!(data, Some(&[1, 2][..]));
    assert_eq!(age.and_then(|v| v.as_integer()), Some(25));
    assert_eq!(custom, Some(Name("Alice")));

    let (name, _, data, age, _) = stmt.next_row()?.expect("row");
    assert_eq!(name, "Bob");
    assert_eq!(data, None);
    assert_eq!(age.and_then(|v| v.as_integer()), None);
    drop(stmt);

    let mut stmt = read.mixed.query()?;
    let (name, owned, custom, data, wrapper, user) = stmt.next_row()?.expect("row");
    assert_eq!((name, custom), (Name("Alice"), Custom(7)));
    assert_eq!(owned, "Alice");
    assert_eq!(wrapper, Wrapper(String::from("Alice")));
    assert_eq!(user, Some(User::Alice));
    assert_eq!(data.as_ref().map(|b| b.as_slice()), Some(&[1, 2][..]));
    drop(stmt);

    // The bind parameter is borrowed from something short-lived.
    let name = String::from("Bob");
    let mut stmt = read.single.bind(name.as_str())?;
    drop(name);
    assert_eq!(stmt.next_row()?, Some("Bob"));
    assert_eq!(stmt.next_row()?, None);
    Ok(())
}

#[test]
fn structs() -> Result<()> {
    // `marker` is ignored by `Bind`, so that it can be derived as well.
    #[derive(Debug, PartialEq, Bind, Row)]
    #[sql(marker = PersonRow)]
    struct Person<'stmt> {
        name: &'stmt str,
        age: Option<i32>,
    }

    #[derive(Debug, PartialEq, Row)]
    struct OwnedPerson {
        name: String,
        age: Option<i32>,
    }

    #[derive(Debug, PartialEq, Row)]
    struct Generic<T, const N: usize>
    where
        T: for<'a> FromColumn<'a>,
    {
        name: T,
    }

    #[derive(Statements)]
    struct Write {
        #[sql = "SELECT name, age FROM users ORDER BY name"]
        person: TypedStatement<(), PersonRow>,
        #[sql = "SELECT name, age FROM users ORDER BY name"]
        owned: TypedStatement<(), OwnedPerson>,
        #[sql = "SELECT name FROM users ORDER BY name"]
        generic: TypedStatement<(), Generic<String, 4>>,
        #[sql = "INSERT INTO users (name, age) VALUES (?, ?)"]
        insert: TypedStatement<(Ref<str>, Option<i32>), ()>,
    }

    let mut c = setup()?;
    let mut write = Write::build(&mut c)?;
    assert_send(&write);

    let name = String::from("Aaron");

    write.insert.execute(Person {
        name: &name,
        age: Some(50),
    })?;

    let mut stmt = write.person.query()?;
    let mut names = Vec::new();

    while let Some(Person { name, .. }) = stmt.next_row()? {
        names.push(name.to_owned());
    }

    assert_eq!(names, ["Aaron", "Alice", "Bob"]);
    drop(stmt);

    let expected = OwnedPerson {
        name,
        age: Some(50),
    };

    // Rows which don't borrow can be read in every way.
    assert_eq!(write.owned.query()?.next_row()?.as_ref(), Some(&expected));
    assert_eq!(write.owned.query()?.first()?, Some(expected));
    assert_eq!(write.owned.query()?.count(), 3);

    let row = write.generic.query()?.next_row()?.expect("row");
    assert_eq!(row.name, "Aaron");
    Ok(())
}

/// Reading borrowed rows is fused just like iterating is.
#[test]
fn fused() -> Result<()> {
    #[derive(Statements)]
    struct Read {
        #[sql = "SELECT name FROM users ORDER BY name"]
        names: TypedStatement<(), Ref<str>>,
        #[sql = "SELECT age FROM users ORDER BY name DESC"]
        ages: TypedStatement<(), i32>,
    }

    let mut c = setup()?;
    let mut read = Read::build(&mut c)?;

    let mut stmt = read.names.query()?;
    assert_eq!(stmt.next_row()?, Some("Alice"));
    assert_eq!(stmt.next_row()?, Some("Bob"));
    assert_eq!(stmt.next_row()?, None);
    assert_eq!(stmt.next_row()?, None);
    drop(stmt);

    // Dropping reset the statement, so it reads from the top again.
    assert_eq!(read.names.query()?.next_row()?, Some("Alice"));

    // The age of Bob is NULL, which is an error.
    let mut stmt = read.ages.query()?;
    assert!(stmt.next_row().is_err());
    assert_eq!(stmt.next_row()?, None);
    Ok(())
}

#[test]
fn column_count_mismatch() -> Result<()> {
    #[derive(Statements)]
    struct Read {
        #[sql = "SELECT name FROM users"]
        _names: TypedStatement<(), (Ref<str>, Ref<str>)>,
    }

    let mut c = setup()?;
    assert!(Read::build(&mut c).is_err());
    Ok(())
}
