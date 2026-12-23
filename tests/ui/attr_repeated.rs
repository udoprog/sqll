use sqll::{Bind, FromColumn, Row, Statements};

#[derive(Row)]
#[sql(crate = ::sqll, crate = ::other)]
struct Crate {
    a: i64,
}

#[derive(Bind)]
#[sql(named)]
#[sql(named)]
struct Named {
    a: i64,
}

#[derive(Row)]
struct Index {
    #[sql(index = 1, index = 2)]
    a: i64,
}

#[derive(FromColumn)]
#[sql(text, rename_all = "lowercase", rename_all = "UPPERCASE")]
enum RenameAll {
    A,
}

#[derive(FromColumn)]
#[sql(text)]
enum Rename {
    #[sql(rename = "a", rename = "b")]
    A,
}

#[derive(FromColumn)]
#[sql(integer)]
enum Value {
    #[sql(value = 1, value = 2)]
    A,
    #[sql(other, other)]
    B,
}

#[derive(Statements)]
#[sql(crate, crate = ::sqll)]
struct Empty {}

fn main() {}
