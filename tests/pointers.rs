//! The traits implemented for references and boxes.

use std::panic::{RefUnwindSafe, UnwindSafe};

use sqll::{
    Bind, BindValue, Columns, Connection, Error, FromUnsizedColumn, Index, Parameters, Result, ty,
};

#[repr(transparent)]
#[derive(Debug, PartialEq)]
struct Path {
    path: str,
}

impl Path {
    fn new(path: &str) -> &Self {
        // SAFETY: Path is #[repr(transparent)] over str.
        unsafe { &*(path as *const str as *const Path) }
    }
}

impl FromUnsizedColumn for Path {
    type Type = ty::Text;

    fn from_unsized_column<S>(stmt: &S, index: ty::Text) -> Result<&Self>
    where
        S: ?Sized + Columns,
    {
        Ok(Path::new(str::from_unsized_column(stmt, index)?))
    }
}

/// Binds more than one value, and so is not a `BindValue`.
struct Pair {
    a: i64,
    b: i64,
}

impl Bind for Pair {
    const COUNT: usize = 2;

    fn bind<S>(&self, stmt: &mut S) -> Result<()>
    where
        S: ?Sized + Parameters,
    {
        self.a.bind_value(stmt, Index::BIND)?;
        self.b.bind_value(stmt, Index::BIND + 1)
    }
}

#[test]
fn borrow_an_unsized_type() -> Result<()> {
    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT 'a/b', NULL")?;

    assert_eq!(
        stmt.next::<(&Path, Option<&Path>)>()?,
        Some((Path::new("a/b"), None))
    );

    Ok(())
}

#[test]
fn bind_through_pointers() -> Result<()> {
    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT ?, ?")?;

    let mut pair = Pair { a: 1, b: 2 };
    assert_eq!(stmt.first::<(i64, i64)>(&mut pair)?, Some((1, 2)));
    assert_eq!(stmt.first::<(i64, i64)>(Box::new(pair))?, Some((1, 2)));
    assert_eq!(<Box<Pair> as Bind>::COUNT, 2);

    let value: Box<str> = Box::from("text");
    assert_eq!(
        stmt.first::<(String, i64)>((value, &mut 2))?,
        Some((String::from("text"), 2))
    );

    Ok(())
}

#[test]
fn read_a_box() -> Result<()> {
    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT 1, NULL, 'text'")?;

    assert_eq!(
        stmt.next::<(Box<i64>, Option<Box<i64>>, Box<str>)>()?,
        Some((Box::new(1), None, Box::from("text")))
    );

    Ok(())
}

#[test]
fn errors_are_unwind_safe() {
    fn check<T: UnwindSafe + RefUnwindSafe + Send + Sync>() {}
    check::<Error>();
}
