//! A trait inside one network: what a program does for the others there, asked by its name and
//! never by the program's. A crate under `crates/traits` states it, a program implements it
//! ([`implements!`](crate::implements)), and [`call`] and [`ask`] reach whichever program does.
use crate::asks;
use crate::crosspond::Version;
use crate::implements::Called;
use crate::{
    AccountNumber, Ctx, Error, ExecCtx, MessageId, ProgramId, QueryCtx, Reply as Wanted, code,
};
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::marker::PhantomData;

/// A trait, by its wire op: its name, its question and the answer, and each version the three were
/// written in, oldest first, by the sha256 of its record. One whose `IS_ROLE` holds is asked of the
/// program that fills the role of its name; any other of the program an address names. The queries of
/// one whose `FOR_ANYONE` holds reach its crate from a key on no account too, also on a network that
/// answers its own alone, so that crate itself judges whom each of them is answered.
pub trait Within: BorshSerialize + BorshDeserialize + BorshSchema + Debug {
    const NAME: &'static str;
    const IS_ROLE: bool = true;
    const FOR_ANYONE: bool = false;
    const VERSIONS: &'static [Version];
    type Query: BorshSerialize + BorshDeserialize + BorshSchema + Debug;
    type Reply: BorshSerialize + BorshDeserialize + BorshSchema;

    fn records() -> &'static [&'static [u8]];
}

/// The trait `W` as an [`Interface`](crate::Interface), for a view, which speaks it to whichever program
/// fills the role now, or to the one an address names.
pub struct ByTrait<W>(PhantomData<W>);

impl<W: Within> crate::Interface for ByTrait<W> {
    const NAME: &'static str = W::NAME;
    const ROLE: Option<&'static str> = match W::IS_ROLE {
        true => Some(W::NAME),
        false => None,
    };
    const TRAIT: Option<&'static str> = Some(W::NAME);
    type Op = W;
    type Query = W::Query;
    type Reply = W::Reply;
}

pub fn recorded<W: Within>() -> (String, Vec<Vec<u8>>) {
    let records = W::records().iter().map(|record| record.to_vec()).collect();
    (W::NAME.to_owned(), records)
}

/// The trait and each version of it that whoever links its crate knows (`program::asks!()`).
pub const fn asks<W: Within>() -> (&'static str, &'static [Version]) {
    (W::NAME, W::VERSIONS)
}

/// The same for whoever needs what its version `from`, counted from 1, brought: a program that speaks
/// earlier ones alone is none it can ask (`program::asks!(files: 2)`).
pub const fn asks_from<W: Within>(from: usize) -> (&'static str, &'static [Version]) {
    let (_, versions) = W::VERSIONS.split_at(from - 1);
    assert!(
        !versions.is_empty(),
        "the trait has no such version recorded"
    );
    (W::NAME, versions)
}

/// Makes `Op` the trait `$name`, with the `Query`, the `Reply` and the recorded versions of the crate
/// it stands in: `within!("transcripts")`, or `within!("resource", of_an_address)` for one that is
/// asked of the program an address names, and `within!("shareable", of_an_address, for_anyone)` for
/// one that whoever has no account asks too.
#[macro_export]
macro_rules! within {
    ($name:literal) => {
        $crate::within!($name, true, false);
    };
    ($name:literal, of_an_address) => {
        $crate::within!($name, false, false);
    };
    ($name:literal, of_an_address, for_anyone) => {
        $crate::within!($name, false, true);
    };
    ($name:literal, $is_role:literal, $for_anyone:literal) => {
        mod written {
            include!(concat!(env!("OUT_DIR"), "/versions.rs"));
        }

        pub const NAME: &str = $name;

        impl $crate::within::Within for Op {
            const NAME: &'static str = NAME;
            const IS_ROLE: bool = $is_role;
            const FOR_ANYONE: bool = $for_anyone;
            const VERSIONS: &'static [$crate::crosspond::Version] = written::VERSIONS;
            type Query = Query;
            type Reply = Reply;

            fn records() -> &'static [&'static [u8]] {
                written::RECORDS
            }
        }
    };
}

