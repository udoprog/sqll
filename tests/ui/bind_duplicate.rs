use sqll::Bind;

#[derive(Bind)]
struct Indexes {
    #[sql(index = 1)]
    a: i64,
    #[sql(index = 1)]
    b: i64,
}

#[derive(Bind)]
struct Tuple(i64, #[sql(index = 0)] i64);

#[derive(Bind)]
#[sql(named)]
struct Names {
    a: i64,
    #[sql(name = ":a")]
    b: i64,
}

fn main() {}
