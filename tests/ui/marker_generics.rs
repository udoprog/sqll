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

#[derive(Row)]
#[sql(marker = TwoRow)]
struct Two<'a, 'b>(&'a str, &'b str);

#[derive(Row)]
#[sql(marker = ConstRow)]
struct Const<'stmt, const N: usize>(&'stmt str, [u8; N]);

#[derive(FromColumn)]
#[sql(marker = OwnedColumn)]
struct OwnedName {
    value: String,
}

#[derive(FromColumn)]
#[sql(integer, marker = LevelColumn)]
enum Level {
    Low,
}

fn main() {}
