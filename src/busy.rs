use core::alloc::Layout;
use core::cell::Cell;
use core::ffi::{c_int, c_void};
use core::ptr::NonNull;

use alloc::boxed::Box;

use crate::{Code, Error, Result};

/// The part of [`Inner`] which does not depend on the type of the closure.
struct Header {
    /// Set while the closure is being called.
    running: Cell<bool>,
    /// Set when the handler was dropped while the closure was being called, so
    /// that it is freed once the call returns.
    dropped: Cell<bool>,
    free: unsafe fn(NonNull<Header>),
}

#[repr(C)]
struct Inner<F> {
    header: Header,
    callback: F,
}

/// An owned busy handler closure.
///
/// The closure can get hold of the connection it is installed on, and use it to
/// cause another busy event, or to replace or clear the handler. The former
/// does not call the closure again, and the latter keeps it alive until it has
/// returned.
pub(crate) struct BusyHandler {
    header: NonNull<Header>,
}

impl BusyHandler {
    pub(crate) fn new<F>(callback: F) -> Result<Self>
    where
        F: FnMut(usize) -> bool,
    {
        // NB: This is never zero-sized, since it has a header.
        let layout = Layout::new::<Inner<F>>();

        // SAFETY: The layout is not zero-sized.
        let ptr = unsafe { alloc::alloc::alloc(layout) };

        let Some(ptr) = NonNull::new(ptr.cast::<Inner<F>>()) else {
            return Err(Error::new(Code::NOMEM, "allocation failed"));
        };

        // SAFETY: This was just allocated with the layout of `Inner<F>`.
        unsafe {
            ptr.write(Inner {
                header: Header {
                    running: Cell::new(false),
                    dropped: Cell::new(false),
                    free: free::<F>,
                },
                callback,
            });
        }

        Ok(Self { header: ptr.cast() })
    }

    /// The argument to install [`call`] with.
    #[inline]
    pub(crate) fn as_ptr(&self) -> *mut c_void {
        self.header.as_ptr().cast()
    }
}

impl Drop for BusyHandler {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: The closure is freed either here or by the call which is
        // running, never both. A running call is on this thread, since SQLite
        // holds the mutex of the connection while it calls the handler, and the
        // handler has to be uninstalled before this is dropped.
        unsafe {
            let header = self.header.as_ref();

            if header.running.get() {
                header.dropped.set(true);
            } else {
                (header.free)(self.header);
            }
        }
    }
}

/// # Safety
///
/// `header` must be from an [`Inner<F>`] which is not used afterwards.
unsafe fn free<F>(header: NonNull<Header>) {
    // SAFETY: It was allocated with the global allocator and the same layout.
    drop(unsafe { Box::from_raw(header.cast::<Inner<F>>().as_ptr()) });
}

/// The function to install as a busy handler.
///
/// # Safety
///
/// `ptr` must be from [`BusyHandler::as_ptr`] of a handler for `F` which has
/// not been dropped.
pub(crate) unsafe extern "C" fn call<F>(ptr: *mut c_void, attempts: c_int) -> c_int
where
    F: FnMut(usize) -> bool,
{
    // SAFETY: `running` ensures that there is only one reference to the closure,
    // and keeps it from being freed while it is being called. Only shared
    // references are made to the header.
    unsafe {
        let inner = ptr.cast::<Inner<F>>();
        let header = &raw const (*inner).header;

        if (*header).running.replace(true) {
            return 0;
        }

        let retry = ((*inner).callback)(usize::try_from(attempts).unwrap_or_default());

        (*header).running.set(false);

        if (*header).dropped.get() {
            free::<F>(NonNull::new_unchecked(header.cast_mut()));
        }

        c_int::from(retry)
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use core::cell::RefCell;

    use super::{BusyHandler, call};

    /// Get the function for the type of a closure.
    fn call_of<F>(_: &F) -> unsafe extern "C" fn(*mut core::ffi::c_void, i32) -> i32
    where
        F: FnMut(usize) -> bool,
    {
        call::<F>
    }

    #[test]
    fn calls_and_frees() {
        let token = Rc::new(());
        let captured = token.clone();
        let mut calls = 0;

        let f = move |attempts| {
            let _ = &captured;
            calls += 1;
            calls == attempts
        };

        let call = call_of(&f);
        let handler = BusyHandler::new(f).unwrap();

        unsafe {
            assert_eq!(call(handler.as_ptr(), 1), 1);
            assert_eq!(call(handler.as_ptr(), 1), 0);
        }

        assert_eq!(Rc::strong_count(&token), 2);
        drop(handler);
        assert_eq!(Rc::strong_count(&token), 1);
    }

    #[test]
    fn dropped_while_running() {
        let token = Rc::new(());
        let captured = token.clone();
        let slot = Rc::new(RefCell::new(None::<BusyHandler>));
        let inner = slot.clone();

        let f = move |_| {
            drop(inner.borrow_mut().take());
            // The captured values are still there.
            Rc::strong_count(&captured) == 2
        };

        let call = call_of(&f);
        let handler = BusyHandler::new(f).unwrap();
        let ptr = handler.as_ptr();
        *slot.borrow_mut() = Some(handler);

        assert_eq!(unsafe { call(ptr, 0) }, 1);
        assert_eq!(Rc::strong_count(&token), 1);
        assert_eq!(Rc::strong_count(&slot), 1);
    }
}
