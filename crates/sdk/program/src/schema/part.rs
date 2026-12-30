//! The part of a program's interface that what is asked of it needs: the ops sent, the queries asked, the
//! replies that answer them, and each type those hold. A view asks by a program's own ops and
//! queries, so the traits the program implements are no part of it. A role's part keeps which
//! requests are of a feature that a program filling the role may leave out.
use std::collections::{BTreeMap, BTreeSet};

use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

use super::{roots, without_traits};
use crate::asks::Asked;
use crate::features;
use abi::open;

fn named_part(of: &str) -> String {
    format!("Asked<{of}>")
}

pub fn asked(whole: &BorshSchemaContainer, asked: &Asked) -> Result<BorshSchemaContainer, String> {
    let program = &asked.program;
    let whole = &without_traits(whole);
    let of = roots(whole)
        .ok_or_else(|| format!("the interface of {program} names no op, query and reply"))?;
    let routes = asked.queries.as_ref();
    let ops = asked.ops.as_ref();
    let sends_any = ops.is_none_or(|ops| !ops.is_empty());
    let ops = ops.map(|ops| ops.iter().collect());
    let queries = routes.map(|routes| routes.keys().collect());
    let replies = routes.map(|routes| routes.values().flatten().collect());
    let mut part = Part {
        whole,
        definitions: BTreeMap::new(),
    };
    let lacks = |variant: String| format!("{program} has no {variant}, which is asked of it");
    let mut fields = vec![
        ("op", part.only(of.op, ops).map_err(lacks)?),
        ("query", part.only(of.query, queries).map_err(lacks)?),
        ("reply", part.only(of.reply, replies).map_err(lacks)?),
    ];
    if let Some(returns) = of.returns.filter(|_| sends_any) {
        fields.push(("returns", part.with(returns)));
    }
    if let Some((field, features)) = features::said(whole) {
        fields.push((field, part.with(features)));
    }
    let of: Vec<&str> = fields.iter().map(|(_, of)| of.as_str()).collect();
    let root = named_part(&of.join(", "));
    let fields = fields.into_iter().map(|(name, of)| (name.to_owned(), of));
    let fields = Fields::NamedFields(fields.collect());
    part.definitions
        .insert(root.clone(), Definition::Struct { fields });
    Ok(BorshSchemaContainer::new(root, part.definitions))
}

struct Part<'s> {
    whole: &'s BorshSchemaContainer,
    definitions: BTreeMap<Declaration, Definition>,
}

impl Part<'_> {
    /// `of` with those of its variants, or as it is where none are named; the first it lacks is the `Err`.
    fn only(&mut self, of: &str, named: Option<BTreeSet<&String>>) -> Result<Declaration, String> {
        let Some(named) = named else {
            return Ok(self.with(of));
        };
        let Some(Definition::Enum {
            tag_width,
            variants,
        }) = self.whole.get_definition(of)
        else {
            return match named.first() {
                Some(variant) => Err((*variant).clone()),
                None => Ok(self.with(of)),
            };
        };
        let has = |variant: &&&String| variants.iter().any(|(_, name, _)| name == **variant);
        if let Some(lacks) = named.iter().find(|variant| !has(variant)) {
            return Err((*lacks).clone());
        }
        let variants: Vec<_> = (variants.iter())
            .filter(|(_, name, _)| named.contains(&name))
            .cloned()
            .collect();
        for (_, _, held) in &variants {
            self.with(held);
        }
        let part = named_part(of);
        let tag_width = *tag_width;
        self.definitions.insert(
            part.clone(),
            Definition::Enum {
                tag_width,
                variants,
            },
        );
        Ok(part)
    }

    fn with(&mut self, of: &str) -> Declaration {
        let whole = self.whole;
        let new = whole.get_definition(of);
        if let Some(definition) = new.filter(|_| !self.definitions.contains_key(of)) {
            self.definitions.insert(of.to_owned(), definition.clone());
            for held in held(definition) {
                self.with(held);
            }
            // An `Open` is defined as bytes, and only its name says whose.
            if let Some(framed) = open::held(of) {
                self.with(framed);
            }
        }
        of.to_owned()
    }
}

fn held(definition: &Definition) -> Vec<&Declaration> {
    match definition {
        Definition::Primitive(_) => Vec::new(),
        Definition::Sequence { elements, .. } => vec![elements],
        Definition::Tuple { elements } => elements.iter().collect(),
        Definition::Enum { variants, .. } => variants.iter().map(|(_, _, of)| of).collect(),
        Definition::Struct { fields } => match fields {
            Fields::NamedFields(named) => named.iter().map(|(_, of)| of).collect(),
            Fields::UnnamedFields(unnamed) => unnamed.iter().collect(),
            Fields::Empty => Vec::new(),
        },
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
