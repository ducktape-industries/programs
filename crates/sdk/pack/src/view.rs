//! A view as it packs: its code, and whom that asks, each program with the part of its interface the
//! view needs, for the code it is packed as to say (`program::asks`).
use std::path::{Path, PathBuf};

use borsh::schema::BorshSchemaContainer;
use program::asks;
use program::schema::{Callee, Calls, asking, asks_by_trait_alone, part};

use crate::{Result, interface, read};

/// A folder that holds the interfaces of one namespace's programs, each by the name of the program's
/// crate: `chat.schema`, as crates/sdk/founding/interfaces keeps them. Two programs of one name in two
/// namespaces are two programs, so a folder says whose it holds. What a role is asked by its own crate is
/// under that crate's name, with no namespace: `validators-role.schema`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interfaces {
    /// Empty for programs of no namespace, as `valset` is.
    pub namespace: String,
    pub folder: PathBuf,
}

/// A view's code, and the interfaces of the programs it asks.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub code: &'a Path,
    pub interfaces: &'a [Interfaces],
}

/// The program a view is packed into: its id, the roles it fills, whom it calls, and what it takes by a
/// trait.
#[derive(Default)]
pub(crate) struct Rides {
    pub(crate) program: Option<String>,
    pub(crate) fills: Vec<String>,
    pub(crate) calls: Calls,
    pub(crate) takes: Vec<String>,
}

pub(crate) struct Read {
    pub(crate) code: Vec<u8>,
    pub(crate) asks: Calls,
}

impl View<'_> {
    pub(crate) fn read(self, rides: &Rides) -> Result<Read> {
        let code = read(self.code)?;
        let asks = self
            .asks(&code, rides)
            .map_err(|error| format!("{}: {error}", self.code.display()))?;
        Ok(Read { code, asks })
    }

    /// Whom `code` asks beside its own program, which runs with it and fills the roles it says, and those
    /// that program calls by their contract, which its calls name whole. One it calls by a trait alone is
    /// named here: its calls say nothing of what of the trait a view asks. A trait its own program
    /// implements runs with it too.
    fn asks(&self, code: &[u8], rides: &Rides) -> Result<Calls> {
        let mut called = Vec::new();
        for (callee, built_against) in &rides.calls {
            if !asks_by_trait_alone(&interface(built_against)?.schema) {
                called.push(callee);
            }
        }
        let asked = asks::of(code)?.into_iter();
        let others = asked.filter(|asked| {
            let is_its_own = rides.program.as_ref() == Some(&asked.program);
            let fills_it =
                matches!(&asked.callee, Callee::Role(role) if rides.fills.contains(role));
            !is_its_own && !fills_it && !called.contains(&&asked.callee)
        });
        let each = others.map(|asked| {
            let whole = self.recorded(&asked.program)?;
            let part = part::asked(&whole, &asked)?;
            Ok((asked.callee, borsh::to_vec(&part)?))
        });
        let mut asks = each.collect::<Result<Calls>>()?;
        let by_trait = asks::by_trait(code)?.into_iter();
        let by_trait = by_trait.filter(|(role, _)| !rides.takes.contains(role));
        asks.extend(by_trait.map(|(role, methods)| {
            let methods: Vec<String> = methods.into_iter().collect();
            let asked = asking(&role, &methods);
            (Callee::Role(role), asked)
        }));
        Ok(asks)
    }

    fn recorded(&self, program: &str) -> Result<BorshSchemaContainer> {
        let (namespace, name) = program.rsplit_once('/').unwrap_or(("", program));
        let file = format!("{name}.schema");
        let of_it = self.interfaces.iter();
        let of_it = of_it.filter(|interfaces| interfaces.namespace == namespace);
        let mut kept = of_it.map(|interfaces| interfaces.folder.join(&file));
        let Some(path) = kept.find(|path| path.is_file()) else {
            return Err(format!(
                "the view asks {program}, and nobody gave the interface it was built against: name the \
                 folder that holds it as {file} with --interfaces {namespace}=FOLDER"
            )
            .into());
        };
        let whole = interface(&read(&path)?);
        let whole = whole.map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(whole.schema)
    }
}
