//! What a program is ([`Program`]): its name, the three borsh types it
//! speaks and what it does with each; the questions a caller asks it
//! ([`Ask`]); the plain functions that decode an invocation and answer it; and [`export!`](crate::export), which only points the two
//! wasm exports at them.

use std::fmt::Debug;

use abi::hook::Record;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::implements::{Called, Implements, Traits};
use crate::{
    Cause, Error, ExecCtx, Feature, LeftOut, MessageId, Need, Outcome, QueryCtx, Resource, Upgrade,
    code, features,
};

/// A program: its name on the node, the types it speaks and what it does
/// with each op and query. A read-only program names `()` as its `Op`. The
/// bounds are borsh on both sides: a program's own request rides a method
/// with no second encoding around it. Whatever speaks to the program names
/// it by its contract's [`Interface`] (`Query<chat_contract::Contract>`,
/// `Submit<forge_contract::Contract>`), and the method encodes that `NAME`
/// as the target.
pub trait Program {
    /// The id the program runs under: the target a view's method names.
    const NAME: &'static str;
    type Op: BorshSerialize + BorshDeserialize + Debug;
    type Query: BorshSerialize + BorshDeserialize + Debug;
    type Reply: BorshSerialize + BorshDeserialize;

    // The name its code says it is founded and published under. `None` for one code that runs under
    // several names and reads in `Env::program` which one it is asked as: a founding's catalog then says
    // which names those are (`runs`).
    const RUNS_AS: Option<&'static str> = Some(Self::NAME);

    // Every table the program keeps (store's `Map::table`), `&[]` for one that keeps none: an
    // interface is written only of a program that says.
    const TABLES: &'static [crate::schema::Table] = crate::schema::UNSAID;

    // The walks its upgrades make over older rows (`moves::names`), so that the code that comes after
    // it knows which ones a network that ran this code was sent through.
    const WALKS: &'static [&'static str] = &[];

    // What the program calls, `program::calls!()`: each program its manifest links the contract
    // crate of. Its parts are written only of a program that says.
    fn calls() -> Option<crate::schema::Calls> {
        None
    }

    // The traits it asks other programs by, `program::asks!()`: each its manifest links the crate
    // of, with the versions it knows. `calls!()` does not compile where one is linked and none said.
    const ASKS: Traits = &[];

    // Those of them it asks only where they are known (`within::ask_where_known`), by name: it does as well
    // where the role's program is from before the trait, so no update of either waits for the other's.
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[];

    const ENDS: &'static str = "";

    // Its tables of owned rows (store's `Map::owned`), each with what a person calls them.
    const OWNS: &'static [crate::owns::Owns] = &[];

    const FLUSHES: &'static [&'static str] = &[];

    fn anyone() -> crate::schema::Anyone {
        crate::schema::Anyone::default()
    }

    const CROSSPOND: Option<crate::crosspond::Entry> = None;

    // The traits it implements for the programs of its own network, `program::implements!(..)`.
    const IMPLEMENTS: Option<Implements> = None;

    const ON_A_COMPUTER: Option<crate::requires::OnAComputer> = None;

    const DELIVERS: bool = false;

    const REQUIRES: crate::requires::Requires = crate::requires::Requires::NONE;

    const FILLS: &'static [&'static str] = &[];

    // What it leaves out of the roles it fills: `LeftOut::of::<identity_role::Contract>("invites")`.
    const LEAVES_OUT: &'static [LeftOut] = &[];

    // The programs that do since this code what the program did itself before. An update from older
    // code lands after them, and brings each that does not run, with no params, held as this one is.
    const SPLIT_OFF: &'static [&'static str] = &[];

    // The programs whose newer code lands before this one where an update brings both, since what this
    // code expects of them shows in no interface.
    const LANDS_AFTER: &'static [&'static str] = &[];

    const TOOL_FILES: crate::tools::ToolFiles = &[];

    const ANSWERS: Option<crate::answers::Answers<Self::Query, Self::Reply>> = None;

    fn tools() -> crate::tools::Tools {
        crate::tools::Tools::default()
    }

    fn init(_ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn execute(_ctx: &ExecCtx, _op: Self::Op) -> Result<(), Error> {
        Err(Error::new(code::UNSUPPORTED, "this program executes no op"))
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        match outcome {
            Outcome::Applied { .. } => Ok(()),
            Outcome::Rejected(refusal) => Err(refusal.clone()),
        }
    }

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error>;

    fn access(_ctx: &QueryCtx, _op: &Self::Op) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }

    // What a call by a trait it implements needs, as `access` says it of the op that does the same.
    fn access_by_trait(_ctx: &QueryCtx, _called: &Called) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }

    fn resource(_ctx: &QueryCtx, _key: &str) -> Result<Resource, Error> {
        Ok(Resource::default())
    }

    fn hook(_ctx: &ExecCtx, _record: Record) -> Result<(), Error> {
        Err(Error::new(code::UNSUPPORTED, "this program is no hook"))
    }

    fn hooks(ctx: &ExecCtx, records: Vec<Record>) -> Result<(), Error> {
        records
            .into_iter()
            .try_for_each(|record| Self::hook(ctx, record))
    }

    fn session(_ctx: &ExecCtx, _call: abi::session::Call) -> Result<(), Error> {
        Err(Error::new(
            code::UNSUPPORTED,
            "this program runs no session",
        ))
    }

    fn renamed(_ctx: &ExecCtx, _from: &str, _to: &str) -> Result<(), Error> {
        Ok(())
    }

    fn upgraded(_upgrade: Upgrade) -> Result<(), Error> {
        Ok(())
    }

    fn carrier(_ctx: &ExecCtx, _act: abi::carrier::Act) -> Result<(), Error> {
        Err(Error::new(
            code::UNSUPPORTED,
            "this program takes no carrier act",
        ))
    }

    fn carrier_access(_ctx: &QueryCtx, _act: &abi::carrier::Act) -> Result<Vec<Need>, Error> {
        Err(Error::new(
            code::UNSUPPORTED,
            "this program takes no carrier act",
        ))
    }

    fn read(_ctx: &QueryCtx, _read: abi::carrier::Read) -> Result<abi::carrier::Answer, Error> {
        Err(Error::new(
            code::UNSUPPORTED,
            "this program answers no carrier read",
        ))
    }

    fn kernel(_ctx: &ExecCtx, ask: abi::kernel::Ask) -> Result<(), Error> {
        Err(kernel_unasked(&ask))
    }

    fn kernel_read(_ctx: &QueryCtx, read: abi::kernel::Read) -> Result<Vec<u8>, Error> {
        Err(kernel_unasked(&read))
    }

    fn answer(ctx: &QueryCtx, query: Self::Query) -> Result<Vec<u8>, Error> {
        Ok(abi::encode(&Self::query(ctx, query)?))
    }
}