/// Makes the crate it stands in the trait of a role that is asked nothing: a program implements it to be the
/// one its network knows by that role, as whose pages a link leads to. `seat!("pages")` there, and
/// `implements!(Pages: pages_trait)` in the program. The role is the trait's, so it is a seat and no office,
/// and no person is asked before a page sends its program an op (`docs/roles.md`, "Offices and seats").
#[macro_export]
macro_rules! seat {
    ($name:literal) => {
        $crate::within!($name);

        #[derive(
            Clone,
            Debug,
            PartialEq,
            Eq,
            ::borsh::BorshSerialize,
            ::borsh::BorshDeserialize,
            ::borsh::BorshSchema,
        )]
        pub struct Op(pub $crate::within::Nothing);
        pub type Query = $crate::within::Nothing;
        pub type Reply = $crate::within::Nothing;

        pub fn take<P>(_: &$crate::ExecCtx, op: Op) -> ::core::result::Result<(), $crate::Error> {
            match op.0 {}
        }

        pub fn answer<P>(
            _: &$crate::QueryCtx,
            query: Query,
        ) -> ::core::result::Result<Reply, $crate::Error> {
            match query {}
        }
    };
}

/// What can be asked by the trait `W`: the trait, then each of its ops and queries, as
/// `files/query/Stat`. A program's interface names them, so that whoever judges an update sees what
/// the one that runs was built before.
pub fn methods<W: Within>() -> Vec<String> {
    let of = |kind: &str, names: Vec<String>| {
        let named = names.into_iter().map(|name| method(W::NAME, kind, &name));
        named.collect::<Vec<_>>()
    };
    let ops = of(asks::OP, variants::<W>());
    let queries = of(asks::QUERY, variants::<W::Query>());
    [vec![W::NAME.to_owned()], ops, queries].concat()
}

pub(crate) fn method(of: &str, kind: &str, name: &str) -> String {
    format!("{of}/{kind}/{name}")
}

fn variants<T: BorshSchema>() -> Vec<String> {
    let schema = BorshSchemaContainer::for_type::<T>();
    named_in(&schema, schema.declaration())
}

/// An op that is a struct around what a program may be told is told by the names of that.
fn named_in(schema: &BorshSchemaContainer, of: &Declaration) -> Vec<String> {
    match schema.get_definition(of) {
        Some(Definition::Enum { variants, .. }) => {
            variants.iter().map(|(_, name, _)| name.clone()).collect()
        }
        Some(Definition::Struct {
            fields: Fields::UnnamedFields(within),
        }) => within.iter().flat_map(|of| named_in(schema, of)).collect(),
        _ => Vec::new(),
    }
}

pub fn record<W: Within>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<(W, W::Query, W::Reply)>()
}

pub fn read<W: Within, T: BorshDeserialize>(called: &Called) -> Result<T, Error> {
    abi::decode(&called.asked).map_err(|fault| {
        Error::new(
            code::UNSUPPORTED,
            format!(
                "this program was built before what was asked of {}: {}",
                W::NAME,
                fault.sentence
            ),
        )
    })
}

