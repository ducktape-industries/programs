//! `#[derive(Ask)]` on a program's `Query`: one type per variant, asked alone, each knowing the
//! reply that answers it (`program::Ask`) and the tables it reads (`program::Reads`); and
//! `#[derive(Described)]` on its `Op` and `Query`: each variant as it tells an agent.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprLit, Fields, Ident, Lit, LitStr, Meta, Path,
    Token, Type, Variant, braced, parenthesized, parse_macro_input,
};

#[proc_macro_derive(Ask, attributes(ask, answers, reads, reads_every_block_of))]
pub fn derive_ask(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    asks(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

enum Answer {
    One(Path, Box<Type>),
    Fields(Path, Vec<(Ident, Type)>),
}

impl Parse for Answer {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let variant = Path::parse_mod_style(input)?;
        let content;
        if input.peek(syn::token::Paren) {
            parenthesized!(content in input);
            return Ok(Answer::One(variant, Box::new(content.parse()?)));
        }
        if input.peek(syn::token::Brace) {
            braced!(content in input);
            let fields = content.parse_terminated(
                |field| {
                    let name: Ident = field.parse()?;
                    field.parse::<Token![:]>()?;
                    Ok((name, field.parse::<Type>()?))
                },
                Token![,],
            )?;
            return Ok(Answer::Fields(variant, fields.into_iter().collect()));
        }
        Err(input.error(
            "name the reply that answers it: `Reply::List(PageResponse<Row>)` \
             or `Reply::Thread { root: Option<Row>, replies: PageResponse<Row> }`",
        ))
    }
}

fn ask_attr(attrs: &[Attribute]) -> Option<&Attribute> {
    attrs.iter().find(|attr| attr.path().is_ident("ask"))
}

struct ReadGroup {
    program: Option<Path>,
    tables: Vec<Path>,
}

impl Parse for ReadGroup {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut group = ReadGroup {
            program: None,
            tables: Vec::new(),
        };
        if input.is_empty() {
            return Ok(group);
        }
        let first = Path::parse_mod_style(input)?;
        if input.parse::<Option<Token![:]>>()?.is_some() {
            group.program = Some(first);
        } else {
            group.tables.push(first);
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        let rest = Punctuated::<Path, Token![,]>::parse_terminated(input)?;
        group.tables.extend(rest);
        Ok(group)
    }
}

struct FieldPath {
    field: Ident,
    rest: Vec<Ident>,
}

impl Parse for FieldPath {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let field = input.parse()?;
        let mut rest = Vec::new();
        while input.parse::<Option<Token![.]>>()?.is_some() {
            rest.push(input.parse()?);
        }
        Ok(FieldPath { field, rest })
    }
}

struct ReadBy {
    touched_by: Tokens,
    read_under: Tokens,
    bound: Vec<(Ident, Ident)>,
}

