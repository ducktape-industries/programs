//! How one program interface differs from another: where the new reads old bytes otherwise than the
//! old did, what a sender writes that its receiver reads otherwise, what a caller built against one
//! meets in the other, request by request (`met`), what an older one meets in the rows a newer one
//! wrote (`newer_rows`), and whether variants agree.

use std::collections::{BTreeMap, BTreeSet};
use std::{fmt, mem};

use super::{Roots, TRAITS, is_by_trait, reads_for, returned, roots};
use abi::open;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    // Old bytes read the same: a variant added at an enum's end, an op that now names its return.
    Appended,
    Grown,
    // A variant of an answer, a declared table or a row's last field that is gone: nothing sends it any
    // more, and no other bytes move.
    Retired,
    // An op, a query or a kind one of them carries that is gone, its tag kept: no other bytes move, and
    // whoever still names it is told nothing of what to use instead.
    Unanswered,
    // An answer gained a variant no `Open` holds: old bytes read the same, and a reader built earlier
    // that stays on its code can't read an answer that holds it.
    Outgrown,
    // Old bytes read otherwise, or not at all, or an agent's JSON names it otherwise.
    Breaking,
}

impl Change {
    // What a contract in use never does, whoever still reads it.
    pub fn is_refused(self) -> bool {
        matches!(
            self,
            Change::Unanswered | Change::Outgrown | Change::Breaking
        )
    }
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
            Change::Grown => '~',
            Change::Retired => '-',
            Change::Unanswered | Change::Outgrown | Change::Breaking => '!',
        };
        write!(f, "{mark} {}: {}", self.at, self.what)
    }
}

pub fn differences(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let mut found = spoken(old, new)?;
    found.extend(kept(old, new)?);
    Ok(found)
}

pub fn kept(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(old)?, named(new)?);
    let mut rows = Walk {
        rows_kept: true,
        within: Within::RowEnd,
        ..Walk::over(old, new)
    };
    rows.tables(&was, &is);
    Ok(rows.found)
}

/// The rows a newer interface keeps, as the code before it reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewerRows {
    /// What stops it in a row of a table both keep.
    pub unread: Vec<Difference>,
    /// The tables it keeps and the newer one does not.
    pub let_go: Vec<String>,
    /// The tables the newer one keeps and it knows nothing of.
    pub unseen: Vec<String>,
}

/// None where one of the two was built before code said which tables it keeps.
pub fn newer_rows(
    before: &BorshSchemaContainer,
    newer: &BorshSchemaContainer,
) -> Result<Option<NewerRows>, &'static str> {
    let (was, is) = (named(before)?, named(newer)?);
    let (Some(known), Some(kept)) = (tables_of(before, &was), tables_of(newer, &is)) else {
        return Ok(None);
    };
    let mut walk = Walk {
        within: Within::RowEnd,
        ..Walk::reads(before, newer)
    };
    let mut rows = NewerRows::default();
    let tables = At::Named("tables");
    for (name, of) in &known {
        let Some((_, now)) = kept.iter().find(|(table, _)| table == name) else {
            rows.let_go.push((*name).to_owned());
            continue;
        };
        let at = At::Variant(&tables, name);
        let unread = walk.part(
            |walk| walk.newer_row(&at, of, now),
            |found| is_unread(found.change, false),
        );
        rows.unread.extend(unread);
    }
    let unseen = kept
        .iter()
        .filter(|(table, _)| !known.iter().any(|(name, _)| name == table));
    rows.unseen = unseen.map(|(table, _)| (*table).to_owned()).collect();
    Ok(Some(rows))
}

fn tables_of<'s>(
    schema: &'s BorshSchemaContainer,
    of: &Roots<'s>,
) -> Option<Vec<(&'s str, &'s str)>> {
    match of.tables {
        Some(tables) => returned(schema, tables),
        None => reads_for(schema).then(Vec::new),
    }
}

// Whether a difference is one the receiver of these bytes cannot take. A sender that never sends what
// the receiver has grown by meets nothing of it.
fn is_unread(change: Change, sending: bool) -> bool {
    match change {
        Change::Unanswered | Change::Outgrown | Change::Breaking => true,
        Change::Appended => !sending,
        Change::Grown | Change::Retired => false,
    }
}

