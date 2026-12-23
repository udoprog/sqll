//! Integration tests for rows which borrow from a [`TypedStatement`].

#![allow(clippy::type_complexity)]

use anyhow::Result;
use sqll::{
    Bind, Code, Columns, Connection, Error, FixedBlob, FixedText, FromColumn, Null, OpenOptions,
    OwnedValue, Ref, Row, Statements, Text, TypedRow, TypedStatement, ty,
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
struct Name<'stmt> {
    value: &'stmt str,
}

/// A column which is implemented by hand, so it can't be declared directly.
#[derive(Debug, PartialEq)]
struct Custom {
    value: i64,
}

impl FromColumn<'_> for Custom {
    type Type = ty::Integer;

    fn from_column<S>(stmt: &S, index: ty::Integer) -> Result<Self, Error>
    where
        S: ?Sized + Columns,
    {
        Ok(Self {
            value: i64::from_column(stmt, index)?,
        })
    }
}

/// Types without a lifetime declare themselves.
#[derive(Debug, Clone, PartialEq, FromColumn)]
struct Wrapper<T> {
    value: T,
}

#[derive(Debug, Clone, PartialEq, FromColumn)]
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
                Wrapper<Custom>,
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
    assert_eq!(custom, Some(Name { value: "Alice" }));

    let (name, _, data, age, _) = stmt.next_row()?.expect("row");
    assert_eq!(name, "Bob");
    assert_eq!(data, None);
    assert_eq!(age.and_then(|v| v.as_integer()), None);
    drop(stmt);

    let mut stmt = read.mixed.query()?;
    let (name, owned, custom, data, wrapper, user) = stmt.next_row()?.expect("row");
    assert_eq!(
        (name, custom),
        (
            Name { value: "Alice" },
            Wrapper {
                value: Custom { value: 7 }
            }
        )
    );
    assert_eq!(owned, "Alice");
    assert_eq!(
        wrapper,
        Wrapper {
            value: String::from("Alice")
        }
    );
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

/// Declare a statement without going through the `Statements` derive.
fn typed<I, O>(c: &Connection, sql: &str) -> Result<TypedStatement<I, O>>
where
    I: Bind,
    O: TypedRow,
{
    // SAFETY: The connection is only used by a single thread.
    let stmt = unsafe { c.prepare(sql)?.into_send()? };
    Ok(TypedStatement::try_from(stmt)?)
}

#[test]
fn blobs() -> Result<()> {
    let c = setup()?;

    let sql = "SELECT X'0102' UNION ALL SELECT X'' UNION ALL SELECT 'text'";
    let mut stmt = typed::<(), Ref<[u8]>>(&c, sql)?;
    let mut stmt = stmt.query()?;
    assert_eq!(stmt.next_row()?, Some(&[1, 2][..]));
    assert_eq!(stmt.next_row()?, Some(&[][..]));
    // Text is not converted into a blob.
    assert_eq!(stmt.next_row().unwrap_err().code(), Code::MISMATCH);

    // An empty blob is not NULL.
    let mut stmt = typed::<(), (Option<Ref<[u8]>>, Option<Ref<[u8]>>)>(&c, "SELECT X'', NULL")?;
    assert_eq!(stmt.query()?.next_row()?, Some((Some(&[][..]), None)));

    let mut stmt = typed::<Ref<[u8]>, Ref<[u8]>>(&c, "SELECT ?")?;
    let data = Vec::from([1, 2, 3]);
    assert_eq!(stmt.bind(&data[..])?.next_row()?, Some(&[1, 2, 3][..]));
    Ok(())
}

/// Every type which can be read from a column without borrowing declares
/// itself, and can be optional.
#[test]
fn owned_columns() -> Result<()> {
    let c = setup()?;

    macro_rules! check {
        ($($sql:literal => $ty:ty = $value:expr),* $(,)?) => {$(
            let mut stmt = typed::<(), ($ty, Option<$ty>, Option<$ty>)>(
                &c,
                concat!("SELECT ", $sql, ", ", $sql, ", NULL"),
            )?;

            let expected: $ty = $value;
            let expected = (expected.clone(), Some(expected), None);
            assert_eq!(stmt.query()?.next_row()?.as_ref(), Some(&expected));
            assert_eq!(stmt.query()?.first()?, Some(expected));
        )*};
    }

    check! {
        "1" => i8 = 1,
        "1" => i16 = 1,
        "1" => i32 = 1,
        "1" => i64 = 1,
        "1" => i128 = 1,
        "1" => u8 = 1,
        "1" => u16 = 1,
        "1" => u32 = 1,
        "1" => u64 = 1,
        "1" => u128 = 1,
        "1.5" => f32 = 1.5,
        "1.5" => f64 = 1.5,
        "1" => bool = true,
        "X'0102'" => [u8; 2] = [1, 2],
        "X'0102'" => Vec<u8> = vec![1, 2],
        "X'0102'" => Box<[u8]> = Box::from([1, 2]),
        "'Alice'" => String = String::from("Alice"),
        "'Alice'" => Box<str> = Box::from("Alice"),
        "'Alice'" => User = User::Alice,
        "'Alice'" => Wrapper<String> = Wrapper { value: String::from("Alice") },
    }

    let mut stmt =
        typed::<(), (Null, FixedText<5>, FixedBlob<2>)>(&c, "SELECT NULL, 'Bob', X'01'")?;
    let mut stmt = stmt.query()?;
    let (Null, text, blob) = stmt.next_row()?.expect("row");
    assert_eq!(text.as_text(), Text::new("Bob"));
    assert_eq!(blob.as_slice(), [1]);

    // `NULL` is one of its values, so it is never optional.
    let mut stmt = typed::<(), (OwnedValue, OwnedValue)>(&c, "SELECT 1, NULL")?;
    let expected = (OwnedValue::integer(1), OwnedValue::null());
    assert_eq!(stmt.query()?.next_row()?.as_ref(), Some(&expected));
    assert_eq!(stmt.query()?.first()?, Some(expected));

    let mut stmt = typed::<(), OwnedValue>(&c, "SELECT 'Alice'")?;
    assert_eq!(stmt.query()?.first()?, Some(OwnedValue::from("Alice")));
    Ok(())
}

