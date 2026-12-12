use sqll::{BoundStatement, Ref, Row};

#[derive(Row)]
#[sql(marker = PersonRow)]
struct Person<'stmt> {
    name: &'stmt str,
}

fn iterate(mut stmt: BoundStatement<'_, (), Ref<str>>) {
    for row in &mut stmt {}
}

fn first(stmt: BoundStatement<'_, (), (Ref<[u8]>, i32)>) {
    let _ = stmt.first();
}

fn first_marker(stmt: BoundStatement<'_, (), PersonRow>) {
    let _ = stmt.first();
}

fn main() {}
