//! How one program interface differs from another: where the new reads old bytes otherwise than the
//! old did, what a sender writes that its receiver reads otherwise, what a caller built against one
//! meets in the other, whole (`called`) or request by request (`met`), and whether variants agree.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{Roots, returned, roots};
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    // Old bytes read the same: a variant added at an enum's end, an op that now names its return.
    Appended,
    // A variant deleted while a later tag stays: its tag is still taken, so no other bytes move.
    Retired,
    // Old bytes read otherwise, or not at all, or an agent's JSON names it otherwise.
    Breaking,
}

// Which way the bytes of the variants `agrees` is asked of go between a client and a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    // The client writes them and the program reads them: a query or an op it sends.
    Sends,
    // The program writes them and the client reads them: a reply it reads.
    Reads,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub at: String,
    pub change: Change,
    pub what: String,
}

// Which replies answer each query, by the names of their variants (`answers::read`).
pub type Routes = BTreeMap<String, BTreeSet<String>>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Request {
    Op(String),
    Query(String),
}

impl fmt::Display for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Request::Op(name) => write!(f, "op {name}"),
            Request::Query(name) => write!(f, "query {name}"),
        }
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = match self.change {
            Change::Appended => '+',
            Change::Retired => '-',
            Change::Breaking => '!',
        };
        write!(f, "{mark} {}: {}", self.at, self.what)
    }
}

pub fn differences(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(old)?, named(new)?);
    let mut walk = Walk {
        old,
        new,
        rows_kept: false,
        sending: false,
        reading: false,
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.types("op", was.op, is.op);
    walk.types("query", was.query, is.query);
    walk.types("reply", was.reply, is.reply);
    walk.returns(&was, &is);
    let mut rows = Walk {
        old,
        new,
        rows_kept: true,
        sending: false,
        reading: false,
        seen: BTreeSet::new(),
        found: walk.found,
    };
    rows.tables(&was, &is);
    Ok(rows.found)
}

pub fn protocol(old: &BorshSchemaContainer, new: &BorshSchemaContainer) -> Vec<Difference> {
    let mut walk = Walk {
        old,
        new,
        rows_kept: false,
        sending: false,
        reading: false,
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.types("record", old.declaration(), new.declaration());
    walk.found
}

pub fn decoded(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(old)?, named(new)?);
    let mut walk = Walk {
        old,
        new,
        rows_kept: false,
        sending: false,
        reading: false,
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.types("reply", was.reply, is.reply);
    walk.returns(&was, &is);
    Ok(walk.found)
}

pub fn sent(
    view: &BorshSchemaContainer,
    live: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(view)?, named(live)?);
    let mut walk = Walk {
        old: view,
        new: live,
        rows_kept: false,
        sending: true,
        reading: false,
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.types("op", was.op, is.op);
    walk.types("query", was.query, is.query);
    Ok(walk.found)
}

pub fn called(
    view: &BorshSchemaContainer,
    runs: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(view)?, named(runs)?);
    let mut sends = Walk::sends(view, runs);
    sends.types("op", was.op, is.op);
    sends.types("query", was.query, is.query);
    let mut reads = Walk::reads(view, runs);
    reads.types("reply", was.reply, is.reply);
    reads.returns(&was, &is);
    Ok(sends.unread().chain(reads.unread()).collect())
}

