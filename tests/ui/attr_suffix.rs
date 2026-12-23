use sqll::{FromColumn, Row};

#[derive(Row)]
struct Index {
    #[sql(index = 7banana)]
    a: i64,
}

#[derive(FromColumn)]
#[sql(integer)]
enum Value {
    #[sql(value = 1banana)]
    A,
}

#[derive(FromColumn)]
#[sql(integer)]
enum Constant {
    #[sql(value = VALUE)]
    A,
}

#[derive(FromColumn)]
#[sql(integer)]
enum Discriminant {
    A = VALUE,
}

const VALUE: isize = 1;

fn main() {}
