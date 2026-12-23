use std::thread;

use alloc::vec::Vec;

use anyhow::{Context, Result};

use crate::{Code, Connection, Index, Null, OpenOptions};

use super::data;

#[test]
fn connection_open_with_flags() -> Result<()> {
    let dir = tempfile::tempdir().context("tempdir")?;
    let path = dir.path().join("database.sqlite3");

    let mut c = Connection::open(&path)?;

    data::users(&mut c)?;

    let mut flags = OpenOptions::new();
    flags.read_only();
    let c = flags.open(path)?;
    let e = c
        .execute("INSERT INTO users VALUES (2, 'Bob', NULL, NULL, NULL)")
        .unwrap_err();

    assert_eq!(e.code(), Code::READONLY);
    Ok(())
}

#[test]
fn connection_busy_handler() -> Result<()> {
    let dir = tempfile::tempdir().context("tempdir")?;
    let path = dir.path().join("database.sqlite3");

    let mut c = Connection::open(&path)?;

    data::users(&mut c)?;

    let mut guards = Vec::with_capacity(100);

    for _ in 0..100 {
        let path = path.to_path_buf();

        guards.push(thread::spawn(move || -> Result<bool> {
            let mut c = Connection::open(path)?;
            c.busy_handler(|_| true)?;
            let mut stmt = c.prepare("INSERT INTO users VALUES (?, ?, ?, ?, ?)")?;
            stmt.bind_value(Index::BIND, 2i64)?;
            stmt.bind_value(Index::BIND + 1, "Bob")?;
            stmt.bind_value(Index::BIND + 2, 69.42)?;
            stmt.bind_value(Index::BIND + 3, &[0x69u8, 0x42u8][..])?;
            stmt.bind_value(Index::BIND + 4, Null)?;
            assert!(stmt.step()?.is_done());
            Ok(true)
        }));
    }

    for guard in guards {
        assert!(guard.join().unwrap()?);
    }

    Ok(())
}

#[test]
fn connection_busy_handler_drops_closure() -> Result<()> {
    use alloc::sync::Arc;

    let first = Arc::new(());
    let second = Arc::new(());

    let mut c = Connection::open_in_memory()?;

    let captured = first.clone();
    c.busy_handler(move |_| {
        let _ = &captured;
        false
    })?;
    assert_eq!(Arc::strong_count(&first), 2);

    // Replacing the handler drops the previous closure.
    let captured = second.clone();
    c.busy_handler(move |_| {
        let _ = &captured;
        false
    })?;
    assert_eq!(Arc::strong_count(&first), 1);
    assert_eq!(Arc::strong_count(&second), 2);

    // Clearing the handler drops the closure.
    c.clear_busy_handler()?;
    assert_eq!(Arc::strong_count(&second), 1);

    // Dropping the connection drops the closure.
    let captured = first.clone();
    c.busy_handler(move |_| {
        let _ = &captured;
        false
    })?;
    assert_eq!(Arc::strong_count(&first), 2);
    drop(c);
    assert_eq!(Arc::strong_count(&first), 1);
    Ok(())
}

/// A busy handler closure stays alive while statements keep the connection
/// open, and is freed once the last of them is dropped.
#[test]
fn connection_busy_handler_outlives_connection() -> Result<()> {
    use alloc::sync::Arc;

    let token = Arc::new(());

    let mut c = Connection::open_in_memory()?;

    let captured = token.clone();
    c.busy_handler(move |_| {
        let _ = &captured;
        false
    })?;

    let mut stmt = c.prepare("SELECT 1")?;
    drop(c);
    assert_eq!(Arc::strong_count(&token), 2);

    assert_eq!(stmt.next::<i64>()?, Some(1));
    drop(stmt);
    assert_eq!(Arc::strong_count(&token), 1);
    Ok(())
}

/// Two connections to the same database, where the first one holds a write
/// lock, so that anything the second one writes is busy.
fn contended(dir: &tempfile::TempDir) -> Result<(Connection, Connection)> {
    let path = dir.path().join("database.sqlite3");
    let holder = Connection::open(&path)?;
    holder.execute("CREATE TABLE t (n INTEGER); BEGIN IMMEDIATE")?;
    Ok((holder, Connection::open(&path)?))
}

/// A handler which uses its own connection is not called again while it runs.
#[test]
fn connection_busy_handler_is_not_reentrant() -> Result<()> {
    use alloc::sync::Arc;
    use std::sync::Mutex;

    let dir = tempfile::tempdir().context("tempdir")?;
    let (_holder, mut c) = contended(&dir)?;

    let mut outer = c.prepare("INSERT INTO t VALUES (1)")?;
    let slot = Arc::new(Mutex::new(None::<Connection>));
    let calls = Arc::new(Mutex::new(Vec::new()));

    let (inner, log) = (slot.clone(), calls.clone());

    c.busy_handler(move |attempts| {
        let c = inner.lock().unwrap();
        let code = c
            .as_ref()
            .unwrap()
            .execute("INSERT INTO t VALUES (2)")
            .unwrap_err()
            .code()
            .base();
        log.lock().unwrap().push((attempts, code));
        false
    })?;

    *slot.lock().unwrap() = Some(c);

    assert_eq!(outer.step().unwrap_err().code().base(), Code::BUSY);
    assert_eq!(*calls.lock().unwrap(), [(0, Code::BUSY)]);

    // The connection holds the handler, which holds the connection.
    slot.lock().unwrap().take();
    Ok(())
}

/// A handler which replaces or clears itself is kept until it has returned.
#[test]
fn connection_busy_handler_replaced_while_running() -> Result<()> {
    use alloc::sync::Arc;
    use std::sync::Mutex;

    type Replace = fn(&mut Connection) -> crate::Result<()>;

    let replace: [Replace; 3] = [
        |c| c.clear_busy_handler(),
        |c| c.busy_timeout(0),
        |c| c.busy_handler(|_| false),
    ];

    for replace in replace {
        let dir = tempfile::tempdir().context("tempdir")?;
        let (_holder, mut c) = contended(&dir)?;

        let mut outer = c.prepare("INSERT INTO t VALUES (1)")?;
        let slot = Arc::new(Mutex::new(None::<Connection>));
        let token = Arc::new(());
        let alive = Arc::new(Mutex::new(0));

        let (inner, captured, seen) = (slot.clone(), token.clone(), alive.clone());

        c.busy_handler(move |_| {
            replace(inner.lock().unwrap().as_mut().unwrap()).unwrap();
            *seen.lock().unwrap() = Arc::strong_count(&captured);
            false
        })?;

        *slot.lock().unwrap() = Some(c);

        assert_eq!(outer.step().unwrap_err().code().base(), Code::BUSY);
        assert_eq!(*alive.lock().unwrap(), 2);
        assert_eq!(Arc::strong_count(&token), 1);
    }

    Ok(())
}
