use core::ffi::c_int;
use core::fmt;

/// Defines the index for a column.
///
/// This hides the implementation detail for traits which reference a column.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Column {
    raw: c_int,
}

impl Column {
    /// The first column index used when reading values from a [`Statement`].
    ///
    /// [`Statement`]: https://docs.rs/sqll/latest/sqll/struct.Statement.html
    pub const FIRST: Self = Self::from_raw(0);

    /// Construct a column from its raw representation.
    pub const fn from_raw(raw: c_int) -> Self {
        Self { raw }
    }

    /// Get the raw representation of the column.
    #[inline]
    pub const fn raw(&self) -> c_int {
        self.raw
    }
}

/// Convert from a zero-based index.
///
/// An index which is too large for SQLite becomes the largest one, which is out
/// of range for every statement.
///
/// # Examples
///
/// ```
/// use core::ffi::c_int;
/// use sqll::Column;
///
/// assert_eq!(Column::from(1), Column::from_raw(1));
/// assert_eq!(Column::from(usize::MAX), Column::from_raw(c_int::MAX));
/// ```
impl From<usize> for Column {
    #[inline]
    fn from(value: usize) -> Self {
        Column {
            raw: c_int::try_from(value).unwrap_or(c_int::MAX),
        }
    }
}

impl fmt::Debug for Column {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}