// Each request a caller built against `view` can send that `runs` reads or answers otherwise, with the
// first difference it meets. A query `routes` leaves out may be answered by any reply.
pub fn met(
    view: &BorshSchemaContainer,
    runs: &BorshSchemaContainer,
    routes: &Routes,
) -> Result<Vec<(Request, Difference)>, &'static str> {
    let (was, is) = (named(view)?, named(runs)?);
    let mut met = Vec::new();
    let mut meets = |request: Request, walks: [Walk<'_>; 2]| {
        let first = walks.into_iter().flat_map(Walk::unread).next();
        met.extend(first.map(|difference| (request, difference)));
    };
    let (ops, live) = both(view, was.op, runs, is.op)?;
    for op in ops {
        let mut sends = Walk::sends(view, runs);
        sends.variants("op", std::slice::from_ref(op), live);
        let mut reads = Walk::reads(view, runs);
        reads.returned(&op.1, &was, &is);
        meets(Request::Op(op.1.clone()), [sends, reads]);
    }
    let (queries, live) = both(view, was.query, runs, is.query)?;
    let (known, written) = both(view, was.reply, runs, is.reply)?;
    for query in queries {
        let mut sends = Walk::sends(view, runs);
        sends.variants("query", std::slice::from_ref(query), live);
        let by = routes.get(&query.1);
        let answering: Vec<Variant> = written
            .iter()
            .filter(|(_, reply, _)| by.is_none_or(|by| by.contains(reply)))
            .cloned()
            .collect();
        let mut reads = Walk::reads(view, runs);
        reads.variants("reply", known, &answering);
        meets(Request::Query(query.1.clone()), [sends, reads]);
    }
    Ok(met)
}

pub fn agrees(
    ours: &BorshSchemaContainer,
    ours_enum: &str,
    theirs: &BorshSchemaContainer,
    theirs_enum: &str,
    variants: &[&str],
    direction: Direction,
) -> Vec<Difference> {
    let mut walk = Walk {
        old: ours,
        new: theirs,
        rows_kept: false,
        sending: direction == Direction::Sends,
        reading: direction == Direction::Reads,
        seen: BTreeSet::new(),
        found: Vec::new(),
    };
    let (Some(ours_definition), Some(theirs_definition)) = (
        ours.get_definition(ours_enum),
        theirs.get_definition(theirs_enum),
    ) else {
        walk.note(
            ours_enum,
            Change::Breaking,
            format!("{theirs_enum} is declared nowhere"),
        );
        return walk.found;
    };
    let (
        Definition::Enum {
            tag_width: ours_width,
            variants: ours_variants,
            ..
        },
        Definition::Enum {
            tag_width: theirs_width,
            variants: theirs_variants,
            ..
        },
    ) = (ours_definition, theirs_definition)
    else {
        let what = format!("{ours_enum} and {theirs_enum} are not both enums");
        walk.note(ours_enum, Change::Breaking, what);
        return walk.found;
    };
    if ours_width != theirs_width {
        let what = format!("its tag is {ours_width} bytes here, {theirs_width} there");
        walk.note(ours_enum, Change::Breaking, what);
        return walk.found;
    }
    for name in variants {
        let at = format!("{ours_enum}::{name}");
        let Some((tag, _, ours_type)) =
            ours_variants.iter().find(|(_, of, _)| of.as_str() == *name)
        else {
            walk.note(
                &at,
                Change::Breaking,
                format!("{ours_enum} has no variant {name}"),
            );
            continue;
        };
        let held = theirs_variants
            .iter()
            .find(|(theirs_tag, _, _)| theirs_tag == tag);
        let Some((_, theirs_name, theirs_type)) = held else {
            let what = format!("variant {tag} {name} is declared nowhere there");
            walk.note(&at, Change::Breaking, what);
            continue;
        };
        if theirs_name.as_str() != *name {
            let what = format!("variant {tag} is {name} here, {theirs_name} there");
            walk.note(&at, Change::Breaking, what);
        }
        walk.types(&at, ours_type, theirs_type);
    }
    walk.found
}

fn named(schema: &BorshSchemaContainer) -> Result<Roots<'_>, &'static str> {
    roots(schema).ok_or("a schema names an op, a query and a reply")
}

fn variants<'s>(schema: &'s BorshSchemaContainer, of: &str) -> Option<(u8, &'s [Variant])> {
    match schema.get_definition(of)? {
        Definition::Enum {
            tag_width,
            variants,
            ..
        } => Some((*tag_width, variants)),
        _ => None,
    }
}

// The variants of one enum in two interfaces; none where both name one type that is no enum.
fn both<'s>(
    old: &'s BorshSchemaContainer,
    was: &str,
    new: &'s BorshSchemaContainer,
    is: &str,
) -> Result<(&'s [Variant], &'s [Variant]), &'static str> {
    match (variants(old, was), variants(new, is)) {
        (Some((old_width, old)), Some((new_width, new))) if old_width == new_width => {
            Ok((old, new))
        }
        (None, None) if old.get_definition(was) == new.get_definition(is) => Ok((&[], &[])),
        _ => Err("an op, a query or a reply is an enum of one tag width on one side alone"),
    }
}

