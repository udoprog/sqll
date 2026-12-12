use sqll::{FromColumn, Row};

#[derive(Row)]
#[sql(marker)]
struct Missing<'stmt>(&'stmt str);

#[derive(Row)]
#[sql(marker = "LiteralRow")]
struct Literal<'stmt>(&'stmt str);

#[derive(Row)]
#[sql(marker = path::PathRow)]
struct Path<'stmt>(&'stmt str);

#[derive(Row)]
#[sql(marker = FirstRow, marker = SecondRow)]
struct Twice<'stmt>(&'stmt str);

#[derive(FromColumn)]
#[sql(marker = FirstColumn)]
#[sql(marker = SecondColumn)]
struct TwiceColumn<'stmt>(&'stmt str);

#[derive(FromColumn)]
#[sql(marker)]
struct MissingColumn<'stmt>(&'stmt str);

fn main() {}
