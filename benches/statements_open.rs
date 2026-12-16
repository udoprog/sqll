//! Building a large collection of statements, prepared eagerly or lazily.

use criterion::{BatchSize, Criterion};
use sqll::{Connection, OpenOptions, Prepared, Statements, TypedStatement};

criterion::criterion_group!(benches, open, first_use);
criterion::criterion_main!(benches);

macro_rules! collections {
    ($($name:ident)*) => {
        // Only one statement is used, the rest are there to be prepared.
        #[allow(dead_code)]
        #[derive(Statements)]
        #[sql(read_only)]
        struct Eager {
            $(
                #[sql(query = concat!("SELECT a, b, '", stringify!($name), "' FROM data WHERE a > ? ORDER BY a"))]
                $name: TypedStatement<i64, (i64, f64, String)>,
            )*
        }

        #[allow(dead_code)]
        #[derive(Statements)]
        #[sql(read_only, lazy)]
        struct Lazy {
            $(
                #[sql(query = concat!("SELECT a, b, '", stringify!($name), "' FROM data WHERE a > ? ORDER BY a"))]
                $name: TypedStatement<i64, (i64, f64, String)>,
            )*
        }
    };
}

collections! {
    s0 s1 s2 s3 s4 s5 s6 s7 s8 s9 s10 s11 s12 s13 s14 s15 s16 s17 s18 s19 s20
    s21 s22 s23 s24 s25 s26 s27 s28 s29 s30 s31 s32 s33 s34 s35 s36 s37 s38 s39
    s40 s41 s42 s43 s44 s45 s46 s47 s48 s49 s50 s51 s52 s53 s54 s55 s56 s57 s58
    s59 s60 s61 s62 s63 s64 s65 s66 s67 s68 s69 s70 s71 s72 s73 s74 s75 s76 s77
    s78 s79 s80 s81 s82 s83 s84 s85 s86 s87 s88 s89 s90 s91 s92 s93 s94 s95 s96
    s97 s98 s99 s100 s101 s102 s103 s104 s105 s106 s107 s108 s109 s110 s111
    s112 s113 s114 s115 s116 s117 s118 s119 s120 s121 s122 s123 s124 s125 s126
    s127
}

fn connection() -> Connection {
    let c = OpenOptions::new()
        .create()
        .read_write()
        .open_in_memory()
        .unwrap();
    c.execute("CREATE TABLE data (a INTEGER, b REAL)").unwrap();
    c.execute("INSERT INTO data VALUES (1, 1.0), (2, 2.0)")
        .unwrap();
    c
}

fn open(c: &mut Criterion) {
    let mut group = c.benchmark_group("open_128_statements");

    group.bench_function("eager", |b| {
        b.iter_batched(
            connection,
            |c| Prepared::<Eager>::new(c).unwrap(),
            BatchSize::SmallInput,
        );
    });

    group.bench_function("lazy", |b| {
        b.iter_batched(
            connection,
            |c| Prepared::<Lazy>::new(c).unwrap(),
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn first_use(c: &mut Criterion) {
    let mut group = c.benchmark_group("open_and_use_one");

    group.bench_function("eager", |b| {
        b.iter_batched(
            connection,
            |c| {
                let mut p = Prepared::<Eager>::new(c).unwrap();
                p.s7.bind(0).unwrap().first().unwrap()
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("lazy", |b| {
        b.iter_batched(
            connection,
            |c| {
                let mut p = Prepared::<Lazy>::new(c).unwrap();
                p.s7.bind(0).unwrap().first().unwrap()
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}
