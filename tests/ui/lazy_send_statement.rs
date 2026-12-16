use sqll::{SendStatement, Statements, TypedStatement};

#[derive(Statements)]
#[sql(lazy)]
struct Read {
    #[sql = "SELECT 1"]
    typed: TypedStatement<(), i64>,
    #[sql = "SELECT 2"]
    send: SendStatement,
}

fn main() {}
