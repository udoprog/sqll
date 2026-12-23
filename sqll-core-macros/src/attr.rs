//! Parsing shared by the attributes of all derives.

use syn::{Error, LitInt, Path};

/// Set the value of an attribute, which can only be given once.
pub(super) fn set<T>(slot: &mut Option<T>, path: &Path, value: T) -> Result<(), Error> {
    if slot.is_some() {
        let name = path.get_ident().map(ToString::to_string);

        return Err(Error::new_spanned(
            path,
            format_args!(
                "`{}` may only be specified once",
                name.as_deref().unwrap_or("attribute")
            ),
        ));
    }

    *slot = Some(value);
    Ok(())
}

/// Parse an index, which has no suffix.
pub(super) fn index(lit: &LitInt) -> Result<usize, Error> {
    if !lit.suffix().is_empty() {
        return Err(Error::new_spanned(
            lit,
            "expected an integer without a suffix",
        ));
    }

    lit.base10_parse()
}
