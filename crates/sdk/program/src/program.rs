//! What a program is ([`Program`]): its name, the three borsh types it
//! speaks and what it does with each; the questions a caller asks it
//! ([`Ask`], [`Reads`]); the plain functions that decode an invocation and
//! answer it; and [`export!`](crate::export), which only points the two
//! wasm exports at them.

use std::fmt::Debug;

use abi::hook::Record;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{Cause, Error, ExecCtx, MessageId, Need, Outcome, QueryCtx, Resource, code, decoded};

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

    const TABLES: &'static [crate::schema::Table] = &[];

    const FLUSHES: &'static [&'static str] = &[];

    const CROSSPOND: Option<crate::crosspond::Entry> = None;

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
/// on the enum, and on each variant a caller asks alone the reply that
/// answers it, `#[ask(Reply::List(PageResponse<Row>))]` (or a reply's
/// named fields, `#[ask(Reply::Thread { root: Option<Row>, replies:
/// PageResponse<Row> })]`, answered as their tuple). Each such variant
/// becomes a type of the same name and fields in a `pub mod ask` beside
/// the enum (`identity_contract::ask::List { page }`). A field type that shares a
/// variant's name is written by its full path (`crate::Profile`).
pub trait Ask: Into<<Self::Program as Interface>::Query> {
    type Program: Interface;
    type Reply;
    /// The answer, out of the program's reply; `None` when it answers
    /// another question.
    fn answer(reply: <Self::Program as Interface>::Reply) -> Option<Self::Reply>;
}

/// What a caller speaks to a program: its name and the borsh types of its
/// ops, queries and replies. Every [`Program`] is one; a program's contract
/// crate declares its own, so callers ask it without linking the program.
pub trait Interface {
    const NAME: &'static str;
    type Op: BorshSerialize + BorshDeserialize + Debug;
    type Query: BorshSerialize + BorshDeserialize + Debug;
    type Reply: BorshSerialize + BorshDeserialize;
}

impl<P: Program> Interface for P {
    const NAME: &'static str = <P as Program>::NAME;
    type Op = <P as Program>::Op;
    type Query = <P as Program>::Query;
    type Reply = <P as Program>::Reply;
}

/// Which tables a query reads, so a follower re-reads it only when a block
/// wrote to one of them: a view asks a block's change whether it touches
/// the query (`change.touches::<P, _>(&query)`, `P` the program whose
/// block it is) and never maps keys to queries itself.
///
/// `#[derive(Ask)]` writes it from `#[reads(TABLE, ..)]` on each variant:
/// the `Map`/`Set`/`Item` consts the program answers that question from
/// (`#[reads(MESSAGES, REACTIONS)]`), each asked `owns(&key)`. A question
/// answered partly from another program's tables names them in a second
/// attribute, that program's contract first (`#[reads(chat_contract::Contract:
/// chat_contract::tables::ANSWERED, chat_contract::tables::MESSAGES)]`), so a follower of
/// that program's blocks re-reads the question too. One answered by a
/// program that one of its fields names, known only when it is asked (a
/// hook), says `#[reads_every_block_of(resource.program)]`: every block of
/// that program touches it. The program states it,
/// since only the program knows what it reads. A variant with no `#[reads]`
/// is touched by every block of every program a follower asks about, which
/// is what a follower did before, so a program adopts this one query at a
/// time. A variant with ask types ([`Ask`]) gives them the same answer.
pub trait Reads {
    /// Whether a block of `program` (its [`Program::NAME`]) that wrote
    /// `keys` can have changed this query's answer.
    fn touched_by(&self, program: &str, keys: &[Vec<u8>]) -> bool;

    /// The prefixes of the keys of `program` that can touch this query; `None` when any key can.
    fn read_under(&self, program: &str) -> Option<Vec<Vec<u8>>>;
}

pub const fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_') {
            return false;
        }
        i += 1;
    }
    true
}

pub fn is_id(id: &str) -> bool {
    match id.split_once('/') {
        Some((owner, name)) => is_name(owner) && is_name(name),
        None => is_name(id),
    }
}

pub fn slug(id: &str) -> String {
    id.replace('/', "-")
}

pub fn execute<M: Program>(ctx: &ExecCtx, payload: &[u8]) -> Result<(), Error> {
    let env = ctx.env();
    if let Cause::Reply { id, outcome } = &env.cause {
        return M::reply(ctx, id, outcome);
    }
    if let (Some(entry), Some(from)) = (M::CROSSPOND, env.delivery()) {
        return (entry.run)(ctx, from, payload);
    }
    match decoded::<M::Op>(&env.program, "Op", payload) {
        Ok(op) => M::execute(ctx, op),
        Err(error) => match crate::system::ask(&env, payload)? {
            Some(ask) => M::kernel(ctx, ask),
            None => Err(error),
        },
    }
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
    let env = ctx.env();
    let query = match crate::reading::opened(&env, request)? {
        Some((account, asked)) => {
            ctx.frame().read_for(account);
            decoded::<M::Query>(&env.program, "Query", &asked)?
        }
        None => decoded::<M::Query>(&env.program, "Query", request)?,
    };
    let bytes = match M::ANSWERS {
        Some(answers) => abi::encode(&(answers.dispatch)(ctx, query)?),
        None => M::answer(ctx, query)?,
    };
    ctx.respond(bytes);
    Ok(())
}

pub fn access<M: Program>(ctx: &QueryCtx, payload: &[u8]) -> Result<(), Error> {
    if let (Some(entry), Some(from)) = (M::CROSSPOND, ctx.env().delivery()) {
        ctx.respond(abi::encode(&(entry.needs)(ctx, from, payload)?));
        return Ok(());
    }
    let op = decoded::<M::Op>(&ctx.env().program, "Op", payload)?;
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
    use crate::{ExecCtx, QueryCtx};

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
#[macro_export]
macro_rules! export {
    ($program:ty) => {
        $crate::export_answers!($program);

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
        };
    };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{MockHost, code};

    #[test]
    fn a_program_id_has_one_spelling() {
        assert!(is_name("programs") && is_name("a-b_c9"));
        for name in ["", "a b", "System", "\u{0441}hat", "chat\u{202e}"] {
            assert!(!is_name(name), "{name:?}");
        }
        assert!(is_name(&"x".repeat(64)) && !is_name(&"x".repeat(65)));
    }

    #[test]
    fn an_id_is_a_name_or_an_owner_and_a_name() {
        for id in ["chat", "ducktape-industries/chat", "a/b"] {
            assert!(is_id(id), "{id:?}");
        }
        for id in [
            "", "/", "a/", "/a", "a/b/c", "a//b", "A/b", "a/B", "a@1", "o/a@1",
        ] {
            assert!(!is_id(id), "{id:?}");
        }
        assert!(is_id(&format!("{}/{}", "o".repeat(64), "n".repeat(64))));
        assert!(!is_id(&format!("{}/n", "o".repeat(65))));
    }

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
