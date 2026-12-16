use anyhow::Result;
use sqll::{Code, OpenOptions, PoolBuilder, Prepared, SendStatement, Statements, TypedStatement};

#[derive(Statements)]
#[sql(lazy)]
struct Users {
    #[sql = "INSERT INTO users (name) VALUES (?)"]
    insert: TypedStatement<String, ()>,
    #[sql = "SELECT name FROM users ORDER BY name"]
    names: TypedStatement<(), String>,
}

#[derive(Statements)]
#[sql(read_only, lazy)]
struct ReadOnlyWithInsert {
    #[sql = "SELECT COUNT(*) FROM users"]
    count: TypedStatement<(), i64>,
    #[sql = "INSERT INTO users (name) VALUES ('Mallory')"]
    insert: TypedStatement<(), ()>,
}

#[derive(Statements)]
#[sql(lazy)]
struct WrongColumns {
    #[sql = "SELECT 1"]
    pair: TypedStatement<(), (i64, i64)>,
}

#[derive(Statements)]
#[sql(lazy)]
struct Tuple(#[sql = "SELECT name FROM missing"] TypedStatement<(), String>);

#[derive(Statements)]
struct EagerWithLazy {
    #[sql = "SELECT 1"]
    one: SendStatement,
    #[sql(statements)]
    users: Users,
}

#[derive(Statements)]
#[sql(read_only, lazy)]
struct Read {
    #[sql = "SELECT name FROM users ORDER BY name"]
    names: TypedStatement<(), String>,
}

#[derive(Statements)]
#[sql(lazy)]
struct Write {
    #[sql(statements)]
    read: Read,
    #[sql = "INSERT INTO users (name) VALUES (?)"]
    insert: TypedStatement<String, ()>,
}

fn memory() -> Result<sqll::Connection> {
    Ok(OpenOptions::new().create().read_write().open_in_memory()?)
}

#[test]
fn prepared_on_first_use() -> Result<()> {
    // The table does not exist when the collection is built.
    let mut users = Prepared::<Users>::new(memory()?)?;
    users
        .connection()
        .execute("CREATE TABLE users (name TEXT)")?;

    users.insert.execute("Bob")?;
    users.insert.execute("Alice")?;

    let names = users.names.query()?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(names, ["Alice", "Bob"]);
    Ok(())
}

#[test]
fn error_on_first_use_names_field() -> Result<()> {
    let mut users = Prepared::<Users>::new(memory()?)?;

    let Err(e) = users.insert.execute("Alice") else {
        panic!("expected the insert to fail");
    };

    assert_eq!(e.code(), Code::ERROR);
    assert_eq!(e.to_string(), "field `insert`: no such table: users");

    // A failed statement is prepared again on its next use.
    users
        .connection()
        .execute("CREATE TABLE users (name TEXT)")?;
    users.insert.execute("Alice")?;
    assert_eq!(users.names.query()?.first()?.as_deref(), Some("Alice"));
    Ok(())
}

#[test]
fn read_only_checked_before_step() -> Result<()> {
    let c = memory()?;
    c.execute("CREATE TABLE users (name TEXT)")?;

    let mut read = Prepared::<ReadOnlyWithInsert>::new(c)?;

    let Err(e) = read.insert.execute(()) else {
        panic!("expected the insert to be rejected");
    };

    assert_eq!(e.code(), Code::MISUSE);
    assert_eq!(e.to_string(), "field `insert`: statement is not read-only");
    assert_eq!(read.count.query()?.first()?, Some(0));

    let e = read.prepare_all().unwrap_err();
    assert_eq!(e.to_string(), "field insert is not read-only");
    Ok(())
}

#[test]
fn column_count_checked() -> Result<()> {
    let mut stmts = Prepared::<WrongColumns>::new(memory()?)?;

    let Err(e) = stmts.pair.query() else {
        panic!("expected the query to be rejected");
    };

    assert_eq!(
        e.to_string(),
        "field `pair`: unexpected column count for statement: expected 2, got 1"
    );

    let e = stmts.prepare_all().unwrap_err();
    assert_eq!(
        e.to_string(),
        "field pair build failed: unexpected column count for statement: expected 2, got 1"
    );
    Ok(())
}

#[test]
fn tuple_struct() -> Result<()> {
    let mut stmts = Prepared::<Tuple>::new(memory()?)?;

    let Err(e) = stmts.0.query() else {
        panic!("expected the query to fail");
    };

    assert_eq!(e.to_string(), "no such table: missing");

    let e = stmts.prepare_all().unwrap_err();
    assert_eq!(e.to_string(), "index 0 prepare failed");
    Ok(())
}

#[test]
fn prepare_all_nested() -> Result<()> {
    let mut stmts = Prepared::<EagerWithLazy>::new(memory()?)?;
    let e = stmts.prepare_all().unwrap_err();
    assert_eq!(e.to_string(), "field insert prepare failed");

    stmts
        .connection()
        .execute("CREATE TABLE users (name TEXT)")?;
    stmts.prepare_all()?;
    stmts.users.insert.execute("Alice")?;
    assert_eq!(stmts.one.first::<i64>(())?, Some(1));
    Ok(())
}

#[test]
fn pool() -> Result<()> {
    let mut pool = PoolBuilder::new(OpenOptions::new(), 2)
        .with_write_setup(|c| c.execute("CREATE TABLE users (name TEXT)"))
        .open_in_memory::<Read, Write>()?;

    pool.prepare_all()?;

    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let pool = std::sync::Arc::new(pool);

    runtime.block_on(async {
        let mut write = pool.exclusive().await?;
        write.insert.execute("Alice")?;
        assert_eq!(write.read.names.query()?.first()?.as_deref(), Some("Alice"));
        drop(write);

        let mut read = pool.shared().await?;
        assert_eq!(read.names.query()?.first()?.as_deref(), Some("Alice"));
        Ok(())
    })
}
