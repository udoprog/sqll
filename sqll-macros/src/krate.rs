//! The crate which generated code refers to.
//!
//! This is parsed the same way as in `sqll-core-macros`.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::{Error, Ident, LitStr, Path, Token};

/// The path used without a `crate` attribute.
pub(super) fn default_path() -> Path {
    syn::parse_quote!(::sqll)
}

/// Parse `#[sql(crate)]`, which is the current crate, or
/// `#[sql(crate = <path>)]`.
pub(super) fn parse(meta: &ParseNestedMeta<'_>) -> Result<Path, Error> {
    if !meta.input.peek(Token![=]) {
        return Ok(Ident::new("crate", Span::call_site()).into());
    }

    let value = meta.value()?;

    if value.peek(LitStr) {
        let s = value.parse::<LitStr>()?;

        return Err(Error::new(
            s.span(),
            "expected a path which is not in quotes, such as `crate = ::sqll`",
        ));
    }

    value.call(Path::parse_mod_style)
}

#[cfg(test)]
mod tests {
    use proc_macro2::TokenStream;
    use quote::quote;

    fn expand(attr: TokenStream) -> String {
        crate::statements::expand(quote!(#attr struct S;)).to_string()
    }

    #[test]
    fn paths() {
        assert!(expand(quote!()).contains(":: sqll ::"));

        for (attr, expected) in [
            (quote!(#[sql(crate)]), "crate ::"),
            (quote!(#[sql(crate = ::a::b)]), ":: a :: b ::"),
        ] {
            let out = expand(attr);
            assert!(out.contains(expected), "{out}");
            assert!(!out.contains(":: sqll ::"), "{out}");
        }

        let out = expand(quote!(#[sql(crate = "::sqll")]));
        assert!(out.contains("compile_error"), "{out}");
    }
}