struct Walk<'s> {
    old: &'s BorshSchemaContainer,
    new: &'s BorshSchemaContainer,
    rows_kept: bool,
    sending: bool,
    reading: bool,
    seen: BTreeSet<(Declaration, Declaration)>,
    found: Vec<Difference>,
}

impl<'s> Walk<'s> {
    fn sends(old: &'s BorshSchemaContainer, new: &'s BorshSchemaContainer) -> Self {
        Walk {
            old,
            new,
            rows_kept: false,
            sending: true,
            reading: false,
            seen: BTreeSet::new(),
            found: Vec::new(),
        }
    }

    fn reads(old: &'s BorshSchemaContainer, new: &'s BorshSchemaContainer) -> Self {
        Walk {
            sending: false,
            reading: true,
            ..Walk::sends(old, new)
        }
    }

    // What the receiver of these bytes cannot take: a request it has only grown past reads the same.
    fn unread(self) -> impl Iterator<Item = Difference> {
        let sending = self.sending;
        self.found
            .into_iter()
            .filter(move |found| match found.change {
                Change::Breaking => true,
                Change::Appended => !sending,
                Change::Retired => false,
            })
    }
}

impl Walk<'_> {
    fn note(&mut self, at: &str, change: Change, what: String) {
        self.found.push(Difference {
            at: at.to_owned(),
            change,
            what,
        });
    }

    fn types(&mut self, at: &str, was: &str, is: &str) {
        if !self.seen.insert((was.to_owned(), is.to_owned())) {
            return;
        }
        let (old, new) = (self.old, self.new);
        match (old.get_definition(was), new.get_definition(is)) {
            (None, None) if was == is => {}
            (Some(old), Some(new)) => self.definitions(at, (was, old), (is, new)),
            _ => self.note(at, Change::Breaking, format!("was {was}, is {is}")),
        }
    }

    fn definitions(&mut self, at: &str, was: (&str, &Definition), is: (&str, &Definition)) {
        let ((old_name, old), (new_name, new)) = (was, is);
        let differs = || {
            format!(
                "was {old_name} ({}), is {new_name} ({})",
                shape(old),
                shape(new)
            )
        };
        match (old, new) {
            (Definition::Primitive(a), Definition::Primitive(b)) => {
                if a != b || old_name != new_name {
                    self.note(at, Change::Breaking, differs());
                }
            }
            (
                Definition::Sequence {
                    length_width: old_width,
                    length_range: old_range,
                    elements: old_elements,
                },
                Definition::Sequence {
                    length_width: new_width,
                    length_range: new_range,
                    elements: new_elements,
                },
            ) => {
                if old_width != new_width || old_range != new_range {
                    let what = format!("was {old_name}, is {new_name}: its length reads otherwise");
                    self.note(at, Change::Breaking, what);
                } else {
                    self.types(&format!("{at}[]"), old_elements, new_elements);
                }
            }
            (Definition::Tuple { elements: a }, Definition::Tuple { elements: b }) => {
                self.fields(at, unnamed(a), unnamed(b));
            }
            (Definition::Struct { fields: a }, Definition::Struct { fields: b }) => {
                self.fields(at, listed(a), listed(b));
            }
            (
                Definition::Enum {
                    tag_width: old_width,
                    variants: old_variants,
                    ..
                },
                Definition::Enum {
                    tag_width: new_width,
                    variants: new_variants,
                    ..
                },
            ) => {
                if old_width != new_width {
                    let what = format!("its tag was {old_width} bytes, is {new_width}");
                    self.note(at, Change::Breaking, what);
                } else {
                    self.variants(at, old_variants, new_variants);
                }
            }
            _ => self.note(at, Change::Breaking, differs()),
        }
    }

    fn fields(&mut self, at: &str, old: Vec<Field<'_>>, new: Vec<Field<'_>>) {
        let pairs = old.iter().zip(&new).enumerate();
        for (index, ((old_name, old_type), (new_name, new_type))) in pairs {
            let (was, is) = (label(index, *old_name), label(index, *new_name));
            if was != is {
                let what = format!("field {index} was {was}, is {is}");
                self.note(at, Change::Breaking, what);
            }
            self.types(&format!("{at}.{is}"), old_type, new_type);
        }
        for (index, (name, _)) in new.iter().enumerate().skip(old.len()) {
            let what = format!("field {} added", label(index, *name));
            self.note(at, Change::Breaking, what);
        }
        for (index, (name, _)) in old.iter().enumerate().skip(new.len()) {
            let what = format!("field {} is gone", label(index, *name));
            self.note(at, Change::Breaking, what);
        }
    }

    fn variants(&mut self, at: &str, old: &[Variant], new: &[Variant]) {
        let old_last = old.iter().map(|(tag, _, _)| *tag).max();
        let new_last = new.iter().map(|(tag, _, _)| *tag).max();
        for (old_tag, old_name, old_type) in old {
            let kept = new.iter().find(|(new_tag, _, _)| new_tag == old_tag);
            let Some((_, new_name, new_type)) = kept else {
                if self.reading {
                    continue;
                }
                if self.sending {
                    let what = format!(
                        "variant {old_tag} {old_name} can be sent, and the receiver doesn't read it"
                    );
                    self.note(at, Change::Breaking, what);
                    continue;
                }
                let tag_still_held = new_last.is_some_and(|last| last > *old_tag);
                match (tag_still_held, self.rows_kept) {
                    (true, false) => {
                        let what = format!("variant {old_tag} {old_name} retired, its tag kept");
                        self.note(at, Change::Retired, what);
                    }
                    (true, true) => {
                        let what = format!(
                            "variant {old_tag} {old_name} is gone from a type the program keeps rows of, so a row written with it no longer reads"
                        );
                        self.note(at, Change::Breaking, what);
                    }
                    (false, _) => {
                        let what = format!(
                            "variant {old_tag} {old_name} is gone from the end, where the next variant appended would take its tag"
                        );
                        self.note(at, Change::Breaking, what);
                    }
                }
                continue;
            };
            if old_name != new_name {
                let what = format!("variant {old_tag} was {old_name}, is {new_name}");
                self.note(at, Change::Breaking, what);
            }
            self.types(&format!("{at}::{new_name}"), old_type, new_type);
        }
        for (tag, name, _) in new {
            let known = old.iter().any(|(old_tag, _, _)| old_tag == tag);
            if known {
                continue;
            }
            if self.reading {
                let what =
                    format!("variant {tag} {name} can be written, and the reader doesn't read it");
                self.note(at, Change::Appended, what);
                continue;
            }
            if self.sending {
                let what = format!("variant {tag} {name} is read by the receiver and never sent");
                self.note(at, Change::Appended, what);
                continue;
            }
            match old_last {
                Some(last) if *tag <= last => {
                    let what = format!(
                        "variant {tag} {name} takes a tag at or below {last}, the old last: a tag never means two things"
                    );
                    self.note(at, Change::Breaking, what);
                }
                _ => {
                    let what = format!("variant {tag} {name} added at the end");
                    self.note(at, Change::Appended, what);
                }
            }
        }
    }

    fn returns(&mut self, was: &Roots<'_>, is: &Roots<'_>) {
        let (old, new) = (returning(self.old, was), returning(self.new, is));
        let gone = old.keys().filter(|op| !new.contains_key(*op));
        for op in new.keys().chain(gone) {
            self.returned(op, was, is);
        }
    }

    fn returned(&mut self, op: &str, was: &Roots<'_>, is: &Roots<'_>) {
        let (old, new) = (returning(self.old, was), returning(self.new, is));
        match (old.get(op), new.get(op)) {
            (None, None) => {}
            (Some(was), Some(is)) => self.types(&format!("returns::{op}"), was, is),
            (None, Some(of)) => {
                let what = format!("op {op} now says it returns {of}");
                self.note("returns", Change::Appended, what);
            }
            (Some(of), None) => {
                let live = variants(self.new, is.op)
                    .is_some_and(|(_, ops)| ops.iter().any(|(_, name, _)| name == op));
                match live {
                    true => {
                        let what = format!("op {op} no longer says it returns {of}");
                        self.note("returns", Change::Breaking, what);
                    }
                    false => {
                        let what = format!("op {op} is gone, and what it returned with it");
                        self.note("returns", Change::Retired, what);
                    }
                }
            }
        }
    }
}