/// The traits a program implements for its own network, by their crates, which compiles only for
/// a program with each one's trait: `const IMPLEMENTS: Option<Implements> =
/// Some(program::implements!(Chat: resource_trait));`.
#[macro_export]
macro_rules! implements {
    ($program:ty: $($within:ident),+ $(,)?) => {
        $crate::implements::Implements {
            traits: &[$((
                <$within::Op as $crate::within::Within>::NAME,
                <$within::Op as $crate::within::Within>::VERSIONS,
            )),+],
            roles: {
                fn roles() -> ::std::vec::Vec<&'static str> {
                    let traits = [$((
                        <$within::Op as $crate::within::Within>::NAME,
                        <$within::Op as $crate::within::Within>::IS_ROLE,
                    )),+];
                    (traits.into_iter())
                        .filter_map(|(name, is_role)| is_role.then_some(name))
                        .collect()
                }
                roles
            },
            for_anyone: {
                fn for_anyone() -> ::std::vec::Vec<&'static str> {
                    let traits = [$((
                        <$within::Op as $crate::within::Within>::NAME,
                        <$within::Op as $crate::within::Within>::FOR_ANYONE,
                    )),+];
                    (traits.into_iter())
                        .filter_map(|(name, for_anyone)| for_anyone.then_some(name))
                        .collect()
                }
                for_anyone
            },
            records: {
                fn records() -> $crate::crosspond::Records {
                    ::std::vec![$($crate::within::recorded::<$within::Op>()),+]
                }
                records
            },
            methods: {
                fn methods() -> ::std::vec::Vec<::std::string::String> {
                    [$($crate::within::methods::<$within::Op>()),+].concat()
                }
                methods
            },
            take: {
                fn take(
                    ctx: &$crate::Ctx,
                    called: &$crate::implements::Called,
                ) -> $crate::awaiting::Root {
                    use $crate::implements::Taken as _;
                    $(
                        if called.of == <$within::Op as $crate::within::Within>::NAME {
                            return match $crate::within::read::<$within::Op, $within::Op>(called) {
                                Ok(op) => $within::take::<$program>(ctx, op).root(),
                                Err(unread) => Err(unread).root(),
                            };
                        }
                    )+
                    Err(called.unasked()).root()
                }
                take
            },
            answer: {
                fn answer(
                    ctx: &$crate::QueryCtx,
                    called: &$crate::implements::Called,
                ) -> ::core::result::Result<::std::vec::Vec<u8>, $crate::Error> {
                    $(
                        if called.of == <$within::Op as $crate::within::Within>::NAME {
                            let query = $crate::within::read::<$within::Op, $within::Query>(called)?;
                            let reply = $within::answer::<$program>(ctx, query)?;
                            return Ok($crate::abi::encode(&reply));
                        }
                    )+
                    Err(called.unasked())
                }
                answer
            },
        }
    };
}

/// The question, and the answer, of a trait that has none, and the op of a program that takes none but by
/// the traits it implements: `type Query = Nothing;`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {}

impl BorshSerialize for Nothing {
    fn serialize<O: std::io::Write>(&self, _: &mut O) -> std::io::Result<()> {
        match *self {}
    }
}

impl BorshDeserialize for Nothing {
    fn deserialize_reader<R: std::io::Read>(_: &mut R) -> std::io::Result<Nothing> {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "nothing is asked this way",
        ))
    }
}

impl crate::tools::Described for Nothing {
    fn tools() -> Vec<crate::tools::Tool> {
        Vec::new()
    }
}

impl BorshSchema for Nothing {
    fn declaration() -> Declaration {
        "Nothing".to_owned()
    }

    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        let none = Definition::Enum {
            tag_width: 1,
            variants: Vec::new(),
        };
        definitions.insert(Self::declaration(), none);
    }
}

/// The program that fills the trait's role, or a refusal that says the network has none.
pub fn filler<W: Within>(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(W::NAME)?.clone())
}

/// The bytes that ask a program by a trait, which stand wherever its own op or query does: in
/// `ctx.emit`, in `ctx.call`, in what a scheduler is handed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed(Vec<u8>);

impl Sealed {
    pub fn of<W: Within>(asked: &impl BorshSerialize) -> Sealed {
        Sealed(Called::sealed(W::NAME, asked))
    }

    /// The bytes, for what takes a call as bytes: `ctx.call_raw` and its kin.
    pub fn bytes(self) -> Vec<u8> {
        self.0
    }
}

impl BorshSerialize for Sealed {
    fn serialize<O: std::io::Write>(&self, out: &mut O) -> std::io::Result<()> {
        out.write_all(&self.0)
    }
}

/// The program that fills the trait's role, if the network has one.
pub fn filled_by<W: Within>(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().roles.get(W::NAME).cloned()
}

