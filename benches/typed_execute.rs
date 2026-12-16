//! The cost of using a `TypedStatement` which is already prepared.

use criterion::Criterion;
use sqll::{OpenOptions, Prepared, Statements, TypedStatement};

criterion::criterion_group!(benches, typed);
criterion::criterion_main!(benches);

#[derive(Statements)]
struct Counter {
    #[sql = "UPDATE counter SET n = ?"]
    set: TypedStatement<i64, ()>,
    #[sql = "SELECT n FROM counter"]
    get: TypedStatement<(), i64>,
}

fn typed(c: &mut Criterion) {
    let conn = OpenOptions::new()
        .create()
        .read_write()
        .open_in_memory()
        .unwrap();

    conn.execute("CREATE TABLE counter (n INTEGER); INSERT INTO counter VALUES (0)")
        .unwrap();

    let mut counter = Prepared::<Counter>::new(conn).unwrap();

    c.bench_function("typed_execute", |b| {
        b.iter(|| counter.set.execute(42).unwrap());
    });

    c.bench_function("typed_query_first", |b| {
        b.iter(|| counter.get.query().unwrap().first().unwrap());
    });
}
