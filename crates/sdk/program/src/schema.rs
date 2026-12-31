//! A program's interface as its [`Program`] impl declares it, in the schema any reader of its code
//! reads (`abi::section::schema`), with the SDK's own mark that `program::query` opens a query asked
//! for an account ([`crate::reads_for`]); the tables it says it keeps, the traits it implements, and
//! the programs it calls.
use std::collections::BTreeMap;

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

pub use abi::section::schema::*;

use crate::implements::{BY_TRAIT, FOR_ANYONE, answers_anyone};
use crate::tools::{Tool, Tools};
use crate::within::Within;
use crate::{AccountNumber, Program, features, requires};

pub mod diff;
pub mod judge;
pub mod part;

const READS_FOR: &str = "reads_for";
const WALKS: &str = "walks";

pub const WALKED: &str = "moves/";

const TAKES_BY_TRAIT: &str = "ByTrait";
const TRAITS: &str = "TraitsByName";
const TRAIT_TAG_WIDTH: u8 = 8;

pub const fn table_at<T: BorshSchema>(prefix: &'static [u8]) -> Table {
    match core::str::from_utf8(prefix) {
        Ok(name) => table::<T>(name),
        Err(_) => panic!("a table's name is text"),
    }
}

// What `Program::TABLES` holds until the program says which tables it keeps.
pub const UNSAID: &[Table] = &[table::<()>("")];

pub fn said(tables: &[Table]) -> bool {
    !tables.iter().any(|table| table.name.is_empty())
}

// The tables a program keeps and those a library keeps in it, as one list: `N` is how many there are.
pub const fn joined<const N: usize>(lists: &[&[Table]]) -> [Table; N] {
    let mut all = [table::<()>(""); N];
    let (mut at, mut list) = (0, 0);
    while list < lists.len() {
        let mut row = 0;
        while row < lists[list].len() {
            all[at] = lists[list][row];
            at += 1;
            row += 1;
        }
        list += 1;
    }
    assert!(at == N, "N is how many tables the lists hold together");
    all
}

// The first key of `written` in no table of `tables`. The rows the node reads (`abi::live`) are the
// kernel's own tables, which no program names.
pub fn undeclared<'k>(
    tables: &[Table],
    mut written: impl Iterator<Item = &'k [u8]>,
) -> Option<&'k [u8]> {
    let of_the_kernel = |key: &[u8]| {
        [abi::live::TABLE, abi::live::NODES]
            .iter()
            .any(|table| key.starts_with(format!("{table}/").as_bytes()))
    };
    let declared = |key: &[u8]| {
        tables
            .iter()
            .any(|table| key.starts_with(table.name.as_bytes()))
    };
    written.find(|key| !of_the_kernel(key) && !declared(key))
}

pub struct Called {
    name: &'static str,
    callee: Callee,
    by_role: bool,
    schema: Vec<u8>,
}

// A program as a caller built against its contract `C` speaks to it.
pub fn called<C: crate::Interface>() -> Called
where
    C::Op: BorshSchema,
    C::Query: BorshSchema,
    C::Reply: BorshSchema,
{
    let schema = contract::<C>();
    let callee = match C::ROLE {
        Some(role) => Callee::Role(role.to_owned()),
        None => Callee::Program(C::NAME.to_owned()),
    };
    Called {
        name: C::NAME,
        callee,
        by_role: C::BY_ROLE,
        schema: borsh::to_vec(&schema).expect("borsh encodes an in-memory value"),
    }
}

/// The interface a caller built against the contract `C` knows, a role's features in it.
pub fn contract<C: crate::Interface>() -> BorshSchemaContainer
where
    C::Op: BorshSchema,
    C::Query: BorshSchema,
    C::Reply: BorshSchema,
{
    let mut schema = marked::<C::Op, C::Query, C::Reply>(C::NAME, C::RETURNS, &[]);
    features::say(&mut schema, C::ROLE.unwrap_or(C::NAME), C::OPTIONAL);
    schema
}

/// The role a caller by the trait `W` reaches its program at; none for a trait asked of an address.
pub fn asked<W: Within>() -> Option<&'static str> {
    W::IS_ROLE.then_some(W::NAME)
}

