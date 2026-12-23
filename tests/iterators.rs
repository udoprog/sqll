//! Iterators over rows end for good, where SQLite would start over.

use sqll::{Connection, Result};

#[test]
fn ends_after_the_last_row() -> Result<()> {
    let c = Connection::open_in_memory()?;
    c.execute("CREATE TABLE t (n INTEGER)")?;

    let mut insert = c.prepare("INSERT INTO t VALUES (1) RETURNING n")?;
    let mut rows = insert.iter::<i64>();
    assert_eq!(rows.next().transpose()?, Some(1));
    assert!(rows.next().is_none());
    assert!(rows.next().is_none());

    let mut rows = c.prepare("SELECT n FROM t")?.into_iter::<i64>();
    assert_eq!(rows.next().transpose()?, Some(1));
    assert!(rows.next().is_none());
    assert!(rows.next().is_none());
    Ok(())
}

#[test]
fn ends_after_a_failure() -> Result<()> {
    let c = Connection::open_in_memory()?;
    let sql = "SELECT abs(-9223372036854775808)";

    assert_eq!(c.prepare(sql)?.iter::<i64>().count(), 1);
    assert_eq!(c.prepare(sql)?.into_iter::<i64>().count(), 1);
    assert_eq!(c.prepare(sql)?.iter::<i64>().flatten().count(), 0);
    Ok(())
}

#[test]
fn continues_after_a_row_of_the_wrong_type() -> Result<()> {
    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("VALUES (1), ('two'), (3)")?;

    let rows = stmt.iter::<i64>().map(Result::ok).collect::<Vec<_>>();
    assert_eq!(rows, [Some(1), None, Some(3)]);

    // The statement can be used again.
    assert_eq!(stmt.iter::<i64>().flatten().count(), 2);
    Ok(())
}
