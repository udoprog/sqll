use core::cell::RefCell;

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Error, Expr, ExprLit, Ident, ItemStruct, Lit, LitStr, Member};

use crate::krate;

pub(super) struct Ctxt {
    errors: RefCell<Vec<Error>>,
}

impl Ctxt {
    fn capture<T>(&self, res: Result<T, Error>) -> Result<T, ()> {
        match res {
            Ok(val) => Ok(val),
            Err(err) => {
                self.errors.borrow_mut().push(err);
                Err(())
            }
        }
    }

    fn error(&self, err: Error) {
        self.errors.borrow_mut().push(err);
    }
}

fn cx() -> Ctxt {
    Ctxt {
        errors: RefCell::new(Vec::new()),
    }
}

pub(super) fn expand(input: TokenStream) -> TokenStream {
    let cx = cx();

    let errors = 'errors: {
        if let Ok(stream) = inner(&cx, input) {
            let errors = cx.errors.into_inner();

            if !errors.is_empty() {
                break 'errors errors;
            }

            return stream;
        }

        cx.errors.into_inner()
    };

    debug_assert!(!errors.is_empty());
    let mut out = TokenStream::new();

    for err in errors {
        out.extend(err.to_compile_error());
    }

    out
}

fn inner(cx: &Ctxt, input: TokenStream) -> Result<TokenStream, ()> {
    let st: ItemStruct = cx.capture(syn::parse2(input))?;

    let mut read_only = false;
    let mut lazy = false;
    let mut crate_path = None;

    for a in &st.attrs {
        if !a.path().is_ident("sql") {
            continue;
        }

        let result = a.parse_nested_meta(|s: ParseNestedMeta<'_>| {
            if s.path.is_ident("read_only") {
                read_only = true;
                return Ok(());
            }

            if s.path.is_ident("lazy") {
                lazy = true;
                return Ok(());
            }

            if s.path.is_ident("crate") {
                let path = krate::parse(&s)?;

                if crate_path.replace(path).is_some() {
                    return Err(Error::new_spanned(
                        &s.path,
                        "`crate` may only be specified once",
                    ));
                }

                return Ok(());
            }

            Err(Error::new_spanned(
                &s.path,
                "unsupported attribute, expected `read_only`, `lazy` or `crate`",
            ))
        });

        if let Err(error) = result {
            cx.error(error);
        }
    }

    let crate_path = crate_path.unwrap_or_else(krate::default_path);
    let connection = quote!(#crate_path::Connection);
    let pool_error = quote!(#crate_path::PoolError);
    let send_statement = quote!(#crate_path::SendStatement);
    let is_read_only_t = quote!(#crate_path::IsReadOnly);
    let statements_t = quote!(#crate_path::Statements);
    let try_from_t = quote!(::core::convert::TryFrom);
    let private = quote!(#crate_path::__private);

    let mut assert_read_only_impl = None;
    let mut members = Vec::new();
    let mut variables = Vec::new();
    let mut builders = Vec::new();
    let mut prepares = Vec::new();
    let mut resets = Vec::new();

    for (index, f) in st.fields.iter().enumerate() {
        let span = match f.ident {
            Some(ref name) => name.span(),
            None => f.span(),
        };

        let member = match f.ident {
            Some(ref name) => Member::from(name.clone()),
            None => Member::from(index),
        };

        // Named by index, since a field name like `_marker` would make a
        // local that is not snake case.
        variables.push(Ident::new(&format!("__sqll_{index}"), span));

        let mut query = QueryString::default();
        let mut statements = false;
        let mut skip = None;

        for a in &f.attrs {
            if !a.path().is_ident("sql") {
                continue;
            }

            match &a.meta {
                syn::Meta::Path(..) => {
                    cx.error(Error::new_spanned(
                        &a.meta,
                        "unsupported attribute, expected `statements`, `skip`, `query = ..` or a string literal",
                    ));

                    continue;
                }
                syn::Meta::List(list) => {
                    let result = list.parse_nested_meta(|s: ParseNestedMeta<'_>| {
                        if s.path.is_ident("statements") {
                            statements = true;
                            return Ok(());
                        }

                        if s.path.is_ident("query") {
                            let expr: Expr = s.value()?.parse()?;
                            return query.push(&expr);
                        }

                        if s.path.is_ident("skip") {
                            skip = Some(s.path.span());
                            return Ok(());
                        }

                        Err(Error::new_spanned(
                            &s.path,
                            "unsupported attribute, expected `statements`, `skip` or `query = ..`",
                        ))
                    });

                    if let Err(error) = result {
                        cx.error(error);
                    }

                    continue;
                }
                syn::Meta::NameValue(name_value) => {
                    if let Err(error) = query.push(&name_value.value) {
                        cx.error(error);
                    }
                }
            }
        }

        members.push(member.clone());

        let ty = &f.ty;

        let (read_only_method, prepare_failed, not_thread_safe, build_failed, name, lazy_member) =
            match f.ident {
                Some(ref name) => {
                    let message = name.unraw().to_string();

                    (
                        Ident::new("field_not_read_only", Span::call_site()),
                        Ident::new("field_prepare_failed", Span::call_site()),
                        Ident::new("field_not_thread_safe", Span::call_site()),
                        Ident::new("field_build_failed", Span::call_site()),
                        quote!(#message),
                        quote!(#private::Member::Field(#message)),
                    )
                }
                None => (
                    Ident::new("index_not_read_only", Span::call_site()),
                    Ident::new("index_prepare_failed", Span::call_site()),
                    Ident::new("index_not_thread_safe", Span::call_site()),
                    Ident::new("index_build_failed", Span::call_site()),
                    quote!(#index),
                    quote!(#private::Member::Index(#index)),
                ),
            };

        let read_only_check = read_only.then(|| {
            quote! {
                if !stmt.is_read_only() {
                    return ::core::result::Result::Err(#pool_error::#read_only_method(#name));
                }
            }
        });

        if let Some(skip) = skip {
            if statements {
                cx.error(Error::new(skip, "cannot have both `skip` and `statements`"));
            }

            if query.span.is_some() {
                cx.error(Error::new(skip, "cannot have both `skip` and a query"));
            }

            builders.push(quote!(::core::default::Default::default()));
        } else if statements {
            if let Some(span) = query.span {
                cx.error(Error::new(
                    span,
                    "cannot have both `statements` and a query string",
                ));
            }

            // A `read_only` collection can only embed other read-only
            // collections, otherwise its `IsReadOnly` implementation would be
            // unsound since the per-statement checks below are bypassed for
            // nested statements.
            let assert_read_only = read_only.then(|| {
                quote! {
                    let _ = _assert_is_read_only::<#ty>;
                }
            });

            if assert_read_only_impl.is_none() {
                assert_read_only_impl = Some(quote! {
                    fn _assert_is_read_only<T: #is_read_only_t>() {}
                });
            }

            builders.push(quote! {{
                #assert_read_only
                <#ty as #statements_t>::build(c)?
            }});

            prepares.push(quote! {
                <#ty as #statements_t>::prepare_all(&mut self.#member)?;
            });

            resets.push(quote! {
                <#ty as #statements_t>::reset_all(&mut self.#member);
            });
        } else {
            resets.push(quote! {{
                #[allow(unused_imports)]
                use #private::{AnyField as _, Field as __SqllField};
                __SqllField::<#ty>::reset(&mut self.#member);
            }});
        }

        if skip.is_some() || statements {
            continue;
        }

        if lazy {
            let query = query.output();

            let check = quote_spanned! { ty.span() =>
                __SqllField::<#ty>::check();
            };

            // Spanned so that a field which cannot be lazy points to its type.
            let constructor = quote_spanned! { ty.span() =>
                #private::lazy::<#ty>
            };

            builders.push(quote! {{
                #[allow(unused_imports)]
                use #private::{AnyField as _, Field as __SqllField};
                #check
                #constructor(c, #query, #lazy_member, #read_only)?
            }});

            prepares.push(quote! {{
                #[allow(unused_imports)]
                use #private::{AnyField as _, Field as __SqllField};
                __SqllField::<#ty>::prepare(&mut self.#member)?;
            }});
        } else {
            let query = query.output();

            // Spanned so that errors point to the type of the field.
            let check = quote_spanned! { ty.span() =>
                __SqllField::<#ty>::check();
            };

            builders.push(quote! {{
                #[allow(unused_imports)]
                use #private::{AnyField as _, Field as __SqllField};
                #check

                let stmt = match c.prepare_with(#query).persistent().build() {
                    ::core::result::Result::Ok(stmt) => stmt,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(#pool_error::#prepare_failed(#name, error));
                    }
                };

                let stmt = match unsafe { stmt.into_send() } {
                    ::core::result::Result::Ok(stmt) => stmt,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(#pool_error::#not_thread_safe(#name, error));
                    }
                };

                #read_only_check

                match <#ty as #try_from_t<#send_statement>>::try_from(stmt) {
                    ::core::result::Result::Ok(stmt) => stmt,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(#pool_error::#build_failed(#name, error));
                    }
                }
            }});
        }
    }

    let ident = &st.ident;
    let (impl_generics, type_generics, where_clause) = st.generics.split_for_impl();

    let impl_read_only = read_only.then(|| {
        quote! {
            #[automatically_derived]
            unsafe impl #impl_generics #is_read_only_t for #ident #type_generics #where_clause {}
        }
    });

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics #statements_t for #ident #type_generics #where_clause {
            fn build(c: &mut #connection) -> ::core::result::Result<Self, #pool_error> {
                #assert_read_only_impl

                #(let #variables = #builders;)*

                ::core::result::Result::Ok(Self {
                    #(#members: #variables,)*
                })
            }

            fn prepare_all(&mut self) -> ::core::result::Result<(), #pool_error> {
                #(#prepares)*
                ::core::result::Result::Ok(())
            }

            fn reset_all(&mut self) {
                #(#resets)*
            }
        }

        #impl_read_only
    })
}

/// The query of a field, from its `#[sql = ..]` attributes.
///
/// String literals, from `#[sql = ".."]` or `#[sql(query = "..")]`, are trimmed
/// and joined with a single space at compile time. Any other expression, which
/// can only be given as `#[sql(query = ..)]` since rustc only accepts literals
/// in `#[sql = ..]`, must evaluate to a `&'static str` in a const context, such
/// as a path to an associated constant, and is used as-is when the collection
/// is built. An expression cannot be combined with other queries on the same
/// field.
#[derive(Default)]
struct QueryString {
    output: String,
    expr: Option<Expr>,
    span: Option<Span>,
}

impl QueryString {
    fn push(&mut self, value: &Expr) -> Result<(), Error> {
        if let Some(expr) = &self.expr {
            return Err(Error::new_spanned(
                expr,
                "a query expression cannot be combined with other queries",
            ));
        }

        if let Expr::Lit(ExprLit {
            lit: Lit::Str(lit), ..
        }) = value
        {
            self.append(lit);
            return Ok(());
        }

        if self.span.is_some() {
            return Err(Error::new_spanned(
                value,
                "a query expression cannot be combined with other queries",
            ));
        }

        if let Expr::Lit(lit) = value {
            return Err(Error::new_spanned(
                lit,
                "expected a string literal or a const `&'static str` expression",
            ));
        }

        self.span = Some(value.span());
        self.expr = Some(value.clone());
        Ok(())
    }

    fn append(&mut self, s: &LitStr) {
        self.span = Some(s.span());

        let s = s.value();
        let s = s.trim();

        if s.is_empty() {
            return;
        }

        if !self.output.is_empty() {
            self.output.push(' ');
        }

        self.output.push_str(s);
    }

    fn output(&self) -> TokenStream {
        match &self.expr {
            Some(expr) => quote_spanned! { expr.span() =>
                const {
                    let query: &'static str = #expr;
                    query
                }
            },
            None => {
                let output = &self.output;
                quote!(#output)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proc_macro2::{TokenStream, TokenTree};
    use quote::quote;

    fn idents(stream: TokenStream, out: &mut Vec<String>) {
        for tt in stream {
            match tt {
                TokenTree::Ident(ident) => out.push(ident.to_string()),
                TokenTree::Group(group) => idents(group.stream(), out),
                _ => {}
            }
        }
    }

    fn expand(input: TokenStream) -> Vec<String> {
        let mut out = Vec::new();
        idents(super::expand(input), &mut out);
        assert!(
            !out.iter().any(|i| i == "compile_error"),
            "expansion failed: {out:?}"
        );
        out
    }

    #[test]
    fn default_crate_path() {
        let out = expand(quote! {
            #[sql(read_only)]
            struct Read {
                #[sql = "SELECT 1"]
                one: SendStatement,
            }
        });

        assert!(out.iter().any(|i| i == "sqll"));
    }

    #[test]
    fn renamed_crate_path() {
        let read = expand(quote! {
            #[sql(read_only, crate = renamed)]
            struct Read {
                #[sql = "SELECT 1"]
                one: SendStatement,
                #[sql(statements)]
                inner: Inner,
            }
        });

        let write = expand(quote! {
            #[sql(crate = renamed)]
            struct Write {
                #[sql(statements)]
                read: Read,
                #[sql = "CREATE TABLE foo (id INTEGER)"]
                create_table: SendStatement,
            }
        });

        for out in [read, write] {
            assert!(out.iter().any(|i| i == "renamed"));
            assert!(!out.iter().any(|i| i == "sqll"), "{out:?}");
        }
    }
}