/// One question to a program, as its own type: the program it asks, the
/// reply that answers it, and how it rides the wire (`into` the program's
/// `Query`, so its bytes are the enum's). A caller asks it and gets that
/// reply, typed, with no arm for the others.
///
/// `#[derive(Ask)]` on a program's `Query` writes them: `#[ask(Contract)]`
/// on the enum, and on each variant the reply that answers it,
/// `#[ask(Reply::List(PageResponse<Row>))]` (or a reply's named fields,
/// `#[ask(Reply::Thread { root: Option<Row>, replies: PageResponse<Row> })]`,
/// answered as their tuple, where a field named `height` is the block the
/// answer was read at). One answered in bytes that are no reply says
/// `bytes`, one answered as the query a field carries says `as field`, and
/// neither is asked alone. Each other variant becomes a type of the same
/// name and fields in a `pub mod ask` beside
/// the enum (`identity_contract::ask::List { page }`). A field type that shares a
/// variant's name is written by its full path (`crate::Profile`).
pub trait Ask: Into<<Self::Program as Interface>::Query> {
    type Program: Interface;
    type Reply;
    /// The query by its name and the replies that answer it, as the program's `ANSWERS` routes it.
    const ROUTE: &'static str;
    /// The answer, out of the program's reply; `None` when it answers
    /// another question.
    fn answer(reply: <Self::Program as Interface>::Reply) -> Option<Self::Reply>;
    /// Whether two answers say the same: the block each was read at is no part
    /// of what it says.
    fn says_the_same(before: &Self::Reply, now: &Self::Reply) -> bool;
}

/// One op of a trait or of a role, as its own type: `#[derive(Act)]` on its `Op`, with `#[act(Asked)]`
/// as [`Ask`] has it, writes `act::Commit` for its variant `Commit`. The type names the op, so the code
/// of a view that sends it says which one it is ([`asks`](crate::asks)). A view that holds a role's op
/// and not its type sends it as the `Op`, and its code then says that it may send any.
pub trait Act: Into<<Self::Program as Interface>::Op> {
    type Program: Interface;
    const NAME: &'static str;
}

