//! `#[derive(Ask)]` on a program's `Query`: one type per variant, asked alone, each knowing the
//! reply that answers it (`program::Ask`); `#[derive(Act)]` on a trait's or a role's `Op`: one type per variant, sent
//! alone (`program::Act`); `#[derive(Described)]` on an `Op` and a `Query`: each variant as it tells an
//! agent; `calls!()`: the programs a crate's manifest links; and `asks!()`: the traits it asks other
//! programs by.
mod calls;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprLit, Fields, Ident, Lit, LitStr, Meta, Path,
    Token, Type, Variant, braced, parenthesized, parse_macro_input,
};

#[proc_macro]
pub fn calls(input: TokenStream) -> TokenStream {
    calls::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn asks(input: TokenStream) -> TokenStream {
    calls::asked(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(Ask, attributes(ask, answers))]
pub fn derive_ask(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    askable(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(Act, attributes(act))]
pub fn derive_act(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    actable(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// The field of a reply that is the block it was read at (`program::Ask::says_the_same`).
const READ_AT: &str = "height";

enum Answer {
    One(Path, Box<Type>),
    Fields(Path, Vec<(Ident, Type)>),
    Bytes,
    As(Ident),
}

impl Parse for Answer {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.parse::<Option<Token![as]>>()?.is_some() {
            return Ok(Answer::As(input.parse()?));
        }
        let variant = Path::parse_mod_style(input)?;
        if variant.is_ident("bytes") {
            return Ok(Answer::Bytes);
        }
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
            "name the reply that answers it, `Reply::List(PageResponse<Row>)` \
             or `Reply::Thread { root: Option<Row>, replies: PageResponse<Row> }`, \
             or say `bytes` where the answer is no `Reply`, or `as field` where it \
             is the answer to the query that field carries",
        ))
    }
}

struct Asked {
    answer: Answer,
    others: Vec<Path>,
}

impl Parse for Asked {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let answer = input.parse()?;
        let mut others = Vec::new();
        while input.parse::<Option<Token![,]>>()?.is_some() {
            others.push(Path::parse_mod_style(input)?);
        }
        Ok(Asked { answer, others })
    }
}

fn named(path: &Path) -> syn::Result<&Ident> {
    let last = path.segments.last();
    last.map(|segment| &segment.ident)
        .ok_or_else(|| Error::new_spanned(path, "missing reply variant"))
}

fn ask_attr(attrs: &[Attribute]) -> Option<&Attribute> {
    attrs.iter().find(|attr| attr.path().is_ident("ask"))
}

fn docs(attrs: &[Attribute]) -> impl Iterator<Item = &Attribute> {
    attrs.iter().filter(|attr| attr.path().is_ident("doc"))
}

/// A variant as a type of its own: how it is declared in `module`, and how it is taken apart there and
/// put together as the variant.
struct Shaped {
    shape: Tokens,
    unpack: Tokens,
    pack: Tokens,
}

impl Shaped {
    fn of(variant: &Variant, of: &Ident, module: &Ident) -> Shaped {
        let name = &variant.ident;
        match &variant.fields {
            Fields::Named(fields) => {
                let names: Vec<_> = fields.named.iter().map(|f| &f.ident).collect();
                let declared = fields.named.iter().map(|f| {
                    let (field_docs, field, ty) = (docs(&f.attrs), &f.ident, &f.ty);
                    quote!(#(#field_docs)* pub #field: #ty)
                });
                Shaped {
                    shape: quote!({ #(#declared),* }),
                    unpack: quote!(#module::#name { #(#names),* }),
                    pack: quote!(#of::#name { #(#names),* }),
                }
            }
            Fields::Unnamed(fields) => {
                let names: Vec<_> = (0..fields.unnamed.len())
                    .map(|at| format_ident!("field{at}"))
                    .collect();
                let declared = fields.unnamed.iter().map(|f| {
                    let ty = &f.ty;
                    quote!(pub #ty)
                });
                Shaped {
                    shape: quote!((#(#declared),*);),
                    unpack: quote!(#module::#name(#(#names),*)),
                    pack: quote!(#of::#name(#(#names),*)),
                }
            }
            Fields::Unit => Shaped {
                shape: quote!(;),
                unpack: quote!(#module::#name),
                pack: quote!(#of::#name),
            },
        }
    }
}

fn actable(input: &DeriveInput) -> syn::Result<Tokens> {
    let op = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            op,
            "`#[derive(Act)]` goes on the `Op` enum of a trait or a role",
        ));
    };
    let program: Path = (input.attrs.iter())
        .find(|attr| attr.path().is_ident("act"))
        .ok_or_else(|| {
            let why =
                "`#[act(Asked)]` names the trait, or the role's `Contract`, as a view asks it";
            Error::new_spanned(op, why)
        })?
        .parse_args()?;
    let mut types = Vec::new();
    let mut impls = Vec::new();
    for variant in &data.variants {
        let name = &variant.ident;
        let said = name.to_string();
        let variant_docs = docs(&variant.attrs);
        let Shaped {
            shape,
            unpack,
            pack,
        } = Shaped::of(variant, op, &format_ident!("act"));
        types.push(quote! {
            #(#variant_docs)*
            #[derive(Debug)]
            pub struct #name #shape
        });
        impls.push(quote! {
            impl ::core::convert::From<act::#name> for #op {
                fn from(#unpack: act::#name) -> #op {
                    #pack
                }
            }

            impl ::program::Act for act::#name {
                type Program = #program;
                const NAME: &'static str = #said;
            }
        });
    }
    let doc = format!(
        "Each [`{op}`] a view sends, as its own type: built like the variant, it is that variant on \
         the wire, and the view's code says that it sends it. Sent as an [`{op}`], a role's may be any."
    );
    Ok(quote! {
        #[doc = #doc]
        pub mod act {
            #[allow(unused_imports)]
            use super::*;
            #(#types)*
        }

        impl ::program::Act for #op {
            type Program = #program;
            const NAME: &'static str = ::program::asks::EVERY;
        }

        #(#impls)*
    })
}

fn askable(input: &DeriveInput) -> syn::Result<Tokens> {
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
    let typed = input.attrs.iter().any(|a| a.path().is_ident("answers"));
    let mut dispatch = Vec::new();
    let mut said = Vec::new();
    let mut routes = String::new();
    let context = Ident::new("context", proc_macro2::Span::mixed_site());
    for variant in &data.variants {
        let name = &variant.ident;
        let Some(attr) = ask_attr(&variant.attrs) else {
            return Err(Error::new_spanned(
                name,
                "every query says what answers it: `#[ask(Reply::..)]`, `#[ask(bytes)]` or `#[ask(as field)]`",
            ));
        };
        let Asked { answer, others } = attr.parse_args()?;
        let path = match &answer {
            Answer::One(path, _) | Answer::Fields(path, _) => path,
            Answer::Bytes | Answer::As(_) if typed || !others.is_empty() => {
                return Err(Error::new_spanned(
                    attr,
                    "a typed query has one reply, and an answer that is no reply stands alone",
                ));
            }
            Answer::Bytes => {
                said.push(quote!(#query::#name { .. } => ::core::option::Option::None));
                routes.push_str(&format!("{name}\n"));
                continue;
            }
            Answer::As(field) => {
                said.push(quote! {
                    #query::#name { #field, .. } => {
                        ::program::answers::carried(#field, #query::ANSWERS.said)
                    }
                });
                routes.push_str(&format!("{name}\n"));
                continue;
            }
        };
        let reply = named(path)?;
        let mut route = format!("{name} {reply}");
        for other in &others {
            route.push_str(&format!(" {}", named(other)?));
        }
        said.push(quote! {
            #query::#name { .. } => ::core::option::Option::Some(::program::answers::Said {
                route: #route,
                answers: |reply| ::core::matches!(reply, #path { .. } #(| #others { .. })*),
            })
        });
        routes.push_str(&route);
        routes.push('\n');
        let variant_docs = docs(&variant.attrs);
        let Shaped {
            shape,
            unpack,
            pack,
        } = Shaped::of(variant, query, &format_ident!("ask"));
        types.push(quote! {
            #(#variant_docs)*
            #[derive(Debug)]
            pub struct #name #shape
        });
        if typed {
            if let Some(other) = others.first() {
                return Err(Error::new_spanned(other, "a typed query has one answer"));
            }
            let wrapped = match &answer {
                Answer::One(..) => quote!(WireReply::#reply(payload)),
                Answer::Fields(_, fields) => {
                    let names = fields.iter().map(|(name, _)| name);
                    let values = names.clone();
                    quote!({ let (#(#names,)*) = payload; WireReply::#reply { #(#values),* } })
                }
                Answer::Bytes | Answer::As(_) => continue,
            };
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
        let (reply, arm, same) = match answer {
            Answer::One(variant, ty) => (
                quote!(#ty),
                quote!(#variant(answer) => ::core::option::Option::Some(answer)),
                quote!(before == now),
            ),
            Answer::Fields(variant, fields) => {
                let names = fields.iter().map(|(name, _)| name);
                let tys = fields.iter().map(|(_, ty)| ty);
                let answered = names.clone();
                let says = (fields.iter().enumerate())
                    .filter(|(_, (name, _))| *name != READ_AT)
                    .map(|(at, _)| syn::Index::from(at));
                (
                    quote!((#(#tys,)*)),
                    quote!(#variant { #(#names),* } => ::core::option::Option::Some((#(#answered,)*))),
                    quote!(true #(&& before.#says == now.#says)*),
                )
            }
            Answer::Bytes | Answer::As(_) => continue,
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
                const ROUTE: &'static str = #route;
                fn answer(
                    reply: <#program as ::program::Interface>::Reply,
                ) -> ::core::option::Option<Self::Reply> {
                    #[allow(unreachable_patterns)]
                    match reply {
                        #arm,
                        _ => ::core::option::Option::None,
                    }
                }
                fn says_the_same(before: &Self::Reply, now: &Self::Reply) -> bool {
                    #same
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
    let answers = (!said.is_empty()).then(|| {
        let routes = syn::LitByteStr::new(routes.as_bytes(), query.span());
        quote! {
            impl #query {
                pub const ANSWERS: ::program::answers::Answers<
                    Self, <#program as ::program::Interface>::Reply,
                > = ::program::answers::Answers {
                    said: |query| match query { #(#said,)* },
                    routes: #routes,
                };
            }
        }
    });
    let respond = typed.then(|| {
        let names = data.variants.iter().map(|variant| &variant.ident);
        quote! {
            impl #query {
                pub fn respond<Provider>(
                    #context: &::program::QueryCtx, query: Self,
                ) -> ::core::result::Result<
                    <#program as ::program::Interface>::Reply, ::program::Error,
                >
                where
                    #(Provider: ::program::answers::Respond<ask::#names>,)*
                {
                    match query { #(#dispatch,)* }
                }
            }
        }
    });
    Ok(quote! {
        #asks
        #answers
        #respond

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
    ends: Option<&'static str>,
    role: Option<Type>,
}

const ENDS: &str = "say when this op's work is over: `ends = at_once` where its answer is the end, \
                    or `ends = later` where work goes on after it";

fn told(attr: &Attribute, op: bool) -> syn::Result<ToolDescription> {
    let mut told = ToolDescription::default();
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("description") {
            told.description = meta.value()?.parse::<LitStr>()?.value();
        } else if meta.path.is_ident("returns") && op {
            told.returns = Some(meta.value()?.parse::<Type>()?);
        } else if meta.path.is_ident("returns") {
            return Err(meta.error("a query returns its `Reply` variant: `#[ask(..)]` names it"));
        } else if meta.path.is_ident("ends") && op {
            let when = meta.value()?.parse::<Ident>()?;
            told.ends = Some(match when.to_string().as_str() {
                "at_once" => "at_once",
                "later" => "later",
                _ => return Err(Error::new_spanned(when, ENDS)),
            });
        } else if meta.path.is_ident("ends") {
            return Err(meta.error("a query is over with its reply"));
        } else if meta.path.is_ident("example") {
            let made = match meta.value()?.parse::<Expr>()? {
                Expr::Path(path) => quote!(#path()),
                value => quote!(#value),
            };
            told.example = Some(made);
        } else if meta.path.is_ident("role") {
            told.role = Some(meta.value()?.parse::<Type>()?);
        } else {
            return Err(meta.error(
                "a tool tells `description`, `returns` and `ends` (an op's) and `example`, or `role`, \
                 the interface of a role that says them of the variant of the same name",
            ));
        }
        Ok(())
    })?;
    let says_it_twice =
        told.role.is_some() && (!told.description.is_empty() || told.example.is_some());
    if says_it_twice {
        return Err(Error::new_spanned(
            attr,
            "the role's interface says what this variant is: leave out `description` and `example`",
        ));
    }
    let unsaid = op && told.ends.is_none();
    if unsaid {
        return Err(Error::new_spanned(attr, ENDS));
    }
    Ok(told)
}

fn reply_variant_name(attrs: &[Attribute]) -> syn::Result<String> {
    let Some(attr) = ask_attr(attrs) else {
        return Ok(String::new());
    };
    let (Answer::One(path, _) | Answer::Fields(path, _)) = attr.parse_args::<Asked>()?.answer
    else {
        return Ok(String::new());
    };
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
    let mut ends = String::new();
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
        if let Some(when) = told.ends {
            ends.push_str(&format!("{variant} {when}\n"));
        }
        let example = match &told.example {
            Some(made) => quote! {
                ::core::option::Option::Some(::program::tools::example::<#name>(#made))
            },
            None => quote!(::core::option::Option::None),
        };
        if let Some(ty) = &told.returns {
            returns.push(quote!(::program::schema::returns::<#ty>(#variant)));
        }
        listed.push(match &told.role {
            Some(role) => quote!(::program::tools::of_role::<#role>(#variant)),
            None => quote! {
                ::program::tools::Tool {
                    variant: #variant,
                    description: #description,
                    example: #example,
                    reply: #reply,
                    deprecated: #deprecated,
                }
            },
        });
    }
    let (generics, types, bounds) = input.generics.split_for_impl();
    let ends = (kind == Some(true)).then(|| {
        quote! {
            impl #generics #name #types #bounds {
                pub const ENDS: &'static str = #ends;
            }
        }
    });
    Ok(quote! {
        #ends

        impl #generics ::program::tools::Described for #name #types #bounds {
            const ABOUT: &'static str = #about;
            const RETURNS: &'static [::program::schema::Return] = &[#(#returns),*];
            fn tools() -> ::std::vec::Vec<::program::tools::Tool> {
                ::std::vec![#(#listed),*]
            }
        }
    })
}