pub fn call<W: Within>(ctx: &ExecCtx, op: &W) -> Result<MessageId, Error> {
    Ok(call_of(ctx, filler::<W>(ctx)?, op))
}

pub fn call_as<W: Within>(
    ctx: &ExecCtx,
    account: AccountNumber,
    op: &W,
) -> Result<MessageId, Error> {
    let asked = Sealed::of::<W>(op);
    Ok(ctx.emit_as(account, filler::<W>(ctx)?, &asked, Wanted::None))
}

pub fn call_of<W: Within>(ctx: &ExecCtx, program: ProgramId, op: &W) -> MessageId {
    ctx.emit(program, &Sealed::of::<W>(op), Wanted::None)
}

/// Asks a program and has its refusal come to the caller's own `reply`, where it undoes nothing the
/// caller lets stand.
pub fn wanted_of<W: Within>(ctx: &ExecCtx, program: ProgramId, op: &W) -> MessageId {
    ctx.emit(program, &Sealed::of::<W>(op), Wanted::Wanted)
}

/// Asks the role's program and waits for what it answers, however many blocks that takes.
pub async fn wait<W: Within>(ctx: &Ctx, op: &W) -> Result<Vec<u8>, Error> {
    let program = filler::<W>(ctx)?;
    ctx.call_raw(program, Sealed::of::<W>(op).bytes()).await
}

/// The same, sent as an account whose program calls.
pub async fn wait_as<W: Within>(
    ctx: &Ctx,
    account: AccountNumber,
    op: &W,
) -> Result<Vec<u8>, Error> {
    let program = filler::<W>(ctx)?;
    ctx.call_raw_as(account, program, Sealed::of::<W>(op).bytes())
        .await
}

/// Asks what no block may read: one validator answers it outside the block, so the caller checks
/// an answer that must be true against what the chain keeps.
pub async fn ask_outside<W: Within>(ctx: &Ctx, query: &W::Query) -> Result<W::Reply, Error> {
    let program = filler::<W>(ctx)?;
    let answer = ctx
        .query_outside_raw(program, Called::sealed(W::NAME, query))
        .await?;
    abi::decode(&answer).map_err(crate::kernel::error_from)
}

pub fn ask<W: Within>(ctx: &QueryCtx, query: &W::Query) -> Result<W::Reply, Error> {
    ask_of::<W>(ctx, filler::<W>(ctx)?, query)
}

/// The answer, or none where nobody fills the trait's role or whoever does is from before the question: for
/// what the caller does without there, as it says in `Program::ASKS_WHERE_KNOWN`.
pub fn ask_where_known<W: Within>(
    ctx: &QueryCtx,
    query: &W::Query,
) -> Result<Option<W::Reply>, Error> {
    let Some(program) = filled_by::<W>(ctx) else {
        return Ok(None);
    };
    let from_before = [code::UNSUPPORTED, code::INVALID_INPUT];
    match ask_of::<W>(ctx, program, query) {
        Err(refused) if from_before.contains(&refused.code.as_str()) => Ok(None),
        answer => answer.map(Some),
    }
}

pub fn ask_of<W: Within>(
    ctx: &QueryCtx,
    program: ProgramId,
    query: &W::Query,
) -> Result<W::Reply, Error> {
    let answer = ctx.query_raw(program, Called::sealed(W::NAME, query))?;
    abi::decode(&answer).map_err(crate::kernel::error_from)
}

/// The same of a program that may know nothing of the trait: none where it was built with no answer to it.
pub fn asked_of<W: Within>(
    ctx: &QueryCtx,
    program: ProgramId,
    query: &W::Query,
) -> Result<Option<W::Reply>, Error> {
    let answers_none = [
        code::UNKNOWN_PROGRAM,
        code::UNSUPPORTED,
        code::INVALID_INPUT,
    ];
    match ask_of::<W>(ctx, program, query) {
        Ok(reply) => Ok(Some(reply)),
        Err(refusal) if answers_none.contains(&refusal.code.as_str()) => Ok(None),
        Err(refusal) => Err(refusal),
    }
}
