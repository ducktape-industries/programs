//! A program's interface as one borsh schema: its op, query and reply, and what each op returns,
//! under the named fields of [`Interface`]. A founding packs it as the [`SECTION`] custom section,
//! and as [`CALLS_SECTION`] each program the code calls, by its role or else its name, with the
//! schema it was built against.
use std::collections::BTreeMap;
use std::marker::PhantomData;

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields, add_definition};

use crate::{AccountNumber, Program};

pub mod diff;
pub mod judge;

pub const SECTION: &str = "ducktape.schema";
pub const CALLS_SECTION: &str = "ducktape.calls";

pub type Calls = Vec<(Callee, Vec<u8>)>;

#[derive(Clone, Debug, PartialEq, Eq, borsh::BorshSerialize, borsh::BorshDeserialize)]
pub enum Callee {
    Program(String),
    Role(String),
}

#[derive(BorshSchema)]
pub struct Interface<O, Q, R, T> {
    pub op: O,
    pub query: Q,
    pub reply: R,
    pub returns: T,
    pub reads_for: AccountNumber,
}

#[derive(BorshSchema)]
pub struct Stateful<O, Q, R, T, S> {
    pub op: O,
    pub query: Q,
    pub reply: R,
    pub returns: T,
    pub tables: S,
    pub reads_for: AccountNumber,
}

// One op variant and the type its output is the borsh of, as `Tools::returns` lists them.
#[derive(Clone, Copy, Debug)]
pub struct Return {
    pub op: &'static str,
    pub of: fn(&mut BTreeMap<Declaration, Definition>) -> Declaration,
}

pub const fn returns<T: BorshSchema>(op: &'static str) -> Return {
    Return {
        op,
        of: declared::<T>,
    }
}

fn declared<T: BorshSchema>(definitions: &mut BTreeMap<Declaration, Definition>) -> Declaration {
    T::add_definitions_recursively(definitions);
    T::declaration()
}

#[derive(Clone, Copy)]
pub struct Table {
    pub name: &'static str,
    pub of: fn(&mut BTreeMap<Declaration, Definition>) -> Declaration,
}

pub const fn table<T: BorshSchema>(name: &'static str) -> Table {
    Table {
        name,
        of: declared::<T>,
    }
}

#[derive(BorshSchema)]
pub struct ReadsALongerRow<T>(pub T);

pub const fn longer_table<T: BorshSchema>(name: &'static str) -> Table {
    Table {
        name,
        of: declared::<ReadsALongerRow<T>>,
    }
}

// A struct with a field per op variant `P::tools()` says returns, of the type that op returns.
pub struct Returns<P>(PhantomData<P>);

impl<P: Program> BorshSchema for Returns<P>
where
    P::Op: BorshSchema,
{
    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        P::Op::add_definitions_recursively(definitions);
        let variants = variants(definitions, &P::Op::declaration());
        let mut fields: Vec<(String, Declaration)> = Vec::new();
        for Return { op, of } in P::tools().returns {
            let program = P::NAME;
            let named = variants.iter().any(|variant| variant == op);
            assert!(
                named,
                "{program} says what its op {op} returns, and its Op has no variant {op}"
            );
            let again = fields.iter().any(|(field, _)| field == op);
            assert!(!again, "{program} says what its op {op} returns twice");
            fields.push(((*op).to_owned(), of(definitions)));
        }
        let definition = Definition::Struct {
            fields: Fields::NamedFields(fields),
        };
        add_definition(Self::declaration(), definition, definitions);
    }

    fn declaration() -> Declaration {
        format!("Returns<{}>", P::Op::declaration())
    }
}

pub struct Tables<P>(PhantomData<P>);

impl<P: Program> BorshSchema for Tables<P> {
    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        let mut fields: Vec<(String, Declaration)> = Vec::new();
        for Table { name, of } in P::TABLES {
            let program = P::NAME;
            let again = fields.iter().any(|(field, _)| field == name);
            assert!(!again, "{program} declares its table {name} twice");
            fields.push(((*name).to_owned(), of(definitions)));
        }
        let definition = Definition::Struct {
            fields: Fields::NamedFields(fields),
        };
        add_definition(Self::declaration(), definition, definitions);
    }

    fn declaration() -> Declaration {
        format!("Tables<{}>", P::NAME)
    }
}

