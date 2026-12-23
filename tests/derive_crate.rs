//! The two forms of `#[sql(crate)]`: on its own for the current crate, which is
//! this file, and with a path.

// What `#[sql(crate)]` refers to.
pub use sqll::*;

mod nested {
    pub mod exported {
        pub use sqll_core::*;
    }
}

/// Everything here is derived without `sqll` in scope under its own name.
mod current {
    #[derive(Debug, PartialEq, crate::FromColumn, crate::BindValue)]
    #[sql(crate)]
    pub struct Id {
        pub value: i64,
    }

    #[derive(Debug, PartialEq, crate::FromColumn, crate::BindValue)]
    #[sql(crate, integer)]
    pub enum Kind {
        A,
        B,
    }

    #[derive(crate::Bind)]
    #[sql(named, crate)]
    pub struct Params {
        pub id: Id,
        pub kind: Kind,
    }

    #[derive(Debug, PartialEq, crate::Row)]
    #[sql(crate, marker = PairRow)]
    pub struct Pair<'stmt>(pub Id, pub Kind, pub &'stmt str);

    #[cfg(feature = "pool")]
    #[derive(crate::Statements)]
    #[sql(crate, read_only)]
    pub struct Read {
        #[sql = "SELECT :id, :kind, 'text'"]
        pub pair: crate::TypedStatement<(Id, Kind), PairRow>,
    }
}

mod path {
    #[derive(Debug, PartialEq, sqll_core::FromColumn, sqll_core::BindValue)]
    #[sql(crate = crate::nested::exported)]
    pub struct Id {
        pub value: i64,
    }

    #[derive(sqll_core::Bind)]
    #[sql(crate = super::nested::exported)]
    pub struct Params {
        pub value: Id,
    }

    #[derive(Debug, PartialEq, sqll_core::Row)]
    #[sql(crate = ::sqll_core)]
    pub struct Single {
        pub id: Id,
    }
}

#[test]
fn current_crate() -> Result<()> {
    use self::current::{Id, Kind, Pair, Params};

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT :id, :kind, 'text'")?;

    stmt.bind(Params {
        id: Id { value: 4 },
        kind: Kind::B,
    })?;

    assert_eq!(stmt.next()?, Some(Pair(Id { value: 4 }, Kind::B, "text")));
    Ok(())
}

#[cfg(feature = "pool")]
#[test]
fn current_crate_statements() -> anyhow::Result<()> {
    use self::current::{Id, Kind, Pair, Read};

    let mut c = Connection::open_in_memory()?;
    let mut read = Read::build(&mut c)?;
    let mut stmt = read.pair.bind((Id { value: 1 }, Kind::A))?;
    assert_eq!(
        stmt.next_row()?,
        Some(Pair(Id { value: 1 }, Kind::A, "text"))
    );
    Ok(())
}

#[test]
fn path() -> Result<()> {
    use self::path::{Id, Params, Single};

    let c = Connection::open_in_memory()?;
    let mut stmt = c.prepare("SELECT ?")?;
    assert_eq!(
        stmt.first(Params {
            value: Id { value: 7 }
        })?,
        Some(Single {
            id: Id { value: 7 }
        })
    );
    Ok(())
}