/// What a caller speaks to a program: its name and the borsh types of its
/// ops, queries and replies. Every [`Program`] is one; a program's contract
/// crate declares its own, so callers ask it without linking the program.
pub trait Interface {
    const NAME: &'static str;
    type Op: BorshSerialize + BorshDeserialize + Debug;
    type Query: BorshSerialize + BorshDeserialize + Debug;
    type Reply: BorshSerialize + BorshDeserialize;
    // The role a caller reaches it by; `None` for a program called by its name. A call to a role that no
    // program fills is judged against no code, and holds back only code that needs the role
    // (`schema::judge::stops`).
    const ROLE: Option<&'static str> = None;
    // Whether it is asked of whichever program fills `ROLE`, and not of a program called `NAME`: so of a
    // role's own crate (`crates/roles`), whose `NAME` is the crate's.
    const BY_ROLE: bool = false;
    // The trait this speaks, for whichever program implements it ([`within::ByTrait`]); `None` for a
    // program's own ops and queries.
    const TRAIT: Option<&'static str> = None;
    // What its ops return, as the program's own `Tools::returns`.
    const RETURNS: &'static [crate::schema::Return] = &[];
    // Which replies answer each of its queries, as their `#[ask]`s say it: `Query::ANSWERS.routes`.
    const ROUTES: &'static [u8] = &[];
    // Of a role: what a program that fills it may leave out. It has all else that the role is asked.
    const OPTIONAL: &'static [Feature] = &[];
}

impl<P: Program> Interface for P {
    const NAME: &'static str = <P as Program>::NAME;
    type Op = <P as Program>::Op;
    type Query = <P as Program>::Query;
    type Reply = <P as Program>::Reply;
    const ROUTES: &'static [u8] = crate::answers::routes::<P>();
}

pub fn slug(id: &str) -> String {
    id.replace('/', "-")
}

/// What a frame may hold besides an op of the program: the answer to a message it sent, or what another
/// network sent to a protocol role it fills. None is an op, which `execute` and `awaiting::start` each
/// run their own way.
pub(crate) fn replied_or_delivered<M: Program>(
    ctx: &ExecCtx,
    payload: &[u8],
) -> Option<Result<(), Error>> {
    let env = ctx.env();
    if let Cause::Reply { id, outcome } = &env.cause {
        return Some(M::reply(ctx, id, outcome));
    }
    let (entry, from) = M::CROSSPOND.zip(env.delivery())?;
    Some((entry.run)(ctx, from, payload))
}

pub fn execute<M: Program>(ctx: &ExecCtx, payload: &[u8]) -> Result<(), Error> {
    if let Some(done) = replied_or_delivered::<M>(ctx, payload) {
        return done;
    }
    let env = ctx.env();
    if let Some(called) = Called::read(payload) {
        return crate::awaiting::at_once::<M>(ctx, &called);
    }
    match features::op::<M>(&env.program, payload) {
        Ok(op) => run::<M>(ctx, op),
        Err(error) => match crate::system::ask(&env, payload)? {
            Some(ask) => M::kernel(ctx, ask),
            None => Err(error),
        },
    }
}

#[cfg(target_arch = "wasm32")]
fn run<M: Program>(ctx: &ExecCtx, op: M::Op) -> Result<(), Error> {
    M::execute(ctx, op)
}

#[cfg(not(target_arch = "wasm32"))]
fn run<M: Program>(ctx: &ExecCtx, op: M::Op) -> Result<(), Error> {
    let named = crate::ends::variant(&op);
    M::execute(ctx, op)?;
    crate::ends::hold::<M>(&named, ctx.frame());
    crate::owns::hold::<M>(ctx.frame());
    Ok(())
}

pub fn hook<M: Program>(ctx: &ExecCtx, record: Record) -> Result<(), Error> {
    ctx.env().kernel()?;
    M::hook(ctx, record)
}

pub fn hooks<M: Program>(ctx: &ExecCtx, records: Vec<Record>) -> Result<(), Error> {
    ctx.env().kernel()?;
    M::hooks(ctx, records)
}

pub fn query<M: Program>(ctx: &QueryCtx, request: &[u8]) -> Result<(), Error> {
    ctx.respond(answered::<M>(ctx, request)?);
    Ok(())
}

