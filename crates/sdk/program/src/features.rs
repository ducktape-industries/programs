//! What of a role a program that fills it may leave out. The role names each feature with its ops and
//! queries, and a program without one says so in `Program::LEAVES_OUT`: whoever asks for it is refused
//! with what nobody can do there, and no caller waits for it (`schema::judge::meets`).
use std::borrow::Cow;

use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

use crate::refuse::decoded;
use crate::schema::{Types, fields_of, listed, root_fields, roots};
use crate::{Error, Interface, Program, code, ends, requires};

const FEATURES: &str = "features";
const LEAVES_OUT: &str = "leaves_out";

/// A part of a role that a program in it has whole or not at all.
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub name: &'static str,
    /// What nobody can do where it is left out, one sentence for the person who asks.
    pub without: &'static str,
    /// Its ops and queries, as `"op Invite"` or `"query Invite"`.
    pub asked: &'static [&'static str],
}

/// A feature that a program leaves out of a role it fills.
#[derive(Clone, Copy, Debug)]
pub struct LeftOut {
    pub role: &'static str,
    pub feature: Feature,
    op: fn(&[u8]) -> Option<String>,
    query: fn(&[u8]) -> Option<String>,
}

impl LeftOut {
    /// The feature `name` of the role `R`; the build stops where `R` has none.
    pub const fn of<R: Interface>(name: &str) -> Self {
        let Some(role) = R::ROLE else {
            panic!("only a role has features that a program leaves out");
        };
        let mut at = 0;
        while at < R::OPTIONAL.len() {
            if is(R::OPTIONAL[at].name, name) {
                return Self {
                    role,
                    feature: R::OPTIONAL[at],
                    op: op_named::<R>,
                    query: query_named::<R>,
                };
            }
            at += 1;
        }
        panic!("the role has no feature of this name")
    }
}

const fn is(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    one.len() == other.len() && requires::begins(one, other)
}

fn op_named<R: Interface>(bytes: &[u8]) -> Option<String> {
    let op: R::Op = abi::decode(bytes).ok()?;
    Some(format!("op {}", ends::variant(&op)))
}

fn query_named<R: Interface>(bytes: &[u8]) -> Option<String> {
    let query: R::Query = abi::decode(bytes).ok()?;
    Some(format!("query {}", ends::variant(&query)))
}

pub(crate) fn op<P: Program>(program: &str, bytes: &[u8]) -> Result<P::Op, Error> {
    let op = decoded(program, "Op", bytes);
    op.map_err(|unread| refused::<P>(unread, |left_out| (left_out.op)(bytes)))
}

pub(crate) fn query<P: Program>(program: &str, bytes: &[u8]) -> Result<P::Query, Error> {
    let query = decoded(program, "Query", bytes);
    query.map_err(|unread| refused::<P>(unread, |left_out| (left_out.query)(bytes)))
}

fn refused<P: Program>(unread: Error, asked: impl Fn(&LeftOut) -> Option<String>) -> Error {
    let is_of_it = |left_out: &&LeftOut| {
        let asked = asked(left_out);
        asked.is_some_and(|asked| left_out.feature.asked.contains(&asked.as_str()))
    };
    let left_out = P::LEAVES_OUT.iter().find(is_of_it);
    left_out.map_or(unread, |left_out| {
        Error::new(code::UNSUPPORTED, left_out.feature.without)
    })
}

/// A feature as a caller's interface and the program's own both name it.
fn full(role: &str, feature: &str) -> String {
    format!("{role}/{feature}")
}

/// Writes the features of `role` into the interface its callers are built against.
pub(crate) fn say(schema: &mut BorshSchemaContainer, role: &str, features: &[Feature]) {
    if features.is_empty() {
        return;
    }
    let each = features.iter().map(|feature| {
        let name = full(role, feature.name);
        let asked = listed(schema, format!("Feature<{name}>"), feature.asked);
        (name, asked)
    });
    let fields = Fields::NamedFields(each.collect());
    let all = format!("Features<{role}>");
    schema.insert_definition(all.clone(), Definition::Struct { fields });
    root_fields(schema).push((FEATURES.to_owned(), all));
}

/// Writes what `program` leaves out into its own interface.
pub(crate) fn leave_out(schema: &mut BorshSchemaContainer, program: &str, left_out: &[LeftOut]) {
    if left_out.is_empty() {
        return;
    }
    let names = left_out
        .iter()
        .map(|left| full(left.role, left.feature.name));
    let names: Vec<String> = names.collect();
    let all = listed(schema, format!("LeavesOut<{program}>"), &names);
    root_fields(schema).push((LEAVES_OUT.to_owned(), all));
}

/// Where a caller's interface names the features of the role, as a field of its root.
pub(crate) fn said(schema: &BorshSchemaContainer) -> Option<(&'static str, &Declaration)> {
    let root = fields_of(schema, schema.declaration())?;
    let (_, features) = root.iter().find(|(field, _)| field == FEATURES)?;
    Some((FEATURES, features))
}

fn names<'s>(schema: &'s dyn Types, field: &str) -> &'s [(String, Declaration)] {
    let root = fields_of(schema, schema.declaration()).unwrap_or_default();
    let of = root.iter().find(|(name, _)| name == field);
    let named = of.and_then(|(_, of)| fields_of(schema, of));
    named.unwrap_or_default()
}

/// Whether the program which speaks `runs` says it leaves `feature` out of `role`.
pub(crate) fn leaves_out(runs: &BorshSchemaContainer, role: &str, feature: &str) -> bool {
    let feature = full(role, feature);
    let mut left_out = names(runs, LEAVES_OUT).iter();
    left_out.any(|(name, _)| *name == feature)
}

/// `asked`, the interface a caller was built against, less each op and query of a feature that the
/// program which speaks `runs` says it leaves out.
pub fn less<'s>(
    asked: &'s BorshSchemaContainer,
    runs: &BorshSchemaContainer,
) -> Cow<'s, BorshSchemaContainer> {
    let left_out = names(runs, LEAVES_OUT);
    let is_left_out = |feature: &str| left_out.iter().any(|(name, _)| name == feature);
    let features = names(asked, FEATURES).iter();
    let features = features.filter(|(name, _)| is_left_out(name));
    let gone = features.flat_map(|(_, of)| fields_of(asked, of).unwrap_or_default());
    let gone: Vec<&String> = gone.map(|(request, _)| request).collect();
    let (false, Some(of)) = (gone.is_empty(), roots(asked)) else {
        return Cow::Borrowed(asked);
    };
    let mut less = asked.clone();
    for (side, of) in [("op", of.op), ("query", of.query)] {
        if let Some(Definition::Enum { variants, .. }) = less.get_mut_definition(of) {
            variants.retain(|(_, name, _)| !gone.contains(&&format!("{side} {name}")));
        }
    }
    Cow::Owned(less)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