// What `calls!()` answers for `P` over every contract it links: its own, which must tell its callers
// the interface `P` answers, and those of the programs it calls; and over every trait it links, each
// at the role a program that implements it fills. A role `P` fills itself is none it calls: it links
// that role's crate for what it answers.
pub fn calls<P: Program>(linked: Vec<Called>, asked: Vec<Option<&'static str>>) -> Option<Calls>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let program = P::NAME;
    let answered = marked::<P::Op, P::Query, P::Reply>(program, P::tools().returns, &[]);
    let answered = borsh::to_vec(&answered).expect("borsh encodes an in-memory value");
    let (own, others): (Vec<_>, Vec<_>) = linked
        .into_iter()
        .partition(|called| called.name == program);
    assert!(
        own.iter().all(|own| own.schema == answered),
        "{program}'s contract says another Op, Query, Reply or RETURNS than {program} answers"
    );
    let fills = requires::fills::<P>();
    let is_its_own = |called: &Called| {
        let by_its_contract = own.iter().any(|own| own.callee == called.callee);
        let of_a_role =
            matches!(&called.callee, Callee::Role(role) if fills.contains(&role.as_str()));
        called.by_role && (by_its_contract || of_a_role)
    };
    let others: Vec<Called> = (others.into_iter())
        .filter(|called| !is_its_own(called))
        .collect();
    let own = P::IMPLEMENTS.map(|implements| (implements.roles)());
    let own = own.unwrap_or_default();
    let by_trait = asked
        .into_iter()
        .flatten()
        .filter(|role| !own.contains(role) && !P::ASKS_WHERE_KNOWN.contains(role));
    let named = |called: Called| (called.callee, called.schema);
    let by_trait = by_trait.map(|role| (Callee::Role(role.to_owned()), asking(role, &[role])));
    Some(others.into_iter().map(named).chain(by_trait).collect())
}

// The ops, the queries or the replies of a program whose own a caller does not know.
struct Unknown<const OF: char>;

impl<const OF: char> BorshSchema for Unknown<OF> {
    fn declaration() -> Declaration {
        format!("Unknown<{OF}>")
    }

    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        let none_known = Definition::Enum {
            tag_width: 1,
            variants: Vec::new(),
        };
        definitions.insert(Self::declaration(), none_known);
    }
}

/// The interface of whichever program implements the trait `name`, as a caller knows it that asks
/// `methods` of it. A program's calls name the trait alone, since it handles what the one that runs
/// was built before; a view's name each op and query it sends.
pub fn asking(name: &str, methods: &[impl AsRef<str>]) -> Vec<u8> {
    let schema = marked::<Unknown<'o'>, Unknown<'q'>, Unknown<'r'>>(name, &[], &[]);
    let schema = taking(schema, methods);
    borsh::to_vec(&schema).expect("borsh encodes an in-memory value")
}

/// `schema` with the op a program takes a call by a trait as, which names `traits`, each with what can
/// be asked by it ([`within::methods`](crate::within::methods)). It opens with the byte such a call
/// does, so whoever compares two interfaces sees what is asked of a program that does not implement it
/// as an op sent that is never read.
fn taking(mut schema: BorshSchemaContainer, traits: &[impl AsRef<str>]) -> BorshSchemaContainer {
    if traits.is_empty() {
        return schema;
    }
    let mut unit = BTreeMap::new();
    <()>::add_definitions_recursively(&mut unit);
    for (declaration, definition) in unit {
        schema.insert_definition(declaration, definition);
    }
    let named = |name: &str| (trait_tag(name), name.to_owned(), <()>::declaration());
    let traits = Definition::Enum {
        tag_width: TRAIT_TAG_WIDTH,
        variants: (traits.iter()).map(|name| named(name.as_ref())).collect(),
    };
    schema.insert_definition(TRAITS.to_owned(), traits);
    let by_trait = (
        i64::from(BY_TRAIT[0]),
        TAKES_BY_TRAIT.to_owned(),
        TRAITS.to_owned(),
    );
    let op = roots(&schema).map(|roots| roots.op.to_owned());
    let op = op.unwrap_or_default();
    match schema.get_mut_definition(&op) {
        Some(Definition::Enum { variants, .. }) => variants.push(by_trait),
        _ => panic!("a program that implements a trait has an enum for its Op"),
    }
    schema
}

