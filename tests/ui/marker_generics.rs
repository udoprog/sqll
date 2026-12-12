use sqll::{FromColumn, Row};

#[derive(Row)]
#[sql(marker = OwnedRow)]
struct Owned {
    name: String,
}

#[derive(Row)]
#[sql(marker = GenericRow)]
struct Generic<'stmt, T>
where
    T: FromColumn<'stmt>,
{
    name: &'stmt str,
    value: T,
}

#[derive(FromColumn)]
#[sql(integer, marker = LevelColumn)]
enum Level {
    Low,
}

fn main() {}