fn variants(definitions: &BTreeMap<Declaration, Definition>, op: &str) -> Vec<String> {
    match definitions.get(op) {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().map(|(_, name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    }
}

pub fn flushes<P: Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
{
    let program = P::NAME;
    let mut definitions = BTreeMap::new();
    P::Op::add_definitions_recursively(&mut definitions);
    let tags: Vec<(i64, String)> = match definitions.get(&P::Op::declaration()) {
        Some(Definition::Enum { variants, .. }) => variants
            .iter()
            .map(|(tag, name, _)| (*tag, name.clone()))
            .collect(),
        _ => Vec::new(),
    };
    P::FLUSHES
        .iter()
        .map(|op| {
            let tag = tags
                .iter()
                .find(|(_, name)| name == op)
                .map(|(tag, _)| *tag);
            let Some(tag) = tag else {
                panic!("{program} flushes its op {op}, and its Op has no variant {op}");
            };
            u8::try_from(tag).unwrap_or_else(|_| {
                panic!("{program} flushes its op {op}, whose tag {tag} is no byte")
            })
        })
        .collect()
}

pub fn interface<P: Program>() -> BorshSchemaContainer
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let keeps_no_tables = P::TABLES.is_empty();
    if keeps_no_tables {
        return BorshSchemaContainer::for_type::<Interface<P::Op, P::Query, P::Reply, Returns<P>>>(
        );
    }
    BorshSchemaContainer::for_type::<Stateful<P::Op, P::Query, P::Reply, Returns<P>, Tables<P>>>()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roots<'s> {
    pub op: &'s str,
    pub query: &'s str,
    pub reply: &'s str,
    // none in a schema packed before its interface named what ops return
    pub returns: Option<&'s str>,
    pub tables: Option<&'s str>,
    // whether the program reads a query one program asks for an account it runs
    pub reads_for: bool,
}

pub fn roots(schema: &BorshSchemaContainer) -> Option<Roots<'_>> {
    let Some(Definition::Struct {
        fields: Fields::NamedFields(fields),
    }) = schema.get_definition(schema.declaration())
    else {
        return None;
    };
    let field = |name: &str| {
        fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, declaration)| declaration.as_str())
    };
    Some(Roots {
        op: field("op")?,
        query: field("query")?,
        reply: field("reply")?,
        returns: field("returns"),
        tables: field("tables"),
        reads_for: field("reads_for").is_some(),
    })
}

// Each op variant `returns` (a schema's `Roots::returns`) names, with what it returns.
pub fn returned<'s>(
    schema: &'s BorshSchemaContainer,
    returns: &str,
) -> Option<Vec<(&'s str, &'s str)>> {
    match schema.get_definition(returns)? {
        Definition::Struct {
            fields: Fields::NamedFields(fields),
        } => Some(
            fields
                .iter()
                .map(|(op, declaration)| (op.as_str(), declaration.as_str()))
                .collect(),
        ),
        Definition::Struct {
            fields: Fields::Empty,
        } => Some(Vec::new()),
        _ => None,
    }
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

    mod near {
        #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
        pub enum Op {
            Schedule { height: u64 },
        }

        #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
        pub enum Reply {
            Done,
        }
    }

    mod far {
        #[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
        pub enum Reply {
            Done,
            Later { at: u64 },
        }
    }

    struct Asked;

    impl Program for Asked {
        const NAME: &'static str = "asked";
        type Op = Op;
        type Query = ();
        type Reply = near::Reply;

        fn query(_: &QueryCtx, (): ()) -> Result<near::Reply, Error> {
            Ok(near::Reply::Done)
        }
    }

    struct Narrower;

    impl Program for Narrower {
        const NAME: &'static str = "asked";
        type Op = near::Op;
        type Query = ();
        type Reply = near::Reply;

        fn query(_: &QueryCtx, (): ()) -> Result<near::Reply, Error> {
            Ok(near::Reply::Done)
        }
    }

    struct Wider;

    impl Program for Wider {
        const NAME: &'static str = "asked";
        type Op = Op;
        type Query = ();
        type Reply = far::Reply;

        fn query(_: &QueryCtx, (): ()) -> Result<far::Reply, Error> {
            Ok(far::Reply::Done)
        }
    }

    #[test]
    fn a_caller_meets_what_it_sends_unread_or_replies_it_cannot_read_and_nothing_else() {
        let asked = interface::<Asked>();
        assert_eq!(diff::called(&asked, &asked), Ok(Vec::new()));
        let narrower = interface::<Narrower>();
        let unread = diff::called(&asked, &narrower).unwrap();
        assert!(!unread.is_empty());
        assert!(
            unread
                .iter()
                .all(|found| found.change == diff::Change::Breaking)
        );
        assert_eq!(diff::called(&narrower, &asked), Ok(Vec::new()));
        let wider = interface::<Wider>();
        let replies = diff::called(&asked, &wider).unwrap();
        assert!(
            replies
                .iter()
                .any(|found| found.change == diff::Change::Appended)
        );
    }

    struct Quiet;

    impl Program for Quiet {
        const NAME: &'static str = "quiet";
        type Op = Op;
        type Query = ();
        type Reply = ();

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Misnamed;

    impl Program for Misnamed {
        const NAME: &'static str = "misnamed";
        type Op = Op;
        type Query = ();
        type Reply = ();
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
    #[should_panic(expected = "doubled declares its table count twice")]
    fn a_table_declared_twice_fails_the_interface() {
        interface::<Doubled>();
    }
}
