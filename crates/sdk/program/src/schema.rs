//! A program's interface as its [`Program`] impl declares it, in the schema any reader of its code
//! reads (`abi::section::schema`), with the SDK's own mark that `program::query` opens a query asked
//! for an account ([`crate::reads_for`]); the tables it says it keeps, and the programs it calls.
use std::collections::BTreeMap;

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};

pub use abi::section::schema::*;

use crate::{AccountNumber, Program};

pub mod diff;
pub mod judge;

const READS_FOR: &str = "reads_for";
const WALKS: &str = "walks";

pub const WALKED: &str = "moves/";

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
    schema: Vec<u8>,
}

// A program as a caller built against its contract `C` speaks to it.
pub fn called<C: crate::Interface>() -> Called
where
    C::Op: BorshSchema,
    C::Query: BorshSchema,
    C::Reply: BorshSchema,
{
    let schema = marked::<C::Op, C::Query, C::Reply>(C::NAME, C::RETURNS, &[]);
    let callee = match C::ROLE {
        Some(role) => Callee::Role(role.to_owned()),
        None => Callee::Program(C::NAME.to_owned()),
    };
    Called {
        name: C::NAME,
        callee,
        schema: borsh::to_vec(&schema).expect("borsh encodes an in-memory value"),
    }
}

// What `calls!()` answers for `P` over every contract it links: its own, which must tell its callers
// the interface `P` answers, and those of the programs it calls.
pub fn calls<P: Program>(linked: Vec<Called>) -> Option<Calls>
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
    let named = |called: Called| (called.callee, called.schema);
    Some(others.into_iter().map(named).collect())
}

/// What a program lets anyone ask, also on a network that answers its own accounts and computers
/// alone: its queries by name, and the rows a node proves by their whole key.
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
    let declared = abi::section::anyone::Anyone {
        queries: tags_named::<P, P::Query>("Query", queries)
            .into_iter()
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
    let mut unit = BTreeMap::new();
    <()>::add_definitions_recursively(&mut unit);
    for (declaration, definition) in unit {
        schema.insert_definition(declaration, definition);
    }
    let named = |walk: &&str| ((*walk).to_owned(), <()>::declaration());
    let walked = format!("Walks<{program}>");
    let walks = Definition::Struct {
        fields: Fields::NamedFields(walks.iter().map(named).collect()),
    };
    schema.insert_definition(walked.clone(), walks);
    root_fields(&mut schema).push((WALKS.to_owned(), walked));
    schema
}

pub fn walks(schema: &BorshSchemaContainer) -> Option<Vec<String>> {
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

/// The tags the query named `name` and the reply of that name open with, none where the interface
/// lacks either.
pub fn tags(schema: &BorshSchemaContainer, name: &str) -> Option<(u8, u8)> {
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

fn fields_of<'s>(
    schema: &'s BorshSchemaContainer,
    of: &str,
) -> Option<&'s [(String, Declaration)]> {
    match schema.get_definition(of) {
        Some(Definition::Struct {
            fields: Fields::NamedFields(fields),
        }) => Some(fields),
        _ => None,
    }
}

fn root_fields(schema: &mut BorshSchemaContainer) -> &mut Vec<(String, Declaration)> {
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

pub fn reads_for(schema: &BorshSchemaContainer) -> bool {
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
        let named: Vec<Callee> = calls::<Quiet>(vec![called::<Says<true>>(), called::<Clock>()])
            .unwrap()
            .into_iter()
            .map(|(callee, _)| callee)
            .collect();
        let program = Callee::Program("timer".to_owned());
        assert_eq!(named, [program, Callee::Role("scheduler".to_owned())]);
        assert_eq!(calls::<Timer>(vec![called::<Says<true>>()]), Some(vec![]));
    }

    #[test]
    #[should_panic(expected = "timer's contract says another Op, Query, Reply or RETURNS")]
    fn a_contract_that_leaves_out_what_an_op_returns_is_refused_by_its_own_program() {
        calls::<Timer>(vec![called::<Says<false>>()]);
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