pub(crate) fn answered<M: Program>(ctx: &QueryCtx, request: &[u8]) -> Result<Vec<u8>, Error> {
    let env = ctx.env();
    let asked_for = crate::reading::opened(&env, request)?;
    if let Some((account, _)) = &asked_for {
        ctx.frame().read_for(*account);
    }
    let asked = asked_for.as_ref().map_or(request, |(_, asked)| asked);
    if let Some(answered) = crate::implements::answered::<M>(ctx, asked) {
        return answered;
    }
    let query = features::query::<M>(&env.program, asked)?;
    let said = M::ANSWERS.and_then(|answers| (answers.said)(&query));
    match said {
        Some(said) => Ok(abi::encode(&said.hold(M::query(ctx, query)?)?)),
        None => M::answer(ctx, query),
    }
}

pub fn access<M: Program>(ctx: &QueryCtx, payload: &[u8]) -> Result<(), Error> {
    let judged_by_its_entry = M::CROSSPOND.is_some() && ctx.env().delivery().is_some();
    if judged_by_its_entry {
        ctx.respond(abi::encode(&Vec::<Need>::new()));
        return Ok(());
    }
    if let Some(called) = Called::read(payload) {
        ctx.respond(abi::encode(&M::access_by_trait(ctx, &called)?));
        return Ok(());
    }
    let op = features::op::<M>(&ctx.env().program, payload)?;
    ctx.respond(abi::encode(&M::access(ctx, &op)?));
    Ok(())
}

pub fn resource<M: Program>(ctx: &QueryCtx, key: &str) -> Result<(), Error> {
    ctx.respond(abi::encode(&M::resource(ctx, key)?));
    Ok(())
}

pub fn carried<M: Program>(ctx: &QueryCtx, read: abi::carrier::Read) -> Result<(), Error> {
    ctx.respond(abi::encode(&M::read(ctx, read)?));
    Ok(())
}

pub fn kernel_answered<M: Program>(ctx: &QueryCtx, read: abi::kernel::Read) -> Result<(), Error> {
    ctx.respond(M::kernel_read(ctx, read)?);
    Ok(())
}

pub fn kernel_unasked(asked: &impl Debug) -> Error {
    Error::new(
        code::UNSUPPORTED,
        format!("this program answers no kernel ask {asked:?}"),
    )
}

pub fn carrier_unasked(asked: &impl Debug) -> Error {
    Error::new(
        code::UNSUPPORTED,
        format!("this program answers no carrier entry {asked:?}"),
    )
}

pub fn carried_access<M: Program>(ctx: &QueryCtx, act: &abi::carrier::Act) -> Result<(), Error> {
    ctx.respond(abi::encode(&M::carrier_access(ctx, act)?));
    Ok(())
}

/// The two wasm exports' bodies, over the host's calling convention: the
/// host writes an [`Invocation`](abi::Invocation) into memory `alloc` gave
/// it, and `call` answers a [`ProgramReply`](abi::ProgramReply) as `ptr << 32 | len`.
#[cfg(target_arch = "wasm32")]
pub mod exports {
    use abi::{Invocation, ProgramCall, ProgramReply, Refusal, reason};

    use super::{
        Program, access, carried, carried_access, execute, hook, hooks, kernel_answered, query,
        resource,
    };
    use crate::{ExecCtx, QueryCtx, Upgrade};

    pub fn alloc(len: u32) -> u32 {
        let mut buffer = Vec::<u8>::with_capacity(len as usize);
        let ptr = buffer.as_mut_ptr();
        core::mem::forget(buffer);
        ptr as u32
    }

    pub fn call<M: Program>(ptr: u32, len: u32) -> u64 {
        let request = unsafe { Vec::from_raw_parts(ptr as *mut u8, len as usize, len as usize) };
        let reply = match abi::decode::<Invocation>(&request) {
            Ok(invocation) => dispatch::<M>(invocation),
            Err(fault) => Err(Refusal::new(reason::PROTOCOL, fault.sentence)),
        };
        leak(abi::encode(&reply))
    }