/// A statement without columns never has a row to borrow.
#[test]
fn no_columns() -> Result<()> {
    let c = setup()?;
    let mut stmt = typed::<Ref<str>, ()>(&c, "DELETE FROM users WHERE name = ?")?;
    assert_eq!(stmt.bind("Alice")?.next_row()?, None);
    assert_eq!(stmt.execute("Alice")?, 0);
    assert_eq!(stmt.execute("Bob")?, 1);
    Ok(())
}

#[test]
fn longest_tuple() -> Result<()> {
    type R = Ref<str>;

    let c = setup()?;
    let sql = (0..32).map(|n| format!("'{n}'")).collect::<Vec<_>>();

    let mut stmt = typed::<
        (),
        (
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
            R,
        ),
    >(&c, &format!("SELECT {}", sql.join(", ")))?;

    let mut stmt = stmt.query()?;
    let row = stmt.next_row()?.expect("row");
    assert_eq!((row.0, row.15, row.31), ("0", "15", "31"));
    Ok(())
}

/// `#[sql(index = ..)]` applies to rows declared through a marker.
#[test]
fn marker_with_index() -> Result<()> {
    #[derive(Debug, PartialEq, Row)]
    #[sql(marker = SwappedRow)]
    struct Swapped<'stmt> {
        #[sql(index = 1)]
        name: &'stmt str,
        #[sql(index = 0)]
        custom: Custom,
    }

    let c = setup()?;
    let mut stmt = typed::<(), SwappedRow>(&c, "SELECT 1, 'Alice'")?;
    assert_eq!(
        stmt.query()?.next_row()?,
        Some(Swapped {
            name: "Alice",
            custom: Custom { value: 1 }
        })
    );
    Ok(())
}

/// Markers are as visible as the struct, and follow `#[sql(crate = ..)]`.
#[test]
fn marker_in_module() -> Result<()> {
    mod types {
        // Shadows the crate so that only the specified path can be used.
        extern crate sqll as renamed;

        #[derive(renamed::Row)]
        #[sql(crate = renamed, marker = PublicRow)]
        pub struct Public<'a> {
            pub name: &'a str,
            pub column: PublicColumn<'a>,
        }

        #[derive(renamed::FromColumn)]
        #[sql(marker = PublicColumnMarker, crate = renamed)]
        pub struct PublicColumn<'a> {
            pub value: &'a [u8],
        }
    }

    let c = setup()?;
    let mut stmt = typed::<(), types::PublicRow>(&c, "SELECT 'Alice', X'01'")?;
    let mut stmt = stmt.query()?;
    let row = stmt.next_row()?.expect("row");
    assert_eq!((row.name, row.column.value), ("Alice", &[1][..]));

    let mut stmt = typed::<(), types::PublicColumnMarker>(&c, "SELECT X'01'")?;
    assert_eq!(stmt.query()?.next_row()?.expect("row").value, [1]);
    Ok(())
}

/// Declarations are checked against the statement when it is converted.
#[test]
fn count_mismatch() -> Result<()> {
    #[derive(Row)]
    #[sql(marker = PairRow)]
    #[allow(dead_code)]
    struct Pair<'stmt>(&'stmt str, &'stmt str);

    #[track_caller]
    fn check<I, O>(c: &Connection, sql: &str, expected: &str)
    where
        I: Bind,
        O: TypedRow,
    {
        let error = typed::<I, O>(c, sql).map(drop).unwrap_err();
        assert_eq!(error.to_string(), expected);
    }

    let c = setup()?;

    let columns = "unexpected column count for statement: expected 2, got 1";
    check::<(), (Ref<str>, Ref<str>)>(&c, "SELECT name FROM users", columns);
    check::<(), PairRow>(&c, "SELECT name FROM users", columns);

    let columns = "unexpected column count for statement: expected 1, got 2";
    check::<(), Ref<str>>(&c, "SELECT name, age FROM users", columns);
    check::<(), NameColumn>(&c, "SELECT name, age FROM users", columns);
    check::<(), Option<NameColumn>>(&c, "SELECT name, age FROM users", columns);

    let columns = "unexpected column count for statement: expected 0, got 1";
    check::<(), ()>(&c, "SELECT name FROM users", columns);

    let binds = "unexpected bind parameter count for statement: expected 1, got 2";
    check::<Ref<str>, i32>(&c, "SELECT ? + ?", binds);
    check::<(Option<Ref<str>>,), i32>(&c, "SELECT ? + ?", binds);
    Ok(())
}

