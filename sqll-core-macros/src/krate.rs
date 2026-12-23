//! The crate which generated code refers to.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::{Error, Ident, LitStr, Path, Token};

/// The crate a derive is exported from, which its generated code uses unless
/// `#[sql(crate)]` says otherwise.
#[derive(Clone, Copy)]
pub(super) enum Krate {
    Sqll,
    Core,
}

impl Krate {
    /// The path used without a `crate` attribute.
    fn default_path(self) -> Path {
        match self {
            Krate::Sqll => syn::parse_quote!(::sqll),
            Krate::Core => syn::parse_quote!(::sqll_core),
        }
    }
}

/// The path of the module which has everything that generated code uses.
///
/// Generated code only refers to items through this module. That way it can use
/// ones which are added to `sqll-core` later, even through an `sqll` which was
/// published before that.
pub(super) fn items(path: Option<Path>, krate: Krate) -> Path {
    let mut path = path.unwrap_or_else(|| krate.default_path());
    let ident = Ident::new("__derive", Span::call_site());
    path.segments.push(ident.into());
    path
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

    use super::Krate;
    use crate::{implement, value};

    /// Expand every derive which has two entry points.
    fn expand(attr: TokenStream, krate: Krate) -> [String; 4] {
        let input = quote!(#attr struct S(i64););

        [
            implement::expand(input.clone(), implement::What::Row, krate),
            implement::expand(input.clone(), implement::What::Bind, krate),
            value::expand(input.clone(), value::What::FromColumn, krate),
            value::expand(input, value::What::BindValue, krate),
        ]
        .map(|stream| stream.to_string())
    }

    #[test]
    fn default_paths() {
        for out in expand(quote!(), Krate::Sqll) {
            assert!(out.contains(":: sqll ::"), "{out}");
            assert!(!out.contains("sqll_core"), "{out}");
        }

        for out in expand(quote!(), Krate::Core) {
            assert!(out.contains(":: sqll_core ::"), "{out}");
            assert!(!out.contains(":: sqll ::"), "{out}");
        }
    }

    #[test]
    fn configured_paths() {
        for krate in [Krate::Sqll, Krate::Core] {
            for (attr, expected) in [
                (quote!(#[sql(crate)]), "crate ::"),
                (quote!(#[sql(crate = crate::a)]), "crate :: a ::"),
                (quote!(#[sql(crate = ::a::b)]), ":: a :: b ::"),
            ] {
                for out in expand(attr.clone(), krate) {
                    assert!(out.contains(expected), "{out}");
                    assert!(!out.contains("sqll"), "{out}");
                }
            }
        }
    }

    #[test]
    fn rejects_strings() {
        for out in expand(quote!(#[sql(crate = "::sqll")]), Krate::Sqll) {
            assert!(out.contains("compile_error"), "{out}");
        }
    }
}