// Each program names its own traits, so a trait's tag comes from its name and not from its place.
fn trait_tag(name: &str) -> i64 {
    let fnv = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325, fnv);
    i64::from_ne_bytes((hash >> 1).to_ne_bytes())
}

/// Whether a variant of a program's `Op` stands for the calls it takes by a trait, which are no op of
/// its own.
pub fn is_by_trait((tag, name, _): &(i64, String, Declaration)) -> bool {
    *tag == i64::from(BY_TRAIT[0]) && name == TAKES_BY_TRAIT
}

/// Whether `schema` tells only that a trait is asked, by a caller that knows nothing else of whoever
/// implements it.
pub fn asks_by_trait_alone(schema: &BorshSchemaContainer) -> bool {
    let op = roots(schema).and_then(|roots| schema.get_definition(roots.op));
    match op {
        Some(Definition::Enum { variants, .. }) => {
            !variants.is_empty() && variants.iter().all(is_by_trait)
        }
        _ => false,
    }
}

/// Each trait `schema` takes calls by, and what of it.
pub fn taken_by_trait(schema: &BorshSchemaContainer) -> Vec<String> {
    match schema.get_definition(TRAITS) {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().map(|(_, name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    }
}

// `schema` as a contract tells it, which knows nothing of the traits its program implements.
fn without_traits(schema: &BorshSchemaContainer) -> BorshSchemaContainer {
    let mut schema = schema.clone();
    let op = roots(&schema).map(|roots| roots.op.to_owned());
    if let Some(Definition::Enum { variants, .. }) =
        schema.get_mut_definition(&op.unwrap_or_default())
    {
        variants.retain(|variant| !is_by_trait(variant));
    }
    schema
}

fn implemented<P: Program>() -> Vec<String> {
    P::IMPLEMENTS.map_or_else(Vec::new, |implements| (implements.methods)())
}

/// What `P` tells of its ops and queries, and of the op its [`interface`] takes a call by a trait as.
pub fn tools<P: Program>() -> Tools {
    let mut tools = P::tools();
    if !tools.is_empty() && !implemented::<P>().is_empty() {
        tools.ops.push(Tool {
            variant: TAKES_BY_TRAIT,
            description: "What another program asks of this one by a trait it implements, each named here.",
            example: None,
            reply: "",
            deprecated: Some(
                "Not written by hand: a program sends it through the trait's own functions.",
            ),
        });
    }
    tools
}

/// What a program lets anyone ask, also on a network that answers its own accounts and computers
/// alone: its queries by name, and the rows a node proves by their whole key. A trait it implements
/// that is `for_anyone` is asked so too, with no line here.
#[derive(Clone, Debug, Default)]
pub struct Anyone {
    pub queries: &'static [&'static str],
    pub rows: Vec<Vec<u8>>,
}

pub fn flushes<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
{
    tags_named::<P, P::Op>("Op", P::FLUSHES)
}

pub fn anyone<P: Program>() -> Vec<u8>
where
    P::Query: BorshSchema,
{
    let Anyone { queries, rows } = P::anyone();
    let by_trait = answers_anyone::<P>().then_some(FOR_ANYONE[0]);
    let declared = abi::section::anyone::Anyone {
        queries: tags_named::<P, P::Query>("Query", queries)
            .into_iter()
            .chain(by_trait)
            .collect(),
        rows: rows.into_iter().collect(),
    };
    match declared == abi::section::anyone::Anyone::default() {
        true => Vec::new(),
        false => abi::encode(&declared),
    }
}

fn tags_named<P: Program, T: BorshSchema>(kind: &str, named: &[&str]) -> Vec<u8> {
    let program = P::NAME;
    let mut definitions = BTreeMap::new();
    T::add_definitions_recursively(&mut definitions);
    let variants: Vec<(i64, String)> = match definitions.get(&T::declaration()) {
        Some(Definition::Enum { variants, .. }) => variants
            .iter()
            .map(|(tag, name, _)| (*tag, name.clone()))
            .collect(),
        _ => Vec::new(),
    };
    named
        .iter()
        .map(|named| {
            let tag = variants
                .iter()
                .find(|(_, name)| name == named)
                .map(|(tag, _)| *tag);
            let Some(tag) = tag else {
                panic!("{program} names {named}, and its {kind} has no variant {named}");
            };
            u8::try_from(tag)
                .unwrap_or_else(|_| panic!("{program}'s {kind} {named} has a tag {tag}, no byte"))
        })
        .collect()
}

pub fn interface<P: Program>() -> BorshSchemaContainer
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let program = P::NAME;
    assert!(
        said(P::TABLES),
        "{program} does not say which tables it keeps: name each in its TABLES, or &[] for none"
    );
    let schema = marked::<P::Op, P::Query, P::Reply>(program, P::tools().returns, P::TABLES);
    let mut schema = taking(schema, &implemented::<P>());
    features::leave_out(&mut schema, program, P::LEAVES_OUT);
    match P::WALKS.is_empty() {
        true => schema,
        false => walking(schema, program, P::WALKS),
    }
}

