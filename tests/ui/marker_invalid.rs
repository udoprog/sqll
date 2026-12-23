use sqll::{FromColumn, Row};

#[derive(Row)]
#[sql(marker)]
struct Missing<'stmt> {
    value: &'stmt str,
}

#[derive(Row)]
#[sql(marker = "LiteralRow")]
struct Literal<'stmt> {
    value: &'stmt str,
}

#[derive(Row)]
#[sql(marker = path::PathRow)]
struct Path<'stmt> {
    value: &'stmt str,
}

#[derive(Row)]
#[sql(marker = FirstRow, marker = SecondRow)]
struct Twice<'stmt> {
    value: &'stmt str,
}

#[derive(FromColumn)]
#[sql(marker = FirstColumn)]
#[sql(marker = SecondColumn)]
struct TwiceColumn<'stmt> {
    value: &'stmt str,
}

#[derive(FromColumn)]
#[sql(marker)]
struct MissingColumn<'stmt> {
    value: &'stmt str,
}

fn main() {}
