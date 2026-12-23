use core::ffi::{CStr, c_char};

use crate::Text;

/// Helper to evaluate sqlite3 statements.
macro_rules! __sqlite3_try {
    ($db:expr, $expr:expr) => {{
        let code = $expr;

        if code != $crate::ffi::SQLITE_OK {
            return Err($crate::Error::new(
                $crate::Code::from_raw(code),
                $db.error_message(),
            ));
        }
    }};
}

pub(crate) use __sqlite3_try as sqlite3_try;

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

pub(crate) unsafe fn c_to_error_text(ptr: *const c_char) -> &'static Text {
    // NB: This is the same message as set by sqlite.
    static DEFAULT_MESSAGE: &Text = Text::from_bytes(b"not an error");
    unsafe { c_to_text(ptr).unwrap_or(DEFAULT_MESSAGE) }
}