/// Whether `new` grew from `old` in what `asked` says of them, one interface or a part of it: whatever
/// else either reads or answers with is no part of the question, nor is which traits either implements.
pub fn grew(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
    asked: &BorshSchemaContainer,
) -> Result<bool, &'static str> {
    let (was, is, of) = (named(old)?, named(new)?, named(asked)?);
    let mut walk = Walk::over(old, new);
    walk.asked = true;
    walk.only(&At::Named("op"), (was.op, is.op), (asked, of.op))?;
    walk.only(
        &At::Named("query"),
        (was.query, is.query),
        (asked, of.query),
    )?;
    walk.asked = false;
    walk.answers = Answers::Kinds;
    walk.only(
        &At::Named("reply"),
        (was.reply, is.reply),
        (asked, of.reply),
    )?;
    walk.answers = Answers::Inside;
    let returns = (returning(old, &was), returning(new, &is));
    for (_, op, _) in variants(asked, of.op).map_or(&[][..], |(_, ops)| ops) {
        walk.returned(op, &returns, &is);
    }
    let breaks = |difference: &Difference| difference.change == Change::Breaking;
    Ok(!walk.found.iter().any(breaks))
}

fn spoken(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(old)?, named(new)?);
    let mut walk = Walk::over(old, new);
    walk.asked = true;
    walk.types(&At::Named("op"), was.op, is.op);
    walk.types(&At::Named("query"), was.query, is.query);
    walk.asked = false;
    walk.answers(&was, &is);
    Ok(walk.found)
}

pub fn protocol(old: &BorshSchemaContainer, new: &BorshSchemaContainer) -> Vec<Difference> {
    let mut walk = Walk::over(old, new);
    walk.types(&At::Named("record"), old.declaration(), new.declaration());
    walk.found
}

pub fn delivered(hands: &BorshSchemaContainer, takes: &BorshSchemaContainer) -> Vec<Difference> {
    let (old, new) = match fields_in(hands) > fields_in(takes) {
        true => (takes, hands),
        false => (hands, takes),
    };
    let mut walk = Walk {
        rows_kept: true,
        within: Within::RowEnd,
        answers: Answers::Inside,
        ..Walk::over(old, new)
    };
    walk.types(
        &At::Named("delivered"),
        old.declaration(),
        new.declaration(),
    );
    walk.found
}

fn fields_in(schema: &BorshSchemaContainer) -> usize {
    match schema.get_definition(schema.declaration()) {
        Some(Definition::Struct { fields }) => listed(fields).len(),
        _ => 0,
    }
}

pub fn decoded(
    old: &BorshSchemaContainer,
    new: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(old)?, named(new)?);
    let mut walk = Walk::over(old, new);
    walk.answers(&was, &is);
    Ok(walk.found)
}

pub fn sent(
    view: &BorshSchemaContainer,
    live: &BorshSchemaContainer,
) -> Result<Vec<Difference>, &'static str> {
    let (was, is) = (named(view)?, named(live)?);
    let mut walk = Walk::sends(view, live);
    walk.types(&At::Named("op"), was.op, is.op);
    walk.types(&At::Named("query"), was.query, is.query);
    Ok(walk.found)
}