fn returning<'s>(schema: &'s BorshSchemaContainer, of: &Roots<'s>) -> BTreeMap<&'s str, &'s str> {
    let returns = of.returns.and_then(|returns| returned(schema, returns));
    returns.unwrap_or_default().into_iter().collect()
}

impl Walk<'_> {
    fn tables(&mut self, was: &Roots<'_>, is: &Roots<'_>) {
        let (old, new) = (self.old, self.new);
        let Some(old_tables) = was.tables.and_then(|tables| returned(old, tables)) else {
            return;
        };
        let new_tables = is
            .tables
            .and_then(|tables| returned(new, tables))
            .unwrap_or_default();
        for (name, of) in &old_tables {
            match new_tables.iter().find(|(table, _)| table == name) {
                Some((_, now)) => {
                    self.seen.clear();
                    self.rows(&format!("tables::{name}"), of, now);
                }
                None => {
                    let what =
                        format!("table {name} is no longer declared, so nothing reads its rows");
                    self.note("tables", Change::Retired, what);
                }
            }
        }
        for (name, of) in &new_tables {
            let declared_before = old_tables.iter().any(|(table, _)| table == name);
            if declared_before {
                continue;
            }
            let what = format!("table {name} of {of} declared");
            self.note("tables", Change::Appended, what);
        }
    }

    fn rows(&mut self, at: &str, was: &str, is: &str) {
        let (old, new) = (self.old, self.new);
        let wrapped = longer_row(old, was);
        let was = wrapped.unwrap_or(was);
        let Some(head) = longer_row(new, is) else {
            if wrapped.is_some() {
                let what = "the table no longer reads a longer row".to_owned();
                self.note(at, Change::Breaking, what);
            }
            return self.types(at, was, is);
        };
        let (Some(Definition::Struct { fields: a }), Some(Definition::Struct { fields: b })) =
            (old.get_definition(was), new.get_definition(head))
        else {
            return self.types(at, was, head);
        };
        let (mut a, b) = (listed(a), listed(b));
        for (index, (name, _)) in a.iter().enumerate().skip(b.len()) {
            let what = format!(
                "field {} is left unread: the table reads a longer row",
                label(index, *name)
            );
            self.note(at, Change::Retired, what);
        }
        a.truncate(b.len());
        self.fields(at, a, b);
    }
}

