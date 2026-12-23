//! Reading a column which the query does not return.

use sqll::{Code, Connection, FromColumn, Null, OwnedValue, Result, Row, Value};

#[derive(Debug, Row)]
#[allow(dead_code)]
struct User {
    id: i64,
    email: Option<String>,
}

#[track_caller]
fn missing<T>(c: &Connection)
where
    T: for<'stmt> FromColumn<'stmt> + core::fmt::Debug,
{
    let mut stmt = c.prepare("SELECT 1, NULL").unwrap();
    assert!(stmt.step().unwrap().is_row());

    for column in [2, 1000, usize::MAX] {
        let e = stmt.column::<T>(column).unwrap_err();
        assert_eq!(e.code(), Code::RANGE);
    }
}

#[test]
fn every_type() -> Result<()> {
    let c = Connection::open_in_memory()?;
    missing::<Null>(&c);
    missing::<i64>(&c);
    missing::<f64>(&c);
    missing::<String>(&c);
    missing::<Vec<u8>>(&c);
    missing::<OwnedValue>(&c);
    missing::<Option<i64>>(&c);
    missing::<Option<String>>(&c);

    let mut stmt = c.prepare("SELECT 1")?;
    assert!(stmt.step()?.is_row());
    let e = stmt.column::<Value<'_>>(1).unwrap_err();
    assert_eq!(e.code(), Code::RANGE);
    Ok(())
}

#[test]
fn names_the_field() -> Result<()> {
    let c = Connection::open_in_memory()?;

    let mut stmt = c.prepare("SELECT 1")?;
    let e = stmt.next::<User>().unwrap_err();
    assert_eq!(e.code(), Code::RANGE);
    assert_eq!(
        e.to_string(),
        "field `email` from column 1: no such column, the number of columns is 1"
    );

    let mut stmt = c.prepare("SELECT 1, NULL")?;
    assert_eq!(stmt.next::<User>()?.expect("row").email, None);
    Ok(())
}
