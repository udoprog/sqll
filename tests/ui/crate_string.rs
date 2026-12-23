use sqll::{Bind, BindValue, FromColumn, Row, Statements};

#[derive(Row)]
#[sql(crate = "::sqll")]
struct A(i64);

#[derive(Bind)]
#[sql(crate = "::sqll")]
struct B(i64);

#[derive(FromColumn)]
#[sql(crate = "::sqll")]
struct C(i64);

#[derive(BindValue)]
#[sql(crate = "::sqll")]
struct D(i64);

#[derive(Statements)]
#[sql(crate = "::sqll")]
struct E {}

fn main() {}
