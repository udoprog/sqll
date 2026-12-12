use sqll::{BoundStatement, Ref, Result, Row, TypedStatement};

#[derive(Row)]
#[sql(marker = PersonRow)]
struct Person<'stmt> {
    name: &'stmt str,
}

fn next_row(mut stmt: BoundStatement<'_, (), Ref<[u8]>>) -> Result<()> {
    let a = stmt.next_row()?;
    let b = stmt.next_row()?;
    assert_ne!(a, b);
    Ok(())
}

fn next_marker(mut stmt: BoundStatement<'_, (), PersonRow>) -> Result<()> {
    let a = stmt.next_row()?;
    stmt.next_row()?;
    drop(a);
    Ok(())
}

fn reset(mut stmt: BoundStatement<'_, (), Ref<str>>) -> Result<()> {
    let row = stmt.next_row()?;
    stmt.reset()?;
    drop(row);
    Ok(())
}

fn drop_bound(stmt: &mut TypedStatement<(), Ref<str>>) -> Result<()> {
    let row = {
        let mut stmt = stmt.query()?;
        stmt.next_row()?
    };
    drop(row);
    Ok(())
}

// The row would outlive the statement being reset when `bound` is dropped.
fn outlive<'a>(stmt: &'a mut TypedStatement<(), Ref<str>>) -> Result<Option<&'a str>> {
    let mut bound = stmt.query()?;
    bound.next_row()
}

fn main() {}
