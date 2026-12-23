use core::cell::RefCell;
use core::ffi::c_int;
use core::fmt;

use std::collections::HashSet;
use std::ffi::CString;

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Data, DataStruct, DeriveInput, Error, GenericParam, Ident, Index, Lifetime, LifetimeParam,
    LitCStr, LitInt, LitStr, Member, Path, PathArguments, PathSegment, Type,
};

use crate::attr;
use crate::krate::{self, Krate};
use crate::marker;

#[derive(Clone, Copy)]
pub(super) enum What {
    Bind,
    Row,
}

impl What {
    fn name(self) -> &'static str {
        match self {
            What::Bind => "Bind",
            What::Row => "Row",
        }
    }

    fn offset_index(&self) -> isize {
        match self {
            What::Bind => 1,
            What::Row => 0,
        }
    }
}

struct Tokens<'a> {
    bind_t: TypePath<'a, 1>,
    bind_value_t: TypePath<'a, 1>,
    code: TypePath<'a, 1>,
    error: TypePath<'a, 1>,
    from_column_t: TypePath<'a, 1>,
    result: TypePath<'a, 2>,
    row_t: TypePath<'a, 1>,
    parameters_t: TypePath<'a, 1>,
    columns_t: TypePath<'a, 1>,
    type_t: TypePath<'a, 2>,
    index: TypePath<'a, 1>,
    column: TypePath<'a, 1>,
}

struct TypePath<'a, const N: usize> {
    base: &'a Path,
    ident: [&'a str; N],
}

impl<'a, const N: usize> TypePath<'a, N> {
    #[inline]
    fn new(base: &'a Path, ident: [&'a str; N]) -> Self {
        Self { base, ident }
    }
}

impl<const N: usize> ToTokens for TypePath<'_, N> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        let mut path = self.base.clone();

        for ident in &self.ident {
            path.segments.push(PathSegment {
                ident: Ident::new(ident, Span::call_site()),
                arguments: PathArguments::None,
            });
        }

        path.to_tokens(tokens);
    }
}

impl<'a> Tokens<'a> {
    fn new(crate_path: &'a Path, core_path: &'a Path) -> Self {
        Self {
            bind_t: TypePath::new(crate_path, ["Bind"]),
            bind_value_t: TypePath::new(crate_path, ["BindValue"]),
            code: TypePath::new(crate_path, ["Code"]),
            error: TypePath::new(crate_path, ["Error"]),
            from_column_t: TypePath::new(crate_path, ["FromColumn"]),
            result: TypePath::new(core_path, ["result", "Result"]),
            row_t: TypePath::new(crate_path, ["Row"]),
            parameters_t: TypePath::new(crate_path, ["Parameters"]),
            columns_t: TypePath::new(crate_path, ["Columns"]),
            type_t: TypePath::new(crate_path, ["ty", "Type"]),
            index: TypePath::new(crate_path, ["Index"]),
            column: TypePath::new(crate_path, ["Column"]),
        }
    }
}

pub(super) struct Ctxt {
    errors: RefCell<Vec<Error>>,
}

impl Ctxt {
    fn error(&self, span: Span, message: impl fmt::Display) {
        self.errors.borrow_mut().push(Error::new(span, message));
    }

    fn spanned(&self, span: impl ToTokens, message: impl fmt::Display) {
        let err = Error::new_spanned(span, message);
        self.errors.borrow_mut().push(err);
    }
}

fn cx() -> Ctxt {
    Ctxt {
        errors: RefCell::new(Vec::new()),
    }
}