fn read_by(variant: &Variant, own: &Path) -> syn::Result<ReadBy> {
    let attrs = &variant.attrs;
    let mut groups = Vec::new();
    let mut under = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("reads")) {
        let group: ReadGroup = attr.parse_args()?;
        if group.tables.is_empty() {
            groups.push(quote!(false));
            continue;
        }
        let program = group.program.as_ref().unwrap_or(own);
        let owns = group.tables.iter().map(|table| quote!(#table.owns(key)));
        let prefixes = (group.tables.iter())
            .map(|table| quote!(prefixes.extend(::program::Reads::read_under(&#table, program)?);));
        under.push(quote! {
            if program == <#program as ::program::Interface>::NAME {
                #(#prefixes)*
            }
        });
        groups.push(quote! {
            (program == <#program as ::program::Interface>::NAME
                && keys.iter().any(|key| #(#owns)||*))
        });
    }
    let mut bound: Vec<(Ident, Ident)> = Vec::new();
    let has_named_fields = matches!(variant.fields, Fields::Named(_));
    for attr in (attrs.iter()).filter(|attr| attr.path().is_ident("reads_every_block_of")) {
        if !has_named_fields {
            return Err(Error::new_spanned(
                attr,
                "`#[reads_every_block_of(field.program)]` names a field, so its variant's fields \
                 are named",
            ));
        }
        let FieldPath { field, rest } = attr.parse_args()?;
        let held = match bound.iter().find(|(named, _)| *named == field) {
            Some((_, held)) => held.clone(),
            None => {
                let held = format_ident!("__reads_every_block_of_{}", bound.len());
                bound.push((field, held.clone()));
                held
            }
        };
        groups.push(quote!((program == #held #(.#rest)*)));
        under.push(quote! {
            if program == #held #(.#rest)* {
                return ::core::option::Option::None;
            }
        });
    }
    if groups.is_empty() {
        return Ok(ReadBy {
            touched_by: quote!(true),
            read_under: quote!(::core::option::Option::None),
            bound,
        });
    }
    Ok(ReadBy {
        touched_by: quote!(#(#groups)||*),
        read_under: quote! {
            {
                #[allow(unused_mut)]
                let mut prefixes = ::std::vec::Vec::new();
                #(#under)*
                ::core::option::Option::Some(prefixes)
            }
        },
        bound,
    })
}

fn docs(attrs: &[Attribute]) -> impl Iterator<Item = &Attribute> {
    attrs.iter().filter(|attr| attr.path().is_ident("doc"))
}

fn asks(input: &DeriveInput) -> syn::Result<Tokens> {
    let query = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            query,
            "`#[derive(Ask)]` goes on a program's `Query` enum",
        ));
    };
    let program: Path = ask_attr(&input.attrs)
        .ok_or_else(|| {
            Error::new_spanned(
                query,
                "`#[ask(Program)]` names the program this is the query of",
            )
        })?
        .parse_args()?;
    let mut types = Vec::new();
    let mut impls = Vec::new();
    let mut touched = Vec::new();
    let mut under = Vec::new();
    let typed = input.attrs.iter().any(|a| a.path().is_ident("answers"));
    let mut dispatch = Vec::new();
    let mut routes = String::new();
    let context = Ident::new("context", proc_macro2::Span::mixed_site());
    for variant in &data.variants {
        let name = &variant.ident;
        let ReadBy {
            touched_by,
            read_under,
            bound,
        } = read_by(variant, &program)?;
        let (fields, held): (Vec<Ident>, Vec<Ident>) = bound.into_iter().unzip();
        touched.push(quote!(#query::#name { #(#fields: #held,)* .. } => #touched_by));
        under.push(quote!(#query::#name { #(#fields: #held,)* .. } => #read_under));
        let Some(attr) = ask_attr(&variant.attrs) else {
            if typed {
                return Err(Error::new_spanned(
                    name,
                    "every typed query needs an answer",
                ));
            }
            continue;
        };
        let answer: Answer = attr.parse_args()?;
        let variant_docs = docs(&variant.attrs);
        let (shape, unpack, pack) = match &variant.fields {
            Fields::Named(fields) => {
                let names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();
                let declared = fields.named.iter().map(|f| {
                    let (field_docs, field, ty) = (docs(&f.attrs), &f.ident, &f.ty);
                    quote!(#(#field_docs)* pub #field: #ty)
                });
                (
                    quote!({ #(#declared),* }),
                    quote!(ask::#name { #(#names),* }),
                    quote!(#query::#name { #(#names),* }),
                )
            }
            Fields::Unnamed(fields) => {
                let names: Vec<_> = (0..fields.unnamed.len())
                    .map(|at| format_ident!("field{at}"))
                    .collect();
                let declared = fields.unnamed.iter().map(|f| {
                    let ty = &f.ty;
                    quote!(pub #ty)
                });
                (
                    quote!((#(#declared),*);),
                    quote!(ask::#name(#(#names),*)),
                    quote!(#query::#name(#(#names),*)),
                )
            }
            Fields::Unit => (quote!(;), quote!(ask::#name), quote!(#query::#name)),
        };
        types.push(quote! {
            #(#variant_docs)*
            #[derive(Debug)]
            pub struct #name #shape
        });
        if typed {
            let (Answer::One(path, _) | Answer::Fields(path, _)) = &answer;
            let Some(segment) = path.segments.last() else {
                return Err(Error::new_spanned(path, "missing reply variant"));
            };
            let reply = &segment.ident;
            let wrapped = match &answer {
                Answer::One(..) => quote!(WireReply::#reply(payload)),
                Answer::Fields(_, fields) => {
                    let names = fields.iter().map(|(name, _)| name);
                    let values = names.clone();
                    quote!({ let (#(#names,)*) = payload; WireReply::#reply { #(#values),* } })
                }
            };
            routes.push_str(&format!("{name} {reply}\n"));
            dispatch.push(quote! {
                #pack => {
                    let payload = <Provider as ::program::answers::Respond<ask::#name>>::respond(
                        #context, #unpack,
                    )?;
                    type WireReply = <#program as ::program::Interface>::Reply;
                    ::core::result::Result::Ok(#wrapped)
                }
            });
        }
        let (reply, arm) = match answer {
            Answer::One(variant, ty) => (
                quote!(#ty),
                quote!(#variant(answer) => ::core::option::Option::Some(answer)),
            ),
            Answer::Fields(variant, fields) => {
                let names = fields.iter().map(|(name, _)| name);
                let tys = fields.iter().map(|(_, ty)| ty);
                let answered = names.clone();
                (
                    quote!((#(#tys,)*)),
                    quote!(#variant { #(#names),* } => ::core::option::Option::Some((#(#answered,)*))),
                )
            }
        };
        impls.push(quote! {
            impl ::core::convert::From<ask::#name> for #query {
                fn from(#unpack: ask::#name) -> #query {
                    #pack
                }
            }

            impl ::program::Ask for ask::#name {
                type Program = #program;
                type Reply = #reply;
                fn answer(
                    reply: <#program as ::program::Interface>::Reply,
                ) -> ::core::option::Option<Self::Reply> {
                    #[allow(unreachable_patterns)]
                    match reply {
                        #arm,
                        _ => ::core::option::Option::None,
                    }
                }
            }

            impl ::program::Reads for ask::#name {
                // an undeclared variant answers `true` without reading either
                #[allow(unused_variables)]
                fn touched_by(&self, program: &str, keys: &[::std::vec::Vec<u8>]) -> bool {
                    let ask::#name { #(#fields: #held,)* .. } = self;
                    #touched_by
                }

                #[allow(unused_variables)]
                fn read_under(
                    &self,
                    program: &str,
                ) -> ::core::option::Option<::std::vec::Vec<::std::vec::Vec<u8>>> {
                    let ask::#name { #(#fields: #held,)* .. } = self;
                    #read_under
                }
            }
        });
    }
    let doc = format!(
        "Each [`{query}`] a caller asks alone, as its own type: built like the \
         variant, it is that variant on the wire, and [`program::Ask`] names \
         the reply that answers it."
    );
    let asks = (!types.is_empty()).then(|| {
        quote! {
            #[doc = #doc]
            pub mod ask {
                #[allow(unused_imports)]
                use super::*;
                #(#types)*
            }
        }
    });
    let answers = typed.then(|| {
        let routes = syn::LitByteStr::new(routes.as_bytes(), query.span());
        let names = data.variants.iter().map(|variant| &variant.ident);
        quote! {
            impl #query {
                pub const fn answers<Provider>() -> ::program::answers::Answers<
                    Self, <#program as ::program::Interface>::Reply,
                >
                where
                    #(Provider: ::program::answers::Respond<ask::#names>,)*
                {
                    ::program::answers::Answers {
                        routes: #routes,
                        dispatch: |#context, query| match query { #(#dispatch,)* },
                    }
                }
            }
        }
    });
    Ok(quote! {
        #asks
        #answers

        impl ::program::Reads for #query {
            // a `Query` with no `#[reads]` answers `true` without reading either
            #[allow(unused_variables)]
            fn touched_by(&self, program: &str, keys: &[::std::vec::Vec<u8>]) -> bool {
                match self {
                    #(#touched,)*
                }
            }

            #[allow(unused_variables)]
            fn read_under(
                &self,
                program: &str,
            ) -> ::core::option::Option<::std::vec::Vec<::std::vec::Vec<u8>>> {
                match self {
                    #(#under,)*
                }
            }
        }

        #(#impls)*
    })
}

#[proc_macro_derive(Described, attributes(tool_about, tool_op, tool_query, ask))]
pub fn derive_described(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    described(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[derive(Default)]
struct ToolDescription {
    description: String,
    returns: Option<Type>,
    example: Option<Tokens>,
}

fn told(attr: &Attribute, op: bool) -> syn::Result<ToolDescription> {
    let mut told = ToolDescription::default();
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("description") {
            told.description = meta.value()?.parse::<LitStr>()?.value();
        } else if meta.path.is_ident("returns") && op {
            told.returns = Some(meta.value()?.parse::<Type>()?);
        } else if meta.path.is_ident("returns") {
            return Err(meta.error("a query returns its `Reply` variant: `#[ask(..)]` names it"));
        } else if meta.path.is_ident("example") {
            let made = match meta.value()?.parse::<Expr>()? {
                Expr::Path(path) => quote!(#path()),
                value => quote!(#value),
            };
            told.example = Some(made);
        } else {
            return Err(meta.error("a tool tells `description`, `returns` (an op's) and `example`"));
        }
        Ok(())
    })?;
    Ok(told)
}

fn reply_variant_name(attrs: &[Attribute]) -> syn::Result<String> {
    let Some(attr) = ask_attr(attrs) else {
        return Ok(String::new());
    };
    let (Answer::One(path, _) | Answer::Fields(path, _)) = attr.parse_args::<Answer>()?;
    let last = path
        .segments
        .last()
        .map(|segment| segment.ident.to_string());
    Ok(last.unwrap_or_default())
}

fn deprecated(attrs: &[Attribute]) -> syn::Result<Option<String>> {
    let Some(attr) = attrs.iter().find(|attr| attr.path().is_ident("deprecated")) else {
        return Ok(None);
    };
    let mut note = String::new();
    match &attr.meta {
        Meta::NameValue(named) => {
            if let Expr::Lit(ExprLit {
                lit: Lit::Str(said),
                ..
            }) = &named.value
            {
                note = said.value();
            }
        }
        Meta::List(_) => attr.parse_nested_meta(|meta| {
            let said = meta.value()?.parse::<LitStr>()?;
            if meta.path.is_ident("note") {
                note = said.value();
            }
            Ok(())
        })?,
        Meta::Path(_) => {}
    }
    match note.trim().is_empty() {
        true => Err(Error::new_spanned(
            attr,
            "a deprecated op or query says why in `#[deprecated(note = \"..\")]`",
        )),
        false => Ok(Some(note)),
    }
}

fn described(input: &DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            name,
            "`#[derive(Described)]` goes on a program's `Op` or `Query` enum",
        ));
    };
    let about = match input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("tool_about"))
    {
        Some(attr) => attr.parse_args::<LitStr>()?.value(),
        None => String::new(),
    };
    let mut kind: Option<bool> = None;
    let mut listed = Vec::new();
    let mut returns = Vec::new();
    for variant in &data.variants {
        let is_tool = |attr: &&Attribute| {
            attr.path().is_ident("tool_op") || attr.path().is_ident("tool_query")
        };
        let mut tool = variant.attrs.iter().filter(is_tool);
        let attr = tool.next();
        if let Some(again) = tool.next() {
            return Err(Error::new_spanned(
                again,
                "a variant has one `#[tool_op(..)]` or `#[tool_query(..)]`",
            ));
        }
        let told = match attr {
            Some(attr) => {
                let op = attr.path().is_ident("tool_op");
                if kind.is_some_and(|kind| kind != op) {
                    return Err(Error::new_spanned(
                        attr,
                        "an enum's variants are all `tool_op` (an `Op`) or all `tool_query` (a `Query`)",
                    ));
                }
                kind = Some(op);
                told(attr, op)?
            }
            None => ToolDescription::default(),
        };
        let reply = reply_variant_name(&variant.attrs)?;
        let deprecated = match deprecated(&variant.attrs)? {
            Some(_) if told.example.is_some() => {
                return Err(Error::new_spanned(
                    &variant.ident,
                    "a deprecated variant gives no example",
                ));
            }
            Some(note) => quote!(::core::option::Option::Some(#note)),
            None => quote!(::core::option::Option::None),
        };
        let variant = variant.ident.to_string();
        let description = &told.description;
        let example = match &told.example {
            Some(made) => quote! {
                ::core::option::Option::Some(::program::tools::example::<#name>(#made))
            },
            None => quote!(::core::option::Option::None),
        };
        if let Some(ty) = &told.returns {
            returns.push(quote!(::program::schema::returns::<#ty>(#variant)));
        }
        listed.push(quote! {
            ::program::tools::Tool {
                variant: #variant,
                description: #description,
                example: #example,
                reply: #reply,
                deprecated: #deprecated,
            }
        });
    }
    let (generics, types, bounds) = input.generics.split_for_impl();
    Ok(quote! {
        impl #generics ::program::tools::Described for #name #types #bounds {
            const ABOUT: &'static str = #about;
            const RETURNS: &'static [::program::schema::Return] = &[#(#returns),*];
            fn tools() -> ::std::vec::Vec<::program::tools::Tool> {
                ::std::vec![#(#listed),*]
            }
        }
    })
}