pub fn walking(
    mut schema: BorshSchemaContainer,
    program: &str,
    walks: &[&str],
) -> BorshSchemaContainer {
    let walked = listed(&mut schema, format!("Walks<{program}>"), walks);
    root_fields(&mut schema).push((WALKS.to_owned(), walked));
    schema
}

/// The declaration `of`, which only lists `names`: a struct with a field of nothing for each.
pub(crate) fn listed(
    schema: &mut BorshSchemaContainer,
    of: Declaration,
    names: &[impl AsRef<str>],
) -> Declaration {
    let mut unit = BTreeMap::new();
    <()>::add_definitions_recursively(&mut unit);
    for (declaration, definition) in unit {
        schema.insert_definition(declaration, definition);
    }
    let named = |name: &str| (name.to_owned(), <()>::declaration());
    let names = names.iter().map(|name| named(name.as_ref()));
    let fields = Fields::NamedFields(names.collect());
    schema.insert_definition(of.clone(), Definition::Struct { fields });
    of
}

pub fn walks(schema: &dyn Types) -> Option<Vec<String>> {
    let root = schema.declaration();
    let of_the_root = fields_of(schema, root)?;
    if let Some((_, walks)) = of_the_root.iter().find(|(field, _)| field == WALKS) {
        let named = fields_of(schema, walks)?;
        return Some(named.iter().map(|(walk, _)| walk.clone()).collect());
    }
    let Some(tables) = roots(schema)?.tables else {
        let had_to_say_its_tables = reads_for(schema);
        return had_to_say_its_tables.then(Vec::new);
    };
    let keeps_a_place = returned(schema, tables)?
        .iter()
        .any(|(table, _)| *table == WALKED);
    (!keeps_a_place).then(Vec::new)
}

/// Whether the program says that it keeps a table of this name. One that doesn't say which it keeps
/// says so of none.
pub fn keeps(schema: &dyn Types, name: &str) -> bool {
    let tables = roots(schema).and_then(|of| returned(schema, of.tables?));
    tables.is_some_and(|tables| tables.iter().any(|(table, _)| *table == name))
}

/// The tags the query named `name` and the reply of that name open with, none where the interface
/// lacks either.
pub fn tags(schema: &dyn Types, name: &str) -> Option<(u8, u8)> {
    let of = roots(schema)?;
    let tag = |side: &str| {
        let Some(Definition::Enum { variants, .. }) = schema.get_definition(side) else {
            return None;
        };
        let (tag, ..) = variants.iter().find(|(_, variant, _)| variant == name)?;
        u8::try_from(*tag).ok()
    };
    Some((tag(of.query)?, tag(of.reply)?))
}

pub(crate) fn fields_of<'s>(
    schema: &'s dyn Types,
    of: &str,
) -> Option<&'s [(String, Declaration)]> {
    match schema.get_definition(of) {
        Some(Definition::Struct {
            fields: Fields::NamedFields(fields),
        }) => Some(fields),
        _ => None,
    }
}

pub(crate) fn root_fields(schema: &mut BorshSchemaContainer) -> &mut Vec<(String, Declaration)> {
    let root = schema.declaration().clone();
    let Some(Definition::Struct {
        fields: Fields::NamedFields(fields),
    }) = schema.get_mut_definition(&root)
    else {
        unreachable!("an interface's root is a struct of named fields")
    };
    fields
}