// Each request a caller built against `view` can send that `runs` reads or answers otherwise, with the
// first difference it meets. A request is held against the one of its tag alone: what else `runs` reads,
// this one never sends. A query `routes` leaves out may be answered by any reply.
pub fn met(
    view: &BorshSchemaContainer,
    runs: &BorshSchemaContainer,
    routes: &Routes,
) -> Result<Vec<(Request, Difference)>, &'static str> {
    let (was, is) = (named(view)?, named(runs)?);
    let (mut sends, mut reads) = (Walk::sends(view, runs), Walk::reads(view, runs));
    let mut met = Vec::new();
    let (ops, live) = both(view, was.op, runs, is.op)?;
    let returns = (returning(view, &was), returning(runs, &is));
    for op in ops {
        let first = sends
            .first_unread(|walk| walk.request("op", op, live))
            .or_else(|| reads.first_unread(|walk| walk.returned(&op.1, &returns, &is)));
        met.extend(first.map(|difference| (Request::Op(op.1.clone()), difference)));
    }
    let (queries, live) = both(view, was.query, runs, is.query)?;
    let (known, written) = both(view, was.reply, runs, is.reply)?;
    let mut answered_by = |by: Option<&BTreeSet<String>>| {
        let answers = |(_, reply, _): &&Variant| by.is_none_or(|by| by.contains(reply));
        let replies = written.iter().filter(answers).collect();
        reads.first_unread(|walk| walk.variants(&At::Named("reply"), every(known), replies))
    };
    let mut by_any = None;
    for query in queries {
        let first = sends
            .first_unread(|walk| walk.request("query", query, live))
            .or_else(|| match routes.get(&query.1) {
                Some(by) => answered_by(Some(by)),
                None => by_any.get_or_insert_with(|| answered_by(None)).clone(),
            });
        met.extend(first.map(|difference| (Request::Query(query.1.clone()), difference)));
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
    let mut walk = match direction {
        Direction::Sends => Walk::sends(ours, theirs),
        Direction::Reads => Walk::reads(ours, theirs),
    };
    let (Some(ours_definition), Some(theirs_definition)) = (
        ours.get_definition(ours_enum),
        theirs.get_definition(theirs_enum),
    ) else {
        let what = format!("{theirs_enum} is declared nowhere");
        walk.note(&At::Named(ours_enum), Change::Breaking, what);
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
        walk.note(&At::Named(ours_enum), Change::Breaking, what);
        return walk.found;
    };
    if ours_width != theirs_width {
        let what = format!("its tag is {ours_width} bytes here, {theirs_width} there");
        walk.note(&At::Named(ours_enum), Change::Breaking, what);
        return walk.found;
    }
    for name in variants {
        let ours_enum_at = At::Named(ours_enum);
        let at = At::Variant(&ours_enum_at, name);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Within {
    Closed,
    RowEnd,
    Open,
    OpenEnd,
}

impl Within {
    fn unless_last(self, last: bool) -> Within {
        match (self, last) {
            (Within::OpenEnd, false) => Within::Open,
            (Within::RowEnd, false) => Within::Closed,
            (within, _) => within,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Answers {
    No,
    Kinds,
    Inside,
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

// Where in an interface a type stands, put in words only where something differs.
#[derive(Clone, Copy)]
enum At<'p> {
    Named(&'p str),
    Variant(&'p At<'p>, &'p str),
    Field(&'p At<'p>, Label<'p>),
    Each(&'p At<'p>),
}

impl fmt::Display for At<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            At::Named(name) => f.write_str(name),
            At::Variant(of, name) => write!(f, "{of}::{name}"),
            At::Field(of, field) => write!(f, "{of}.{field}"),
            At::Each(of) => write!(f, "{of}[]"),
        }
    }
}

struct Walk<'s> {
    old: &'s BorshSchemaContainer,
    new: &'s BorshSchemaContainer,
    rows_kept: bool,
    asked: bool,
    sending: bool,
    reading: bool,
    within: Within,
    answers: Answers,
    seen: BTreeSet<Pair<'s>>,
    // What earlier parts walked whole and said nothing of, so no later part walks it again (`part`).
    clean: BTreeSet<Pair<'s>>,
    found: Vec<Difference>,
}

impl<'s> Walk<'s> {
    fn over(old: &'s BorshSchemaContainer, new: &'s BorshSchemaContainer) -> Self {
        Walk {
            old,
            new,
            rows_kept: false,
            asked: false,
            sending: false,
            reading: false,
            within: Within::Closed,
            answers: Answers::No,
            seen: BTreeSet::new(),
            clean: BTreeSet::new(),
            found: Vec::new(),
        }
    }

    fn sends(old: &'s BorshSchemaContainer, new: &'s BorshSchemaContainer) -> Self {
        Walk {
            sending: true,
            ..Walk::over(old, new)
        }
    }

    fn reads(old: &'s BorshSchemaContainer, new: &'s BorshSchemaContainer) -> Self {
        Walk {
            reading: true,
            ..Walk::over(old, new)
        }
    }

    // Walks one part of an interface, a request or a table, and answers what of it `is_told`.
    fn part(
        &mut self,
        walked: impl FnOnce(&mut Self),
        is_told: impl Fn(&Difference) -> bool,
    ) -> Vec<Difference> {
        let before = mem::take(&mut self.found);
        walked(self);
        let mut told = mem::replace(&mut self.found, before);
        told.retain(is_told);
        let seen = mem::take(&mut self.seen);
        if told.is_empty() {
            self.clean.extend(seen);
        }
        told
    }

    fn first_unread(&mut self, walked: impl FnOnce(&mut Self)) -> Option<Difference> {
        let sending = self.sending;
        let unread = self.part(walked, |found| is_unread(found.change, sending));
        unread.into_iter().next()
    }

    // The variants of one enum in both interfaces that the enum of `asked` has.
    fn only(
        &mut self,
        at: &At<'_>,
        (was, is): (&str, &str),
        (asked, of): (&BorshSchemaContainer, &str),
    ) -> Result<(), &'static str> {
        let (old, new) = both(self.old, was, self.new, is)?;
        let asked = variants(asked, of).map_or(&[][..], |(_, asked)| asked);
        let its_own = |asked: &&Variant| !is_by_trait(asked);
        let its_own: BTreeSet<i64> = asked
            .iter()
            .filter(its_own)
            .map(|(tag, _, _)| *tag)
            .collect();
        let is_asked = |(tag, _, _): &&Variant| its_own.contains(tag);
        // Which tags are taken is the whole enum's to say, whatever of it is asked.
        let (mut old, mut new) = (every(old), every(new));
        let lasts = (last(&old), last(&new));
        old.retain(is_asked);
        new.retain(is_asked);
        self.variants_beside(at, (old, new), lasts);
        Ok(())
    }

    fn request(&mut self, kind: &str, request: &'s Variant, live: &'s [Variant]) {
        let read_as = live.iter().find(|(tag, _, _)| *tag == request.0);
        self.variants(
            &At::Named(kind),
            vec![request],
            read_as.into_iter().collect(),
        );
    }
}

impl<'s> Walk<'s> {
    fn note(&mut self, at: &At<'_>, change: Change, what: String) {
        self.found.push(Difference {
            at: at.to_string(),
            change,
            what,
        });
    }

    fn types(&mut self, at: &At<'_>, was: &'s str, is: &'s str) {
        if let (Some(was), Some(is)) = (open::held(was), open::held(is)) {
            return self.inside(Within::OpenEnd, |walk| walk.types(at, was, is));
        }
        let pair = (was, is, self.within, self.answers);
        if self.clean.contains(&pair) || !self.seen.insert(pair) {
            return;
        }
        let (old, new) = (self.old, self.new);
        match (old.get_definition(was), new.get_definition(is)) {
            (None, None) if was == is => {}
            (Some(old), Some(new)) => self.definitions(at, (was, old), (is, new)),
            _ => self.note(at, Change::Breaking, format!("was {was}, is {is}")),
        }
    }

    fn inside(&mut self, within: Within, walked: impl FnOnce(&mut Self)) {
        let around = std::mem::replace(&mut self.within, within);
        walked(self);
        self.within = around;
    }

    fn definitions(
        &mut self,
        at: &At<'_>,
        was: (&'s str, &'s Definition),
        is: (&'s str, &'s Definition),
    ) {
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
                    let within = self.within.unless_last(false);
                    self.inside(within, |walk| {
                        walk.types(&At::Each(at), old_elements, new_elements);
                    });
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
                } else if old_name == TRAITS && new_name == TRAITS {
                    self.traits(at, old_variants, new_variants);
                } else {
                    self.variants(at, every(old_variants), every(new_variants));
                }
            }
            (Definition::Struct { fields }, Definition::Enum { variants, .. })
                if has_no_value(self.old, fields) =>
            {
                self.variants(at, Vec::new(), every(variants));
            }
            _ => self.note(at, Change::Breaking, differs()),
        }
    }

    fn answers(&mut self, was: &Roots<'s>, is: &Roots<'s>) {
        self.answers = Answers::Kinds;
        self.types(&At::Named("reply"), was.reply, is.reply);
        self.answers = Answers::Inside;
        self.returns(was, is);
        self.answers = Answers::No;
    }

    fn fields(&mut self, at: &At<'_>, old: Vec<Field<'s>>, new: Vec<Field<'s>>) {
        let pairs = old.iter().zip(&new).enumerate();
        for (index, ((old_name, old_type), (new_name, new_type))) in pairs {
            let (was, is) = (Label(index, *old_name), Label(index, *new_name));
            if was != is {
                let what = format!("field {index} was {was}, is {is}");
                self.note(at, Change::Breaking, what);
            }
            let last = index + 1 == old.len().max(new.len());
            self.inside(self.within.unless_last(last), |walk| {
                walk.types(&At::Field(at, is), old_type, new_type);
            });
        }
        for (index, (name, of)) in new.iter().enumerate().skip(old.len()) {
            let field = Label(index, *name);
            let (change, what) = match (self.within, open::later(of)) {
                (Within::OpenEnd, later) if self.reading | later.is_some() => (
                    Change::Grown,
                    format!("field {field} added, which a reader built earlier passes over"),
                ),
                (Within::RowEnd, Some(_)) if !self.reading => (
                    Change::Grown,
                    format!("field {field} added, its default in what was written before it"),
                ),
                (Within::OpenEnd, _) => (
                    Change::Breaking,
                    format!("field {field} added as no Later, so an earlier writer's value is cut"),
                ),
                _ => (Change::Breaking, format!("field {field} added")),
            };
            self.note(at, change, what);
        }
        for (index, (name, of)) in old.iter().enumerate().skip(new.len()) {
            let ends_here = matches!(self.within, Within::OpenEnd | Within::RowEnd);
            let read_as_its_default = ends_here && open::later(of).is_some();
            if self.reading & read_as_its_default {
                continue;
            }
            let what = format!("field {} is gone", Label(index, *name));
            self.note(at, Change::Breaking, what);
        }
    }

    fn variants(&mut self, at: &At<'_>, old: Vec<&'s Variant>, new: Vec<&'s Variant>) {
        let lasts = (last(&old), last(&new));
        self.variants_beside(at, (old, new), lasts);
    }

    fn variants_beside(
        &mut self,
        at: &At<'_>,
        (old, new): (Vec<&'s Variant>, Vec<&'s Variant>),
        (old_last, new_last): (Option<i64>, Option<i64>),
    ) {
        let kept_whole = matches!(self.within, Within::Open | Within::OpenEnd);
        let passed_over = kept_whole || old.iter().any(|variant| names_the_rest(variant));
        let answers = self.answers;
        if answers == Answers::Kinds {
            self.answers = Answers::Inside;
        }
        for (old_tag, old_name, old_type) in &old {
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
                    (true, false) if self.asked => {
                        let what = format!(
                            "variant {old_tag} {old_name} is gone, and whoever still sends it is not told what to use instead: keep it, deprecated"
                        );
                        self.note(at, Change::Unanswered, what);
                    }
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
            self.types(&At::Variant(at, new_name), old_type, new_type);
        }
        for variant in new {
            let (tag, name, _) = variant;
            let known = old.iter().any(|(old_tag, _, _)| old_tag == tag);
            if known {
                continue;
            }
            if names_the_rest(variant) {
                let what = "a byte it has no name for is read and kept".to_owned();
                self.note(at, Change::Grown, what);
                continue;
            }
            let after_the_last = old_last.is_none_or(|last| *tag > last);
            if passed_over & after_the_last {
                let what =
                    format!("variant {tag} {name} added, which a reader built earlier passes over");
                self.note(at, Change::Grown, what);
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
                _ if answers == Answers::Inside => {
                    let what = format!(
                        "variant {tag} {name} added to what an answer holds, and a reader built earlier can't read the answer: hold the enum in an Open, or name it with words!"
                    );
                    self.note(at, Change::Outgrown, what);
                }
                _ => {
                    let what = format!("variant {tag} {name} added at the end");
                    self.note(at, Change::Appended, what);
                }
            }
        }
        self.answers = answers;
    }

    // Each trait's tag is its name's, so which one comes last says nothing.
    fn traits(&mut self, at: &At<'_>, old: &[Variant], new: &[Variant]) {
        let missing = |one: &[Variant], other: &[Variant]| {
            let named = |name: &str| other.iter().any(|(_, held, _)| held == name);
            let names = one.iter().map(|(_, name, _)| name.clone());
            names.filter(|name| !named(name)).collect::<Vec<_>>()
        };
        for name in missing(old, new) {
            let what = format!("the trait {name} is not implemented");
            self.note(at, Change::Breaking, what);
        }
        for name in missing(new, old) {
            let what = format!("the trait {name} is implemented");
            self.note(at, Change::Appended, what);
        }
    }

    fn returns(&mut self, was: &Roots<'s>, is: &Roots<'s>) {
        let returns = (returning(self.old, was), returning(self.new, is));
        let (old, new) = &returns;
        let gone = old.keys().filter(|op| !new.contains_key(*op));
        for op in new.keys().chain(gone) {
            self.returned(op, &returns, is);
        }
    }

    fn returned(&mut self, op: &str, (old, new): &(Returns<'s>, Returns<'s>), is: &Roots<'s>) {
        match (old.get(op), new.get(op)) {
            (None, None) => {}
            (None, Some(_)) if self.reading => {}
            (Some(was), Some(is)) => {
                self.types(&At::Variant(&At::Named("returns"), op), was, is);
            }
            (None, Some(of)) => {
                let what = format!("op {op} now says it returns {of}");
                self.note(&At::Named("returns"), Change::Appended, what);
            }
            (Some(of), None) => {
                let live = variants(self.new, is.op)
                    .is_some_and(|(_, ops)| ops.iter().any(|(_, name, _)| name == op));
                match live {
                    true => {
                        let what = format!("op {op} no longer says it returns {of}");
                        self.note(&At::Named("returns"), Change::Breaking, what);
                    }
                    false => {
                        let what = format!("op {op} is gone, and what it returned with it");
                        self.note(&At::Named("returns"), Change::Retired, what);
                    }
                }
            }
        }
    }
}

