use sqll::{FromColumn, Result, SendStatement, Statement, Statements, TypedStatement, ty};

type Alias<O> = TypedStatement<(), O>;

struct Custom;

impl FromColumn<'_> for Custom {
    type Type = ty::Integer;

    fn from_column(_: &Statement, _: ty::Integer) -> Result<Self> {
        Ok(Self)
    }
}

#[derive(Statements)]
struct Read {
    #[sql = "SELECT 1"]
    send: SendStatement,
    #[sql = "SELECT 'Alice'"]
    borrowed: TypedStatement<(), &'static str>,
    #[sql = "SELECT 1, 2"]
    custom: Alias<(i64, Custom)>,
}

fn main() {}