fn longer_row<'s>(schema: &'s BorshSchemaContainer, of: &str) -> Option<&'s str> {
    if !of.starts_with("ReadsALongerRow<") {
        return None;
    }
    match schema.get_definition(of)? {
        Definition::Struct {
            fields: Fields::UnnamedFields(fields),
        } if fields.len() == 1 => Some(fields[0].as_str()),
        _ => None,
    }
}

type Field<'d> = (Option<&'d str>, &'d Declaration);
type Variant = (i64, String, Declaration);

fn label(index: usize, name: Option<&str>) -> String {
    name.map_or_else(|| index.to_string(), str::to_owned)
}

fn unnamed(elements: &[Declaration]) -> Vec<Field<'_>> {
    elements.iter().map(|of| (None, of)).collect()
}

fn listed(fields: &Fields) -> Vec<Field<'_>> {
    match fields {
        Fields::NamedFields(named) => named
            .iter()
            .map(|(name, of)| (Some(name.as_str()), of))
            .collect(),
        Fields::UnnamedFields(unnamed) => unnamed.iter().map(|of| (None, of)).collect(),
        Fields::Empty => Vec::new(),
    }
}

fn shape(definition: &Definition) -> &'static str {
    match definition {
        Definition::Primitive(_) => "a fixed-size value",
        Definition::Sequence { .. } => "a sequence",
        Definition::Tuple { .. } => "a tuple",
        Definition::Struct { .. } => "a struct",
        Definition::Enum { .. } => "an enum",
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