// What each op says it returns, by the op's name.
type Returns<'s> = BTreeMap<&'s str, &'s str>;

fn returning<'s>(schema: &'s BorshSchemaContainer, of: &Roots<'s>) -> Returns<'s> {
    let returns = of.returns.and_then(|returns| returned(schema, returns));
    returns.unwrap_or_default().into_iter().collect()
}

impl<'s> Walk<'s> {
    fn tables(&mut self, was: &Roots<'s>, is: &Roots<'s>) {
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
                    let at = At::Named("tables");
                    let told =
                        self.part(|walk| walk.rows(&At::Variant(&at, name), of, now), |_| true);
                    self.found.extend(told);
                }
                None => {
                    let what =
                        format!("table {name} is no longer declared, so nothing reads its rows");
                    self.note(&At::Named("tables"), Change::Retired, what);
                }
            }
        }
        for (name, of) in &new_tables {
            let declared_before = old_tables.iter().any(|(table, _)| table == name);
            if declared_before {
                continue;
            }
            let what = format!("table {name} of {of} declared");
            self.note(&At::Named("tables"), Change::Appended, what);
        }
    }

    fn rows(&mut self, at: &At<'_>, was: &'s str, is: &'s str) {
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
                Label(index, *name)
            );
            self.note(at, Change::Retired, what);
        }
        a.truncate(b.len());
        self.fields(at, a, b);
    }

    // A row's reader takes it whole, but for a table that reads a longer row.
    fn newer_row(&mut self, at: &At<'_>, was: &'s str, is: &'s str) {
        let (old, new) = (self.old, self.new);
        let is = longer_row(new, is).unwrap_or(is);
        let Some(head) = longer_row(old, was) else {
            return self.types(at, was, is);
        };
        let (Some(Definition::Struct { fields: a }), Some(Definition::Struct { fields: b })) =
            (old.get_definition(head), new.get_definition(is))
        else {
            return self.types(at, head, is);
        };
        let (a, mut b) = (listed(a), listed(b));
        b.truncate(a.len());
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

fn names_the_rest((tag, name, _): &Variant) -> bool {
    open::other(*tag, name)
}

fn last(variants: &[&Variant]) -> Option<i64> {
    let of_its_own = |variant: &&&Variant| !names_the_rest(variant) && !is_by_trait(variant);
    let named = variants.iter().filter(of_its_own);
    named.map(|(tag, _, _)| *tag).max()
}

type Field<'d> = (Option<&'d str>, &'d Declaration);
type Variant = (i64, String, Declaration);
type Pair<'s> = (&'s str, &'s str, Within, Answers);

// A field by its name, or by its place where it has none.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Label<'p>(usize, Option<&'p str>);

impl fmt::Display for Label<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.1 {
            Some(name) => f.write_str(name),
            None => write!(f, "{}", self.0),
        }
    }
}

fn every(variants: &[Variant]) -> Vec<&Variant> {
    variants.iter().collect()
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

/// Whether nobody ever wrote a struct of these fields, since one of them is an enum of no variants. The op of
/// a trait that has none is such a one, and its first op reads every byte of it.
fn has_no_value(schema: &BorshSchemaContainer, fields: &Fields) -> bool {
    let mut fields = listed(fields).into_iter();
    fields.any(|(_, of)| match schema.get_definition(of) {
        Some(Definition::Enum { variants, .. }) => variants.is_empty(),
        _ => false,
    })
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