fn marked<O, Q, R>(program: &str, returning: &[Return], tables: &[Table]) -> BorshSchemaContainer
where
    O: BorshSchema,
    Q: BorshSchema,
    R: BorshSchema,
{
    let mut schema = abi::section::schema::interface::<O, Q, R>(program, returning, tables);
    root_fields(&mut schema).push((READS_FOR.to_owned(), AccountNumber::declaration()));
    let mut account = BTreeMap::new();
    AccountNumber::add_definitions_recursively(&mut account);
    for (declaration, definition) in account {
        schema.insert_definition(declaration, definition);
    }
    schema
}

pub fn reads_for(schema: &dyn Types) -> bool {
    let of_the_root = fields_of(schema, schema.declaration());
    of_the_root.is_some_and(|fields| fields.iter().any(|(field, _)| field == READS_FOR))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
    enum Op {
        Schedule { height: u64 },
        Cancel { entry: u64 },
    }

    use super::*;
    use crate::tools::Tools;
    use crate::{Error, QueryCtx};

    struct Timer;

    impl Program for Timer {
        const NAME: &'static str = "timer";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[];
        fn tools() -> Tools {
            Tools {
                returns: const { &[returns::<u64>("Schedule")] },
                ..Tools::default()
            }
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Flushing;

    impl Program for Flushing {
        const NAME: &'static str = "flushing";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const FLUSHES: &'static [&'static str] = &["Cancel"];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Misflushed;

    impl Program for Misflushed {
        const NAME: &'static str = "misflushed";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const FLUSHES: &'static [&'static str] = &["Cancle"];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn the_ops_a_program_flushes_are_their_tags_and_a_flush_of_no_variant_fails() {
        let mut definitions = BTreeMap::new();
        Op::add_definitions_recursively(&mut definitions);
        let Some(Definition::Enum { variants, .. }) = definitions.get(&Op::declaration()) else {
            panic!("the scheduler's op is an enum");
        };
        let cancel = variants
            .iter()
            .find(|(_, name, _)| name == "Cancel")
            .map(|(tag, _, _)| *tag as u8);
        assert_eq!(
            flushes::<Flushing>(),
            cancel.into_iter().collect::<Vec<_>>()
        );
        assert!(flushes::<Timer>().is_empty());
        assert!(std::panic::catch_unwind(flushes::<Misflushed>).is_err());
    }

    #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
    enum Asks {
        Entries,
        Entry { id: u64 },
    }

    struct AnswersAnyone;

    impl Program for AnswersAnyone {
        const NAME: &'static str = "answers-anyone";
        type Op = Op;
        type Query = Asks;
        type Reply = ();

        fn anyone() -> Anyone {
            Anyone {
                queries: &["Entry"],
                rows: vec![b"halos".to_vec()],
            }
        }

        fn query(_: &QueryCtx, _: Asks) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Misanswers;

    impl Program for Misanswers {
        const NAME: &'static str = "misanswers";
        type Op = Op;
        type Query = Asks;
        type Reply = ();

        fn anyone() -> Anyone {
            Anyone {
                queries: &["Entyr"],
                rows: Vec::new(),
            }
        }

        fn query(_: &QueryCtx, _: Asks) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn what_a_program_answers_anyone_is_its_queries_tags_and_its_rows_and_a_query_of_no_name_fails()
    {
        let declared = abi::section::anyone::Anyone {
            queries: [1].into(),
            rows: [b"halos".to_vec()].into(),
        };
        assert_eq!(anyone::<AnswersAnyone>(), abi::encode(&declared));
        assert!(anyone::<Timer>().is_empty());
        assert!(std::panic::catch_unwind(anyone::<Misanswers>).is_err());
    }

    mod near {
        #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
        pub enum Reply {
            Done,
        }
    }

    struct Asked;

    impl Program for Asked {
        const NAME: &'static str = "asked";
        type Op = Op;
        type Query = ();
        type Reply = near::Reply;
        const TABLES: &'static [Table] = &[];

        fn query(_: &QueryCtx, (): ()) -> Result<near::Reply, Error> {
            Ok(near::Reply::Done)
        }
    }

    #[test]
    fn an_interface_marks_that_its_program_opens_a_query_for_an_account() {
        let marked = interface::<Asked>();
        assert!(reads_for(&marked));
        assert_eq!(marked.validate(), Ok(()));
        let plain = abi::section::schema::interface::<Op, (), near::Reply>("asked", &[], &[]);
        assert!(!reads_for(&plain));
    }

    struct Quiet;

    impl Program for Quiet {
        const NAME: &'static str = "quiet";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Says<const RETURNS: bool>;

    impl<const RETURNS: bool> crate::Interface for Says<RETURNS> {
        const NAME: &'static str = "timer";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const RETURNS: &'static [Return] = match RETURNS {
            true => const { &[returns::<u64>("Schedule")] },
            false => &[],
        };
    }

    struct Clock;

    impl crate::Interface for Clock {
        const NAME: &'static str = "clock";
        const ROLE: Option<&'static str> = Some("scheduler");
        type Op = Op;
        type Query = ();
        type Reply = ();
    }

    #[test]
    fn a_program_calls_the_contracts_it_links_but_its_own_by_role_or_else_name() {
        let named: Vec<Callee> =
            calls::<Quiet>(vec![called::<Says<true>>(), called::<Clock>()], vec![])
                .unwrap()
                .into_iter()
                .map(|(callee, _)| callee)
                .collect();
        let program = Callee::Program("timer".to_owned());
        assert_eq!(named, [program, Callee::Role("scheduler".to_owned())]);
        assert_eq!(
            calls::<Timer>(vec![called::<Says<true>>()], vec![]),
            Some(vec![])
        );
    }

    const fn implementing(
        traits: crate::implements::Traits,
        methods: fn() -> Vec<String>,
    ) -> crate::implements::Implements {
        crate::implements::Implements {
            traits,
            roles: || vec!["bells"],
            for_anyone: Vec::new,
            records: Vec::new,
            methods,
            take: |_, called| Box::pin(std::future::ready(Err(called.unasked()))),
            answer: |_, called| Err(called.unasked()),
        }
    }

    const BELLS: (&str, &[crate::crosspond::Version]) = ("bells", &[[1; 32]]);
    const DOORS: (&str, &[crate::crosspond::Version]) = ("doors", &[[2; 32]]);

    #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
    enum Rings {
        Ring,
        Mute,
    }

    #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
    enum RingsAndStops {
        Ring,
        Mute,
        Stop,
    }

    struct Bell<const TRAITS: usize, O>(std::marker::PhantomData<O>);

    impl<const TRAITS: usize, O> Program for Bell<TRAITS, O>
    where
        O: borsh::BorshSerialize + borsh::BorshDeserialize + BorshSchema + std::fmt::Debug,
    {
        const NAME: &'static str = "bell";
        type Op = O;
        type Query = near::Reply;
        type Reply = near::Reply;
        const TABLES: &'static [Table] = &[];
        const IMPLEMENTS: Option<crate::implements::Implements> = match TRAITS {
            0 => None,
            1 => Some(implementing(&[BELLS], || vec!["bells".to_owned()])),
            2 => Some(implementing(&[DOORS, BELLS], || {
                vec!["doors".to_owned(), "bells".to_owned()]
            })),
            _ => Some(implementing(&[DOORS], || vec!["doors".to_owned()])),
        };

        fn query(_: &QueryCtx, _: near::Reply) -> Result<near::Reply, Error> {
            Ok(near::Reply::Done)
        }
    }

    fn found<Was: Program, Is: Program>() -> Vec<diff::Change>
    where
        Was::Op: BorshSchema,
        Was::Query: BorshSchema,
        Was::Reply: BorshSchema,
        Is::Op: BorshSchema,
        Is::Query: BorshSchema,
        Is::Reply: BorshSchema,
    {
        let found = diff::differences(&interface::<Was>(), &interface::<Is>()).unwrap();
        found.into_iter().map(|found| found.change).collect()
    }

    #[test]
    fn an_asker_by_a_trait_is_met_only_by_a_program_that_implements_it() {
        fn runs<P: Program>() -> judge::Runs
        where
            P::Op: BorshSchema,
            P::Query: BorshSchema,
            P::Reply: BorshSchema,
        {
            let interface = borsh::to_vec(&interface::<P>()).unwrap();
            judge::Runs::of("bell", Ok(Some(interface)), Ok(None))
        }
        let calls = calls::<Quiet>(vec![], vec![Some("bells"), None]).unwrap();
        let [(callee, asks)] = calls.as_slice() else {
            panic!("one trait is a role's: {calls:?}");
        };
        assert_eq!(*callee, Callee::Role("bells".to_owned()));
        assert!(asks_by_trait_alone(&borsh::from_slice(asks).unwrap()));
        assert!(!asks_by_trait_alone(&interface::<Bell<1, Rings>>()));
        let asks = judge::BuiltAgainst::read(asks);
        let unmet = |runs| match judge::meets("bell", &asks, Some(&runs)) {
            Some(judge::Unmet::Older(_)) => true,
            Some(other) => panic!("the asked program comes first: {other:?}"),
            None => false,
        };
        assert!(unmet(runs::<Bell<0, Rings>>()));
        assert!(unmet(runs::<Bell<3, Rings>>()));
        assert!(!unmet(runs::<Bell<1, Rings>>()));
        assert!(!unmet(runs::<Bell<2, Rings>>()));
        assert!(!unmet(runs::<Bell<1, crate::within::Nothing>>()));
        let own = super::calls::<Bell<1, Rings>>(vec![], vec![Some("bells")]);
        assert_eq!(own, Some(vec![]), "a program asks nobody else for its own");
    }

    struct Asker<const WHERE_KNOWN: bool>;

    impl<const WHERE_KNOWN: bool> Program for Asker<WHERE_KNOWN> {
        const NAME: &'static str = "asker";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[];
        const ASKS: crate::implements::Traits = &[BELLS, DOORS];
        const ASKS_WHERE_KNOWN: &'static [&'static str] = match WHERE_KNOWN {
            true => &["bells"],
            false => &[],
        };

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn a_program_that_asks_a_trait_only_where_it_is_known_is_held_to_nobody_by_it() {
        fn held_to<P: Program>() -> (Vec<Callee>, Vec<String>)
        where
            P::Op: BorshSchema,
            P::Query: BorshSchema,
            P::Reply: BorshSchema,
        {
            let calls = calls::<P>(vec![], vec![Some("bells"), Some("doors")]).unwrap();
            let asks = crate::requires::of::<P>().asks;
            (
                calls.into_iter().map(|(callee, _)| callee).collect(),
                asks.into_iter().map(|asked| asked.of).collect(),
            )
        }
        let role = |name: &str| Callee::Role(name.to_owned());
        let both = (
            vec![role("bells"), role("doors")],
            vec!["bells".to_owned(), "doors".to_owned()],
        );
        assert_eq!(held_to::<Asker<false>>(), both);
        let doors = (vec![role("doors")], vec!["doors".to_owned()]);
        assert_eq!(held_to::<Asker<true>>(), doors);
    }

    #[test]
    fn the_op_taken_by_trait_leaves_the_tags_after_the_last_op_free() {
        use diff::Change;
        assert_eq!(interface::<Bell<2, Rings>>().validate(), Ok(()));
        assert_eq!(
            found::<Bell<0, Rings>, Bell<1, Rings>>(),
            [Change::Appended]
        );
        assert_eq!(
            found::<Bell<1, Rings>, Bell<2, RingsAndStops>>(),
            [Change::Appended, Change::Appended]
        );
        assert_eq!(
            found::<Bell<1, RingsAndStops>, Bell<1, Rings>>(),
            [Change::Breaking]
        );
        assert_eq!(
            found::<Bell<2, Rings>, Bell<1, Rings>>(),
            [Change::Breaking]
        );
    }

    #[test]
    #[should_panic(expected = "timer's contract says another Op, Query, Reply or RETURNS")]
    fn a_contract_that_leaves_out_what_an_op_returns_is_refused_by_its_own_program() {
        calls::<Timer>(vec![called::<Says<false>>()], Vec::new());
    }

    struct Misnamed;

    impl Program for Misnamed {
        const NAME: &'static str = "misnamed";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[];
        fn tools() -> Tools {
            Tools {
                returns: const { &[returns::<u64>("Shedule")] },
                ..Tools::default()
            }
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Twice;

    impl Program for Twice {
        const NAME: &'static str = "twice";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[];
        fn tools() -> Tools {
            Tools {
                returns: const { &[returns::<u64>("Cancel"), returns::<()>("Cancel")] },
                ..Tools::default()
            }
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Keeper;

    impl Program for Keeper {
        const NAME: &'static str = "keeper";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[table::<u64>("count"), table::<Op>("op/")];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Doubled;

    impl Program for Doubled {
        const NAME: &'static str = "doubled";
        type Op = Op;
        type Query = ();
        type Reply = ();
        const TABLES: &'static [Table] = &[table::<u64>("count"), table::<u32>("count")];

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn the_interface_names_what_each_declared_op_returns_and_no_other() {
        let schema = interface::<Timer>();
        schema.validate().unwrap();
        let named = roots(&schema).unwrap();
        assert_eq!(
            (named.op, named.query, named.reply, named.returns),
            ("Op", "()", "()", Some("Returns<Op>"))
        );
        assert_eq!(
            returned(&schema, "Returns<Op>"),
            Some(vec![("Schedule", "u64")])
        );

        let quiet = interface::<Quiet>();
        quiet.validate().unwrap();
        let returns = roots(&quiet).unwrap().returns.unwrap();
        assert_eq!(returned(&quiet, returns), Some(Vec::new()));
    }

    #[test]
    #[should_panic(
        expected = "misnamed says what its op Shedule returns, and its Op has no variant Shedule"
    )]
    fn a_return_for_no_variant_of_the_op_fails_the_interface() {
        interface::<Misnamed>();
    }

    #[test]
    #[should_panic(expected = "twice says what its op Cancel returns twice")]
    fn a_return_said_twice_fails_the_interface() {
        interface::<Twice>();
    }

    #[test]
    fn a_program_that_keeps_tables_names_each_ones_row_type_under_tables() {
        let schema = interface::<Keeper>();
        schema.validate().unwrap();
        let tables = roots(&schema).unwrap().tables.unwrap();
        assert_eq!(
            returned(&schema, tables),
            Some(vec![("count", "u64"), ("op/", "Op")])
        );
        assert_eq!(roots(&interface::<Timer>()).unwrap().tables, None);
    }

    #[test]
    fn code_that_says_it_keeps_no_table_makes_no_walk_and_older_code_cannot_tell() {
        assert_eq!(walks(&interface::<Timer>()), Some(Vec::new()));
        let from_before = abi::section::schema::interface::<Op, (), ()>("timer", &[], &[]);
        assert_eq!(walks(&from_before), None);
    }

    struct Unsaid;

    impl Program for Unsaid {
        const NAME: &'static str = "unsaid";
        type Op = Op;
        type Query = ();
        type Reply = ();

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    #[should_panic(expected = "unsaid does not say which tables it keeps")]
    fn a_program_silent_on_its_tables_has_no_interface() {
        interface::<Unsaid>();
    }

    #[test]
    fn a_key_outside_every_declared_table_is_undeclared() {
        let written: [&[u8]; 2] = [b"count", b"cuont"];
        assert_eq!(
            undeclared(Keeper::TABLES, written.into_iter()),
            Some(&b"cuont"[..])
        );
        assert_eq!(undeclared(Keeper::TABLES, [&b"op/7"[..]].into_iter()), None);
        assert_eq!(
            undeclared(&[], [&b"op/7"[..]].into_iter()),
            Some(&b"op/7"[..])
        );
    }

    #[test]
    fn the_rows_the_node_reads_are_the_kernels_tables() {
        let grant = abi::live::key("lobby", Some(7));
        let nodes = abi::live::nodes_key("lobby", 7);
        let read = [grant.as_slice(), nodes.as_slice()];
        assert_eq!(undeclared(&[], read.into_iter()), None);
        assert!(undeclared(&[], [&b"lively"[..]].into_iter()).is_some());
    }

    #[test]
    fn a_librarys_tables_join_the_programs_own() {
        const KEPT: &[Table] = &[table::<u64>("queue/count")];
        const ALL: &[Table] =
            &joined::<{ Keeper::TABLES.len() + KEPT.len() }>(&[Keeper::TABLES, KEPT]);
        let names: Vec<&str> = ALL.iter().map(|table| table.name).collect();
        let own = Keeper::TABLES.iter().map(|table| table.name);
        assert_eq!(names, own.chain(["queue/count"]).collect::<Vec<_>>());
    }

    #[test]
    #[should_panic(expected = "doubled declares its table count twice")]
    fn a_table_declared_twice_fails_the_interface() {
        interface::<Doubled>();
    }
}