/// Values of the wrong type are rejected when the row is read, after which the
/// statement can still be used.
#[test]
fn type_mismatch() -> Result<()> {
    #[derive(Debug, Row)]
    #[sql(marker = PersonRow)]
    #[allow(dead_code)]
    struct Person<'stmt> {
        name: &'stmt str,
    }

    #[track_caller]
    fn check<O>(c: &Connection)
    where
        O: TypedRow,
    {
        // Converts for 'Alice', but not for the other rows.
        let mut stmt = typed::<Ref<str>, O>(
            c,
            "SELECT name FROM (SELECT 'Alice' AS name UNION ALL SELECT 1 UNION ALL SELECT NULL) WHERE name IS NOT ?",
        )
        .unwrap();

        for _ in 0..2 {
            let mut stmt = stmt.bind("Alice").unwrap();
            let Err(error) = stmt.next_row() else {
                panic!("expected error");
            };
            assert_eq!(error.code(), Code::MISMATCH);
            assert!(matches!(stmt.next_row(), Ok(None)));
        }

        let mut stmt = stmt.bind("Bob").unwrap();
        assert!(matches!(stmt.next_row(), Ok(Some(..))));
    }

    let c = setup()?;
    check::<Ref<str>>(&c);
    check::<Ref<Text>>(&c);
    check::<(Ref<str>,)>(&c);
    check::<Option<Ref<str>>>(&c);
    check::<NameColumn>(&c);
    check::<PersonRow>(&c);

    // Text which isn't valid UTF-8 can only be borrowed as `Text`.
    let sql = "SELECT CAST(X'FF' AS TEXT)";
    assert!(typed::<(), Ref<str>>(&c, sql)?.query()?.next_row().is_err());
    let mut stmt = typed::<(), Ref<Text>>(&c, sql)?;
    assert_eq!(stmt.query()?.next_row()?, Some(Text::new(b"\xff")));
    Ok(())
}

/// Binding again in the middle of reading starts over with the new parameters.
#[test]
fn rebind() -> Result<()> {
    let c = setup()?;
    let mut stmt =
        typed::<Ref<str>, Ref<str>>(&c, "SELECT name FROM users WHERE name >= ?1 ORDER BY name")?;

    assert_eq!(stmt.bind("A")?.next_row()?, Some("Alice"));
    assert_eq!(stmt.bind("B")?.next_row()?, Some("Bob"));

    let mut bound = stmt.bind("A")?;
    assert_eq!(bound.next_row()?, Some("Alice"));
    bound.reset()?;
    assert_eq!(stmt.bind("A")?.next_row()?, Some("Alice"));
    Ok(())
}

/// Iterating and reading rows directly share the same position.
#[test]
fn mixed_with_iterator() -> Result<()> {
    let c = setup()?;
    let mut stmt = typed::<(), String>(&c, "SELECT name FROM users ORDER BY name")?;
    let mut stmt = stmt.query()?;

    assert_eq!(stmt.next_row()?.as_deref(), Some("Alice"));
    assert_eq!(stmt.next().transpose()?.as_deref(), Some("Bob"));
    assert_eq!(stmt.next_row()?, None);
    assert!(stmt.next().is_none());
    Ok(())
}

/// Borrowed rows can be read through a pool.
#[cfg(feature = "pool")]
#[tokio::test]
async fn pool() -> Result<()> {
    use std::sync::Arc;

    use sqll::PoolBuilder;

    #[derive(Statements)]
    #[sql(read_only)]
    struct Read {
        #[sql = "SELECT name, name FROM users ORDER BY name"]
        names: TypedStatement<(), (Ref<str>, NameColumn)>,
    }

    #[derive(Statements)]
    struct Write {
        #[sql = "INSERT INTO users VALUES (?)"]
        insert: TypedStatement<Ref<str>, ()>,
    }

    let dir = tempfile::tempdir()?;
    let mut options = OpenOptions::new();
    options.create();

    let pool = PoolBuilder::new(options, 2)
        .with_write_setup(|c| c.execute("CREATE TABLE users (name TEXT)"))
        .open::<Read, Write>(dir.path().join("pool.db"))?;

    let pool = Arc::new(pool);

    pool.write(|write| write.insert.execute("Alice")).await??;

    let len = pool
        .read(|read| {
            let mut stmt = read.names.query()?;
            let row = stmt.next_row()?;
            assert_eq!(row, Some(("Alice", Name { value: "Alice" })));
            Ok::<_, Error>(row.map(|(name, _)| name.len()))
        })
        .await??;

    assert_eq!(len, Some(5));
    Ok(())
}
