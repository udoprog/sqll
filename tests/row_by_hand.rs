//! A `Row` implemented by hand, without any unsafe code.

#![forbid(unsafe_code)]

use sqll::{Column, Columns, Connection, Result, Row, Text};

/// Reads the same columns over and over while holding on to what it borrowed.
struct Repeated<'stmt> {
    text: [&'stmt Text; 2],
    blob: [&'stmt [u8]; 2],
}

impl<'stmt> Row<'stmt> for Repeated<'stmt> {
    const COUNT: usize = 2;

    fn from_row<S>(stmt: &'stmt mut S) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        let stmt: &'stmt S = stmt;
        let (a, b) = (Column::from_raw(0), Column::from_raw(1));

        let first = (stmt.column_text(a)?, stmt.column_blob(b)?);

        // None of these may invalidate what was borrowed above.
        for column in [a, b] {
            stmt.column_integer(column)?;
            stmt.column_float(column)?;
            stmt.column_type(column);
            stmt.column_name(column);
        }

        assert!(stmt.column_blob(a).is_err());
        assert!(stmt.column_text(b).is_err());

        let second = (stmt.column_text(a)?, stmt.column_blob(b)?);

        Ok(Self {
            text: [first.0, second.0],
            blob: [first.1, second.1],
        })
    }
}

#[test]
fn repeated_reads_stay_valid() -> Result<()> {
    for encoding in ["UTF-8", "UTF-16le", "UTF-16be"] {
        let c = Connection::open_in_memory()?;
        c.execute(format!(
            "PRAGMA encoding = '{encoding}'; CREATE TABLE t (a TEXT, b BLOB);"
        ))?;
        c.execute("INSERT INTO t VALUES ('12 bröd', zeroblob(4000)), ('', x'3132')")?;

        let mut stmt = c.prepare("SELECT a, b FROM t")?;

        let row = stmt.next::<Repeated<'_>>()?.expect("missing row");
        assert_eq!(row.text, [Text::new("12 bröd"); 2], "{encoding}");
        assert_eq!(row.blob, [&[0; 4000][..]; 2], "{encoding}");

        let row = stmt.next::<Repeated<'_>>()?.expect("missing row");
        assert_eq!(row.text, [Text::new(""); 2], "{encoding}");
        assert_eq!(row.blob, [&b"12"[..]; 2], "{encoding}");
    }

    Ok(())
}
