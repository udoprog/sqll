//! Tests for how the `Row` and `Bind` derives match up fields with columns and
//! parameters, in particular that overriding it does not affect which field is
//! used.

use anyhow::Result;
use sqll::{Bind, Code, Connection, Row};

#[test]
fn row_tuple_struct() -> Result<()> {
    #[derive(Debug, PartialEq, Row)]
    struct Swapped(#[sql(index = 1)] i64, #[sql(index = 0)] i64);

    // Fields without an index continue from the field before it.
    #[derive(Debug, PartialEq, Row)]
    struct Continued(#[sql(index = 1)] i64, i64, #[sql(index = 0)] i64);

    // Indexes don't have to be within the number of fields.
    #[derive(Debug, PartialEq, Row)]
    struct Last(#[sql(index = 2)] i64);

    #[derive(Debug, PartialEq, Row)]
    struct Types<'stmt>(#[sql(index = 3)] &'stmt str, #[sql(index = 0)] i64);

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT 10, 20, 30, 'text'")?;
    assert!(stmt.step()?.is_row());

    assert_eq!(stmt.row::<Swapped>()?, Swapped(20, 10));
    assert_eq!(stmt.row::<Continued>()?, Continued(20, 30, 10));
    assert_eq!(stmt.row::<Last>()?, Last(30));
    assert_eq!(stmt.row::<Types<'_>>()?, Types("text", 10));
    Ok(())
}

#[test]
fn row_named_struct() -> Result<()> {
    #[derive(Debug, PartialEq, Row)]
    struct Continued {
        #[sql(index = 1)]
        a: i64,
        b: i64,
        #[sql(index = 0)]
        c: i64,
    }

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT 10, 20, 30")?;

    let expected = Continued {
        a: 20,
        b: 30,
        c: 10,
    };

    assert_eq!(stmt.next::<Continued>()?, Some(expected));
    Ok(())
}

/// Errors refer to the field by its position in the struct, and to the column
/// which was read.
#[test]
fn row_tuple_struct_error() -> Result<()> {
    #[derive(Debug, Row)]
    #[allow(dead_code)]
    struct Swapped(#[sql(index = 1)] i64, #[sql(index = 0)] i8);

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT 1000 AS a, 20 AS b")?;
    let error = stmt.next::<Swapped>().unwrap_err();
    assert_eq!(error.code(), Code::MISMATCH);

    let error = error.to_string();
    assert!(error.contains("column 0 (`a`)"), "{error}");
    assert!(error.contains("field `1`"), "{error}");
    Ok(())
}

#[test]
fn bind_tuple_struct() -> Result<()> {
    #[derive(Bind)]
    struct Swapped(#[sql(index = 1)] i64, #[sql(index = 0)] i64);

    #[derive(Bind)]
    struct Continued(#[sql(index = 1)] i64, i64, #[sql(index = 0)] i64);

    #[derive(Bind)]
    struct Types<'a>(#[sql(index = 1)] &'a str, #[sql(index = 0)] i64);

    let c = Connection::open_in_memory()?;

    let mut stmt = c.prepare("SELECT ?1, ?2")?;
    stmt.bind(Swapped(10, 20))?;
    assert_eq!(stmt.next::<(i64, i64)>()?, Some((20, 10)));

    stmt.reset()?;
    stmt.bind(Types("text", 20))?;
    assert_eq!(stmt.next::<(i64, &str)>()?, Some((20, "text")));

    let mut stmt = c.prepare("SELECT ?1, ?2, ?3")?;
    stmt.bind(Continued(10, 20, 30))?;
    assert_eq!(stmt.next::<(i64, i64, i64)>()?, Some((30, 10, 20)));
    Ok(())
}

/// Fields bound by name don't take up an index, but do take up a position.
#[test]
fn bind_tuple_struct_names() -> Result<()> {
    #[derive(Bind)]
    struct Names(#[sql(name = ":a")] i64, #[sql(name = c":b")] i64);

    #[derive(Bind)]
    struct Mixed(#[sql(name = ":b")] i64, i64);

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT :a, :b")?;

    stmt.bind(Names(10, 20))?;
    assert_eq!(stmt.next::<(i64, i64)>()?, Some((10, 20)));

    stmt.reset()?;
    stmt.bind(Mixed(10, 20))?;
    assert_eq!(stmt.next::<(i64, i64)>()?, Some((20, 10)));
    Ok(())
}
