//! With the `threadsafe` feature `Connection` is `Send` while statements do not
//! borrow it, so every safely opened connection must be serialized.

use std::format;
use std::thread;

use anyhow::Result;

use crate::{Connection, OpenOptions, State, ffi};

fn rw() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read_write().create();
    options
}

fn is_serialized(c: &Connection) -> Result<bool> {
    let stmt = c.prepare("SELECT 1")?;

    // SAFETY: The statement and its connection are alive. This returns NULL
    // unless the connection is in the "serialized" threading mode.
    let mutex = unsafe { ffi::sqlite3_db_mutex(ffi::sqlite3_db_handle(stmt.as_ptr())) };
    Ok(!mutex.is_null())
}

#[test]
fn safe_open_is_serialized() -> Result<()> {
    assert!(is_serialized(&rw().open_in_memory()?)?);
    assert!(is_serialized(
        &OpenOptions::empty().read_write().open_in_memory()?
    )?);
    assert!(is_serialized(&rw().open_in_memory()?)?);
    assert!(is_serialized(&rw().full_mutex().open_in_memory()?)?);
    assert!(is_serialized(&rw().full_mutex().open_in_memory()?)?);
    assert!(is_serialized(&Connection::open_in_memory()?)?);
    Ok(())
}

#[test]
#[allow(deprecated)]
fn deprecated_no_mutex_is_still_serialized() -> Result<()> {
    assert!(is_serialized(&rw().no_mutex().open_in_memory()?)?);
    assert!(is_serialized(
        &rw().no_mutex().full_mutex().open_in_memory()?
    )?);
    Ok(())
}

#[test]
fn no_mutex_unchecked_is_not_serialized() -> Result<()> {
    // SAFETY: The connection and its statements stay on this thread.
    let c = unsafe { rw().no_mutex_unchecked().open_in_memory()? };
    assert!(!is_serialized(&c)?);
    Ok(())
}

#[test]
fn into_send_accepts_every_safe_open() -> Result<()> {
    for options in [rw(), *rw().full_mutex()] {
        let c = options.open_in_memory()?;
        let stmt = c.prepare("SELECT 1")?;

        // SAFETY: Nothing is sent anywhere.
        unsafe {
            stmt.into_send()?;
            c.into_send()?;
        }
    }

    Ok(())
}

/// Moving a connection to another thread while one of its statements keeps
/// stepping on this one. This used to drive a `SQLITE_OPEN_NOMUTEX` handle from
/// two threads at once.
#[test]
#[cfg_attr(miri, ignore)]
fn connection_and_statement_on_different_threads() -> Result<()> {
    let c = rw().open_in_memory()?;

    c.execute(
        "
        CREATE TABLE src (n INTEGER);
        CREATE TABLE dst (n INTEGER);
        WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 1000)
        INSERT INTO src SELECT n FROM r;
        ",
    )?;

    let mut select = c.prepare("SELECT n FROM src")?;

    let writer = thread::spawn(move || -> Result<()> {
        for n in 0..2000 {
            c.execute(format!("INSERT INTO dst VALUES ({n})"))?;
        }

        Ok(())
    });

    let mut total = 0i64;

    for _ in 0..20 {
        select.reset()?;

        while let State::Row = select.step()? {
            total += select.column::<i64>(0)?;
        }
    }

    writer.join().unwrap()?;
    assert_eq!(total, 20 * 500_500);
    Ok(())
}

/// An error message outlives the errors which come after it.
#[test]
#[cfg(feature = "alloc")]
fn error_message_is_owned() {
    let c = crate::Connection::open_in_memory().unwrap();

    c.execute("SELECT * FROM first_missing").unwrap_err();
    let message = c.error_message();
    c.execute("SELECT * FROM second_missing").unwrap_err();

    assert_eq!(message, "no such table: first_missing");
    assert_eq!(c.error_message(), "no such table: second_missing");
}

/// Every error has the message of its own call, when a connection and one of
/// its statements fail on different threads.
#[test]
#[cfg(all(feature = "alloc", feature = "threadsafe"))]
fn errors_on_two_threads() {
    use alloc::string::ToString;

    let c = crate::Connection::open_in_memory().unwrap();
    c.execute("CREATE TABLE t (n INTEGER CHECK (n > 0))")
        .unwrap();

    let stmt = c.prepare("INSERT INTO t VALUES (?)").unwrap();
    // SAFETY: The connection is serialized.
    let mut stmt = unsafe { stmt.into_send().unwrap() };

    std::thread::scope(|scope| {
        scope.spawn(move || {
            for _ in 0..2000 {
                let e = stmt.execute(0).unwrap_err();
                assert_eq!(e.to_string(), "CHECK constraint failed: n > 0");
                stmt.reset().unwrap();
            }
        });

        scope.spawn(move || {
            for n in 0..2000 {
                let e = c.execute(alloc::format!("SELECT * FROM t{n}")).unwrap_err();
                assert_eq!(e.to_string(), alloc::format!("no such table: t{n}"));
            }
        });
    });
}

/// Errors from binding do not go through the connection, but have the same
/// message.
#[test]
#[cfg(feature = "alloc")]
fn bind_error_message() {
    use alloc::string::ToString;

    let c = crate::Connection::open_in_memory().unwrap();
    let mut stmt = c.prepare("SELECT ?").unwrap();

    let e = stmt.bind_value(crate::Index::BIND + 1, 1).unwrap_err();
    assert_eq!(e.code(), crate::Code::RANGE);
    assert_eq!(e.to_string(), c.error_message());

    assert!(stmt.step().unwrap().is_row());
    let e = stmt.bind_value(crate::Index::BIND, 1).unwrap_err();
    assert_eq!(e.code(), crate::Code::MISUSE);
    assert_eq!(e.to_string(), c.error_message());
}