    fn dispatch<M: Program>(Invocation { env, call }: Invocation) -> ProgramReply {
        let env = env.into();
        let reply = match call {
            ProgramCall::Init(params) => M::init(&ExecCtx::new(env), &params),
            ProgramCall::Execute(payload) => execute::<M>(&ExecCtx::new(env), &payload),
            ProgramCall::Query(request) => query::<M>(&QueryCtx::new(env), &request),
            ProgramCall::Access(payload) => access::<M>(&QueryCtx::new(env), &payload),
            ProgramCall::Resource(key) => resource::<M>(&QueryCtx::new(env), &key),
            ProgramCall::Hook(record) => hook::<M>(&ExecCtx::new(env), record),
            ProgramCall::Hooks(records) => hooks::<M>(&ExecCtx::new(env), records),
            ProgramCall::Session(call) => M::session(&ExecCtx::new(env), call),
            ProgramCall::Renamed { from, to } => M::renamed(&ExecCtx::new(env), &from, &to),
            ProgramCall::Upgraded { from } => M::upgraded(Upgrade::new(ExecCtx::new(env), from)),
            ProgramCall::Carrier(act) => M::carrier(&ExecCtx::new(env), act),
            ProgramCall::Read(read) => carried::<M>(&QueryCtx::new(env), read),
            ProgramCall::CarrierAccess(act) => carried_access::<M>(&QueryCtx::new(env), &act),
            ProgramCall::Kernel(ask) => M::kernel(&ExecCtx::new(env), ask),
            ProgramCall::KernelRead(read) => kernel_answered::<M>(&QueryCtx::new(env), read),
            ProgramCall::Resume { .. } => Err(crate::Error::new(
                crate::code::UNSUPPORTED,
                "this program awaits nothing",
            )),
            other => Err(super::kernel_unasked(&other)),
        };
        reply.map_err(crate::kernel::refusal_from)
    }

    pub(crate) fn leak(bytes: Vec<u8>) -> u64 {
        let len = bytes.len() as u64;
        let ptr = bytes.as_ptr() as u64;
        core::mem::forget(bytes);
        (ptr << 32) | len
    }
}

