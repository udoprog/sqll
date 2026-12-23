use core::ffi::{CStr, c_char, c_int};

#[cfg(feature = "alloc")]
use alloc::string::{String, ToString};

use crate::{Code, Error, Text, ffi};

/// Evaluate a function on `$db`, which is a raw connection, and return an error
/// with its message if it fails.
macro_rules! __sqlite3_try {
    ($db:expr, $expr:expr) => {{
        let lock = $crate::utils::DatabaseLock::new($db);
        let code = $expr;

        if code != $crate::ffi::SQLITE_OK {
            return Err(lock.error(code));
        }

        drop(lock);
    }};
}

pub(crate) use __sqlite3_try as sqlite3_try;

/// Holds the mutex of a connection.
///
/// The message of an error belongs to the connection, and is replaced and freed
/// by the next call which fails. To get the message of a particular call, this
/// has to be held from before the call until the message has been copied, since
/// statements can be used from other threads.
///
/// The mutex is recursive. It does nothing for a connection without one.
pub(crate) struct DatabaseLock {
    db: *mut ffi::sqlite3,
    mutex: *mut ffi::sqlite3_mutex,
}

impl DatabaseLock {
    /// # Safety
    ///
    /// `db` must be an open connection which outlives this.
    #[inline]
    pub(crate) unsafe fn new(db: *mut ffi::sqlite3) -> Self {
        unsafe {
            let mutex = ffi::sqlite3_db_mutex(db);
            ffi::sqlite3_mutex_enter(mutex);
            Self { db, mutex }
        }
    }

    /// Construct an error for the last call on the connection, which failed with
    /// `code`.
    #[cold]
    pub(crate) fn error(&self, code: c_int) -> Error {
        // SAFETY: The connection is open, and the message is copied while its
        // mutex is held.
        unsafe { Error::new(Code::from_raw(code), errmsg(self.db)) }
    }

    /// Copy the message of the last error on the connection.
    #[cfg(feature = "alloc")]
    pub(crate) fn message(&self) -> String {
        // SAFETY: As above.
        unsafe { errmsg(self.db).to_string() }
    }
}

impl Drop for DatabaseLock {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: This was entered on construction, and can't have moved to
        // another thread since it contains raw pointers.
        unsafe { ffi::sqlite3_mutex_leave(self.mutex) }
    }
}

/// Get the message of the last error on a connection.
///
/// # Safety
///
/// `db` must be an open connection. The message must not be used past the next
/// call on it, by any thread.
pub(crate) unsafe fn errmsg<'a>(db: *mut ffi::sqlite3) -> &'a Text {
    // NB: This is the same message as set by sqlite.
    static DEFAULT_MESSAGE: &Text = Text::from_bytes(b"not an error");
    unsafe { c_to_text(ffi::sqlite3_errmsg(db)).unwrap_or(DEFAULT_MESSAGE) }
}

/// Coerce a null-terminated string into UTF-8, returning `None` if the pointer
/// is null.
pub(crate) unsafe fn c_to_text<'a>(ptr: *const c_char) -> Option<&'a Text> {
    if ptr.is_null() {
        return None;
    }

    // SAFETY: The one assumption we are allowed to make about strings is that
    // they are null-terminated.
    let c_str = unsafe { CStr::from_ptr(ptr) };
    Some(Text::new(c_str.to_bytes()))
}