pub(super) fn expand(input: TokenStream, what: What, krate: Krate) -> TokenStream {
    let cx = cx();

    let errors = 'errors: {
        if let Ok(stream) = inner(&cx, input, what, krate) {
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

#[derive(Default)]
struct Attrs {
    crate_path: Option<Path>,
    named: Option<()>,
    marker: Option<Ident>,
}

fn inner(cx: &Ctxt, input: TokenStream, what: What, krate: Krate) -> Result<TokenStream, ()> {
    let input: DeriveInput = match syn::parse2(input) {
        Ok(input) => input,
        Err(err) => {
            cx.errors.borrow_mut().push(err);
            return Err(());
        }
    };

    let mut attrs = Attrs::default();

    for attr in &input.attrs {
        if !attr.path().is_ident("sql") {
            continue;
        }

        let result = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("crate") {
                let path = krate::parse(&meta)?;
                return attr::set(&mut attrs.crate_path, &meta.path, path);
            }

            if meta.path.is_ident("marker") {
                return marker::parse(&mut attrs.marker, &meta);
            }

            if meta.path.is_ident("named") {
                return attr::set(&mut attrs.named, &meta.path, ());
            }

            Err(Error::new_spanned(
                meta.path,
                "unsupported attribute, expected `crate`, `marker` or `named`",
            ))
        });

        if let Err(err) = result {
            cx.errors.borrow_mut().push(err);
            return Err(());
        }
    }

    let crate_path = krate::items(attrs.crate_path.take(), krate);
    let core_path = syn::parse_quote!(::core);
    let tokens = Tokens::new(&crate_path, &core_path);

    let st = match &input.data {
        Data::Struct(data) => expand_struct(cx, data, &attrs, what)?,
        _ => {
            cx.spanned(
                input.ident,
                format_args!("`{}` can only be derived for structs", what.name()),
            );
            return Err(());
        }
    };

    let ident = &input.ident;

    let Tokens {
        bind_t,
        bind_value_t,
        code,
        type_t: column_type_t,
        error,
        from_column_t,
        result,
        row_t,
        parameters_t,
        columns_t,
        index,
        column,
    } = &tokens;

    let Struct {
        fields,
        types,
        bindings,
        spans,
    } = st;

    match what {
        What::Bind => {
            let binds = fields
                .iter()
                .zip(bindings.iter())
                .map(|(field, binding)| match binding {
                    Binding::Index(n) => quote! {
                        #bind_value_t::bind_value(&self.#field, __stmt, #index::from_raw(#n))?;
                    },
                    Binding::Name(name) => quote! {{
                        let ::core::option::Option::Some(__index) = #parameters_t::bind_parameter_index(__stmt, #name) else {
                            return #result::Err(#error::new(#code::MISMATCH, ::core::format_args!("bad parameter name {:?}", #name)));
                        };

                        #bind_value_t::bind_value(&self.#field, __stmt, __index)?;
                    }},
                });

            let count = bind_count(cx, &bindings, &spans);

            let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

            let expanded = quote! {
                #[automatically_derived]
                impl #impl_generics #bind_t for #ident #ty_generics #where_clause {
                    const COUNT: ::core::primitive::usize = #count;

                    #[inline]
                    fn bind<__S>(&self, __stmt: &mut __S) -> #result<(), #error>
                    where
                        __S: ?::core::marker::Sized + #parameters_t,
                    {
                        #(#binds)*
                        #result::Ok(())
                    }
                }
            };

            Ok(expanded)
        }
        What::Row => {
            let mut impl_generics;

            let (lt, impl_generics) = match input.generics.lifetimes().next() {
                Some(param) => (param.lifetime.clone(), &input.generics),
                None => {
                    let lt = Lifetime::new("'__stmt", Span::call_site());

                    impl_generics = input.generics.clone();

                    impl_generics
                        .params
                        .push(GenericParam::Lifetime(LifetimeParam {
                            attrs: Vec::new(),
                            lifetime: lt.clone(),
                            colon_token: None,
                            bounds: Punctuated::new(),
                        }));

                    (lt, &impl_generics)
                }
            };

            let mut indexes = HashSet::new();

            for binding in &bindings {
                match binding {
                    Binding::Index(n) => {
                        if !indexes.insert(*n) {
                            cx.spanned(
                                &input.ident,
                                format_args!("duplicate index {n} used in row"),
                            );
                        }
                    }
                    Binding::Name(name) => {
                        cx.spanned(name, "cannot use named bindings when deriving Row");
                    }
                }
            }

            let mut setup = Vec::new();
            let mut checked = Vec::new();

            for (i, ((b, ty), m)) in bindings.iter().zip(types).zip(fields.iter()).enumerate() {
                let Binding::Index(index) = b else {
                    continue;
                };

                let c = quote::format_ident!("__v{i}");

                let name = match m {
                    Member::Named(ident) => ident.unraw().to_string(),
                    Member::Unnamed(index) => index.index.to_string(),
                };

                setup.push(quote! {
                    let #c = <<#ty as #from_column_t::<#lt>>::Type as #column_type_t>::check(__stmt, #column::from_raw(#index))
                        .map_err(|__e: #error| __e.with_field(#name))?;
                });

                checked.push((m, c, name, *index));
            }

            let fields = checked.iter().map(|(m, c, name, index)| {
                quote! {
                    #m: #from_column_t::<#lt>::from_column(__stmt, #c)
                        .map_err(|__e: #error| __e.with_field(#name).with_column(__stmt, #column::from_raw(#index)))?
                }
            });

            let (impl_generics, _, where_clause) = impl_generics.split_for_impl();
            let (_, ty_generics, _) = input.generics.split_for_impl();

            // The columns a query has to return, which is more than the number of
            // fields if some of them are skipped.
            let count = checked
                .iter()
                .map(|(.., index)| *index as usize + 1)
                .max()
                .unwrap_or_default();

            let expanded = quote! {
                #[automatically_derived]
                impl #impl_generics #row_t<#lt> for #ident #ty_generics #where_clause {
                    const COUNT: ::core::primitive::usize = #count;

                    #[inline]
                    fn from_row<__S>(__stmt: &#lt mut __S) -> #result<Self, #error>
                    where
                        __S: ?::core::marker::Sized + #columns_t,
                    {
                        #(#setup)*
                        let __stmt: &#lt __S = __stmt;
                        #result::Ok(Self { #(#fields),* })
                    }
                }
            };

            match marker::typed_row(&input, attrs.marker.as_ref(), &crate_path) {
                Ok(typed_row) => Ok(quote!(#expanded #typed_row)),
                Err(err) => {
                    cx.errors.borrow_mut().push(err);
                    Err(())
                }
            }
        }
    }
}

/// Get the number of parameters a statement has to have for the given bindings,
/// and reject the ones which would overwrite each other.
///
/// Skipped indexes count, since the statement has parameters for them. Where
/// named parameters end up is not known, so they are taken to be next to the
/// ones bound by index.
fn bind_count(cx: &Ctxt, bindings: &[Binding], spans: &[Span]) -> usize {
    let mut indexes = HashSet::new();
    let mut names = HashSet::new();
    let mut last = 0;

    for (binding, span) in bindings.iter().zip(spans) {
        match binding {
            Binding::Index(n) => {
                last = last.max(*n as usize);

                if !indexes.insert(*n) {
                    cx.error(
                        *span,
                        format_args!("index {} is already bound by another field", *n - 1),
                    );
                }
            }
            Binding::Name(name) => {
                if !names.insert(name.value()) {
                    cx.error(
                        *span,
                        format_args!("name {:?} is already bound by another field", name.value()),
                    );
                }
            }
        }
    }

    last.max(indexes.len() + names.len())
}

enum Binding {
    Index(c_int),
    Name(LitCStr),
}

#[derive(Default)]
struct Struct {
    fields: Vec<Member>,
    types: Vec<Type>,
    bindings: Vec<Binding>,
    spans: Vec<Span>,
}

enum Name {
    None,
    LitStr(LitStr),
    LitCStr(LitCStr),
}

impl Name {
    fn existing(&self) -> Option<Span> {
        match self {
            Name::None => None,
            Name::LitStr(s) => Some(s.span()),
            Name::LitCStr(s) => Some(s.span()),
        }
    }
}

fn expand_struct(cx: &Ctxt, data: &DataStruct, attrs: &Attrs, what: What) -> Result<Struct, ()> {
    let mut st = Struct::default();

    let mut index = 0;

    for (position, field) in data.fields.iter().enumerate() {
        let mut name = Name::None;
        let mut explicit = None;

        for attr in &field.attrs {
            if !attr.path().is_ident("sql") {
                continue;
            }

            let result = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("index") {
                    index = attr::index(&meta.value()?.parse::<LitInt>()?)?;
                    return attr::set(&mut explicit, &meta.path, ());
                }

                if meta.path.is_ident("name") {
                    let value = meta.value()?;

                    if let Some(span) = name.existing() {
                        return Err(Error::new(span, "duplicate `name` attribute for field"));
                    }

                    if let Some(s) = value.parse()? {
                        name = Name::LitStr(s);
                    } else {
                        name = Name::LitCStr(value.parse()?);
                    }

                    return Ok(());
                }

                Err(Error::new_spanned(
                    meta.path,
                    "unsupported attribute, expected `index` or `name`",
                ))
            });

            if let Err(err) = result {
                cx.errors.borrow_mut().push(err);
                return Err(());
            }
        }

        let name = match (what, name, &field.ident) {
            (What::Bind, Name::LitCStr(name), _) => Some(name),
            (What::Bind, Name::LitStr(name), _) => {
                let Ok(c_str) = CString::new(name.value()) else {
                    cx.spanned(
                        &name,
                        format_args!(
                            "custom field name {:?} contains interior null byte",
                            name.value()
                        ),
                    );
                    continue;
                };

                Some(LitCStr::new(&c_str, name.span()))
            }
            (What::Bind, Name::None, Some(ident)) if attrs.named.is_some() => {
                let name = format!(":{}", ident.unraw());

                let Ok(c_str) = CString::new(name.clone()) else {
                    cx.spanned(
                        ident,
                        format_args!("custom field name {name:?} contains interior null byte"),
                    );
                    continue;
                };

                Some(LitCStr::new(&c_str, ident.span()))
            }
            (What::Bind, Name::None, None) if attrs.named.is_some() => {
                cx.spanned(
                    &field.ty,
                    "`named` can only be used with fields which have a name",
                );
                continue;
            }
            _ => None,
        };

        let member = match &field.ident {
            Some(ident) => Member::Named(ident.clone()),
            // NB: `index` is the column or parameter, which can be overridden.
            None => Member::Unnamed(Index::from(position)),
        };

        let access = match name {
            Some(name) => Binding::Name(name),
            None => {
                let Some(n) = index.checked_add_signed(what.offset_index()) else {
                    cx.spanned(field, "index is out of bounds for the derived type");
                    continue;
                };

                let Ok(n) = c_int::try_from(n) else {
                    cx.spanned(
                        field,
                        format_args!("underlying index {n} is too large for a c_int"),
                    );
                    continue;
                };

                index = index.wrapping_add(1);
                Binding::Index(n)
            }
        };

        st.fields.push(member);
        st.types.push(field.ty.clone());
        st.bindings.push(access);
        st.spans.push(match &field.ident {
            Some(ident) => ident.span(),
            None => field.ty.span(),
        });
    }

    Ok(st)
}