/// The program's two wasm exports, `alloc` and `call`, forwarding to
/// `exports::alloc` (wasm32 only) and `exports::call::<$program>`, where
/// the decoding, the error mapping and the response encoding live.
/// `program::export!(Counter);` expands to:
///
/// ```ignore
/// #[cfg(target_arch = "wasm32")]
/// #[unsafe(no_mangle)]
/// pub extern "C" fn alloc(len: u32) -> u32 {
///     program::exports::alloc(len)
/// }
///
/// #[cfg(target_arch = "wasm32")]
/// #[unsafe(no_mangle)]
/// pub extern "C" fn call(ptr: u32, len: u32) -> u64 {
///     program::exports::call::<Counter>(ptr, len)
/// }
/// ```
///
/// The exports are global symbols, so a wasm crate has one `export!`: it is
/// the one line of a program's `<name>-program` crate, which nothing links,
/// and the program crate founding and tests link holds none.
///
/// A program that is `Awaiting` does not compile here: its ops would reach `Program::execute`, which it
/// leaves out, and each be refused. `export_awaiting!` exports it.
#[macro_export]
macro_rules! export {
    ($program:ty) => {
        const _: fn() = || {
            trait TakesExportAwaiting<Of> {
                fn holds() {}
            }
            impl<P: ?Sized> TakesExportAwaiting<()> for P {}
            impl<P: $crate::Awaiting> TakesExportAwaiting<u8> for P {}
            let _ = <$program as TakesExportAwaiting<_>>::holds;
        };

        $crate::export_answers!($program);
        $crate::export_ends!($program);
        $crate::export_owns!($program);

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn alloc(len: u32) -> u32 {
            $crate::exports::alloc(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn call(ptr: u32, len: u32) -> u64 {
            $crate::exports::call::<$program>(ptr, len)
        }

        #[cfg(target_arch = "wasm32")]
        const _: () = {
            #[unsafe(no_mangle)]
            pub extern "C" fn hooks() {}

            #[unsafe(no_mangle)]
            pub extern "C" fn renamed() {}

            #[unsafe(no_mangle)]
            pub extern "C" fn upgraded() {}
        };
    };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{MockHost, code};

    #[test]
    fn a_slug_writes_the_owners_slash_as_a_dash() {
        assert_eq!(
            slug("ducktape-industries/forge"),
            "ducktape-industries-forge"
        );
        assert_eq!(slug("forge"), "forge");
        assert_eq!(slug("a-b/c"), slug("a/b-c"));
    }

    struct Asker;

    impl Program for Asker {
        const NAME: &'static str = "asker";
        type Op = u64;
        type Query = ();
        type Reply = ();

        fn execute(_: &ExecCtx, _: u64) -> Result<(), Error> {
            Err(Error::new(code::WRONG_STATE, "a reply is not an op"))
        }

        fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
            ctx.put("reply", &(id, outcome));
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn a_reply_runs_reply_with_its_id_and_outcome_not_the_op() {
        let id = MessageId {
            program: "asker".into(),
            seq: 3,
        };
        let outcome = Outcome::Rejected(Error::new(code::NOT_FOUND, "no such thing"));
        let env = crate::Env {
            cause: Cause::Reply {
                id: id.clone(),
                outcome: outcome.clone(),
            },
            ..MockHost::env("asker").from_program("target", Some(7))
        };
        let host = MockHost::default();
        execute::<Asker>(&host.exec(env.clone()), &[]).unwrap();
        let kept: Option<(MessageId, Outcome)> = host.query(env.clone()).record("reply").unwrap();
        assert_eq!(kept, Some((id.clone(), outcome.clone())));
        let Outcome::Rejected(refusal) = &outcome else {
            unreachable!()
        };
        assert_eq!(
            Silent::reply(&host.exec(env), &id, &outcome),
            Err(refusal.clone())
        );
    }

    struct Raw;
    impl Program for Raw {
        const NAME: &'static str = "raw";
        type Op = ();
        type Query = ();
        type Reply = u64;

        fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<u64, Error> {
            Ok(7)
        }

        fn answer(_: &QueryCtx, (): ()) -> Result<Vec<u8>, Error> {
            Ok(b"git's own bytes".to_vec())
        }
    }

    #[test]
    fn a_query_is_answered_by_answer_not_by_querys_reply_as_borsh() {
        let host = MockHost::default();
        let request = abi::encode(&());
        query::<Raw>(&host.query(MockHost::env("raw")), &request).unwrap();
        assert_eq!(host.take_response(), b"git's own bytes");
        query::<Silent>(&host.query(MockHost::env("silent")), &request).unwrap();
        assert_eq!(host.take_response(), abi::encode(&()));
    }

    struct Tap;
    impl Program for Tap {
        const NAME: &'static str = "tap";
        type Op = ();
        type Query = ();
        type Reply = ();

        fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn hook(ctx: &ExecCtx, record: Record) -> Result<(), Error> {
            ctx.put("told", &record);
            Ok(())
        }
    }

    #[test]
    fn only_the_kernel_calls_a_hook_and_a_program_is_none_unless_it_says() {
        let record = Record {
            height: 4,
            position: 1,
            signer: vec![1; 32],
            account: Some(1),
            target: "chat".into(),
            applied: true,
        };
        let host = MockHost::default();
        for env in [
            MockHost::env("tap"),
            MockHost::env("tap").from_program("chat", Some(8)),
        ] {
            let refused = host.refused(|| hook::<Tap>(&host.exec(env), record.clone()));
            assert_eq!(refused.code, code::UNAUTHORIZED);
        }
        hook::<Tap>(&host.exec(MockHost::env("tap").root()), record.clone()).unwrap();
        let told: Option<Record> = host.query(MockHost::env("tap")).record("told").unwrap();
        assert_eq!(told, Some(record.clone()));
        let silent =
            host.refused(|| hook::<Silent>(&host.exec(MockHost::env("silent").root()), record));
        assert_eq!(silent.code, code::UNSUPPORTED);
    }

    #[test]
    fn the_marker_the_exports_write_is_the_name_the_kernel_reads() {
        assert_eq!(abi::hook::BATCH_EXPORT, "hooks");
    }

    #[test]
    fn a_batch_is_told_a_record_at_a_time_in_order_and_only_by_the_kernel() {
        let record = |position| Record {
            height: 4,
            position,
            signer: vec![1; 32],
            account: Some(1),
            target: "chat".into(),
            applied: true,
        };
        let host = MockHost::default();
        let refused =
            host.refused(|| hooks::<Tap>(&host.exec(MockHost::env("tap")), vec![record(0)]));
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let root = MockHost::env("tap").root();
        hooks::<Tap>(&host.exec(root), vec![record(0), record(1)]).unwrap();
        let told: Option<Record> = host.query(MockHost::env("tap")).record("told").unwrap();
        assert_eq!(told, Some(record(1)));
        let silent = MockHost::env("silent").root();
        let refused = host.refused(|| hooks::<Silent>(&host.exec(silent), vec![record(0)]));
        assert_eq!(refused.code, code::UNSUPPORTED);
    }

    struct Silent;
    impl Program for Silent {
        const NAME: &'static str = "silent";
        type Op = ();
        type Query = ();
        type Reply = ();

        fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }
    }
}
