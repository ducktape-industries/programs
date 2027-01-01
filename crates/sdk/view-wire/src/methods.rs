//! Every kind a view may ask its host for, with the request and reply each
//! carries. This is the ONE list: a view names a method by its type, the host
//! answers by the same type, and a kind that is not here is a compile error
//! on one side and [`refusal::UNKNOWN_REQUEST`] on the other. [`ALL`] is
//! what a host test checks its handlers against, and [`refusal`] lists every
//! code a host refuses one with. The README says what may be added and what
//! each kind does; its rows and this list hold the same names.
//!
//! THE CODEC RULE. Two layers cross the view boundary and they want
//! opposite things. What a view and its host say to each other (the tree, an
//! event, every body a method carries) is read by builds made at different
//! times, so it is the wire's own codec, which a later build may add a field or
//! a variant to and an earlier one still reads (`codec.rs`, GROWING). What a
//! program signs, stores or answers with is DATA, where the same value must be
//! the same bytes and an unknown field is a fault: that is borsh, the codec the
//! program abi is written in, and it rides a method as bytes no one opens on
//! the way ([`Call::body`], `program.query`'s reply). [`encode`] and [`decode`]
//! are that second one. The rule is held by types, not by review: [`Method`] is
//! sealed, so a view cannot declare a kind or pick a codec, and
//! [`Interface`]'s bounds are borsh, so a program that speaks anything else does not have a
//! method.
//!
//! A view built before [`crate::BODIES_LEVEL`] has its bodies in borsh too, in
//! the shapes of that level, and [`older`] turns them at the host's edge. Those
//! shapes stay as they are: a field added to a method's type since carries
//! `#[serde(default)]` and `#[borsh(skip)]`, and a variant added since is not
//! sent to such a view. `host.methods` alone is borsh for good, since it is how
//! each side learns the other's level.
//!
//! ABSENT is `None`, never a refusal: a method whose thing may not exist replies `Option`, and a refusal means the ask itself failed.
use borsh::{BorshDeserialize, BorshSerialize};
use design::sentence::Words;
use node_wire::tells::Tell;
use serde::{Deserialize, Serialize};

use crate::WidgetCommand;
pub use describe::{Description, Field, To, Value};
use program::asks;
use program::implements::Called;
pub use program::{Interface, Program};

pub mod older;
mod perf;
pub use perf::*;
mod unseen;
pub use unseen::{Spans, Unseen};

mod sealed {
    pub trait Sealed {}
}

/// One kind a view may ask for. Sealed: the methods are the ones in this
/// program.
pub trait Method: sealed::Sealed {
    const KIND: &'static str;
    const SINCE: u32;
    /// The program a node method is addressed to, so a test host can key on
    /// it; `None` for the host's own methods.
    const TARGET: Option<&'static str> = None;
    /// Whether [`Self::TARGET`] names a trait, whichever program implements it: a role's own crate may be
    /// called the same.
    const BY_TRAIT: bool = false;
    type Request: std::fmt::Debug;
    type Reply;
    /// Why the op this method sent did not go, by its program's word or the way there; `None` from a
    /// method that sends none.
    fn refused(_answer: &Result<Self::Reply, crate::Error>) -> Option<&crate::Error> {
        None
    }
    /// Whether the same question always has this answer: what is found by its content's id does, and
    /// what was not found may come later.
    fn lasts(_reply: &Self::Reply) -> bool {
        false
    }
    /// Leaves in the view's code whom this method asks and for what ([`program::asks`]); a method of the
    /// host's own, or to a program known by name only when the view runs, has nothing to leave.
    fn leave_mark() {}
    /// The ask of `payload` as a host that knows it by a former name alone has it.
    fn former(payload: &[u8]) -> Option<former::Turned> {
        former::before(Self::KIND, payload)
    }
    fn encode_request(request: &Self::Request) -> Vec<u8>;
    fn decode_request(bytes: &[u8]) -> Result<Self::Request, String>;
    fn encode_reply(reply: &Self::Reply) -> Vec<u8>;
    fn decode_reply(bytes: &[u8]) -> Result<Self::Reply, String>;
    fn decode_item(bytes: &[u8]) -> Result<Option<Self::Reply>, String> {
        Self::decode_reply(bytes).map(Some)
    }
}

/// What a host is asked by: a method's name, and the wire level it came at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MethodKind {
    pub name: &'static str,
    pub since: u32,
}

impl MethodKind {
    pub const fn of<M: Method>() -> Self {
        Self {
            name: M::KIND,
            since: M::SINCE,
        }
    }
}

pub fn encode<T: BorshSerialize>(value: &T) -> Vec<u8> {
    borsh::to_vec(value).expect("borsh encodes an in-memory value")
}

pub fn decode<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, String> {
    borsh::from_slice(bytes).map_err(|error| error.to_string())
}

macro_rules! method {
    ($(#[$doc:meta])* $name:ident, $kind:literal, $since:literal, $request:ty, $reply:ty $(, $refused:path)? $(=> $lasts:path)?) => {
        $(#[$doc])*
        pub struct $name;
        impl sealed::Sealed for $name {}
        impl Method for $name {
            const KIND: &'static str = $kind;
            const SINCE: u32 = $since;
            type Request = $request;
            type Reply = $reply;
            $(fn refused(answer: &Result<$reply, crate::Error>) -> Option<&crate::Error> {
                $refused(answer)
            })?
            $(fn lasts(reply: &$reply) -> bool {
                $lasts(reply)
            })?
            fn encode_request(request: &$request) -> Vec<u8> {
                crate::encode(request)
            }
            fn decode_request(bytes: &[u8]) -> Result<$request, String> {
                crate::decode_asked(bytes)
            }
            fn encode_reply(reply: &$reply) -> Vec<u8> {
                crate::encode(reply)
            }
            fn decode_reply(bytes: &[u8]) -> Result<$reply, String> {
                crate::decode(bytes)
            }
            fn decode_item(bytes: &[u8]) -> Result<Option<$reply>, String> {
                crate::decode_item(bytes)
            }
        }
    };
}

// What [`each_listed`] hands every method the list below declares, by
// type: the golden's schema reads each one's request and reply through it.
#[cfg(feature = "schema")]
pub trait Listed {
    fn method<M: Method>(&mut self)
    where
        M::Request: borsh::BorshSchema,
        M::Reply: borsh::BorshSchema;
}

macro_rules! methods {
    (
        also: [$($also:expr),* $(,)?];
        $($(#[$doc:meta])* $name:ident, $kind:literal, $since:literal, $request:ty, $reply:ty $(, $refused:path)? $(=> $lasts:path)?;)*
    ) => {
        $(method!($(#[$doc])* $name, $kind, $since, $request, $reply $(, $refused)? $(=> $lasts)?);)*

        /// Every kind, so a host can assert it answers each one.
        pub const ALL: &[&str] = &[$($also.name,)* $($kind),*];

        #[cfg(feature = "schema")]
        pub(in crate::methods) const KINDS: &[$crate::methods::MethodKind] =
            &[$($also,)* $($crate::methods::MethodKind::of::<$name>()),*];

        pub(in crate::methods) fn listed(kind: &str) -> Option<older::Bodies> {
            match kind {
                $($kind => Some(older::Bodies::of::<$request, $reply>()),)*
                _ => None,
            }
        }

        // Each method the list declares, in its order, to `listed`.
        #[cfg(feature = "schema")]
        pub fn each_listed(listed: &mut impl $crate::methods::Listed) {
            $(listed.method::<$name>();)*
        }
    };
}

pub mod former;

#[cfg(feature = "schema")]
pub fn since(kind: &str) -> Option<u32> {
    let mut kinds = KINDS.iter().chain(former::KINDS);
    kinds.find_map(|known| (known.name == kind).then_some(known.since))
}

/// Names no host answers, though a view on a network that has not updated may still ask by one. The
/// README says when a name may end so and what each left such a view without. One that another name
/// took over is in [`former::ALL`] instead, which a host still answers.
pub const GONE: &[&str] = &[
    "chain.pack",
    "host.act_asks",
    "host.acted",
    "host.screen",
    "link.shows",
    "notify.about",
    "notify.answered",
    "notify.needs",
    "notify.opened",
    "notify.opening",
    "notify.sealed",
    "op.model_seal",
    "recipient.call",
    "recipient.list",
    "slot.act",
    "slot.actables",
    "slot.opened",
    "slot.reports",
    "socket.open",
    "socket.send",
    "voice.answer",
];

// ---------- the node ----------

// A node method is addressed to an [`Interface`]: the impl in the program's
// contract crate, on its `Contract` (`Query<chat_contract::Contract>`), or a
// trait's (`Query<files_trait::Asked>`), whose name is its role's: the SDK
// puts there the program that fills it.

/// The envelope of a node method: the program addressed and the bytes it
/// gets, which the host signs into a frame without reading.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Call {
    pub target: String,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
}

impl Call {
    /// `op` for `program`, which takes what `P` does: a program found by its role as the view runs, or
    /// `P` itself in an act of several ops ([`BulkStep`]). A view built with this says that it sends it.
    pub fn op<P: Interface>(program: impl Into<String>, op: &P::Op) -> Self {
        asks::every_op::<P>();
        Self::unmarked::<P>(program, op)
    }

    /// [`Self::op`] by whoever says itself which op of `P` the view sends (`program::asks::act`).
    pub fn unmarked<P: Interface>(program: impl Into<String>, op: &P::Op) -> Self {
        Self {
            target: program.into(),
            body: asked_as::<P, _>(op),
        }
    }

    /// `ask` of `program`, as [`Self::op`] has it.
    pub fn query<A: program::Ask>(program: impl Into<String>, ask: A) -> Self {
        asks::query::<A>();
        Self {
            target: program.into(),
            body: asked_as::<A::Program, <A::Program as Interface>::Query>(&ask.into()),
        }
    }
}

/// An op or a query of `P` as the program that gets it reads it: one of a trait under the trait's name,
/// which whichever program implements it takes for no op or query of its own.
fn asked_as<P: Interface, T: BorshSerialize>(asked: &T) -> Vec<u8> {
    match P::TRAIT {
        Some(of) => Called::sealed(of, asked),
        None => encode(asked),
    }
}

/// Whom a call asks what `P` is asked: a role's own crate says the role, in whose place the view SDK puts
/// the program that fills it.
const fn target_of<P: Interface>() -> &'static str {
    match (P::BY_ROLE, P::ROLE) {
        (true, Some(role)) => role,
        _ => P::NAME,
    }
}

/// `P` by its own name, for a request that goes there whoever fills which role.
pub const fn by_name<P: Interface>() -> &'static str {
    assert!(
        !P::BY_ROLE,
        "whichever program fills the role is asked: an op of it goes by Host::send"
    );
    P::NAME
}

/// What `P` was asked in a call: one by a trait or of a role names whichever program fills the role.
fn read_as<P: Interface, T: BorshDeserialize>(call: &[u8]) -> Result<T, String> {
    let Some(of) = P::TRAIT else {
        return match P::BY_ROLE {
            true => decode(&crate::decode_asked::<Call>(call)?.body),
            false => decode(&called(call, P::NAME)?),
        };
    };
    let call: Call = crate::decode_asked(call)?;
    let called = Called::read(&call.body).filter(|called| called.of == of);
    let called = called.ok_or_else(|| format!("expected what is asked by the trait {of}"))?;
    decode(&called.asked)
}

fn called(bytes: &[u8], target: &str) -> Result<Vec<u8>, String> {
    let call: Call = crate::decode_asked(bytes)?;
    if call.target != target {
        return Err(format!("expected target {target}, got {}", call.target));
    }
    Ok(call.body)
}

/// `program.query`: one query to `P`, answered with the bytes it `Respond`ed.
pub struct Query<P>(std::marker::PhantomData<P>);
impl<P: Interface> sealed::Sealed for Query<P> {}
impl<P: Interface> Method for Query<P> {
    const KIND: &'static str = NamedQuery::KIND;
    const SINCE: u32 = NamedQuery::SINCE;
    const TARGET: Option<&'static str> = Some(target_of::<P>());
    const BY_TRAIT: bool = P::TRAIT.is_some();
    type Request = P::Query;
    type Reply = P::Reply;
    fn leave_mark() {
        asks::every_query::<P>();
    }
    fn encode_request(request: &P::Query) -> Vec<u8> {
        crate::encode(&Call {
            target: target_of::<P>().into(),
            body: asked_as::<P, _>(request),
        })
    }
    fn decode_request(bytes: &[u8]) -> Result<P::Query, String> {
        read_as::<P, _>(bytes)
    }
    fn encode_reply(reply: &P::Reply) -> Vec<u8> {
        encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<P::Reply, String> {
        decode(bytes)
    }
}

pub const CHAIN_ASK: MethodKind = MethodKind {
    name: "chain.ask",
    since: crate::TELLS_LEVEL,
};

/// `chain.ask`: one thing the connected node tells whoever may read of it, by its name there and in the
/// shapes of the node's own contract ([`node_wire::tells`]). The host reads neither the ask nor the
/// answer, so what a node learns to tell needs a view that links it and no newer host. Which names
/// there are is the node's to say: [`refusal::UNKNOWN_REQUEST`] from one that has none such.
pub struct Tells<T>(std::marker::PhantomData<T>);
impl<T: Tell> sealed::Sealed for Tells<T> {}
impl<T: Tell> Method for Tells<T>
where
    T::Ask: std::fmt::Debug,
{
    const KIND: &'static str = CHAIN_ASK.name;
    const SINCE: u32 = CHAIN_ASK.since;
    const TARGET: Option<&'static str> = Some(T::NAME);
    type Request = T::Ask;
    type Reply = T::Answer;
    fn former(payload: &[u8]) -> Option<former::Turned> {
        let before = const { former::node::of_a_tell(T::NAME) };
        before(payload)
    }
    fn encode_request(request: &T::Ask) -> Vec<u8> {
        crate::encode(&Call {
            target: T::NAME.into(),
            body: encode(request),
        })
    }
    fn decode_request(bytes: &[u8]) -> Result<T::Ask, String> {
        decode(&called(bytes, T::NAME)?)
    }
    fn encode_reply(reply: &T::Answer) -> Vec<u8> {
        encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<T::Answer, String> {
        let answer = abi::open::read(bytes);
        answer.ok_or_else(|| {
            format!(
                "the node's `{}` does not begin as this view knows it",
                T::NAME
            )
        })
    }
}

/// `op.submit`: one operation to `P`, signed with the seated key; a host answering `op.held` holds
/// it until its outcome is known, one without asks the node once. Never [`NODE_FAILED`].
pub struct Submit<P>(std::marker::PhantomData<P>);

/// What `op.submit` answers: the frame's id (`chain.tx` finds it by hash) and `until`, the last height at which a
/// block may carry it. A guest's answer is final, in doubt too: its frame is its home network's, which `chain.tx`
/// here never finds, and its `until` is 0, so a view settles from the answer and what it reads then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Submitted {
    /// The program ran it: in the block that carried it under `op.held`, else as the node's preconfirm predicts. A
    /// predicted write reads as landed from then on only where the program lists its op in `Program::FLUSHES`:
    /// any other shows in a read once its block came.
    Applied {
        frame: [u8; 32],
        until: u64,
        output: Vec<u8>,
    },
    /// The program refused it: in the block that carried it under `op.held`, else as the node's preconfirm predicts.
    Refused {
        frame: [u8; 32],
        until: u64,
        refusal: crate::Error,
    },
    /// Sent, and whether it ran cannot be told: sending it again may run it twice.
    InDoubt { frame: [u8; 32], until: u64 },
}
// One op of `op.bulk`: `body` to `target`, each fill writing an earlier step's whole output into
// `body` at `at` before it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BulkStep {
    pub target: String,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
    pub fills: Vec<BulkFill>,
}

impl From<Call> for BulkStep {
    fn from(call: Call) -> Self {
        Self {
            target: call.target,
            body: call.body,
            fills: Vec::new(),
        }
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BulkFill {
    pub step: u32,
    pub len: u32,
    pub at: u32,
}

// What `op.bulk` answers, as [`Submitted`] does for one op: every step's output when all ran, else
// the step that was refused; nothing of a refused bulk stays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Bulked {
    Applied {
        frame: [u8; 32],
        until: u64,
        outputs: Vec<Vec<u8>>,
    },
    Refused {
        frame: [u8; 32],
        until: u64,
        step: u32,
        refusal: crate::Error,
    },
    InDoubt {
        frame: [u8; 32],
        until: u64,
    },
}

impl Submitted {
    pub fn refused(answer: &Result<Submitted, crate::Error>) -> Option<&crate::Error> {
        match answer {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal),
            Ok(Submitted::Applied { .. } | Submitted::InDoubt { .. }) => None,
        }
    }
}

impl Bulked {
    pub fn refused(answer: &Result<Bulked, crate::Error>) -> Option<&crate::Error> {
        match answer {
            Ok(Bulked::Refused { refusal, .. }) | Err(refusal) => Some(refusal),
            Ok(Bulked::Applied { .. } | Bulked::InDoubt { .. }) => None,
        }
    }
    pub fn submitted(self) -> Submitted {
        match self {
            Bulked::Applied {
                frame,
                until,
                outputs,
            } => Submitted::Applied {
                frame,
                until,
                output: encode(&outputs),
            },
            Bulked::Refused {
                frame,
                until,
                refusal,
                ..
            } => Submitted::Refused {
                frame,
                until,
                refusal,
            },
            Bulked::InDoubt { frame, until } => Submitted::InDoubt { frame, until },
        }
    }
}

// Where a step's fill goes: `low` and `high` are its body encoded with the filled value all 0x00
// and all 0xFF bytes, and exactly one run of bytes may differ between them, which is the slot.
pub fn bulk_fill(step: u32, low: &[u8], high: &[u8]) -> Result<BulkFill, String> {
    if low.len() != high.len() {
        return Err(
            "the two encodings differ in length, so the filled value is not fixed-width".into(),
        );
    }
    let differs: Vec<usize> = (0..low.len()).filter(|&at| low[at] != high[at]).collect();
    let (Some(&first), Some(&last)) = (differs.first(), differs.last()) else {
        return Err("the two encodings are the same, so no value is filled".into());
    };
    if last - first + 1 != differs.len() {
        return Err(
            "the encodings differ in more than one place, so the fill has no one slot".into(),
        );
    }
    let index =
        |value: usize| u32::try_from(value).map_err(|_| "the body is past 4 GiB".to_owned());
    Ok(BulkFill {
        step,
        len: index(differs.len())?,
        at: index(first)?,
    })
}

#[cfg(test)]
mod bulk_fill_tests {
    use super::*;

    #[test]
    fn the_slot_is_the_one_run_the_sentinels_change() {
        let body = |value: u64| encode(&(7u8, value, 9u8));
        let fill = bulk_fill(0, &body(0), &body(u64::MAX)).unwrap();
        assert_eq!(
            fill,
            BulkFill {
                step: 0,
                len: 8,
                at: 1
            }
        );
    }

    #[test]
    fn no_slot_or_two_slots_is_refused() {
        let same = encode(&1u64);
        assert!(bulk_fill(0, &same, &same).is_err());
        let twice = |value: u64| encode(&(value, 3u8, value));
        assert!(bulk_fill(0, &twice(0), &twice(u64::MAX)).is_err());
        assert!(bulk_fill(0, &encode(&0u8), &encode(&(0u8, 1u8))).is_err());
    }
}

impl<P: Interface> sealed::Sealed for Submit<P> {}
impl<P: Interface> Method for Submit<P> {
    const KIND: &'static str = NamedSubmit::KIND;
    const SINCE: u32 = NamedSubmit::SINCE;
    const TARGET: Option<&'static str> = Some(target_of::<P>());
    const BY_TRAIT: bool = P::TRAIT.is_some();
    type Request = P::Op;
    type Reply = Submitted;
    fn leave_mark() {
        const {
            assert!(
                P::TRAIT.is_none(),
                "no program has a role's name: Host::send"
            )
        };
        asks::every_op::<P>();
    }
    fn refused(answer: &Result<Submitted, crate::Error>) -> Option<&crate::Error> {
        Submitted::refused(answer)
    }
    fn encode_request(request: &P::Op) -> Vec<u8> {
        crate::encode(&Call {
            target: const { by_name::<P>() }.into(),
            body: asked_as::<P, _>(request),
        })
    }
    fn decode_request(bytes: &[u8]) -> Result<P::Op, String> {
        read_as::<P, _>(bytes)
    }
    fn encode_reply(reply: &Submitted) -> Vec<u8> {
        crate::encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<Submitted, String> {
        crate::decode(bytes)
    }
}

/// One block's writes to a program, as `program.changes` carries them: the
/// block's height and every key it wrote under the program, as the node
/// publishes them. The keys are the program's own: what a block moved for a
/// question is what [`Watch`] answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Change {
    pub height: u64,
    pub keys: Vec<Vec<u8>>,
}

/// `program.changes`: a subscription to `P`, one item per block that wrote to
/// it, carrying the block's height and the keys it wrote ([`Change`]);
/// `None` when the node link was reopened and the view should re-read
/// everything. The request is `P`'s name, as the host reads it.
// The host also says `None` when the view comes back on screen or its app
// back in front: it follows the node only for a view on screen (a notifier:
// always) of an app in front.
pub struct Changes<P>(std::marker::PhantomData<P>);
impl<P: Interface> sealed::Sealed for Changes<P> {}
impl<P: Interface> Method for Changes<P> {
    const KIND: &'static str = NamedChanges::KIND;
    const SINCE: u32 = NamedChanges::SINCE;
    const TARGET: Option<&'static str> = Some(by_name::<P>());
    type Request = ();
    type Reply = Option<Change>;
    fn encode_request(_: &()) -> Vec<u8> {
        crate::encode(&P::NAME)
    }
    fn decode_request(bytes: &[u8]) -> Result<(), String> {
        let name: String = crate::decode_asked(bytes)?;
        match name == P::NAME {
            true => Ok(()),
            false => Err(format!("expected program {}, got {name}", P::NAME)),
        }
    }
    fn encode_reply(reply: &Option<Change>) -> Vec<u8> {
        crate::encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<Option<Change>, String> {
        crate::decode(bytes)
    }
    fn decode_item(bytes: &[u8]) -> Result<Option<Option<Change>>, String> {
        crate::decode_item(bytes)
    }
}

// `program.query` to a program the view knows by name only when it runs (a
// chat widget's source): the envelope `Query<P>` sends, answered with the
// program's reply bytes as they are, which the view reads by the program's
// schema. The same kind and bytes on the wire as `Query<P>`.
pub struct NamedQuery;
impl sealed::Sealed for NamedQuery {}
impl Method for NamedQuery {
    const KIND: &'static str = "program.query";
    const SINCE: u32 = 1;
    type Request = Call;
    type Reply = Vec<u8>;
    fn encode_request(request: &Call) -> Vec<u8> {
        crate::encode(request)
    }
    fn decode_request(bytes: &[u8]) -> Result<Call, String> {
        crate::decode_asked(bytes)
    }
    fn encode_reply(reply: &Vec<u8>) -> Vec<u8> {
        reply.clone()
    }
    fn decode_reply(bytes: &[u8]) -> Result<Vec<u8>, String> {
        Ok(bytes.to_vec())
    }
}

/// `op.submit` to a program the view knows by name only when it runs: the `Call` `Submit<P>` sends, with bytes the view wrote.
pub struct NamedSubmit;
impl sealed::Sealed for NamedSubmit {}
impl Method for NamedSubmit {
    const KIND: &'static str = "op.submit";
    const SINCE: u32 = 1;
    type Request = Call;
    type Reply = Submitted;
    fn refused(answer: &Result<Submitted, crate::Error>) -> Option<&crate::Error> {
        Submitted::refused(answer)
    }
    fn encode_request(request: &Call) -> Vec<u8> {
        crate::encode(request)
    }
    fn decode_request(bytes: &[u8]) -> Result<Call, String> {
        crate::decode_asked(bytes)
    }
    fn encode_reply(reply: &Submitted) -> Vec<u8> {
        crate::encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<Submitted, String> {
        crate::decode(bytes)
    }
}

// `program.changes` of a program named when the view runs: the request is
// its name, as `Changes<P>` sends it, and the items are `Changes<P>`'s.
pub struct NamedChanges;
impl sealed::Sealed for NamedChanges {}
impl Method for NamedChanges {
    const KIND: &'static str = "program.changes";
    const SINCE: u32 = 1;
    type Request = String;
    type Reply = Option<Change>;
    fn encode_request(request: &String) -> Vec<u8> {
        crate::encode(request)
    }
    fn decode_request(bytes: &[u8]) -> Result<String, String> {
        crate::decode_asked(bytes)
    }
    fn encode_reply(reply: &Option<Change>) -> Vec<u8> {
        crate::encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<Option<Change>, String> {
        crate::decode(bytes)
    }
    fn decode_item(bytes: &[u8]) -> Result<Option<Option<Change>>, String> {
        crate::decode_item(bytes)
    }
}

/// `program.watch`'s item as it crosses: a program's own bytes, as `program.query` answers them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pushed(#[serde(with = "crate::codec::bin")] pub Option<Vec<u8>>);

pub const PROGRAM_WATCH: MethodKind = MethodKind {
    name: "program.watch",
    since: 5,
};

/// `program.watch`: a standing query to `P`, one item per answer the node pushes, `None` to read it again.
pub struct Watch<P>(std::marker::PhantomData<P>);
impl<P: Interface> sealed::Sealed for Watch<P> {}
impl<P: Interface> Method for Watch<P> {
    const KIND: &'static str = PROGRAM_WATCH.name;
    const SINCE: u32 = PROGRAM_WATCH.since;
    const TARGET: Option<&'static str> = Some(target_of::<P>());
    const BY_TRAIT: bool = P::TRAIT.is_some();
    type Request = P::Query;
    type Reply = Option<P::Reply>;
    fn encode_request(request: &P::Query) -> Vec<u8> {
        crate::encode(&Call {
            target: target_of::<P>().into(),
            body: asked_as::<P, _>(request),
        })
    }
    fn decode_request(bytes: &[u8]) -> Result<P::Query, String> {
        read_as::<P, _>(bytes)
    }
    fn encode_reply(reply: &Option<P::Reply>) -> Vec<u8> {
        crate::encode(&Pushed(reply.as_ref().map(encode)))
    }
    fn decode_reply(bytes: &[u8]) -> Result<Option<P::Reply>, String> {
        let Pushed(answer) = crate::decode(bytes)?;
        answer.map(|answer| decode(&answer)).transpose()
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NodeStatus {
    pub chain_id: String,
    /// When the network was founded. When its newest block came is [`Facts`]'s to say.
    pub time: u64,
    pub block_time_ms: u64,
    pub epoch_length: u64,
    pub height: u64,
    pub tip: [u8; 32],
    pub root: [u8; 32],
    pub epoch: u64,
    pub identity: Vec<u8>,
    pub contract: u32,
}
/// The halo [`ChainDoor`] asks for.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum HaloAt {
    /// The one that answers at the address the app reaches the network by, once its network lists
    /// it: the answer waits until then.
    Node,
    /// The one this computer runs for the network: its own node's, or the one the app runs where no
    /// node of it is here. It is answered at once, `None` while no such halo serves or its node has
    /// yet to name it. An older app answers of its own alone.
    Computer,
}
/// Where a halo's lanes answer plain HTTP, at `<address>/v1/lane/<lane>/http/<path>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HaloDoor {
    /// Where the halo answers, as asked there: `None` where nothing answers as the network's node at
    /// the address the app knows it by, and only its coordinators reach it.
    pub address: Option<String>,
    /// The halo's key; `None` from a node too old to say whose halo stands at its address, and
    /// such a node may answer no lane there.
    pub halo: Option<Vec<u8>>,
    /// Whether that halo ends as the app does, as one the app runs itself: a node outlives it.
    /// `None` from an older app, of whose answers [`HaloAt::Computer`] alone does.
    #[serde(default)]
    #[borsh(skip)]
    pub ends_with_app: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CreateInvite {
    pub ttl_days: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Invite {
    pub invite: String,
    pub notes: Vec<crate::Error>,
}
/// `invite.device`'s answer: a link that opens this network from anywhere and holds a fresh
/// invite's secret, and the secret's 32-byte public key, which identity's `Invite` keeps until a
/// device uses it. The link is the network's own, `duck://<network>#` and its letters. Where that
/// one leads nobody here yet it is the access info of the node in hand, `duck://#` and its letters;
/// an older host answers that as an `https://` link or as it is. A phone's camera or a press on it
/// opens it in the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct DeviceInvite {
    pub key: Vec<u8>,
    pub text: String,
}
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BlockPage {
    pub before: Option<u64>,
    pub limit: u32,
    pub most: u32,
}
/// One finalized block, by height or by its id (the block digest).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum BlockRef {
    Height(u64),
    Id([u8; 32]),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BlockAsk {
    pub by: BlockRef,
    pub most: u32,
}
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Tx {
    pub hash: [u8; 32],
    pub signer: Vec<u8>,
    pub anchor: Tip,
    pub target: String,
    pub size: u32,
    pub payload: Option<Vec<u8>>,
    #[serde(default)]
    pub receipt: Option<Receipt>,
}
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct BlockList {
    pub blocks: Vec<Block>,
    pub listed_from: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum TxRef {
    At { height: u64, position: u32 },
    Hash([u8; 32]),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TxAsk {
    pub tx: TxRef,
    pub most: u32,
}
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Located {
    pub height: u64,
    pub position: u32,
    pub time: u64,
    pub tx: Tx,
}
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Tip {
    pub height: u64,
    pub id: [u8; 32],
}
/// One run: the program's, how it ended, what it announced, and the runs
/// its messages caused, in order. A nested run's `Applied` stands only
/// where every run above it applied too: an ancestor's rejection undid it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Receipt {
    pub program: String,
    pub outcome: Outcome,
    pub events: Vec<Vec<u8>>,
    #[serde(deserialize_with = "crate::codec::kinds")]
    pub nested: Vec<Receipt>,
}
/// How a run ended: applied with the program's output, or rejected with
/// its refusal (`code` the refusal's reason token, `message` its sentence).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Outcome {
    Applied { output: Vec<u8> },
    Rejected(crate::Error),
}
/// A finalized block as the node's archive keeps it. `proposer` is the
/// validator key that led its round, where the node holds its certificate.
/// No state root or writes: the node keeps neither per height.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Block {
    pub height: u64,
    pub id: [u8; 32],
    pub parent: [u8; 32],
    pub time: u64,
    pub epoch: u64,
    pub proposer: Option<Vec<u8>>,
    pub txs: Vec<Tx>,
}
/// One finalized head, as `chain.heads` pushes it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Head {
    pub height: u64,
    pub time: u64,
    pub id: [u8; 32],
}
/// A page of block facts, newest first, below `before` when it is given.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FactsAsk {
    pub before: Option<u64>,
    pub limit: u32,
}
/// One finalized block without its transactions: `txs` counts them.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Facts {
    pub height: u64,
    pub id: [u8; 32],
    pub parent: [u8; 32],
    pub time: u64,
    pub epoch: u64,
    pub proposer: Option<Vec<u8>>,
    pub txs: u32,
}
/// The facts a `FactsAsk` reaches, and the lowest height the node lists.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FactsPage {
    pub blocks: Vec<Facts>,
    pub listed_from: Option<u64>,
}
/// A transaction's place on the chain: its block's height and its position in that block.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TxPlace {
    pub height: u64,
    pub position: u32,
}
/// The transactions older than `before` down to block `oldest`, newest first, sent to `target` when it is given.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TxRange {
    pub before: Option<TxPlace>,
    pub oldest: u64,
    pub target: Option<String>,
    pub limit: u32,
}
/// A transaction as a list shows it: no payload, and of its receipt only whether it applied.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TxSummary {
    pub height: u64,
    pub position: u32,
    pub time: u64,
    pub hash: [u8; 32],
    pub signer: Vec<u8>,
    pub anchor: Tip,
    pub target: String,
    pub size: u32,
    pub applied: Option<bool>,
}
/// The rows a `TxRange` page answers, and the `before` that reads on while the range holds more.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TxPage {
    pub txs: Vec<TxSummary>,
    pub next: Option<TxPlace>,
}
// ---------- the host ----------

/// The session facts every view is handed: the connection, the
/// network (`<label>#<salt>`), the seated key (hex), the account it belongs
/// to (`None` while the host has not resolved one, or the key has none yet;
/// an item follows when that changes), and the read-only endpoint. No
/// account is nobody else: what waits for one goes only once another is here.
/// A running view keeps the key it was seated with; one that locks or moves
/// to another starts the view again.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Session {
    pub connected: bool,
    pub chain_id: String,
    pub signer: String,
    pub account: Option<u64>,
    pub endpoint: String,
    /// The ids of programs that run here under another, each with that one ([`Session::runs_as`]).
    #[serde(default)]
    #[borsh(skip)]
    pub runs_as: Vec<(String, String)>,
    /// What leads any device to this network, none from an app that does not say.
    #[serde(default)]
    #[borsh(skip)]
    pub lead: Option<Lead>,
}

/// What a person tells somebody who asks where the network is: it leads any device there, and lets nobody in by itself.
/// Only the app knows it, since an app asks one server of its publisher's choice which network a link names, and finds
/// none that this server does not keep.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lead {
    /// Nothing leads there: an invite does, or a device that is there already.
    Nothing,
    /// The network's own link, which every app of this one's publisher finds it by, wherever that is.
    Link(String),
    /// An address of it on the web, for an app and a browser.
    Address(String),
}

impl Session {
    /// The id `program` runs under here, where its own crate names it by the id its code was
    /// written as. A network may run it under another, and what a view asks and sends reaches it
    /// under either. The app reads no program's id inside an op, a link or a conversation's
    /// address, so a view writes this one there, and compares by it.
    pub fn runs_as<'a>(&'a self, program: &'a str) -> &'a str {
        (self.runs_as.iter())
            .find(|(id, _)| id == program)
            .map_or(program, |(_, runs_as)| runs_as)
    }

    /// Whether a reader that holds what it read as `held` begins again: another network, signer
    /// or account, or the first link of this one. A link that drops and comes back begins nothing.
    pub fn begins_after(&self, held: &Session) -> bool {
        let same_reader = (&self.chain_id, &self.signer, self.account)
            == (&held.chain_id, &held.signer, held.account);
        !same_reader | (self.connected & !held.connected)
    }
}

/// `host.float`'s request: this view's pane in a window of its own, the
/// view laid out `width` by `height` (the window's body, under its title
/// bar) and never under `min_width` by `min_height`, kept above other
/// windows when `on_top`. Sizes are the window's logical pixels; the view
/// lays out in them over the reader's zoom. The person resizes the window down to the minimum, never under
/// it; a minimum of zero or over its side, or a side past the largest
/// window the host makes, is refused `malformed_request`.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Float {
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
    pub on_top: bool,
}
/// Where this view's pane is: `floating` in a window `host.float` made for
/// it, and whether that window is kept above other windows.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Placement {
    pub floating: bool,
    pub on_top: bool,
}
/// How the view that embeds a frame lays it out ([`Framing`]), from the embed's `flows` and `fits`.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum FrameLayout {
    /// The frame takes the box its style gives, and a view whose root fills it fills it.
    #[default]
    Fill,
    /// The frame stands at its view's whole height in its embedder's page, which scrolls it.
    Flow,
    /// The frame stands at its view's height up to its box, and the view shrinks what it holds to fit inside.
    Fit,
}

impl FrameLayout {
    pub fn of(flows: bool, fits: bool) -> Self {
        match (flows, fits) {
            (true, _) => Self::Flow,
            (false, true) => Self::Fit,
            (false, false) => Self::Fill,
        }
    }
}

/// What a view drawn in another's [`Node::Embed`](crate::Node::Embed) is handed ([`FramingGiven`]): the embed's `given` bytes, whether its embedder hears its asks, and how the embed lays the frame out.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Framing {
    #[serde(with = "crate::codec::bin")]
    pub given: Vec<u8>,
    pub hears: bool,
    #[serde(default)]
    pub layout: FrameLayout,
}

/// An ask of the view that embeds this one ([`FrameAsk`]): a kind the two agree on, and its body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FrameAsking {
    pub kind: String,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
}

/// The embedder's answer to the ask `ask` its frame made ([`FrameAnswer`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FrameAnswering {
    pub ask: u64,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
}

/// A place of the host's own that a view asks it to bring up
/// ([`HostShow`]). What a place looks like is the host's to decide on its
/// platform: a sheet, a menu, a page. A place this host does not know does
/// not decode, so the request is refused `malformed_request`; a place it
/// knows and has nothing to show for (no reader's account on a host that
/// keeps none) is refused `unknown_request`, as a host that does not
/// answer `host.show` at all refuses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Place {
    /// The reader's own account: who they are, on which network, and the
    /// way to their account, the app's settings and another network (the
    /// Expo app's account sheet, mobile `app/you.tsx`), asked for from the
    /// reader's avatar on a view's first page. From [`crate::ACCOUNT_STEP_LEVEL`]
    /// a reader with no account is taken to where one is made; a host before
    /// it refuses them `unknown_request`.
    Account,
    /// The system's page that allows this app the camera: macOS's privacy
    /// pane for it, the app's own settings on iOS and Android. Asked for
    /// where a refused camera piece's [`crate::MediaState::opens_settings`]
    /// says the host shows it; refused `unknown_request` where it has none.
    CameraSettings,
    /// The system's page that allows this app the microphone, as
    /// [`Place::CameraSettings`] is the camera's.
    MicrophoneSettings,
    /// The host's own Add a device: another device approved onto the reader's account.
    AddDevice,
    /// A page `host.pages` named, by its key, or [`Place::APPROVE_HERE`]; refused `unknown_request` where the host has
    /// none so.
    Page(String),
}

impl Place {
    /// The page on which the person's recovery words make the key of `op.guard` one of those their account asks for. A
    /// host whose `host.guard` checks a face or a finger has it, and `host.pages` leaves it out, since it means something
    /// only to a person whose account has guards and whose device isn't one.
    pub const APPROVE_HERE: &str = "approve-here";
    pub const ADD_DEVICE_SINCE_LEVEL: u32 = 19;
}
/// `host.widget`: a command on the mounted tree. It names typed element ids the tree is drawn
/// with, so it was in the wire's codec before any other method was.
pub struct HostWidget;
impl sealed::Sealed for HostWidget {}
impl Method for HostWidget {
    const KIND: &'static str = "host.widget";
    const SINCE: u32 = 1;
    type Request = WidgetCommand;
    type Reply = ();
    fn encode_request(request: &WidgetCommand) -> Vec<u8> {
        crate::encode(request)
    }
    fn decode_request(bytes: &[u8]) -> Result<WidgetCommand, String> {
        crate::decode_asked(bytes)
    }
    fn encode_reply(_: &()) -> Vec<u8> {
        Vec::new()
    }
    fn decode_reply(_: &[u8]) -> Result<(), String> {
        Ok(())
    }
}

// ---------- the device ----------

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Clipboard {
    pub text: String,
}
/// What `file.pick` asks the person for: files on this device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Pick {
    /// more than one file may be picked at once
    pub multiple: bool,
}
/// One file the person picked: its own name, never where it is on the
/// device; its size as picked; and the handle a [`BlobBody::Picked`] names
/// it by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Picked {
    pub name: String,
    pub size: u64,
    pub file: u64,
}
/// What `op.put` asks: blobs to put on the network as one bundle, in the
/// person's name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PutBlobs {
    pub blobs: Vec<NewBlob>,
}
// One blob of a [`PutBlobs`]: its kind (the program that names it reads
// the kind, as files reads `chunk`) and its bytes, of any size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NewBlob {
    pub kind: String,
    pub body: BlobBody,
}
/// Where a [`NewBlob`]'s bytes come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum BlobBody {
    /// bytes the view holds
    Bytes(Vec<u8>),
    Picked {
        file: u64,
        offset: u64,
        len: u64,
    },
    /// what the connected node offers and the network may not hold yet, by its id as `blob.get`
    /// names one, with the framed length it was listed with ([`node_wire::tells::Catalog`],
    /// [`node_wire::tells::Pack`]). The node takes one of [`node_wire::CORE_KIND`] from its release
    /// channel, at the length that names now.
    /// Its bytes never reach the device. A host that puts one lists [`PUTS_OFFERED`].
    Offered {
        blob: String,
        len: u64,
    },
    /// segment `index` of a picked file, sealed on the device under `key` as the library `seal`
    /// seals a file's bytes (`seal::segments`), a key a file. A host that answers `blob.unseal`
    /// puts one ([`Hosted::seals_files`]).
    Sealed {
        file: u64,
        index: u64,
        key: [u8; 32],
    },
}

/// What a host that puts a [`BlobBody::Offered`] lists in `host.methods`.
pub const PUTS_OFFERED: &str = "put/Offered";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Putting {
    Sent(u64),
    Held(Vec<[u8; 32]>),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SaveFile {
    pub name: String,
    pub blobs: Vec<[u8; 32]>,
}
/// The request of `blob.unseal`: the blobs one file's segments were put as ([`BlobBody::Sealed`]), in
/// order, and the key that sealed them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Unseal {
    pub key: [u8; 32],
    pub blobs: Vec<[u8; 32]>,
}
/// The request of `file.save_bytes`: `bytes` the view holds itself, such as a sealed file it opened, saved on the device as `name`. Answered as `file.save` is, and nothing of it leaves the device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SaveBytes {
    pub name: String,
    #[serde(with = "crate::codec::bin")]
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
#[non_exhaustive]
pub struct PreviewFiles {
    pub files: Vec<SaveFile>,
    pub selected: u32,
}

impl PreviewFiles {
    pub fn new(files: Vec<SaveFile>, selected: u32) -> Self {
        Self { files, selected }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Pasted {
    pub files: Vec<Picked>,
    pub text: String,
}
/// The request of `file.shrink`: the picture `blobs` hold, in order, made as small as a grid of `columns` by `rows`. Answered with a cell's mean colour for each, row by row from the top: red, green, blue and how much of it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ShrinkPicture {
    pub blobs: Vec<[u8; 32]>,
    pub columns: u32,
    pub rows: u32,
}
// What `file.read` asks: `len` bytes from `offset` of the file the view
// holds as `file`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadFile {
    pub file: u64,
    pub offset: u64,
    pub len: u64,
}
/// One notice for the host to decide on: `notify.post`. The view asks; the
/// host logs it in its notification centre and decides whether a banner
/// reaches the screen (the person's per-view choice, focus, a burst limit).
/// `link` is a `duck://` link the centre opens when the notice is picked,
/// or empty.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub tag: String,
    pub link: String,
    /// What the notice is to a carrier: a [`NoticeKind::Notice`] is shown
    /// and logged; a [`NoticeKind::Call`] rings (a VoIP push on a phone, a
    /// banner with Answer and Decline on a desktop) until `notify.seen` of
    /// its tag or `until`.
    #[serde(default)]
    pub kind: NoticeKind,
    /// Unix seconds past which the notice is stale: a carrier drops it
    /// undelivered, and a ring stops. 0: never.
    pub until: u64,
    /// For a [`NoticeKind::Call`]: a `duck://` link the carrier opens when
    /// the person ends the call they answered from the system's own call
    /// screen (iOS CallKit's end button; later Android's ConnectionService).
    /// Never for a decline, nor for an end made in the app or by the
    /// program. What that hang-up means is the program's to decide, as
    /// `link` decides what Answer means. Empty: nothing is opened.
    pub end_link: String,
    /// It needs the person: the carrier raises it past Focus where the OS has a level for that
    /// (iOS Time Sensitive).
    #[serde(default)]
    pub attention: bool,
    #[doc(hidden)]
    #[serde(default)]
    pub retired_answers: Vec<NoticeAnswer>,
}
/// A notice about attribution change `seq` to the person. The host reads the change and files it under what the change names (its program, or a message's conversation's program; its tag; its link; a reply's thread), so `notice` carries only words and leaves its tag and link empty. `fresh` says the person has yet to hear of the change: one that is not is filed read, with no banner. `item` is what it is about in that program's `host.showing` grammar and `title` that item's title. A withdrawn or transferred-out change needs no words.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeOfChange {
    pub seq: u64,
    pub fresh: bool,
    pub notice: Notification,
    pub item: String,
    pub title: String,
}
/// What a notice is to its person. That a device received it and that the person read it are two facts: only `Past` files it read.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum NoticeNews {
    /// No device of theirs was told of it: unread, and a banner may go up.
    New,
    /// Another device received it, which says nothing of whether they looked: unread, with no banner.
    Received,
    /// It stood before this device read any, or was taken back since: read, with no banner.
    #[default]
    Past,
}
/// A [`NoticeOfChange`] whose `news` says what it is to the person, where `fresh` told only whether to raise it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeTold {
    pub seq: u64,
    pub news: NoticeNews,
    pub notice: Notification,
    pub item: String,
    pub title: String,
}
/// Where the person has read conversations of one program to: every such place in the first item of `host.read_places`, then the places that moved.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadPlaces {
    pub places: Vec<ReadPlace>,
}
/// How many of the person's notices linked into conversations of one program show as new, unread and of posts past where each is read: every conversation whose count is above 0 in the first item of `host.notice_counts`, then the conversations whose count moved, one that emptied as 0.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeCounts {
    pub counts: Vec<NoticeCount>,
}
/// One conversation, named by its link path under conversations, and how many of the person's notices linked into it show as new, unread and of posts past where it is read.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeCount {
    pub conversation: String,
    pub unread: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadPart {
    pub conversation: String,
    pub thread: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadStart {
    pub conversation: String,
    pub display_after: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PartRead {
    pub read_to: Option<u64>,
    pub display_after: Option<u64>,
    /// The unread notices of posts past `read_to`.
    pub unread_notices: u32,
    /// Every unread notice of the part, those of posts `read_to` passed and nobody looked at too: while there is one, a view tells of older posts as they are looked at. An older app says 0.
    #[serde(default)]
    #[borsh(skip)]
    pub unseen_notices: u32,
}

/// One conversation, named by its link path under conversations, read to `read_to`, each thread read to its newest reply read, and everything at or below `since` read, threads included. What is read shows as new nowhere. Whether anyone looked at it is `unseen`'s to say, and a notice stays unread until its own post was looked at. An app that does not know `unseen` takes the notice of every post read as read.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadPlace {
    pub conversation: String,
    pub read_to: u64,
    pub threads: Vec<(u64, u64)>,
    pub since: u64,
    /// The posts read here that nobody looked at; empty where each was looked at, and in `host.read_places`, which says positions alone. To keep it short a device may name more than those, never fewer: a notice may stay listed for it, and none goes.
    #[serde(default)]
    #[borsh(skip)]
    pub unseen: Unseen,
}
/// How far this person read one thing. Every number in it only grows, so what two of their devices read of one thing joins by the furthest of each and by what either looked at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum ReadMark {
    /// One conversation, as `host.shown` tells it.
    Conversation(ReadPlace),
    /// The notices about one item of `program`, in `host.showing`'s grammar, by attribution change number: through `seen` those no message carries (the person looked at the item), and through `closed` every one (the person was done with it).
    Item {
        program: String,
        item: String,
        seen: u64,
        closed: u64,
    },
    /// The notices about one object of `program`, `tag` its `<kind>/<id>`, through attribution change `seen`: the person opened the notice of it. A message's is its conversation's to say, and is told here only where a device keeps the conversation's mark too short to say it.
    Notice {
        program: String,
        tag: String,
        seen: u64,
    },
    /// Every notice through attribution change `through`: the person marked all read.
    Everything { through: u64 },
}
/// The languages the app would say a network's words in, the most wanted first, and the crates whose sentences it says,
/// its own first. `own` are the languages the app brings: a network's words stand beside the app's there, however few they
/// are. An app that names none of its own wants no language while it speaks its reader's first itself.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct WordsWanted {
    pub languages: Vec<String>,
    pub of: Vec<String>,
    /// The sentence of the first of `of` that says the language's own name.
    pub language: String,
    #[serde(default)]
    #[borsh(skip)]
    pub own: Vec<String>,
}
/// How the app says that a network is away, in the reader's language. What a view sends meanwhile stays on the device
/// and goes out once the network is back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NetworkAway {
    /// That it does not open, by its name.
    pub title: String,
    /// Why, as far as this device found out, and what comes next.
    pub note: String,
}
/// What a language does to a number, as Unicode's CLDR writes it: its plural forms, the sign between groups of digits, its
/// zero, and how many digits stand in the last group, in each before it and before the first sign at least.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NumbersWritten {
    pub plurals: String,
    pub between: String,
    pub zero: String,
    pub last: u8,
    pub others: u8,
    pub least: u8,
}
/// A line for one of the app's sentences: the crate that says it, its name there and the English the line was put for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NetworkLine {
    pub of: String,
    pub name: String,
    pub english: String,
    pub line: String,
}
/// What the view's network has for the app's own sentences: each language, by its own name where the network says that,
/// and what it says in the one wanted most.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NetworkWords {
    pub languages: Vec<(String, Option<String>)>,
    pub said: Option<NetworkSaid>,
}
/// A network's words for the app in one language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NetworkSaid {
    pub language: String,
    pub numbers: NumbersWritten,
    pub lines: Vec<NetworkLine>,
}
/// What this device read that the account's record does not hold yet, a page of it, and `taken`, the last read number of that record this device took in (0: none).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadsOwed {
    pub taken: u64,
    #[serde(deserialize_with = "crate::codec::kinds")]
    pub marks: Vec<ReadMark>,
}
/// What the account's record holds past what this device had taken in, through read number `through`.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ReadsTaken {
    pub through: u64,
    pub marks: Vec<ReadMark>,
}
/// One of `host.reads_owed`'s marks as the record is to keep it: the 32-byte name its row stands under and the bytes only this person's devices open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SealedMark {
    pub mark: ReadMark,
    pub place: [u8; 32],
    #[serde(with = "crate::codec::bin")]
    pub sealed: Vec<u8>,
}
/// This network's device key on this device, as `host.key` hands it: one value per state of the key, so a view never reads the state off the signer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum KeyState {
    /// Nothing has asked for the key yet.
    Closed,
    /// The host is opening the key from the OS key store.
    Opening,
    /// The key is open; it signs as this public key, in hex.
    Open(String),
    /// The key waits for the person's password.
    Password,
    /// The key is locked until the person unlocks it.
    Locked,
    /// The key could not be opened, for this reason.
    Failed(String),
    /// This device holds no key for this account, and none will open here: whoever is here only reads.
    Absent,
}
#[doc(hidden)]
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeAnswer {
    pub key: String,
    pub label: String,
    pub typed: bool,
}

/// What a [`Notification`] is to the app and to a push server that carry
/// it: they know a call from a notice by this alone, never by its program.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum NoticeKind {
    /// Shown and logged.
    #[default]
    Notice,
    /// Someone is calling: it rings, its `link` answers, and its
    /// `end_link` is opened when the system's call screen ends it.
    Call,
}
/// What the host did with a [`Notification`].
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Delivery {
    /// Logged, and a banner was raised.
    Banner,
    /// Logged in the centre only: no banner (not yet allowed, silenced,
    /// in front, over the burst limit, or banners are off).
    Logged,
    /// The person blocked this view's notices: dropped, not logged.
    Blocked,
}

/// One camera, as `camera.devices` lists it: `id` is what a camera
/// piece's `device` names it by, `name` what a picker shows, `default`
/// whether the system picks it when a piece names none, `facing` which way
/// it looks. An id is the host's, good while the camera stays plugged in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CameraDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
    #[serde(default)]
    pub facing: Facing,
}
/// Which way a camera looks, as the system says.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Facing {
    /// At the person in front of the screen: a laptop's built-in camera, a
    /// phone's selfie camera.
    Front,
    /// Away from the person: a phone's or tablet's main camera.
    Back,
    /// Not part of the machine: a USB or network camera, which looks
    /// wherever it is put. Also a camera the system says nothing of.
    #[default]
    External,
}
/// One microphone or speaker, as `microphone.devices` lists it: `id` is
/// what a microphone piece's `device` (an input) or `output` (an output)
/// names it by, `name` what a picker shows, `default` whether the system
/// picks it when a piece names none, `kind` what it is. An id is the
/// host's, good while the device stays plugged in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
    #[serde(default)]
    pub kind: AudioKind,
}
/// What an audio device is, as the system says: where an output plays, or
/// which set an input belongs to. A microphone piece's `monitor` howls
/// through a `Speaker`, and not through `Headphones`.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum AudioKind {
    /// A loudspeaker: the computer's own, a phone's at its foot, a set of
    /// speakers plugged in. The microphone hears what it plays.
    Speaker,
    /// A phone's earpiece, held to the ear.
    Earpiece,
    /// Headphones or a headset, wired or Bluetooth; for an input, the
    /// headset's microphone.
    Headphones,
    /// Anything else, or a device the system says nothing of: a line in or
    /// out, a built-in or USB microphone.
    #[default]
    Other,
}
/// `microphone.devices`: the microphones (`inputs`) and the speakers
/// (`outputs`) the host can open.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct AudioDevices {
    pub inputs: Vec<AudioDevice>,
    pub outputs: Vec<AudioDevice>,
}

// ---------- live: tracks through the connected node, off consensus ----------

/// What a view publishes or subscribes to. `room` is the view's, one line
/// of plain text (no control character, bidi control or line separator);
/// the host stamps `<chain>/<program>/` in front, so a view names only its
/// own program's rooms, and the whole is at most 192 bytes. `name` is
/// `/`-separated, at most 128 bytes, no segment empty or `..`
/// (`presence/42`, `doc`). Either out of its rule is refused
/// `malformed_request`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LiveTrack {
    pub room: String,
    pub name: String,
}

/// Why `room` can be no live room, as [`LiveTrack::check`] says it of a track's.
pub fn check_live_room(room: &str) -> Result<(), &'static str> {
    let plain = |c: char| {
        !(c.is_control()
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            || matches!(c, '\u{2028}' | '\u{2029}'))
    };
    let holds =
        !room.is_empty() && room.len() <= program::live::MAX_NAMESPACE && room.chars().all(plain);
    match holds {
        true => Ok(()),
        false => Err("a live room is one line of plain text"),
    }
}

impl LiveTrack {
    /// Why the track is out of its rule, as far as it can be told without
    /// the chain and the program the host stamps in front of `room`; `Ok`
    /// when it holds. A host checks the stamped room's length on top.
    pub fn check(&self) -> Result<(), &'static str> {
        check_live_room(&self.room)?;
        let segments_hold = self
            .name
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "..");
        if self.name.len() > program::live::MAX_TRACK_NAME || !segments_hold {
            return Err("a live track's name is `/`-separated segments, none empty or `..`");
        }
        Ok(())
    }
}

/// How a track's objects travel, chosen at `live.publish` for the track's
/// life. `Stream`: ordered and reliable within a group, groups independent,
/// the latest group replayed to a late subscriber. `Datagram`: unordered,
/// unreliable, the newest wins, the newest object replayed.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum LiveMode {
    Stream,
    Datagram,
}

/// `live.publish`'s request. `priority` is the track's, 0 highest, 128 the
/// default: the node sends a subscriber's higher-priority tracks first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LivePublish {
    pub track: LiveTrack,
    pub mode: LiveMode,
    pub priority: u8,
}

/// Items of a `live.publish` subscription: the track is up while the
/// subscription lives; dropping it unpublishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Publishing {
    /// The room's program has not granted this account the track yet: the
    /// node holds the ask and takes it on the block that writes the grant,
    /// and what the view sends onto the track meanwhile goes out then. Told
    /// each time the ask starts to wait: when first asked, and when a
    /// reconnect asks again while no row covers it.
    Waiting,
    /// How many are listening (every node counted), told each time it
    /// moves: a track no one subscribes to hears none. 0: stop producing
    /// what costs; a rise in stream mode: start a new group (a keyframe, a
    /// full state), so the newcomer has one to start from.
    Subscribers(u32),
    /// Stream mode: the host could not take an object of `group` (the
    /// track's queue to the node is full) and abandoned the group, never a
    /// single object: the node ends it short for every subscriber
    /// (`GroupEnd { complete: false }`), and what the view sends onto
    /// `group` from now on is dropped. Told once per group. Start a newer
    /// group with a full state (a keyframe); it starts clean. In datagram
    /// mode a full queue drops its oldest datagram, the newest wins, and
    /// nothing is told.
    Cut { group: u64 },
}

/// `live.send`'s request: one object. `group` must not decrease per track,
/// and an object of a newer group closes the one before it. In stream mode
/// `end` closes the group after this object, and an empty `body` with `end`
/// closes it adding none; `object` is ignored (objects are in send order).
/// In datagram mode `object` numbers the object within its group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LiveSend {
    pub track: LiveTrack,
    pub group: u64,
    pub object: u32,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
    pub end: bool,
}

/// `live.subscribe`'s request: the track, and where in it to start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LiveSubscribe {
    pub track: LiveTrack,
    pub from: LiveStart,
}

/// Where a subscription starts in its track, as the node names it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum LiveStart {
    /// The group the node holds first (a late joiner's state), then
    /// everything new.
    Latest,
    /// Only what is published from now on. In stream mode the group in
    /// flight is passed over, and each later one is heard from its first
    /// object; in datagram mode every datagram from now on.
    Next,
}

/// Items of a `live.subscribe` subscription.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum LiveItem {
    /// The room's program has not granted this account the track yet: the
    /// node holds the ask, and `Opened` follows on the block that writes
    /// the grant. Told each time the ask starts to wait, as
    /// [`Publishing::Waiting`] is.
    Waiting,
    /// The track as the node has it: who publishes it, how, and the group
    /// the node replays first. Comes again when the host opened the track
    /// anew (a reconnect, a publisher that published it again): what was
    /// built from the items before it starts over.
    Opened {
        by: u64,
        mode: LiveMode,
        latest: Option<u64>,
    },
    Object {
        group: u64,
        object: u32,
        #[serde(with = "crate::codec::bin")]
        body: Vec<u8>,
    },
    /// A stream-mode group closed (`end` on the publisher's side,
    /// `complete`) or was cut short.
    GroupEnd { group: u64, complete: bool },
}

/// Items of a `live.tracks` subscription.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Watching {
    /// The room's program has not granted this account watching the room
    /// yet: the node holds the ask, and the announces follow on the block
    /// that writes the grant. Told each time the ask starts to wait, as
    /// [`Publishing::Waiting`] is.
    Waiting,
    /// A track of the room came up or went down.
    Announce(LiveAnnounce),
}

/// One track of a room, up or down. A person's presence is their own track
/// being up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LiveAnnounce {
    pub name: String,
    pub by: u64,
    pub mode: LiveMode,
    pub up: bool,
}

/// One key of a session's state and its value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SessionEntry {
    #[serde(with = "crate::codec::bin")]
    pub key: Vec<u8>,
    #[serde(with = "crate::codec::bin")]
    pub value: Vec<u8>,
}

/// One key a session's tick changed: its new value, or `None` where it deleted it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SessionWrite {
    #[serde(with = "crate::codec::bin")]
    pub key: Vec<u8>,
    #[serde(with = "crate::codec::bin")]
    pub value: Option<Vec<u8>>,
}

/// What happened for one player at a tick: its host's input track came up, it sent an
/// input (the key that signed it and its seq, as `session.send` answered them), or its
/// track went down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SessionEvent {
    Joined,
    Sent {
        seq: u64,
        #[serde(with = "crate::codec::bin")]
        key: Vec<u8>,
        #[serde(with = "crate::codec::bin")]
        body: Vec<u8>,
    },
    Left,
}

/// One input of a session's tick: whose it is and what happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SessionInput {
    pub account: u64,
    pub event: SessionEvent,
}

/// Items of a `session.watch` subscription, each checked by the host first: signed by the
/// node the sessions role names the session's leader, and its state's root the one it
/// names. `at_micros` is when the host took the object, on the clock
/// `Event::AnimationFrame` and `window.event_at` read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SessionItem {
    /// The whole state at `tick`, sent when the host can't show it continues what it told
    /// before (the first item, a new leader, another root, or a reconnect): start over from it.
    Reset {
        tick: u64,
        state: Vec<SessionEntry>,
        at_micros: u64,
    },
    /// One tick after it: the inputs it ran, in order, and the keys they changed.
    Tick {
        tick: u64,
        #[serde(deserialize_with = "crate::codec::kinds")]
        inputs: Vec<SessionInput>,
        writes: Vec<SessionWrite>,
        at_micros: u64,
    },
    /// What the host could not take: an object that failed its check, or a
    /// `session.send` that did not reach the track. The subscription goes on.
    Rejected { reason: String },
    /// The host is opening the state track again (the connection dropped, the node opened it
    /// anew, or its leader went off air): nothing is told until the `Reset` that follows. The
    /// watch and its sends go on.
    Reopening,
}

/// `session.send`'s request: one input to the room's session, as this view's program
/// reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SessionSend {
    pub room: String,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
}

/// `session.send`'s answer: the key that signed the input and its seq, which the tick that
/// runs it names in its [`SessionEvent::Sent`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Queued {
    #[serde(with = "crate::codec::bin")]
    pub key: Vec<u8>,
    pub seq: u64,
}

/// What a code blob says of its view: `blob.manifest`'s answer. A program's
/// code carries its view in the `ducktape.view` section; a view-only
/// entry's blob is the view itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Manifested {
    /// the blob's body, in bytes
    pub size: u64,
    /// `None` for a program whose code carries no view
    pub view: Option<CarriedView>,
}
/// The view a blob carries, by size, and what its manifest declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CarriedView {
    /// the view's bytes (the section's, or the whole blob's for a view-only
    /// entry)
    pub size: u64,
    /// `None` where this host cannot read it: no manifest section, a shape
    /// it does not know, or a capability it does not know.
    pub manifest: Option<crate::manifest::Manifest>,
}

fn is_what_the_blob_says(found: &Option<Manifested>) -> bool {
    let Some(found) = found else {
        return false;
    };
    let view = found.view.as_ref();
    view.is_none_or(|view| view.manifest.is_some())
}

/// `blob.section`'s ask: a blob by `sha256:<hex>` or `sha1:<hex>` id, and the name of the
/// custom section to read from it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SectionAsk {
    pub id: String,
    pub name: String,
}
/// `blob.section`'s answer for a blob the node holds: the named section's payload, `None` where
/// the blob carries no section by that name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Sectioned {
    pub section: Option<Vec<u8>>,
}
/// `host.methods`'s answer: the wire level this host reads, and by name what it does on this device.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Hosted {
    pub level: u32,
    pub kinds: Vec<String>,
}

impl Hosted {
    // Whether this host answers `kind` (`host.float`).
    pub fn has(&self, kind: &str) -> bool {
        self.kinds.iter().any(|known| known == kind)
    }

    pub fn is_older_than(&self, kind: MethodKind) -> bool {
        !self.has(kind.name) && self.level < kind.since
    }

    pub fn draws(&self, node: crate::NodeKind) -> bool {
        match self.level < crate::BODIES_LEVEL {
            true => self.level >= node.since(),
            false => self.has(&node.listed()),
        }
    }

    pub fn carries_out(&self, command: crate::WebCommandKind) -> bool {
        self.has(&command.listed())
    }

    pub fn draws_svg_pictures(&self) -> bool {
        self.level >= crate::SVG_PICTURE_LEVEL
    }

    /// Whether this app signs what keeps a person's devices together with nobody looking (`key.keep`).
    pub fn keeps_devices(&self) -> bool {
        self.has(KeepDevice::KIND)
    }

    pub fn signs_for_program(&self) -> bool {
        self.has(SignForProgram::KIND)
    }

    /// Whether this app has a key ask for its person each time it signs (`host.guard`, `op.guard`, `op.submit_each`).
    pub fn checks_its_person(&self) -> bool {
        self.has(WatchGuard::KIND)
    }

    pub fn signs_recovery_seals(&self) -> bool {
        self.level >= crate::RECOVERY_SEAL_LEVEL
    }

    pub fn frames_hear(&self) -> bool {
        self.level >= crate::FRAME_ASK_LEVEL
    }

    pub fn draws_found_marks(&self) -> bool {
        self.level >= crate::FOUND_MARK_LEVEL
    }

    pub fn draws_code_blocks(&self) -> bool {
        self.level >= crate::CODE_BLOCK_LEVEL
    }

    pub fn takes_in(&self) -> bool {
        self.level >= crate::TAKE_IN_LEVEL
    }

    pub fn takes_done(&self) -> bool {
        self.level >= crate::DONE_LEVEL && self.has(HostNavigate::KIND)
    }

    pub fn tells_pictures(&self) -> bool {
        self.level >= crate::PICTURE_LEVEL
    }

    pub fn records_takes(&self) -> bool {
        self.has(crate::TAKES)
    }

    pub fn puts_offered(&self) -> bool {
        self.has(PUTS_OFFERED)
    }

    /// Whether a file goes up sealed here ([`BlobBody::Sealed`]) and is opened again ([`BlobUnseal`]).
    pub fn seals_files(&self) -> bool {
        self.has(BlobUnseal::KIND)
    }

    /// Whether a link opens beside the view here ([`LinkPlace::Beside`]).
    pub fn opens_beside(&self) -> bool {
        self.has(LinkVisit::KIND) || self.has(former::LinkPane::KIND)
    }

    pub fn draws_field_tokens(&self) -> bool {
        self.level >= crate::DRAWN_TOKEN_LEVEL
    }

    /// Whether a field may claim Tab here: a host from before refuses the frame that holds one.
    pub fn gives_up_tab(&self) -> bool {
        self.level >= crate::TAB_CLAIM_LEVEL
    }

    pub fn draws_text_ranges(&self) -> bool {
        self.level >= crate::DRAWN_RANGE_LEVEL
    }

    /// Whether a finger selects in a field that is only read here as in one that is written.
    pub fn selects_where_only_read(&self) -> bool {
        self.level >= crate::READ_SELECT_LEVEL
    }

    /// Whether a node may be pulled down here ([`crate::Pans::Down`]): a host from before reads no way
    /// and sends it every scroll over it.
    pub fn pulls_down(&self) -> bool {
        self.level >= crate::PULL_DOWN_LEVEL
    }
}

/// `host.methods`: what this host answers ([`Hosted`]), so a view asks before it offers what needs
/// a kind. Answered to every view, whatever its manifest declares: it grants nothing. Its bytes are
/// borsh and its shape never changes: each side reads it before it knows the other's level.
pub struct HostMethods;
impl sealed::Sealed for HostMethods {}
impl Method for HostMethods {
    const KIND: &'static str = "host.methods";
    const SINCE: u32 = 1;
    type Request = ();
    type Reply = Hosted;
    fn encode_request(_: &()) -> Vec<u8> {
        Vec::new()
    }
    fn decode_request(_: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn encode_reply(reply: &Hosted) -> Vec<u8> {
        encode(reply)
    }
    fn decode_reply(bytes: &[u8]) -> Result<Hosted, String> {
        decode(bytes)
    }
}

/// One stream opened to a node on a lane under the view's own program, `body` written on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LaneCall {
    #[serde(with = "crate::codec::bin")]
    pub node: Vec<u8>,
    pub lane: String,
    #[serde(with = "crate::codec::bin")]
    pub meta: Vec<u8>,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
}

/// `lane.follow`'s request: a stream opened to `node` on `lane`, which belongs to the program its
/// name begins with, and what it asks there, in words of that program's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LaneFollow {
    pub lane: String,
    #[serde(with = "crate::codec::bin")]
    pub node: Vec<u8>,
    #[serde(with = "crate::codec::bin")]
    pub ask: Vec<u8>,
}

/// What comes of a followed lane: what its far end says, in pieces cut anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum LaneHeard {
    /// A stream is open, and what follows is what the far end says on it from its first byte. It comes
    /// again whenever the way it came by went, the app's connection to its node or a link of the app's
    /// own to the far end, since the app then opens another.
    Opened,
    Bytes(#[serde(with = "crate::codec::bin")] Vec<u8>),
    /// The far end said all it had to: the last item.
    Finished,
}

/// `voice.open`'s ask: call `call` of this view, on the app's one voice I/O. `input` and `output`
/// pick its microphone and speaker for every call the app plays; `None` keeps the one a call
/// already up is on, else the system's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceOpen {
    pub call: u64,
    pub input: Option<String>,
    pub output: Option<String>,
    pub channel: String,
}

/// What a voice call tells its view, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum VoiceItem {
    /// The host's WebRTC offer, for the view to have answered.
    Offer { sdp: String },
    /// Media and the data channel are up.
    Connected,
    /// One text message the peer sent on the data channel.
    Event(String),
    /// The microphone failed or was refused, in the host's words; the call stays up.
    Microphone { problem: String },
    /// The peer or the network ended the call.
    Closed { reason: String },
    /// The network dropped and the call is finding a path again; `Connected` follows once it has.
    Reconnecting,
    /// A joined room's people by account, those of them speaking now, and how many ms of input audio the call had sent then.
    Room {
        here: Vec<u64>,
        speaking: Vec<u64>,
        at_ms: u64,
    },
    /// What is wrong with the speaker, in the host's words, until another says otherwise: why
    /// nothing sounds, or that the call plays on the system's own while the one picked is not
    /// there; empty once nothing is. The call stays up. To a view that reads it
    /// ([`crate::VOICE_SPEAKER_LEVEL`] on); an older one hears a problem as a `Microphone` one that
    /// names the speaker.
    Speaker { problem: String },
}

/// `voice.seal`'s ask: call `call`'s offer sealed to node `node` for program `program`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceSeal {
    pub call: u64,
    #[serde(with = "crate::codec::bin")]
    pub node: Vec<u8>,
    pub program: String,
}

/// What `voice.seal` answered: the offer sealed to the node, and the call's one-time key its answer is sealed to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceSealed {
    #[serde(with = "crate::codec::bin")]
    pub offer: Vec<u8>,
    #[serde(with = "crate::codec::bin")]
    pub to: Vec<u8>,
}

/// `voice.accept`'s ask: call `call`'s answer, sealed to the key `voice.seal` named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceAccept {
    pub call: u64,
    #[serde(with = "crate::codec::bin")]
    pub sealed: Vec<u8>,
}

/// `voice.send`'s ask: one text message onto call `call`'s data channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceSend {
    pub call: u64,
    pub event: String,
}

/// `voice.mute`'s ask: call `call`'s microphone muted or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceMute {
    pub call: u64,
    pub muted: bool,
}

/// `voice.farewell`'s ask: the text call `call` puts on its data channel as the host hangs it up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceFarewell {
    pub call: u64,
    pub event: String,
}

/// `voice.output`'s ask: call `call` plays on `output`, an id `microphone.devices` lists, or the system's default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceOutput {
    pub call: u64,
    pub output: Option<String>,
}

/// `voice.lend`'s ask: this view's room `room` lent to one voice call of a view of program `to`,
/// whose audio the host publishes as this view's track `track` in it. The call hears the room's
/// tracks whose names start with one of `hears` (`mic/`), mixed, and never `track` itself; the
/// joining view publishes `tracks` of the room itself, as this view's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceLend {
    pub room: String,
    pub track: String,
    pub to: String,
    pub hears: Vec<String>,
    pub tracks: Vec<String>,
}

/// What a lent room tells the view that lent it, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum VoiceLent {
    /// A voice call took the room: its audio is on the lent track from now.
    Claimed,
    /// The call that took the room ended, in the host's words; the lend is over.
    Ended { reason: String },
}

/// `voice.join`'s ask: call `call` of this view, hearing the room `room` of program `program` that
/// a view of that program lent to this one, and speaking on the track it lent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct VoiceJoin {
    pub call: u64,
    pub channel: String,
    pub program: String,
    pub room: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Signing {
    pub purpose: String,
    #[serde(with = "crate::codec::bin")]
    pub message: Vec<u8>,
}
/// What `link.press` did with a press on a link in a view's text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Pressed {
    /// The secondary modifier was held: the host opened the link in a pane.
    Opened,
    /// Nothing opened: the view previews the link, by the press's place in the window if a pointer made it.
    Preview { at: Option<(f32, f32)> },
}
/// Where a [`Visit`] opens its link, unless a view of its program is in a live room: that one is handed it.
/// A press with the secondary key held (⌘ on a Mac, Ctrl elsewhere) says more than the place named: it
/// opens to the right of the view, which stays and keeps the keys, and with Shift too in front of it.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum LinkPlace {
    /// Where the view stands.
    #[default]
    Here,
    /// In a new pane beside the view and in front (a phone: over it, Back returning to it).
    Beside,
    /// In a window of its own; the one an earlier visit opened for the same link comes forward
    /// instead. A host with one window (a phone) opens it here.
    Window,
    /// Open a local view over the current one in the app's frame ([`crate::CARD_LEVEL`]); other links open normally.
    Card,
}
impl PutBlobs {
    /// Whether the put holds what the node offers ([`BlobBody::Offered`]).
    pub fn offered(&self) -> bool {
        let offered = |blob: &NewBlob| matches!(blob.body, BlobBody::Offered { .. });
        self.blobs.iter().any(offered)
    }
}

/// The email address a `mailto:` link leads to. One that brings a subject, words, a file or a second
/// address for the letter leads nowhere: what is written to somebody is its writer's alone.
pub fn mail_address(link: &str) -> Option<&str> {
    let address = link.strip_prefix("mailto:")?;
    let (name, domain) = address.split_once('@')?;
    let is_plain = |part: &str| {
        let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || b"._+-'".contains(&byte);
        !part.is_empty() && part.bytes().all(is_letter)
    };
    (is_plain(name) && is_plain(domain)).then_some(address)
}

/// What `link.visit` asks: a link, where it opens, and for the view in the app's sidebar slot its own
/// number for the visit, which `slot.showing_from` hands back with the item a visit `Here` opened.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Visit {
    pub link: String,
    pub place: LinkPlace,
    #[serde(default)]
    pub origin: Option<u64>,
}

impl Visit {
    pub fn to(link: impl Into<String>, place: LinkPlace) -> Self {
        Self {
            link: link.into(),
            place,
            origin: None,
        }
    }
}

/// How many bytes of `host.random` an id is made of ([`id_from`]).
pub const ID_BYTES: u32 = 16;

/// A fresh id of the view's own making: `prefix`, `-`, and the bytes drawn in hex.
pub fn id_from(prefix: &str, drawn: &[u8]) -> String {
    use std::fmt::Write;
    let mut id = format!("{prefix}-");
    for byte in drawn {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

/// What `code.open` hands the host: a whole text of code and its language (a fence's name or a file name).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CodeSource {
    pub text: String,
    pub language: String,
}
/// What `link.read` asks: the bytes of what a `duck://` link names (a file, a blob, a shared
/// service's answer) from `offset`, at most `limit`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LinkAsk {
    pub link: String,
    pub offset: u64,
    pub limit: u64,
}
/// A link's content as `link.read` read it: the bytes from the asked offset and where the next read starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LinkContent {
    pub status: u16,
    pub content_type: Option<String>,
    pub total: Option<u64>,
    #[serde(with = "crate::codec::bin")]
    pub body: Vec<u8>,
    pub next: Option<u64>,
}
/// What a web page says of itself, as `link.page` read it: its title, what it is about and its picture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LinkedPage {
    pub title: String,
    pub description: Option<String>,
    pub picture: Option<PagePicture>,
}
/// The picture a web page shows itself with, which the host drew anew as a JPEG, and its size in pixels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PagePicture {
    #[serde(with = "crate::codec::bin")]
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
/// What `link.catch` asks: the page to open, and the loopback address the browser comes back to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatchAsk {
    pub url: String,
    pub back: String,
}
methods! {
    also: [
        MethodKind::of::<NamedQuery>(),
        MethodKind::of::<NamedSubmit>(),
        MethodKind::of::<NamedChanges>(),
        MethodKind::of::<HostWidget>(),
        MethodKind::of::<HostMethods>(),
        PROGRAM_WATCH,
        CHAIN_ASK,
    ];
    /// `chain.status`: the connected node's status.
    ChainStatus, "chain.status", 1, (), NodeStatus;
    #[doc = "`invite.create`: spend a press and ask the person before a validator signs once. Declining gives `consent_refused`."]
    InviteCreate, "invite.create", 1, CreateInvite, Invite;
    /// `chain.blocks`: a page of finalized blocks, newest first.
    ChainBlocks, "chain.blocks", 1, BlockPage, BlockList;
    /// `chain.block`: one finalized block; `None` where the node has none by
    /// that name.
    ChainBlock, "chain.block", 1, BlockAsk, Option<Block>;
    ChainTx, "chain.tx", 1, TxAsk, Option<Located>;
    /// `blob.get`: a blob by `sha256:<hex>` or `sha1:<hex>` id, unframed;
    /// `None` where the node holds no blob by that id.
    BlobGet, "blob.get", 1, String, Option<Vec<u8>> => Option::is_some;
    // `blob.manifest`: what the view in a code blob declares, by the
    // blob's `sha256:<hex>` or `sha1:<hex>` id: the host reads the manifest
    // as it would to seat the view, without fetching the bytes into the
    // view. Any blob may be named, as with `blob.get`. `None` where the
    // node holds no blob by that id. A manifest this host cannot read says
    // something of the host, which the next one may read, so it does not last.
    BlobManifest, "blob.manifest", 1, String, Option<Manifested> => is_what_the_blob_says;
    /// `blob.section`: one custom section of a blob, read on the host as `blob.manifest` reads
    /// the blob, so the rest of its bytes never reach the view.
    BlobSection, "blob.section", 51, SectionAsk, Option<Sectioned> => Option::is_some;
    /// `blob.unseal`: from its answer on, and as long as this view runs, the host opens the blobs it
    /// names wherever a view of its program names one: `blob.get`, a picture, a video, a sound,
    /// `file.save`, `file.preview`, `file.shrink`, `clipboard.image`. A length the view names there is of
    /// the opened bytes. They stay sealed on the device's disk and to every other program's views.
    BlobUnseal, "blob.unseal", 124, Unseal, ();
    /// `link.read`: what a `duck://` link names, read off chain from the node that serves it
    /// (an egress link: a shared service's `GET`); refused for a link nothing serves so. A web
    /// address is no such link: `link` never fetches one, so what a view read cannot leave by it.
    LinkRead, "link.read", 23, LinkAsk, LinkContent;
    /// `host.session`: a subscription to [`Session`], an item per change.
    HostSession, "host.session", 1, (), Session;
    /// `host.visible`: whether a person has the view before them, an item per change: in sight, and in
    /// the window in front. One in plain sight in a window behind hears `false`, so what a view shows
    /// goes on whatever this says (`Event::Drawn` says when nothing of it is painted).
    HostVisible, "host.visible", 1, (), bool;
    /// `host.float`: this view's pane in a window of its own, laid out at
    /// the request's size and never under its minimum, kept above other
    /// windows where the platform can. Floating already: only `on_top` is
    /// applied. Honoured at a press or key in the view, as `link.visit` is,
    /// else refused [`refusal::NEEDS_GESTURE`]. The reply says what the
    /// host could do: `on_top` is false where it keeps no window on top
    /// (Wayland, always). A host that cannot float a pane (a phone) answers
    /// none of `host.float`, `host.unfloat` and `host.placement`:
    /// [`refusal::UNKNOWN_REQUEST`].
    HostFloat, "host.float", 1, Float, Placement;
    /// `host.unfloat`: the pane back onto the desk it left (the main
    /// window's when that one is gone). Nothing while not floating.
    HostUnfloat, "host.unfloat", 1, (), ();
    /// `code.open`: a text the host keeps parsed for this view, under the handle it answers.
    CodeOpen, "code.open", 44, CodeSource, u32;
    /// `code.close`: the host lets a `code.open` handle go.
    CodeClose, "code.close", 44, u32, ();
    /// `host.placement`: a subscription, an item per change of where this
    /// view's pane is ([`Placement`]); the first item is the state at
    /// subscribe. `host.float` itself, the host's own controls (keeping a
    /// window on top, putting a pane back) and the floated window's close
    /// each move it. Refused [`refusal::UNKNOWN_REQUEST`] at subscribe by a
    /// host that cannot float: a view that hears that hides its float
    /// control.
    HostPlacement, "host.placement", 1, (), Placement;
    /// `host.badge`: the count of things unread in the view, shown on its
    /// tab (the app words it "N unread").
    HostBadge, "host.badge", 1, i64, ();
    HostNetworkMark, "host.network_mark", 75, Option<[u8; 32]>, ();
    /// `host.network_away`: a subscription to how the app says that the view's network is away ([`NetworkAway`]), none
    /// while its node answers; an item per change.
    HostNetworkAway, "host.network_away", 132, (), Option<NetworkAway>;
    /// `host.words_wanted`: a subscription to what the app wants of its networks' words ([`WordsWanted`]), an item per change.
    HostWordsWanted, "host.words_wanted", 122, (), WordsWanted;
    /// `host.network_words`: what the view's network has now for the app's own sentences ([`NetworkWords`]).
    HostNetworkWords, "host.network_words", 122, NetworkWords, ();
    /// `link.visit`: a link opened ([`Visit`]). A `duck://` one opens in the app, where
    /// [`Visit::place`] says. An `https://` one opens in the view that declares
    /// [`Capability::Browse`] (as its `host.route`) when the app has one and a web view, else in the
    /// system browser, whatever the place. A `mailto:` one that is an address and nothing more
    /// ([`mail_address`]) opens an empty letter to it in the device's own mail app, on a host of
    /// [`crate::MAIL_LEVEL`]. Any other is refused `malformed_request`. Only a person's press or key
    /// in the view opens one, else `needs_gesture`; but the sidebar's own to a page of its network opens here while the app greets a new account and shows it nothing yet.
    LinkVisit, "link.visit", 102, Visit, ();
    /// `host.route`: a subscription, one item per `duck://` link opened into
    /// this view: the path after the view's own segment (`59` of
    /// `duck://<chain>/@owner/requests/59`). The route is delivered DECODED:
    /// the link spells each segment percent-encoded (`ducklink`), the host
    /// decodes it and joins the segments with `/`, so `forge%3Aweb%3A3/42`
    /// arrives as `forge:web:3/42`. A segment is nonempty, not `.` or `..`,
    /// and holds no `/` and no control character; the whole route is at most
    /// 256 bytes. A link that mounted the view is its first item. An empty route names no link: the
    /// person pressed the door the view stands behind, on it already or not (a phone's tab of its own
    /// that shows a view, from level 119), and the view shows its first place from the top.
    ///
    /// A conversations link to a resource whose type the view's manifest
    /// takes ([`crate::manifest::takes`]) has no segment of the view's own: it
    /// arrives as [`crate::manifest::Taken::route_for`] the view's level, the
    /// resource's kind and `:` (from [`crate::MARKED_TAKEN_LEVEL`]), its id, then
    /// each anchor part as `kind:id`, then the message's seq in decimal where
    /// the link names one (`room:channel-1/thread:7/9`, `room:channel-1/9`,
    /// `room:channel-1`), which [`crate::manifest::Taken::of_marked`] reads back;
    /// an older app hands it without the kind, and
    /// [`crate::manifest::Taken::of_taken`] reads either.
    ///
    /// The view that declares [`Capability::Browse`] gets, besides, each http(s)
    /// link the app opens into it, as the WHOLE address
    /// (`https://example.com/a?b`), at most 2048 bytes, held to the web
    /// piece's rule ([`crate::Node::Web`]): `https://`, or `http://` on this
    /// machine, no user name or password. One waits per view: a second link
    /// before the view reads the first replaces it.
    HostRoute, "host.route", 1, (), String;
    /// `host.showing`: the route this view shows now, in the grammar
    /// `host.route` hands it (`general` for a room `duck://<chain>/chat/general`
    /// opens); empty for none. The host judges a pane's place from what
    /// one turn of its view sent, so this and the `host.title` of the same
    /// place go in either order within that turn.
    HostShowing, "host.showing", 1, String, ();
    /// `clock.ticks`: an item per period, in milliseconds.
    ClockTicks, "clock.ticks", 1, i64, ();
    /// `host.log`: one line to the host's log.
    HostLog, "host.log", 1, String, ();
    #[doc = "`clipboard.read`: pasted text. Ask once instead of `clipboard.files` in the focused view's paste turn. A press alone gets `needs_gesture`."]
    ClipboardRead, "clipboard.read", 1, (), Clipboard;
    #[doc = "`clipboard.write`: put text on the clipboard on a press or key."]
    ClipboardWrite, "clipboard.write", 1, String, ();
    /// `notify.post`: hand the host a notice; it says what it did.
    NotifyPost, "notify.post", 1, Notification, Delivery;
    /// `notify.seen`: the reader has seen what this view posted under a
    /// tag; the host marks this view's rows under it read and takes down
    /// its standing banner. Another view's rows are never touched.
    NotifySeen, "notify.seen", 1, String, ();
    // `store.get`: the value this view keeps under a key on this device,
    // for the network and the key seated in hand (with no key seated, the
    // device's own); `None` where it keeps none. A view sees only its own
    // program's keys, only on the network it runs on and only for the key
    // it runs with: two accounts signed in on one device keep apart.
    StoreGet, "store.get", 1, String, Option<Vec<u8>>;
    /// `store.set`: keep a value under a key, or drop it with `None`.
    StoreSet, "store.set", 1, (String, Option<Vec<u8>>), ();
    /// `store.changes`: a subscription, one item per key another instance
    /// of this program (a pane's view, its notifier) changed on this device
    /// for the network in hand, once the value is kept: a `store.get` asked
    /// after the item reads it. A set of the value already kept changes
    /// nothing and is told to no one. An instance never hears its own sets.
    StoreChanges, "store.changes", 1, (), String;
    // `store.list`: the keys this view keeps under a prefix (empty: every
    // key), as `store.get` scopes them, in byte order. A host older than
    // this method refuses it `unknown_request`: a view reads that as
    // nothing kept and goes on with its defaults.
    StoreList, "store.list", 1, String, Vec<String>;
    /// `chain.heads`: a subscription, one item per finalized block, oldest
    /// first, from the tip at subscribe on. Heights may skip where the host
    /// could not fill a gap (a reconnect, a node with no archive); a view
    /// that must see every block reads the gap with `chain.blocks`.
    ChainHeads, "chain.heads", 1, (), Head;
    /// `program.describe`: an op as its program says a person reads it,
    /// from the `ducktape.describe` module in the program's current code;
    /// `None` where the code carries none or it cannot read these bytes.
    ProgramDescribe, "program.describe", 1, (String, Vec<u8>), Option<Description>;
    /// `host.title`: the name of the view's window, shown by the host
    /// beside the program's name, on one line; empty clears it. At most 80
    /// chars; the host trims longer names and drops control characters,
    /// bidi controls and line or paragraph separators. It names the place
    /// `host.showing` reports by the end of the same turn.
    HostTitle, "host.title", 1, String, ();
    /// `host.show`: bring up one of the host's own places ([`Place`]).
    /// Only a person's press or key in the view brings one up, as with
    /// [`LinkVisit`]: a request without one is refused `needs_gesture`. A
    /// host older than this method refuses it `unknown_request`.
    HostShow, "host.show", 1, Place, ();
    /// `live.publish`: a subscription that IS the published track; its
    /// items are [`Publishing`]: `Waiting` while the room's program has not
    /// granted the track, the subscriber count as it moves, and `Cut` when
    /// the host abandoned a stream group it could not queue. An object the
    /// host refused as `too_large` is an `Err` item that does not end it.
    /// It ends with a refusal
    /// (`not_granted`: the grant taken back; `publisher_gone`: the same
    /// account published the track again elsewhere; `duplicate_track`,
    /// `malformed_request`, `bad_proof`;
    /// [`refusal::LIVE_UNAVAILABLE`]). A reconnect publishes the track again
    /// on the new connection.
    LivePublishTrack, "live.publish", 1, LivePublish, Publishing;
    /// `live.send`: one object onto a track this view publishes. Answered
    /// only when it names no track the view publishes
    /// (`live_not_published`) or does not decode: a 60 Hz sender pays no
    /// reply per frame. A refused object is told on the track's
    /// `live.publish` subscription.
    LiveSendObject, "live.send", 1, LiveSend, ();
    /// `live.subscribe`: a subscription to a track; items [`LiveItem`]:
    /// `Waiting` while the room's program has not granted it, then
    /// [`LiveItem::Opened`] and what the track carries. Ends with a refusal
    /// (`track_ended`, `publisher_gone`, `unknown_track`; `not_granted`:
    /// this account's grant taken back; `malformed_request`, `bad_proof`;
    /// [`refusal::LIVE_UNAVAILABLE`]). A reconnect subscribes again from
    /// [`LiveStart::Latest`], and the next item is a fresh
    /// [`LiveItem::Opened`].
    LiveSubscribeTrack, "live.subscribe", 1, LiveSubscribe, LiveItem;
    /// `live.tracks`: a subscription to a room's track list; items
    /// [`Watching`]: `Waiting` while the room's program has not granted
    /// watching the room, then an `Announce` per track up at subscribe
    /// (`up: true`) and one per track that comes or goes after, each a
    /// track this account's grant lets it subscribe to: a grant that moves
    /// announces the tracks it adds (`up: true`) and drops (`up: false`),
    /// so the list holds what a fresh `live.tracks` would. It ends with a
    /// refusal (`not_granted`: the grant taken back; `malformed_request`,
    /// `bad_proof`; [`refusal::LIVE_UNAVAILABLE`]). A reconnect says every
    /// track that was up went down, then announces again what is up.
    LiveTracks, "live.tracks", 1, String, Watching;
    /// `session.watch`: a subscription to a room's session (`abi::session`), the room's
    /// program being this view's own; items [`SessionItem`], a `Reset` first. The node the
    /// sessions role names its leader is on air only once it has started the room: the watch
    /// waits for it, and for the next leader where one goes off air (`Reopening`). A host from
    /// before that ends the watch there, with `unknown_track` or `publisher_gone`. While it
    /// lives the host keeps this account's input track up, so the session's leader stamps
    /// it `Joined`; it drops the track as the subscription ends, and the leader stamps it
    /// `Left`. One per room per view: a second is refused `duplicate_track`. Ends with
    /// [`refusal::NO_SESSION`] where the sessions role holds none for the room or it ended,
    /// and with why its last leader could not run it where nobody leads it.
    SessionWatch, "session.watch", 18, String, SessionItem;
    /// `session.send`: one input to a room this view watches. The host numbers it past the
    /// last tick it heard from the leader and past the input before it, signs it as this view's
    /// statement and puts it on the input track, in the order the view asked, and answers
    /// [`Queued`] once it is queued there. An input sent before the view was told that its
    /// account `Joined` may be of the stay before and is then dropped, so a view says an
    /// intent it still holds again on its own `Joined` and on each `Reset`. The first send
    /// of a watch needs a press or key
    /// (`needs_gesture`); the ones after it, while the watch lives, do not. Refused
    /// `live_not_published` where the view watches no such room; a send that does not
    /// reach the track is told as `SessionItem::Rejected`.
    SessionSendInput, "session.send", 18, SessionSend, Queued;
    /// `camera.devices`: the cameras the host can open, as listed now
    /// (ask again after a piece reports one `Gone`). A host that captures
    /// nothing does not answer it: [`refusal::UNKNOWN_REQUEST`].
    CameraDevices, "camera.devices", 1, (), Vec<CameraDevice>;
    /// `microphone.devices`: the microphones and speakers the host can
    /// open, as listed now. A host that captures nothing does not answer
    /// it: [`refusal::UNKNOWN_REQUEST`].
    MicrophoneDevices, "microphone.devices", 1, (), AudioDevices;
    /// `microphone.chime`: the host's test chime (0.6 s, two notes) on a
    /// speaker, by an output id `microphone.devices` listed (`None`: the
    /// system's), answered once it has sounded. Apart from any microphone
    /// piece: the speaker test works muted. Refused
    /// [`refusal::HOST_FAULT`] when the speaker does not play; a host that
    /// plays nothing does not answer it: [`refusal::UNKNOWN_REQUEST`].
    MicrophoneChime, "microphone.chime", 1, Option<String>, ();
    /// `file.pick`: the person picks files on this device in the system's
    /// own picker ([`Pick`]), answered with each one picked ([`Picked`]);
    /// cancelled, none. Only a press or key opens the picker: a request
    /// without one is refused `needs_gesture`. A host
    /// whose system has no picker, or a pick it cannot open (one that is
    /// not a file), is refused [`refusal::HOST_FAULT`], naming the file by
    /// its name alone.
    FilePick, "file.pick", 1, Pick, Vec<Picked>;
    // `op.put`: the blobs of a [`PutBlobs`] put on the network as one
    // bundle in the person's name, answered once the network holds the
    // bundle (the blobs role's `Held`), so an op naming them may follow at
    // once. The answer is each blob's sha256 digest, in order, of the blob
    // framed with its kind (`<kind> <len>\0<body>`, as `program::blob_id`
    // makes it): `BlobId::Sha256(digest)` is the id an op names (files'
    // `Content::Chunks`), and `sha256:<hex>` the same id as `blob.get`
    // reads it.
    //
    // The host frames each blob and sends the bytes on the node's blob
    // upload: the bundle's op, signed by the person's key to the program
    // the blobs role binds, carries each blob's id, length and kind, never
    // its bytes. A blob may be of any size: the host moves its bytes to the
    // node in parts as the upload takes them, which the view never sees. A
    // [`BlobBody::Picked`] slice goes from the file to the node, never
    // through the view. A [`BlobBody::Offered`] one goes from the node's own
    // archive, or its release channel, and never to the device: such a put
    // tells no `Sent` and holds nothing but offered blobs, and a core binary
    // the network holds already is not put again. The method is an op (`op`);
    // its picked bodies name handles only `file.pick` (`file`) makes. The host
    // builds the op
    // itself, so a view can only ask it to keep bytes, and no confirm card
    // asks: as for an op to a program bound to no role, the person's press
    // that sent them is the yes. A held blob stays, and anyone may read it
    // by its id.
    //
    // Refused [`refusal::MALFORMED_REQUEST`]: no blob, a kind that is not
    // one word, a slice past the file's size as picked, or an offered blob
    // beside one that is not.
    // [`refusal::HOST_FAULT`]: a picked file that cannot be read, or whose
    // size changed since the pick. [`refusal::SESSION_LOCKED`]: no key is
    // unlocked to sign it. `anchor`: no block carried the put by the last
    // its frame may land at. [`refusal::NODE_FAILED`]: the node stopped
    // telling its blocks or changes before the bundle was held. The
    // node's refusals and the blobs program's (a key with no account) pass
    // on as they came. To put again is safe: the same blobs are the same
    // ids, in a bundle of their own. The answer waits as long as the
    // network takes to hold the bundle.
    OpPut, "op.put", 1, PutBlobs, Putting;
    /// `op.allow`: the person's one yes, under a press, to this view's ops on the role program it
    /// names, for as long as the view is open; answered once given.
    OpAllow, "op.allow", 40, String, ();
    // `op.bulk`: the steps as one frame of the seated key, run in order and kept all or none, the
    // person confirming every step on one card where any step needs one ([`Bulked`]).
    OpBulk, "op.bulk", 88, Vec<BulkStep>, Bulked, Bulked::refused;
    FileRelease, "file.release", 1, Vec<u64>, ();
    FileSave, "file.save", 1, SaveFile, bool;
    FileSaveBytes, "file.save_bytes", 114, SaveBytes, bool;
    #[doc = "`clipboard.files`: pasted text and file or picture handles. Ask once instead of `clipboard.read` in the focused view's paste turn. A press alone gets `needs_gesture`."]
    ClipboardFiles, "clipboard.files", 1, (), Pasted;
    // `file.read`: `len` bytes from `offset` of a file the view holds, by
    // the handle `file.pick`, `clipboard.files` or a drop gave it: any
    // file, of any kind and any size, read as it is, at any offset, as
    // much as the view asks. The answer is exactly those bytes. No press is
    // needed: the person's pick, paste or drop already chose the file.
    // Refused [`refusal::MALFORMED_REQUEST`]: a handle the view does not
    // hold, or a range past the file's size as held.
    // [`refusal::HOST_FAULT`]: the file cannot be read, or its size changed
    // since it was held.
    FileRead, "file.read", 3, ReadFile, Vec<u8>;
    CallLane, "lane.call", 43, LaneCall, Vec<u8>;
    /// `lane.follow`: hears what a node goes on saying on a lane of the view's own program, or on
    /// one of another program's that its own view shares ([`crate::manifest::shared_lanes`]); any
    /// other is refused [`refusal::NOT_SHARED`]. The host signs the ask as the seated account, with
    /// no press, in words good for this node, lane and ask alone (`program::lane_follow`), and the
    /// far end's program judges who may hear. It comes over a link of the app's own to that node where
    /// one holds, else through the connected node, and once that way goes the stream is opened again
    /// ([`LaneHeard::Opened`]). One that breaks otherwise is refused [`refusal::LANE_BROKEN`], which is
    /// its last item.
    FollowLane, "lane.follow", 121, LaneFollow, LaneHeard;
    VoiceConnect, "voice.open", 9, VoiceOpen, VoiceItem;
    VoiceSendEvent, "voice.send", 9, VoiceSend, ();
    VoiceMuting, "voice.mute", 9, VoiceMute, ();
    VoiceSealOffer, "voice.seal", 38, VoiceSeal, VoiceSealed;
    VoiceAcceptAnswer, "voice.accept", 38, VoiceAccept, ();
    VoiceFarewellEvent, "voice.farewell", 40, VoiceFarewell, ();
    VoiceOutputRoute, "voice.output", 42, VoiceOutput, ();
    HostRandom, "host.random", 4, u32, Vec<u8>;
    StoreSecretGet, "store.secret_get", 4, String, Option<Vec<u8>>;
    StoreSecretSet, "store.secret_set", 4, (String, Option<Vec<u8>>), ();
    HostDebug, "host.debug", 5, (), bool;
    #[doc = "`perf.views`: at most the calling pane's own costs, with no app memory or next cursor."]
    PerfViews, "perf.views", 13, PerfAsk, PerfPage;
    PerfRecord, "perf.record", 13, (), bool;
    KeySign, "key.sign", 7, Signing, Vec<u8>;
    ChainFacts, "chain.facts", 7, FactsAsk, FactsPage;
    /// `chain.door`: where one halo answers this app, and which halo it is; `None` where no halo
    /// stands there.
    ChainDoor, "chain.door", 96, HaloAt, Option<HaloDoor>;
    ChainTxs, "chain.txs", 7, TxRange, TxPage;
    FilePreview, "file.preview", 8, PreviewFiles, bool;
    #[doc = "`clipboard.image`: put a picture from the network on the clipboard on a press or key."]
    ClipboardImage, "clipboard.image", 17, SaveFile, ();
    /// `link.press`: a press on a link in a view's text. With the secondary modifier held (⌘ on a
    /// Mac) the host opens it beside the view as a `link.visit` would and answers [`Pressed::Opened`];
    /// otherwise it opens nothing and answers [`Pressed::Preview`]; `unknown_request` before.
    LinkPress, "link.press", 31, String, Pressed;
    /// `voice.lend`: a subscription that IS the lend of this view's room to one voice call that a
    /// view of program `to` joins (`voice.join`); dropping it ends that call. The host publishes
    /// the call's audio as the lent track while it is claimed. `unknown_request` before.
    VoiceLendRoom, "voice.lend", 43, VoiceLend, VoiceLent;
    /// `voice.join`: `voice.open` whose call hears a room lent to this view's program (its
    /// people's microphones mixed with this person's) and speaks on the lent track as well as
    /// the speaker, telling [`VoiceItem::Room`]. Refused `malformed_request` when no lend of
    /// that room waits for this view's program; `unknown_request` before.
    VoiceJoinRoom, "voice.join", 43, VoiceJoin, VoiceItem;
    /// `slot.windows`: a subscription for the view seated in the app's sidebar slot: every window and the item each pane shows, an item per change, the first at subscribe.
    WatchSlotWindows, "slot.windows", 45, (), SlotWindows;
    /// `slot.rail`: a subscription for the slot's view: the rail as it stands, an item per change, the first at subscribe.
    WatchSlotRail, "slot.rail", 45, (), SlotRail;
    /// `slot.unread`: a subscription for the slot's view: each item with notices that show as new ([`SlotUnread`]), with how many, an item per change, the first at subscribe.
    WatchSlotUnread, "slot.unread", 65, (), SlotUnread;
    /// `slot.findable`: the slot's view hands the host the rows Search matches under Items, replacing the ones it handed before.
    SetSlotFindable, "slot.findable", 45, SlotFindable, ();
    /// `host.items`: a subscription, one item per link the host is about to open into this program: the view answers its item with `host.item`.
    WatchItemAsks, "host.items", 45, (), ItemAsk;
    /// `host.item`: the item a `host.items` ask's route belongs to, in `host.showing`'s grammar. For
    /// a place a conversation sits at, it is the path that place's program names in its
    /// conversations label, the item a notice about the place is filed under. A route that names
    /// none of the program's items is answered with an empty item.
    AnswerItem, "host.item", 45, ItemIs, ();
    /// `slot.listed`: a subscription for the slot's view: the programs on this network whose notifier answers `slot.list`, an item per change, the first at subscribe.
    WatchSlotListed, "slot.listed", 45, (), SlotListed;
    /// `slot.list`: a subscription for the slot's view: the first rows of a program's list, which that program's notifier answers, an item each time they move.
    SlotList, "slot.list", 45, ListAsk, Listing;
    /// `notify.lists`: a subscription for a notifier: each ask of its program's list opening and closing; it answers an open ask with `notify.list`, and again each time its rows move.
    WatchListAsks, "notify.lists", 45, (), ListAsked;
    /// `notify.list`: a notifier's rows for an open `notify.lists` ask.
    AnswerList, "notify.list", 45, ListAnswer, ();
    /// `slot.close`: the slot's view closes every pane of its network, in any window, that shows this item.
    CloseSlotItem, "slot.close", 45, SlotItem, ();
    WatchSlotFolderListed, "slot.folder_listed", 48, (), SlotListed;
    SlotFolderList, "slot.folder_list", 48, FolderAsk, FolderListing;
    WatchFolderAsks, "notify.folder_lists", 48, (), FolderAsked;
    AnswerFolderList, "notify.folder_list", 48, FolderAnswer, ();
    WatchSlotTitled, "slot.titled", 48, (), SlotListed;
    SlotTitles, "slot.titles", 48, TitleAsk, Titles;
    WatchTitleAsks, "notify.titles", 48, (), TitleAsked;
    AnswerTitles, "notify.title", 48, TitleAnswer, ();
    /// `slot.endings`: a subscription to which of some items of one program have ended, an item
    /// each time they move, as that program's notifier tells them. `unknown_request` before.
    SlotEndings, "slot.endings", 56, TitleAsk, Endings;
    /// `notify.endings`: the slot's open asks of which items of this program have ended.
    /// `unknown_request` before.
    WatchEndingAsks, "notify.endings", 56, (), TitleAsked;
    /// `notify.ended`: a notifier's answer to an ask `notify.endings` opened.
    AnswerEnded, "notify.ended", 56, EndedAnswer, ();
    /// `host.frame_ask`: an ask of the view that embeds this one, answered with what the embedder answers. Each ask ends once: answered by the embedder (`host.frame_answer`), or refused [`refusal::UNHEARD`] when no embedder hears it as it is asked, when its embed drops `on_ask`, or when the embedder's view goes before answering; a framed view let go ends its asks with it. A notice that wants no answer is `host.frame_tell`.
    FrameAsk, "host.frame_ask", 50, FrameAsking, Vec<u8>;
    /// `host.frame_tell`: a notice to the view that embeds this one, answered by the host as it hands it on and holding nothing open: the embedder hears it as `Event::FrameAsked` with no `ask` and answers nothing. Refused [`refusal::UNHEARD`] when no embedder hears this view.
    FrameTell, "host.frame_tell", 50, FrameAsking, ();
    /// `host.frame_answer`: the embedder's answer to an ask its frame made (`Event::FrameAsked` with an `ask`), which ends that ask; an ask answered already, refused or whose frame is gone takes none.
    FrameAnswer, "host.frame_answer", 50, FrameAnswering, ();
    /// `store.turn`: a subscription that IS this instance's turn on a store key, exclusive across
    /// every instance and process of its program on this device: its one item says the turn is
    /// held, and dropping it lets the turn go. `unknown_request` before.
    StoreTurn, "store.turn", 52, String, ();
    /// `notify.change`: a notice about one attribution change to this person: the host reads the change, refuses one not to this person, files an added one under what the change names and reads away the rows filed for a withdrawn or transferred-out one. `unknown_request` before.
    NotifyChange, "notify.change", 53, NoticeOfChange, Delivery;
    /// `host.read_places`: a subscription to where this person has read the conversations of the named program on this device, as the host keeps it from what conversations' views show: the first item every such place, then an item per move with the places that moved. `unknown_request` before.
    WatchReadPlaces, "host.read_places", 53, String, ReadPlaces;
    /// `host.notice_counts`: a subscription to how many of this person's notices linked into each conversation of the named program show as new ([`NoticeCounts`]), as the host's notification centre keeps them while it files and reads notices and the conversation is read on: the first item every conversation with a count above 0, then an item per move with the counts that moved. `unknown_request` before.
    WatchNoticeCounts, "host.notice_counts", 58, String, NoticeCounts;
    /// `host.shown`: where this person has read a conversation the view draws itself, which the host keeps forward only, as it keeps a framed conversation's `conversations.shown`. `unknown_request` before.
    TellShown, "host.shown", 53, ReadPlace, ();
    /// `notify.seen_all`: the reader has seen everything this view posted itself (`notify.post`): the host marks those rows of its program read and takes down their banners. Rows filed from attribution changes and another view's rows are never touched. `unknown_request` before.
    NotifySeenAll, "notify.seen_all", 53, (), ();
    /// `host.key`: a subscription to this network's device key ([`KeyState`]): the state at subscribe, then an item per change, handed before the `host.session` item the same change moves. `unknown_request` before.
    WatchKey, "host.key", 53, (), KeyState;
    /// `slot.creatables`: every label the app's views name in their manifest's `creates` line, an item at subscribe and one per change.
    WatchSlotCreatables, "slot.creatables", 57, (), Creatables;
    /// `slot.create`: asks the view of a program to make one thing of a label, answered once when it is made or let go.
    SlotCreate, "slot.create", 57, Creatable, Created;
    /// `host.create_asks`: the asks `slot.create` hands this view, an item each.
    WatchCreateAsks, "host.create_asks", 57, (), CreateAsk;
    /// `host.created`: this view's one answer to an ask, which ends it.
    AnswerCreated, "host.created", 57, CreateAnswer, ();
    /// `slot.showing_from`: a subscription for the slot's view: each time a pane comes to show an
    /// item, that item, what the pane showed until then, and the number of the `link.visit` that
    /// opened it ([`SlotShowingFrom`]).
    WatchSlotShowingFrom, "slot.showing_from", 76, (), SlotShowingFrom;
    /// `text.measure`: how big each run draws on this host, in the view's style units before the host's text scale, in the order asked. `unknown_request` before.
    MeasureText, "text.measure", 61, Vec<TextRun>, Vec<TextSize>;
    /// `op.held`: a subscription to the writes the host holds for this view's program, network and key ([`Held`]). `unknown_request` before.
    OpHeld, "op.held", 66, (), Held;
    /// `key.mls`: one `mls_keys::Call` on this device's MLS member of a program's groups, which the host holds for that program's own view; answered with the call's answer. A call that changes the member is refused `wrong_state` unless this view holds `key.mls_turn`. `unknown_request` before.
    KeyMls, "key.mls", 67, KeysAsk, Vec<u8>;
    /// `key.mls_turn`: a subscription that IS this view's turn on a program's MLS member, exclusive across every view and process of this device: its one item says the turn is held, and the host saves the member as it ends. `unknown_request` before.
    KeyMlsTurn, "key.mls_turn", 67, String, ();
    /// `key.keep`: one op of identity's, by its bytes, that keeps this device and the account's others together for the view's own program, by the name it has or had: its entry and KeyPackages, the account's device group, the key and the secrets they share by it, and its recovery seals. Signed and answered as `op.submit` is, and a notifier, which may not declare `op`, asks it too: a device lets another in while nobody looks. Any other op is refused `unauthorized`. `unknown_request` before.
    KeepDevice, "key.keep", 133, Vec<u8>, Submitted, Submitted::refused;
    /// `host.framing`: a subscription for a view drawn in another's [`Node::Embed`](crate::Node::Embed): what its embedder hands it and how the embed lays the frame out ([`Framing`]), an item at subscribe and one per change. A view in a pane is handed `Framing::default()`.
    FramingGiven, "host.framing", 74, (), Framing;
    WatchReadParts, "host.read_parts", 79, Vec<ReadPart>, Vec<PartRead>;
    StartReadDisplay, "host.start_read_display", 79, Vec<ReadStart>, ();
    /// `slot.oldest_unread`: the link of the oldest notice of one item that shows as new ([`SlotUnread`]), none where none does. Asking reads nothing. `unknown_request` before.
    SlotOldestUnread, "slot.oldest_unread", 79, SlotItem, Option<String>;
    WatchSlotItemed, "slot.itemed", 80, (), SlotListed;
    SlotItemsOf, "slot.items_of", 80, TitleAsk, ItemsOf;
    WatchItemsOfAsks, "notify.items_of", 80, (), TitleAsked;
    AnswerItemsOf, "notify.item_of", 80, ItemsOfAnswer, ();
    /// `host.navigate`: this view's step in its window's history, which the host keeps across every view in the window ([`Navigation`]). `Back` is asked at a press or key, else refused `needs_gesture`. `unknown_request` before.
    HostNavigate, "host.navigate", 84, Navigation, ();
    /// `host.return`: a subscription to the places the host returns this view to: each a place the view named in `host.navigate`, or the empty place, its root. One waits per view: a newer one replaces one the view has not read. `unknown_request` before.
    HostReturn, "host.return", 84, (), Vec<u8>;
    SetSlotTrails, "slot.trails", 85, SlotTrails, ();
    /// `invite.device`: a fresh device invite to the node in hand, once (never retried); refused
    /// `invite_unsupported` by a host that holds no access info for it.
    InviteDevice, "invite.device", 85, (), DeviceInvite;
    /// `host.acts`: what this view offers to run now ([`ActsOffered`]), each act under a key of the view's own that names one target and one action and is never used for another: its whole list first, then what changed. The app lists them beside its own commands in Spotlight and its gateway, under this view's network and account, and drops them when the view goes or its connection moves. A view sends it only where [`Hosted::has`] names it; `unknown_request` before.
    OfferActs, "host.acts", 89, ActsOffered, ();
    /// `host.act_runs`: a subscription to the runs of this view's offered acts ([`ActRun`]), each handed once, to the subscription open when it was asked: a later subscription is never handed it again. `unknown_request` before.
    WatchActRuns, "host.act_runs", 89, (), ActRun;
    /// `host.act_ran`: this view's one answer to a run, once its act is done or refused ([`ActRan`]). A run whose view, connection or subscription ends first reads to its asker as not confirmed, and an answer after that is dropped. `unknown_request` before.
    AnswerActRun, "host.act_ran", 89, ActRan, ();
    /// `slot.doorless`: a subscription for the slot's view: the programs on `slot.rail` whose view declares no door of its own (`manifest::doorless`), which a link opens and no list of doors shows, an item per change, the first at subscribe. `unknown_request` before.
    WatchSlotDoorless, "slot.doorless", 90, (), SlotDoorless;
    /// `link.catch`: [`CatchAsk::url`], an `https://` page, handed to the system browser as
    /// `link.visit` hands one, once the host listens at [`CatchAsk::back`], a loopback `http://`
    /// address with a port on this computer; the first request to `back`'s path is answered with
    /// the whole address it came to and the tab is told it can be closed, and any other request
    /// there (a preconnect, a favicon) is answered without ending the catch. The host reads nothing
    /// of either address past its scheme, host, port and path. Honoured at a press or key, else
    /// `needs_gesture`; `malformed_request` for a `url` that is not `https://` or a `back` that is
    /// not `http://127.0.0.1:<port>` or `http://localhost:<port>`; `host_fault` when something
    /// else holds the port. One catch holds a port: a newer `link.catch` on it, from any view, takes
    /// it over and the older is refused `host_fault`; a view's catches end with it. A host that
    /// cannot listen on this computer (a phone, the web) and one older than it answer
    /// `unknown_request`.
    LinkCatch, "link.catch", 91, CatchAsk, String;
    /// `notify.told`: `notify.change` of a [`NoticeTold`], which tells a notice another device received apart from one the person read. A view sends it where [`Hosted::has`] names it. `unknown_request` before.
    NotifyTold, "notify.told", 94, NoticeTold, Delivery;
    /// `host.reads_owed`: a subscription to what this device read that the account's record does not hold yet ([`ReadsOwed`]), an item at subscribe and one per change. Marks past a page follow as those of the page are told. Any program's notifier may ask, which is how a network says who carries its people's reads: one carries at a time on a network, a later subscription takes the seat and the earlier one ends refused `unknown_request`, as one asked by a view that is no notifier is, and before.
    WatchReadsOwed, "host.reads_owed", 94, (), ReadsOwed;
    /// `host.reads_taken`: marks the account's record holds. The host joins each with this device's own, reads the notices they pass and takes their banners down; a mark this device read past stays owed. Answered once they are kept, and only to the notifier whose `host.reads_owed` stands: `unknown_request` to any other.
    TakeReads, "host.reads_taken", 94, ReadsTaken, ();
    /// `host.reads_told`: owed marks, sealed. The host itself writes the one op that keeps them, the notifications role's `Read`, and signs it as this person, only for marks it owes: no view or notifier names the program, the op or what else it says. Answered once a block carries it, with whether there was anything to tell; refused as that op is, `stale` where another device told of one of the places since: take that in, and tell again. Answered to whom `host.reads_taken` is.
    TellReads, "host.reads_told", 94, Vec<SealedMark>, bool;
    /// `op.farewell`: the one op the host sends for this view once it goes, however it goes: its
    /// pane or window closed, another key seated, the view stopped, the app quit. New code that takes
    /// the view's place takes its farewell over, to replace, take back or leave for when it goes
    /// itself. It is judged as `op.submit` judges an op, now, while the person can see the view:
    /// one the person would confirm is refused `not_asked`, since nobody is there to ask when
    /// it goes. A newer ask ends the one before it, refused or not, and `None` takes it back. It goes
    /// out signed by the key seated as it was left, and only while that key is. A view that only
    /// moves between windows has not gone. Nobody hears its answer. An app that ended before it could
    /// say it (a crash, a kill) says it as it next runs and reaches the network with that key, so it
    /// may come late, or once more after it landed: leave an op that then says nothing of what the
    /// person did since. A device that never runs again says nothing, so a program still has to bear
    /// a person who never said goodbye. A host of an older app sends nothing after a crash.
    /// `unknown_request` before.
    OpFarewell, "op.farewell", 95, Option<Call>, ();
    /// `host.card`: puts how far along one of this view's own things is on the device's lock screen
    /// ([`CardAsk`]), and keeps it moving with the app closed until the thing is over, the person
    /// takes it off, or `host.card_lower`. Honoured at a press or key, else `needs_gesture`; answered
    /// once it is up; refused `consent_refused` where the person lets the app show none, and
    /// `host_fault` with why where it could not be put up or kept moving. Up already, it stays.
    /// A device with no such cards, and a host older than this, do not list it in `host.methods`,
    /// where a view looks before it offers one, and answer `unknown_request`.
    RaiseHostCard, "host.card", 97, CardAsk, ();
    /// `host.card_lower`: takes this view's card of that link path off; one that is not up is off
    /// already. `unknown_request` as `host.card`.
    LowerHostCard, "host.card_lower", 97, Vec<String>, ();
    /// `host.cards`: a subscription to the link paths of this view's cards that are up on this
    /// device, all of them an item, the first at subscribe. Listed and `unknown_request` as
    /// `host.card`.
    WatchHostCards, "host.cards", 97, (), Vec<Vec<String>>;
    HostHaptic, "host.haptic", 97, Haptic, ();
    HostFelt, "host.felt", 97, Haptic, bool;
    FileShrink, "file.shrink", 97, ShrinkPicture, Vec<[u8; 4]>;
    /// `slot.choices`: a subscription for the slot's view: what the person chose about the app itself and finds on each of their devices ([`Choices`]), each thing once and none they never chose, an item at subscribe and one per change. The view keeps them where their other devices read them. `unknown_request` before.
    WatchSlotChoices, "slot.choices", 98, (), Choices;
    /// `slot.choices_taken`: what the person's devices keep of them. The host takes each choice made after its own ([`Choice::is_later_than`]) of a thing it knows and in words it reads, and leaves the rest. `unknown_request` before.
    TakeChoices, "slot.choices_taken", 98, Choices, ();
    /// `host.before`: a subscription to whether the window holds a visit before the one this view stands in, in whichever view it was, an item at subscribe and one per change. True, `Back` returns there; false, there is nowhere to return to, and a page of the view is left for the page under it. `unknown_request` before.
    HostBefore, "host.before", 101, (), bool;
    /// `link.page`: what the web page at an `https://` address says of itself, in its Open Graph tags,
    /// read from this device as opening it reads it, but with nothing of the person's: no cookie, no
    /// account, no word of which network or view asks. Only an address the person's own hand gave this
    /// view is read, since a view that names any address could send what it read out in it: one they
    /// typed or pasted into a field of its, as the field stands at a click or Enter, or one on the
    /// clipboard as the view reads it at the paste key. It is named whole, as `ducklink::bare_end` cuts
    /// a link in prose, and is good for one read until they put it there again, else `needs_gesture`;
    /// `malformed_request` for one that is not `https://`. `None` where the page cannot be read, says
    /// no title, or is one only this device or its own network reaches. A device that reads no page
    /// (the web) and a host older than this do not list it in `host.methods`, and answer
    /// `unknown_request`.
    LinkPage, "link.page", 107, String, Option<LinkedPage>;
    /// `spotlight.found`: a subscription for the view the person picked to lay out the app's search window ([`Capability::Spotlight`]): what they typed and what was found for it ([`SpotlightFound`]), an item at subscribe and one per change, each whole. The view orders and groups the rows and places each with a [`crate::Node::SpotlightRow`]. The host draws them and runs one only as the person presses it, or presses Enter, which takes the first the view placed until they move from it. `unknown_request` before.
    WatchSpotlightFound, "spotlight.found", 108, (), SpotlightFound;
    /// `op.out`: whether the write this view asked as request `id` (`op.submit`, `op.bulk`) is on its
    /// way. Answered once: `true` as soon as nothing is left to ask the person about it, at once where
    /// nothing was; `false` where it ended before that, as one they declined does, and for a request
    /// that is no write under way. A view that says in words that something is being done says it from
    /// `true` on, never while the person still decides. `unknown_request` before.
    OpOut, "op.out", 113, u64, bool;
    WatchHostPages, "host.pages", 115, (), HostPages;
    WatchSlotTyped, "slot.typed", 115, (), SlotTyped;
    SetSlotFound, "slot.found", 115, SlotFound, ();
    /// `host.locale`: a subscription to the languages the person reads the app in, the first first, as [`crate::Event::Locale`] tells a view: for a notifier, which hears no events. `unknown_request` before.
    HostLocale, "host.locale", 118, (), Vec<String>;
    /// `notify.filed`: the notifier of the program in the network's `sidebar` role files a finished notice in the person's notification centre: the host shows it and opens its link, and reads nothing else of it. Refused `no_reader` for another account than the person's now. `unknown_request` before.
    NotifyFiled, "notify.filed", 118, FiledNotice, Delivery;
    /// `notify.unfiled`: what `notify.filed` filed under a tag was taken back: its rows are read and its banners down. `unknown_request` before.
    NotifyUnfiled, "notify.unfiled", 118, UnfiledNotices, ();
    /// `slot.askable`: whom the person can ask on this network from the app's search window, whole each time. `unknown_request` before.
    SetSlotAskable, "slot.askable", 118, SlotAskable, ();
    /// `slot.questions`: a subscription for that notifier: every question the person asked there that has no answer yet, whole each time, an item at subscribe and one per change. Each is answered with `slot.done`. `unknown_request` before.
    WatchSlotQuestions, "slot.questions", 118, (), SlotQuestions;
    /// `slot.send`: the one op a question takes, judged and answered as `op.submit` is, the person's card included. A notifier has no person in front of it and may not declare `op`: it sends for what they pressed alone, while that is open and once for it. `unknown_request` before.
    SlotSend, "slot.send", 118, SlotOp, Submitted;
    /// `slot.done`: how a question ended, by its key. One that ended already is let go. `unknown_request` before.
    EndSlotErrand, "slot.done", 118, SlotDone, ();
    /// `notify.held`: a subscription to every notice this device holds for the person on this network, read or not: all of them at subscribe, then what came or changed and which went ([`HeldNotices`]). They carry the words of every program, so two hear it: the view the app seats as the person's list, there alone, which the network's sidebar names ([`crate::manifest::notices`]), and the notifier of the program in the `sidebar` role. `unknown_request` to any other view, that program's own among them, and before.
    WatchNotifyHeld, "notify.held", 119, (), HeldNotices;
    /// `notify.open`: opens a held notice as a press on its banner does, and reads it: its link, or the page of the app it is about, or nothing where it leads nowhere. At a press, else `needs_gesture`; `malformed_request` for one no longer held; `unknown_request` as `notify.held`.
    NotifyOpen, "notify.open", 119, OpenHeld, ();
    /// `notify.read`: held notices read without opening them, their banners down. At a press, else `needs_gesture`; one no longer held is passed over; `unknown_request` as `notify.held`.
    NotifyRead, "notify.read", 119, HeldRead, ();
    /// `notify.clear`: the held notices named let go of, their banners down; an unread one is read first. At a press, else `needs_gesture`; one no longer held is passed over; `unknown_request` as `notify.held`.
    NotifyClear, "notify.clear", 119, Vec<u64>, ();
    /// `notify.menu`: what the app's item in the computer's menu bar lists of the held notices, whole each time ([`NoticeMenu`]). The app draws it, opens the notice a row names and says how long it stood as the menu opens; until it is said, the menu has the app's own row for all notices alone. From the notifier that hears `notify.held`, else `unknown_request`; a device with no such item does not list it in `host.methods`, and takes it for nothing.
    SetNotifyMenu, "notify.menu", 119, NoticeMenu, ();
    /// `spotlight.ask`: a subscription for the view that hears `spotlight.found`: whom the person can ask and where their question stands ([`SpotlightAsk`]), whole each time, an item at subscribe and one per change; `None` while they search, and then what `spotlight.found` said last stands. A view that lays Ask out follows it as it opens, once [`HostMethods`] lists it: a host before level 120 draws Ask itself. For a view that does not follow it, the host lays Ask out with the view it carries. It places each agent with a [`crate::Node::SpotlightRow`], and a press of one picks whom the question goes to. `unknown_request` before.
    WatchSpotlightAsk, "spotlight.ask", 120, (), Option<SpotlightAsk>;
    /// `host.over_all`: a subscription to where the view of the asking view's program that stays over every screen is ([`OverAll`]), an item at subscribe and one per change: whether this is it, and each time the person calls for it by the app's key for asking. The network's sidebar names that view ([`crate::manifest::over_all`]). The key calls it while it follows this, and opens the app's own asking otherwise. `unknown_request` before.
    WatchOverAll, "host.over_all", 128, (), OverAll;
    /// `notify.unseal`: what a notice says sealed, opened on this device with what the view that reads there lent it (`key.mls`), for its words; `None` where nothing lent here opens it. To the notifier that files notices (`notify.filed`) alone, which hears the words of them all as it is, else `unknown_request`. Refused `no_reader` for another account than the person's now. A device that keeps nothing it is lent leaves it out of `host.methods`.
    NotifyUnseal, "notify.unseal", 130, SealedNotice, Option<UnsealedNotice>;
    AskDevice, "device.ask", 134, DeviceAsk, Vec<u8>;
    WaitDevice, "device.wait", 134, DeviceAsk, Vec<u8>;
    WatchDeviceAsks, "device.asks", 134, (), DeviceAsked;
    AnswerDevice, "device.answer", 134, DeviceAnswer, ();
    ConfirmDevice, "device.confirm", 134, DeviceConfirm, bool;
    SignForProgram, "device.sign", 134, Vec<u8>, Submitted, Submitted::refused;
    /// `op.submit_each`: several acts of the person's at one press, each as `op.bulk` takes one and each a frame of its own: one card says them all, those that count are signed once the person was checked (once for all of them where the device's own key signs, once for each where a passkey does), and each is answered by itself in the order asked, so one that is refused holds up no other. Refused whole where the person says no (`consent_refused`) and where the one check for all of them ended without them (`no_check`).
    OpSubmitEach, "op.submit_each", 136, Vec<Vec<BulkStep>>, Vec<EachEnd>;
    /// `host.guard`: a subscription to how this device checks that its person is there, and to the key of its own that signs only then ([`GuardHere`]): the state at subscribe, then an item per change. A view asks it for the key alone, to say whether this device approves. How a device checks its person, and changing that, is between the two of them, on the app's own page: no view reads a kind of check to decide anything, and no method sets one.
    WatchGuard, "host.guard", 136, (), GuardHere;
    /// `op.guard`: identity's `AddGuard` for the account in front, as the bytes of that op, with this device's key that signs only once its person was checked. The request is the op's `beside`: keys the account has already that become guards with it. The device makes the key where it has none, and checks the person to sign that it joins. The view sends it, by `op.submit` where the account has no guard yet and as a request to the person where another device of theirs has to sign it. At a press or key, else `needs_gesture`; refused `no_check` where this device has no such check of its own, or its check ended without the person. For views from before the app had that page itself.
    NewGuard, "op.guard", 136, Vec<Vec<u8>>, Vec<u8>;
    #[doc = "`host.share_text`: offer one plain string in the system share sheet. Spends a press or key in this open view, else `needs_gesture`. Ask only where `host.methods` lists it. `()` acknowledges the handoff, never a destination or outcome."]
    ShareText, "host.share_text", 141, String, ();
}

/// How one act of `op.submit_each` ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct EachEnd {
    /// What `op.bulk` answers for one act. `None` where the app says an end that this build doesn't know, so that
    /// the answers to the other acts are read still.
    #[serde(default)]
    pub answer: Option<Result<Bulked, crate::Error>>,
}

/// An item of `host.guard`. Whether the account wants `key` for anything is identity's to say (`Guards`).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct GuardHere {
    /// `None` where nothing here can check who is there.
    pub check: Option<PersonCheck>,
    /// The public key that signs only after the check, which this device made for `op.guard`.
    pub key: Option<Vec<u8>>,
}

impl GuardHere {
    /// Whether this device signs with a key of the account that asks for its person: the device's own, or any
    /// passkey where passkeys are how it checks them.
    pub fn signs_with(&self, key: &[u8], is_a_passkey: bool) -> bool {
        match self.check {
            Some(PersonCheck::Passkey) => is_a_passkey,
            Some(PersonCheck::Face | PersonCheck::Finger) | None => {
                self.key.as_deref() == Some(key)
            }
        }
    }
}

/// How a device checks that its person is there.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum PersonCheck {
    Face,
    Finger,
    /// By a passkey of the account, in a browser: such a device makes no key of its own.
    Passkey,
}

/// The request of `device.ask` and of `device.wait`. `to` is a program of this network by its name, or the role it fills;
/// `body` is what the two programs agreed on, which the host does not read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct DeviceAsk {
    pub to: String,
    pub body: Vec<u8>,
}

/// An item of `device.asks`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum DeviceAsked {
    /// `from` is the program whose code asks, by its name on this network, as the host knows it.
    Open {
        ask: u64,
        from: String,
        body: Vec<u8>,
    },
    /// An ask its asker let go of, or that ended with it.
    Closed { ask: u64 },
}

/// The request of `device.answer`: what the ask gets, or why it is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct DeviceAnswer {
    pub ask: u64,
    pub answer: Result<Vec<u8>, crate::Error>,
}

/// The request of `device.confirm`: `what` is what the asking program gets, in the person's language,
/// as the thing is called where they know it ("the letter from Ada about Friday").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct DeviceConfirm {
    pub ask: u64,
    pub what: String,
}

/// Where the view that stays over every screen is, as a view of the same program is told
/// (`host.over_all`).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum OverAll {
    /// No view of this program stays over the screens of this window.
    #[default]
    Nowhere,
    /// One does, and it is another than this.
    Elsewhere,
    /// This is it: `calls` is how many times the person called for it since it came.
    Here { calls: u32 },
}

/// One thing of the asking view's program as `host.card` shows it: its link path, decoded, and how
/// the program is asked its progress there, the tags its `link_progress` query and that query's
/// reply open with (the store crate's `ProgressAsk`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CardAsk {
    pub path: Vec<String>,
    pub query: u8,
    pub reply: u8,
}

/// What the device under the reader's hand does for a moment, named for how it feels
/// (`host.haptic`).
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Haptic {
    /// One light tap: what the reader did has gone out.
    Tap,
    /// Lighter than [`Haptic::Tap`]: a press was taken, and something opened, closed, moved or turned.
    Touch,
    /// One click of a dial: a list, a date or a value went one step on.
    Tick,
    /// One firm stop: from here, letting go does it.
    Catch,
    /// A light tap, then a clear one: it is done.
    Done,
    /// Three short taps: it did not go through.
    Failed,
    /// Barely there, sent again and again while something is on its way.
    Murmur,
}

/// The request of `host.navigate`. A place is bytes only the view that names it reads; the empty place is the view's root, where a view that has named no place stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Navigation {
    /// The view shows this place now: a new visit when the view is in front and showed another place.
    Visit(Vec<u8>),
    /// This place stands where the view's visit was: the place it showed is gone (a thread closed, an item removed) or the view stepped up from it. Where the view named this place earlier in its unbroken run of visits in the window, the host returns to that visit, past every visit made after it; otherwise it rewrites the current visit. Back never returns to the place left; a window's Forward may lead there until the person goes somewhere new.
    Replace(Vec<u8>),
    /// The visit before this one in the window, in whichever view it was. With none (`host.before`), the view's root.
    Back,
    /// Finish this visit (level 139): dismiss the pane a link opened in a window of its own, put another float back behind what is read, or uncover the screen the link was followed on. Needs a press or key (`needs_gesture`).
    Done,
}

/// The ask of `key.mls`: one `mls_keys::Call`, borsh, on this device's member of `program`'s groups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct KeysAsk {
    pub program: String,
    pub call: Vec<u8>,
}

/// An item of `op.held`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Held {
    /// The first item: each write held, oldest first, and each end no subscriber of this view heard.
    Now {
        holding: Vec<Call>,
        #[serde(deserialize_with = "crate::codec::kinds")]
        ended: Vec<HeldEnd>,
    },
    /// A held write that ended, told once to a subscriber of this view.
    Ended(HeldEnd),
}

/// A held write that ended: the call it was, and what `op.submit` answers for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HeldEnd {
    pub call: Call,
    pub answer: Result<Submitted, crate::Error>,
}

/// A pane of `window` came to show `item` of `program`, titled `title`, having shown `before` until then (empty when it showed none); or, `retitled`, the item it shows took that title.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotShowing {
    pub window: u32,
    pub program: String,
    pub item: String,
    pub title: String,
    pub retitled: bool,
    pub before: String,
}

/// What the app's views can make, a row per label a manifest's `creates` line names.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Creatables {
    pub rows: Vec<Creatable>,
}

/// One thing a program's view makes, by the label its manifest names it with, which alone tells it
/// apart, and that label in the reader's language, where the manifest says it there.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Creatable {
    pub program: String,
    pub label: String,
    #[serde(default)]
    #[borsh(skip)]
    pub said: Option<String>,
}

/// A run of text to measure: its text, which may hold line breaks, a font family as a text node's `font_family` names it, and its size and weight in the view's style units.
#[derive(
    Clone, Debug, Default, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TextRun {
    pub text: String,
    pub family: String,
    pub size: f32,
    pub weight: f32,
}

/// How big a [`TextRun`] draws on this host, all its lines, unwrapped, in the view's style units before the host's text scale.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TextSize {
    pub width: f32,
    pub height: f32,
}

/// How a `slot.create` ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Created {
    /// The view made it: the item, as its `host.showing` names it.
    Made(String),
    /// Nothing was made: the person let the ask go, or its pane or view went first.
    Cancelled,
}

/// One ask to make a thing: its number, which `host.created` names, and the label asked for.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CreateAsk {
    pub ask: u64,
    pub label: String,
}

/// A view's answer to an ask: the item it made, or none when the person let it go.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CreateAnswer {
    pub ask: u64,
    pub item: Option<String>,
}

/// What a view offers to run now: with `whole`, `put` is every act it offers, in place of its
/// last list, and `gone` is empty; without, `put` adds acts or replaces them by key and `gone`
/// names the keys it no longer offers.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ActsOffered {
    pub whole: bool,
    pub put: Vec<ActOffer>,
    pub gone: Vec<u64>,
}

/// One act a view offers: its key, what it acts on and what it does, in the reader's words
/// (`QA`, `Unstar`), where that sits in the view (`Desk`), and the text it asks for first, in order.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ActOffer {
    pub key: u64,
    pub target: String,
    pub name: String,
    pub place: String,
    pub inputs: Vec<ActInput>,
}

/// One text an act asks for: its name and what to write there.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ActInput {
    pub name: String,
    pub about: String,
}

/// One run of an offered act handed its view: its number, which `host.act_ran` names, the act's
/// key and a value for each of its inputs, in order.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ActRun {
    pub run: u64,
    pub key: u64,
    pub values: Vec<String>,
}

/// A view's one answer to a run.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ActRan {
    pub run: u64,
    pub outcome: ActOutcome,
}

/// How a run ended, as its view says.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum ActOutcome {
    /// Done: what came of it, in one line of the reader's words.
    Done(String),
    /// Not done: its reason, in the reader's words.
    Refused(String),
    /// Not done: the person let it go.
    #[default]
    Cancelled,
}

/// A pane's change, with the number of the `link.visit` whose item it opened, none for any other
/// change: the places a view shows on its way to that item, and every change after it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotShowingFrom {
    pub showing: SlotShowing,
    pub origin: Option<u64>,
}

/// An item of a program, as `host.showing`'s grammar names it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotItem {
    pub program: String,
    pub item: String,
}

/// Every window of the app as the sidebar slot sees it: the one this slot sits in, and the one in front.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotWindows {
    pub here: u32,
    pub front: Option<u32>,
    pub windows: Vec<SlotWindow>,
}
/// One window: its panes and the one in front.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotWindow {
    pub window: u32,
    pub panes: Vec<SlotPane>,
    pub front_pane: u32,
}
/// One pane: its program; its item: what its view answers `host.item` for its `host.showing`, else that
/// `host.showing` itself; and its title: the view's `host.title`, empty while it has sent none.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotPane {
    pub program: String,
    pub item: String,
    pub title: String,
}
/// The programs on the slot's rail whose view has no door of its own.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotDoorless {
    pub programs: Vec<String>,
}
/// One thing the person chose about the app itself: the app's own name for the thing, how many choices of it this one follows, and what they chose, in words the app alone reads. One made before the app counted them has the number 0.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Choice {
    pub name: String,
    pub number: u64,
    pub value: String,
}

impl Choice {
    /// Whether this choice takes the place of `other`, one of the same thing. Two devices that chose apart may have given one number: then what was chosen says which stands, the same one on every device.
    pub fn is_later_than(&self, other: &Self) -> bool {
        (self.number, &self.value) > (other.number, &other.value)
    }
}
/// What the person chose about the app itself, each thing once.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Choices {
    pub choices: Vec<Choice>,
}
/// What the person typed in the app's search window, and what each finder has for it
/// (`spotlight.found`).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightFound {
    /// Without the spaces at its ends. Empty, nothing is typed and the rows are all there are.
    pub text: String,
    /// The networks this device knows, and last the app itself.
    pub sources: Vec<SpotlightSource>,
}
/// The host's own pages `host.pages` names, in the order it shows them.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HostPages {
    pub pages: Vec<HostPage>,
}
/// One of the host's own pages: what it is called and, beside that, what else a person may call what
/// is on it, both in their language. The key is the host's, which a view reads nothing in and hands
/// back in [`Place::Page`].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HostPage {
    pub key: String,
    pub name: String,
    pub beside: String,
}
/// What the person looks for in the app's search, without the spaces at its ends, empty while they
/// look for nothing; and what is asked beside it, for as long as whoever asks waits.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotTyped {
    pub text: String,
    pub asks: Vec<SlotAsk>,
}
/// A text looked for by somebody other than the person at the search, as a session outside the app is,
/// under a number no other ask ever has. It is answered once, with all that is found.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotAsk {
    pub id: u64,
    pub text: String,
}
/// What was found on a network for `text`: `searching` while more may come, and `missed` once part of
/// the network could not be looked through, so that a thing not in the rows may still be there. `ask` is
/// the ask it answers, and none where the person typed it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotFound {
    pub ask: Option<u64>,
    pub text: String,
    pub rows: Vec<SlotFoundRow>,
    pub searching: bool,
    pub missed: bool,
}
/// One thing found: its title, the few words beside it that tell it from another so called, the
/// `duck://` link a press opens and the program it is in. `by_name` stands among what is called that,
/// the best fit first; a row without it stands below, under its program's name: something it says holds
/// the text, which its title then quotes, or it is called that and put away, as an archived room is.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotFoundRow {
    pub title: String,
    pub meta: String,
    pub link: String,
    pub program: String,
    pub by_name: bool,
}
/// A notice about change `seq` of the record of what concerns `account`, finished: `notice` carries
/// its words, its tag and the `duck://` link it opens. It is filed under `program`, about `item` in that
/// program's `host.showing` grammar and titled `title`, and in `thread` of the conversation its link
/// names, if it is a reply there.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FiledNotice {
    pub account: u64,
    pub seq: u64,
    pub news: NoticeNews,
    pub program: String,
    pub notice: Notification,
    pub item: String,
    pub title: String,
    pub thread: Option<u64>,
    /// When what it tells happened, in Unix seconds; none where its network does not say.
    #[serde(default)]
    #[borsh(skip)]
    pub at: Option<u64>,
}
/// What the notifications role hands on of a notice to `account` that was said sealed: `message` in the form named
/// `form`, by an account or by nobody the network knows, as `item` of the program that reported it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SealedNotice {
    pub account: u64,
    pub form: String,
    #[serde(with = "crate::codec::bin")]
    pub message: Vec<u8>,
    pub by: Option<u64>,
    pub item: String,
}
/// What it opened to, and who wrote it where no account did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct UnsealedNotice {
    pub by: Option<String>,
    pub text: String,
}
/// What was filed for `account` under `tag`, whichever programs it was filed under.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct UnfiledNotices {
    pub account: u64,
    pub tag: String,
}
/// The held notices that came or changed since the last item, whole each, and the ids of those that
/// went. The first item has every one. `now` is the device's clock as the item was said, in Unix
/// seconds, to tell an age by until the chain's time is heard ([`ChainHeads`]).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HeldNotices {
    pub now: u64,
    pub put: Vec<HeldNotice>,
    pub gone: Vec<u64>,
}
/// A notice this device holds for the person, as its row stands: a later notice about the same thing
/// takes the row over, at the top of `at`, and `count` says how many it stands for.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HeldNotice {
    pub id: u64,
    /// The program it is filed under, empty for the app's own, and what the app calls it and draws
    /// its tile with, as [`SlotFace`] says.
    pub program: String,
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub tint: crate::manifest::Tint,
    pub title: String,
    pub body: String,
    /// The `duck://` link it opens, empty where it leads to a page of the app or nowhere.
    pub link: String,
    /// What it is about in that program's `host.showing` grammar and what that is called, each empty
    /// where nobody said.
    pub item: String,
    pub item_title: String,
    /// The thread of `item`'s conversation it is in, by its root's `seq`.
    pub thread: Option<u64>,
    /// The change of the notifications role's record it tells, as [`FiledNotice::seq`]; none for the
    /// app's own.
    pub seq: Option<u64>,
    /// When what it tells happened, in Unix seconds, by its network's time ([`FiledNotice::at`]); when it
    /// came here, by the device's clock, where no network said.
    pub at: u64,
    pub count: u32,
    pub read: bool,
    /// Filed as needing the person ([`Notification::attention`]).
    pub attention: bool,
    /// It needs them still.
    pub waits: bool,
    /// Somebody rings them now.
    pub rings: bool,
}
impl HeldNotice {
    /// The program and the item others may tell of with it, so that one line can stand for them all;
    /// none where it is about nothing that has a name, or asks for its reader itself.
    pub fn thing(&self) -> Option<(&str, &str)> {
        let is_named = !self.item.is_empty() & !self.item_title.is_empty();
        let asks = self.attention | self.waits | self.rings;
        (is_named & !asks).then_some((&self.program, &self.item))
    }
}
/// Which held notice opens, and where.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct OpenHeld {
    pub id: u64,
    pub place: LinkPlace,
}
/// Which held notices are read.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum HeldRead {
    /// Every one, and what of this network the person's other devices show that this one has not
    /// taken in yet.
    #[default]
    All,
    These(Vec<u64>),
}
/// What the computer's menu bar lists of the held notices, part by part from the top, a line between
/// two of them. A part of no title has no heading.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeMenu {
    pub parts: Vec<NoticeMenuPart>,
}
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeMenuPart {
    pub title: String,
    pub rows: Vec<NoticeMenuRow>,
}
/// One row: `words`, one short line; `tip`, the whole of it, said as the pointer rests there; and at
/// its end how many it stands for (`count`, 0 for none) or how long since `since` (Unix seconds).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NoticeMenuRow {
    /// The held notice a press opens; none opens the list of all of them.
    pub opens: Option<u64>,
    pub words: String,
    pub tip: String,
    pub count: u32,
    pub since: Option<u64>,
}
/// Whom the person can ask on a network.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SlotAskable {
    /// The network takes no questions, and the app offers none.
    #[default]
    Nobody,
    /// The first is asked where the person picked none.
    These(Vec<SlotAskee>),
    /// They could not be read, for the reason given.
    Unread(String),
}
/// An account that can be asked, and what the person calls it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotAskee {
    pub account: u64,
    pub name: String,
}
/// The person's questions that have no answer yet.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotQuestions {
    pub open: Vec<SlotQuestion>,
}
/// What the person typed to `account`, empty where they only open a conversation with it. `key` is the
/// app's own, and the same each time the person sends this question again, so it is asked once.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotQuestion {
    pub key: String,
    pub account: u64,
    pub text: String,
}
/// The op a question takes, by its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotOp {
    pub key: String,
    pub call: Call,
}
/// How the question of `key` ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotDone {
    pub key: String,
    pub end: SlotEnd,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SlotEnd {
    /// It is there: a question's `duck://` link, which the app opens. `place` is empty: it said where
    /// a report was posted, and no notifier posts one.
    Done { link: String, place: String },
    /// It is not, for the reason given in the person's language.
    Refused(String),
    /// It may be there: sent again under its key, it is looked for first.
    InDoubt,
}
/// One finder's rows: a network this device knows, or the app itself with its own commands.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightSource {
    /// The network in the window the person last used.
    pub in_front: bool,
    /// It is asked and has answered nothing yet that could stand here.
    pub searching: bool,
    /// It could not look through all it holds for the messages and pages here.
    pub missed: bool,
    pub sections: Vec<SpotlightSection>,
    /// Its messages and pages, none too, are what an earlier text found: it has yet to answer this one.
    #[serde(default)]
    #[borsh(skip)]
    pub earlier: bool,
}
/// Rows a finder keeps under one heading, the best fit first. Finders give what is of one kind one
/// title; without a title are the rows found by their own names.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightSection {
    pub title: String,
    pub rows: Vec<SpotlightRow>,
}
/// One row: the words the host draws it with, and what it is to the person. What a press of it does
/// is the host's alone. `also` is another name the host finds it by and draws nowhere (an app's
/// English one, for a person who reads another language), empty for none and from an app before
/// level 123.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightRow {
    /// What a [`crate::Node::SpotlightRow`] names it by; a row found again keeps it.
    pub row: u64,
    pub title: String,
    /// The caption beside the title; empty for none.
    pub meta: String,
    /// What it is, in the person's language.
    pub kind: String,
    /// The network it is on, as the person knows it; empty for a row of the whole app.
    pub network: String,
    /// It opens an app of its network.
    pub app: bool,
    /// How many times the person ran it.
    pub used: u32,
    /// Its place among the rows they ran, the latest at 0; none for one they never ran.
    pub last_used: Option<u32>,
    #[serde(default)]
    #[borsh(skip)]
    pub also: String,
}
/// Whom the person can ask in the app's search window, and where what they asked stands
/// (`spotlight.ask`). What they type to an agent is never told here: the host keeps it, names above the
/// view whom it goes to, and hands it to that network's notifier ([`WatchSlotQuestions`]).
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightAsk {
    /// The networks that take questions, in the order the host lists networks. One whose agents
    /// stand in a way a view was built before is left out.
    #[serde(deserialize_with = "crate::codec::kinds")]
    pub networks: Vec<SpotlightAskable>,
    /// The row of the agent the question goes to; none where it has nobody to go to yet.
    pub to: Option<u64>,
    /// The person is picking whom to ask, by a key or a press: the rows are wanted now.
    pub choosing: bool,
    pub stands: SpotlightAsked,
}
/// Whom the person can ask on one network.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SpotlightAskable {
    /// As the person knows it.
    pub network: String,
    pub agents: SpotlightAgents,
}
/// A network's agents that answer the person, as far as it has said.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SpotlightAgents {
    /// The network has yet to say.
    #[default]
    Reading,
    These(Vec<SpotlightRow>),
    /// They could not be read, for the reason given in the person's language.
    Unread(String),
}
/// Where the question in the field stands.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum SpotlightAsked {
    /// It is not sent: they may still be typing.
    #[default]
    NotSent,
    Sending,
    /// It was not asked, for the reason given in the person's language. What they typed is still there.
    Refused(String),
    /// Nothing says whether it was asked. Sent again it is the same question, asked once.
    InDoubt,
}
/// The rail as the slot's view sees it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotRail {
    pub rows: Vec<SlotRow>,
}
/// One program on the rail: its unread badge, its face, the places inside it, its label in the reader's language with its
/// English name beside it where that is another (`also`), and the group its manifest names, by that one name in every
/// language, with the group as the reader reads it (`group_said`), the same on every row of it, where one of their
/// manifests says it so.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotRow {
    pub program: String,
    pub label: String,
    pub group: Option<String>,
    pub badge: i64,
    /// `None` from a host built before it told faces.
    #[serde(default)]
    #[borsh(skip)]
    pub face: Option<SlotFace>,
    #[serde(default)]
    #[borsh(skip)]
    pub places: Vec<SlotPlace>,
    #[serde(default)]
    #[borsh(skip)]
    pub group_said: Option<String>,
    #[serde(default)]
    #[borsh(skip)]
    pub also: String,
}
/// A place inside a program's view, as its manifest names it: the route a link opens it by, below the
/// program's own, its icon, its name in the reader's language, and its English one where that is another.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotPlace {
    pub route: String,
    pub icon: String,
    pub name: String,
    #[serde(default)]
    pub also: String,
}
/// What a program's tile is drawn with, as its view's manifest last said on this network: an icon
/// the app bundles, empty where it names none, and a tint.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotFace {
    pub icon: String,
    pub tint: crate::manifest::Tint,
}
/// The items of this network that have a notice which shows as new, as the slot's view sees them. A
/// notice shows as new while it is unread, but for one of a message its conversation is read past
/// ([`ReadPlace`]): that one stays unread, in the list of notices and on the badge, and no item is named
/// or counted for it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotUnread {
    pub items: Vec<SlotUnreadItem>,
}
/// One item with notices that show as new: the program and item they name (from an
/// attribution change), that item's title, how many of them there are and when the newest was posted.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotUnreadItem {
    pub program: String,
    pub item: String,
    pub title: String,
    pub unread: u32,
    pub posted: u64,
}
/// The rows the slot's view offers Search that no `slot.found` brings.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotFindable {
    pub rows: Vec<Findable>,
}
/// The rows `slot.trails` hands the host.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotTrails {
    pub rows: Vec<Trail>,
}
/// One item, by its program and its item as `SlotPane` names it, and the names of what it sits
/// within, outermost first; an item no row names shows its title alone.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Trail {
    pub program: String,
    pub item: String,
    pub within: Vec<String>,
}
/// One row Search matches by its title and opens by its link.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Findable {
    pub title: String,
    pub link: String,
}
/// A route the host asks this program's view to name the item of.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ItemAsk {
    pub ask: u64,
    pub route: String,
}
/// A view's answer to an [`ItemAsk`].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ItemIs {
    pub ask: u64,
    pub item: String,
}
/// The programs on this network whose notifier answers `slot.list`.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlotListed {
    pub programs: Vec<String>,
}
/// The slot's view follows the first `limit` rows of `program`'s list.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ListAsk {
    pub program: String,
    pub limit: u32,
}
/// An item of a `slot.list`: its rows; `Failed` with why its notifier could not read them, until it
/// can; `Unlisted` when no notifier of that program answers lists, and `Gone` when its notifier
/// stopped, each ending it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum Listing {
    Page(ListPage),
    Failed(String),
    #[default]
    Unlisted,
    Gone,
}
/// The first rows of a program's list, and whether it holds more after them.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ListPage {
    pub rows: Vec<ListRow>,
    pub more: bool,
}

impl ListPage {
    /// The first `limit` of `rows`, a list read whole.
    pub fn first(limit: u32, rows: &[ListRow]) -> Self {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        ListPage {
            rows: rows.iter().take(limit).cloned().collect(),
            more: rows.len() > limit,
        }
    }
}
/// One row of a program's list: its item, in `host.showing`'s grammar, and its title. `only_here` is a
/// title this device alone made out, as one it opened from a sealed name, so that the program itself
/// can not be asked for the item by it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ListRow {
    pub item: String,
    pub title: String,
    #[serde(default)]
    #[borsh(skip)]
    pub only_here: bool,
}
/// An ask of this notifier's list: opened for its first `limit` rows, or closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum ListAsked {
    Open { ask: u64, limit: u32 },
    Closed { ask: u64 },
}

/// A notifier's open list asks, each with what it was last answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListAsks {
    open: std::collections::BTreeMap<u64, (u32, Option<Listing>)>,
}

impl ListAsks {
    /// Hears a `notify.lists` item.
    pub fn heard(&mut self, asked: ListAsked) {
        match asked {
            ListAsked::Open { ask, limit } => self.open.insert(ask, (limit, None)),
            ListAsked::Closed { ask } => self.open.remove(&ask),
        };
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn widest(&self) -> u32 {
        self.open
            .values()
            .map(|(limit, _)| *limit)
            .max()
            .unwrap_or(0)
    }

    /// What `rows`, the list read whole or why it could not be, owes the open asks: each its first
    /// rows, where they differ from what it was last answered.
    pub fn answers(&mut self, rows: Result<&[ListRow], &str>) -> Vec<ListAnswer> {
        let mut owed = Vec::new();
        for (ask, (limit, told)) in &mut self.open {
            let listing = match rows {
                Ok(rows) => Listing::Page(ListPage::first(*limit, rows)),
                Err(why) => Listing::Failed(why.to_owned()),
            };
            if told.as_ref() != Some(&listing) {
                *told = Some(listing.clone());
                owed.push(ListAnswer { ask: *ask, listing });
            }
        }
        owed
    }
}
/// A notifier's answer to a [`ListAsked`]: a page, or why it could not read one.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ListAnswer {
    pub ask: u64,
    pub listing: Listing,
}

/// The slot's view follows the first `limit` rows of one level of `program`'s list: its top, or the folder at path `folder`.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FolderAsk {
    pub program: String,
    pub folder: Option<String>,
    pub limit: u32,
}
/// An item of a `slot.folder_list`, ending as a [`Listing`] does.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum FolderListing {
    Page(FolderPage),
    Failed(String),
    #[default]
    Unlisted,
    Gone,
}
/// The first rows of one level, and whether it holds more after them.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FolderPage {
    #[serde(deserialize_with = "crate::codec::kinds")]
    pub rows: Vec<FolderRow>,
    pub more: bool,
}

impl FolderPage {
    pub fn first(limit: u32, rows: &[FolderRow]) -> Self {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        FolderPage {
            rows: rows.iter().take(limit).cloned().collect(),
            more: rows.len() > limit,
        }
    }
}
/// One row of a level.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum FolderRow {
    /// An item, as a `slot.list` row.
    Item(ListRow),
    /// A folder: its path, which a `FolderAsk` names, its title, and the item of the folder's own row, if it has one.
    Folder {
        path: String,
        title: String,
        own: Option<String>,
    },
}
/// An ask of one level of this notifier's list: opened for its first `limit` rows, or closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum FolderAsked {
    Open {
        ask: u64,
        folder: Option<String>,
        limit: u32,
    },
    Closed {
        ask: u64,
    },
}
/// A notifier's answer to a [`FolderAsked`].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct FolderAnswer {
    pub ask: u64,
    pub listing: FolderListing,
}

/// Each level's rows read whole, the top's for `None`.
pub type LevelRows<'a> = &'a dyn Fn(Option<&str>) -> Vec<FolderRow>;

/// A notifier's open level asks, each with its level and what it was last answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderAsks {
    open: std::collections::BTreeMap<u64, OpenLevel>,
}

/// One open level ask: the folder it names, its limit and what it was last answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenLevel {
    folder: Option<String>,
    limit: u32,
    told: Option<FolderListing>,
}

impl FolderAsks {
    pub fn heard(&mut self, asked: FolderAsked) {
        match asked {
            FolderAsked::Open { ask, folder, limit } => {
                let level = OpenLevel {
                    folder,
                    limit,
                    told: None,
                };
                self.open.insert(ask, level)
            }
            FolderAsked::Closed { ask } => self.open.remove(&ask),
        };
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn answers(&mut self, level: Result<LevelRows<'_>, &str>) -> Vec<FolderAnswer> {
        let mut owed = Vec::new();
        for (ask, open) in &mut self.open {
            let listing = match level {
                Ok(level) => {
                    let rows = level(open.folder.as_deref());
                    FolderListing::Page(FolderPage::first(open.limit, &rows))
                }
                Err(why) => FolderListing::Failed(why.to_owned()),
            };
            if open.told.as_ref() != Some(&listing) {
                open.told = Some(listing.clone());
                owed.push(FolderAnswer { ask: *ask, listing });
            }
        }
        owed
    }
}

/// The slot's view follows the titles of `items` of `program`, as that program's notifier tells them.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TitleAsk {
    pub program: String,
    pub items: Vec<String>,
}
/// An item of a `slot.titles`: the titles its notifier told, each with the item it names.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Titles {
    pub rows: Vec<ListRow>,
}
/// An ask of the titles of `items` of this notifier's program: opened, or closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub enum TitleAsked {
    /// An ask opened, or handed on from the notifier before this one: every title is owed.
    Open { ask: u64, items: Vec<String> },
    /// An ask its view let go of.
    Closed { ask: u64 },
}
/// A notifier's titles for a [`TitleAsked`]: those it has not told that ask yet, as they are now.
/// The first answer to an ask tells every title of its items, so an item it leaves out has none.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct TitleAnswer {
    pub ask: u64,
    pub rows: Vec<ListRow>,
}

/// What a notifier read of the title of an item an ask names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleRead {
    /// It was not read yet.
    Unread,
    /// It was read, and the program has no title for it.
    Untitled,
    Titled(String),
    /// A title this device alone made out ([`ListRow`]'s `only_here`).
    TitledOnlyHere(String),
}

impl TitleRead {
    /// What `titles` says of `item`: it holds every item that was read, with its title if it has one.
    pub fn of(
        titles: Option<&std::collections::BTreeMap<String, Option<String>>>,
        item: &str,
    ) -> Self {
        match titles.and_then(|titles| titles.get(item)) {
            None => Self::Unread,
            Some(None) => Self::Untitled,
            Some(Some(title)) => Self::Titled(title.clone()),
        }
    }

    /// Whether the program has no title for it, none while that is not read.
    pub fn is_untitled(&self) -> Option<bool> {
        match self {
            Self::Unread => None,
            Self::Untitled => Some(true),
            Self::Titled(_) | Self::TitledOnlyHere(_) => Some(false),
        }
    }
}

/// A notifier's open title asks, each with its items and the title it last told of each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleAsks {
    open: std::collections::BTreeMap<u64, OpenTitles>,
}

/// One open title ask: its items, the title it last told of each and whether it was answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OpenTitles {
    items: Vec<String>,
    told: std::collections::BTreeMap<String, ListRow>,
    answered: bool,
}

impl TitleAsks {
    pub fn heard(&mut self, asked: TitleAsked) {
        match asked {
            TitleAsked::Open { ask, items } => {
                let open = OpenTitles {
                    items,
                    ..OpenTitles::default()
                };
                self.open.insert(ask, open)
            }
            TitleAsked::Closed { ask } => self.open.remove(&ask),
        };
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn items(&self) -> std::collections::BTreeSet<String> {
        (self.open.values())
            .flat_map(|open| open.items.iter().cloned())
            .collect()
    }

    /// What each ask is owed now that `read` says what was read of its items. An ask's first
    /// answer waits until all of them were read and goes out even with no title in it, so whoever
    /// asked learns which of its items have none; after it, a title goes out as it moves.
    pub fn answers(&mut self, read: &dyn Fn(&str) -> TitleRead) -> Vec<TitleAnswer> {
        let mut owed = Vec::new();
        for (ask, open) in &mut self.open {
            let titles: Vec<TitleRead> = open.items.iter().map(|item| read(item)).collect();
            let is_whole = !titles.contains(&TitleRead::Unread);
            let is_first = !open.answered;
            if is_first & !is_whole {
                continue;
            }
            let mut rows = Vec::new();
            for (item, title) in open.items.iter().zip(titles) {
                let only_here = matches!(title, TitleRead::TitledOnlyHere(_));
                let (TitleRead::Titled(title) | TitleRead::TitledOnlyHere(title)) = title else {
                    continue;
                };
                let row = ListRow {
                    item: item.clone(),
                    title,
                    only_here,
                };
                if open.told.get(item) != Some(&row) {
                    open.told.insert(item.clone(), row.clone());
                    rows.push(row);
                }
            }
            open.answered = true;
            if is_first | !rows.is_empty() {
                owed.push(TitleAnswer { ask: *ask, rows });
            }
        }
        owed
    }
}

/// An item of a `slot.endings`: all of the asked items that have ended, as their program's notifier
/// tells it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Endings {
    pub items: Vec<String>,
}
/// A notifier's answer to a `notify.endings` ask: all of the asked items that have ended, told once
/// each was read and again as they move, so one that is there again is left out.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct EndedAnswer {
    pub ask: u64,
    pub items: Vec<String>,
}

/// An item of a `slot.items_of`: asked addresses, each with the item of its program it belongs to.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ItemsOf {
    pub rows: Vec<ItemOf>,
}
/// One asked address and the item it belongs to, in `host.showing`'s grammar: empty when the address is none of the program's items.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ItemOf {
    pub address: String,
    pub item: String,
}
/// A notifier's answer to a `notify.items_of` ask: every address it asked, each with its item.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ItemsOfAnswer {
    pub ask: u64,
    pub rows: Vec<ItemOf>,
}

impl ItemsOfAnswer {
    pub fn to(asked: &TitleAsked, item_of: &dyn Fn(&str) -> String) -> Option<Self> {
        let TitleAsked::Open { ask, items } = asked else {
            return None;
        };
        let rows = (items.iter())
            .map(|address| ItemOf {
                address: address.clone(),
                item: item_of(address),
            })
            .collect();
        Some(Self { ask: *ask, rows })
    }
}

/// A notifier's open ending asks, each with its items and those it told have ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EndingAsks {
    open: std::collections::BTreeMap<u64, OpenEndings>,
}

/// One open ending ask: its items and those it told have ended, none before its first answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OpenEndings {
    items: Vec<String>,
    told: Option<Vec<String>>,
}

impl EndingAsks {
    pub fn heard(&mut self, asked: TitleAsked) {
        match asked {
            TitleAsked::Open { ask, items } => {
                let open = OpenEndings { items, told: None };
                self.open.insert(ask, open)
            }
            TitleAsked::Closed { ask } => self.open.remove(&ask),
        };
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn items(&self) -> std::collections::BTreeSet<String> {
        (self.open.values())
            .flat_map(|open| open.items.iter().cloned())
            .collect()
    }

    /// What each ask is owed now that `has_ended` says which items have ended, none of one not read
    /// yet, on which its ask waits.
    pub fn answers(&mut self, has_ended: &dyn Fn(&str) -> Option<bool>) -> Vec<EndedAnswer> {
        let mut owed = Vec::new();
        for (ask, open) in &mut self.open {
            let read: Option<Vec<bool>> = open.items.iter().map(|item| has_ended(item)).collect();
            let Some(read) = read else {
                continue;
            };
            let ended = open.items.iter().zip(read).filter(|(_, ended)| *ended);
            let items: Vec<String> = ended.map(|(item, _)| item.clone()).collect();
            if open.told.as_ref() != Some(&items) {
                open.told = Some(items.clone());
                owed.push(EndedAnswer { ask: *ask, items });
            }
        }
        owed
    }
}

// The `<capability>` half of every kind in [`ALL`]: what a view's manifest
// declares, and the only names it may. A method is reached only through the
// capability its kind starts with. Two capabilities gate a node, not a
// method: [`Capability::Web`] and [`Capability::Artifact`]; three gate a
// node and their methods: [`Capability::Camera`], [`Capability::Microphone`],
// [`Capability::Live`].
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
#[borsh(use_discriminant = true)]
pub enum Capability {
    Chain,
    Program,
    Op,
    Invite,
    Link,
    Blob,
    Host,
    Clock,
    Clipboard,
    Notify,
    Store,
    /// The view draws web pages ([`crate::Node::Web`]). No method starts with it.
    Web,
    /// Tracks through the connected node, off consensus (`live.*`): the
    /// node lets an account publish or subscribe in a room only as the
    /// view's program granted it. Also gates the pieces that publish or
    /// play one: a camera or microphone piece's `publish`, and every
    /// [`crate::Node::Remote`] and [`crate::Node::Voices`].
    Live,
    /// The view places camera pieces ([`crate::Node::Camera`]) and lists
    /// the cameras (`camera.devices`). Apart from `microphone`, as the
    /// system asks for each apart: a voice-only view never gets a camera.
    Camera,
    /// The view places microphone pieces ([`crate::Node::Microphone`]),
    /// which also play on a speaker, lists the microphones and speakers
    /// (`microphone.devices`) and plays the test chime on a speaker
    /// (`microphone.chime`).
    Microphone,
    // The view asks the person for files on this device (`file.pick`):
    // what they pick, by name, and nothing else of the device's, and reads
    // what it holds of them (`file.read`). Putting them on the network is
    // an op (`op.put`), under [`Capability::Op`].
    File,
    // The view embeds artifacts ([`crate::Node::Artifact`]), `duck://` pages the app reads and confines.
    Artifact,
    Key = 18,
    /// WebRTC voice calls on the app's own microphone and speaker (`voice.*`).
    Voice,
    /// The view plays sound files on the app's speaker ([`crate::Node::Sound`]) and
    /// videos with their sound ([`crate::Node::Video`]).
    Sound,
    /// The view reads only its own costs (`perf.views`) and keeps the counters on while it shows them (`perf.record`).
    Perf,
    /// The view shares a screen ([`crate::Node::Screen`]) on a press and the person's consent for that capture.
    Screen,
    /// The view opens the http(s) links the app opens: the app hands each to the view that declares this, as its `host.route` (the whole address; see [`HostRoute`]), and to the system browser when none does or the app has no web view; when more than one installed view declares it, the first by program name gets them. No method starts with it.
    Browse,
    /// Asked by notifiers built while one could run for many accounts at once. No method starts
    /// with it any more; it stays because the codec writes a capability as its place here.
    Recipient,
    /// The view reads its program's rooms' sessions and sends them its person's inputs
    /// (`session.*`), through the connected node.
    Session,
    /// Calls to a node over a lane under the view's own program (`lane.call`), and what a node goes
    /// on saying on one (`lane.follow`).
    Lane,
    Code,
    /// The view can fill the app's sidebar slot (`slot.*`): the host seats it there only when the network's sidebar role names its program.
    Slot,
    /// The view asks how big runs of text draw on this host (`text.measure`).
    Text,
    /// The view keeps what its microphone piece records ([`crate::MicCommand::Take`]) and hears
    /// how loud it is meanwhile. No method starts with it, and it goes beside `microphone`.
    Recording,
    /// The view lays out the app's search window for the person who picked it (`spotlight.*`,
    /// [`crate::Node::SpotlightRow`]). It sees what every network this device knows found and whom
    /// the person can ask there, so it is the view's only capability, and such a view opens nowhere
    /// else.
    Spotlight,
    /// The view asks the code of other programs on this device, answers theirs, and signs what hands
    /// keys out where its program fills the role that does (`device.*`).
    Device,
}
impl Capability {
    pub const ALL: [Self; 32] = [
        Self::Chain,
        Self::Program,
        Self::Op,
        Self::Invite,
        Self::Link,
        Self::Blob,
        Self::Host,
        Self::Clock,
        Self::Clipboard,
        Self::Notify,
        Self::Store,
        Self::Web,
        Self::Live,
        Self::Camera,
        Self::Microphone,
        Self::File,
        Self::Artifact,
        Self::Key,
        Self::Voice,
        Self::Sound,
        Self::Perf,
        Self::Screen,
        Self::Browse,
        Self::Recipient,
        Self::Session,
        Self::Lane,
        Self::Code,
        Self::Slot,
        Self::Text,
        Self::Recording,
        Self::Spotlight,
        Self::Device,
    ];

    /// The name a manifest and a kind spell it with.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chain => "chain",
            Self::Program => "program",
            Self::Op => "op",
            Self::Invite => "invite",
            Self::Link => "link",
            Self::Blob => "blob",
            Self::Host => "host",
            Self::Clock => "clock",
            Self::Clipboard => "clipboard",
            Self::Notify => "notify",
            Self::Store => "store",
            Self::Web => "web",
            Self::Live => "live",
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::File => "file",
            Self::Artifact => "artifact",
            Self::Key => "key",
            Self::Voice => "voice",
            Self::Sound => "sound",
            Self::Perf => "perf",
            Self::Screen => "screen",
            Self::Browse => "browse",
            Self::Recipient => "recipient",
            Self::Session => "session",
            Self::Lane => "lane",
            Self::Code => "code",
            Self::Slot => "slot",
            Self::Text => "text",
            Self::Recording => "recording",
            Self::Spotlight => "spotlight",
            Self::Device => "device",
        }
    }

    /// The one wording every app and view shows. A method that lets a view do more under a
    /// capability changes its words here, in the same change.
    pub const fn allows(self) -> Words {
        use crate::sentences as says;
        match self {
            Self::Chain => says::allows_chain,
            Self::Program => says::allows_program,
            Self::Op => says::allows_op,
            Self::Invite => says::allows_invite,
            Self::Link => says::allows_link,
            Self::Blob => says::allows_blob,
            Self::Host => says::allows_host,
            Self::Clock => says::allows_clock,
            Self::Clipboard => says::allows_clipboard,
            Self::Notify => says::allows_notify,
            Self::Store => says::allows_store,
            Self::Web => says::allows_web,
            Self::Browse => says::allows_browse,
            Self::Live => says::allows_live,
            Self::Camera => says::allows_camera,
            Self::Microphone => says::allows_microphone,
            Self::Recording => says::allows_recording,
            Self::Spotlight => says::allows_spotlight,
            Self::Device => says::allows_device,
            Self::File => says::allows_file,
            Self::Artifact => says::allows_artifact,
            Self::Key => says::allows_key,
            Self::Voice => says::allows_voice,
            Self::Sound => says::allows_sound,
            Self::Perf => says::allows_perf,
            Self::Screen => says::allows_screen,
            Self::Recipient => says::allows_recipient,
            Self::Session => says::allows_session,
            Self::Lane => says::allows_lane,
            Self::Code => says::allows_code,
            Self::Slot => says::allows_slot,
            Self::Text => says::allows_text,
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == name)
    }

    /// A kind split into its capability and its verb: `chain.status` is
    /// `(Chain, "status")`. `None` for a kind no capability starts.
    pub fn of_kind(kind: &str) -> Option<(Self, &str)> {
        let (capability, verb) = kind.split_once('.')?;
        Some((Self::parse(capability)?, verb))
    }
}

/// Every code a host refuses a method with, beside the program codes in
/// [`crate::code`] that ride through as the node or the program wrote them.
/// A view branches on these; the strings are wire, so one never changes.
pub mod refusal {
    macro_rules! codes {
        ($($(#[$doc:meta])* $code:ident = $wire:literal;)*) => {
            $($(#[$doc])* pub const $code: &str = $wire;)*

            pub const ALL: &[&str] = &[$($code),*];
        };
    }

    codes! {
        /// The kind is not in [`super::ALL`], or this host does not answer it.
        UNKNOWN_REQUEST = "unknown_request";
        /// The kind's capability is not in the view's manifest.
        UNDECLARED_CAPABILITY = "undeclared_capability";
        UNDECLARED_TARGET = "undeclared_target";
        /// The person said no to what the host asked them. A host that does not list `op.out` says it
        /// too of what is [`NOT_ASKED`] since.
        CONSENT_REFUSED = "consent_refused";
        /// The payload does not decode as the method's request, or says nothing
        /// the method can act on.
        MALFORMED_REQUEST = "malformed_request";
        /// `session.watch` names a room the sessions role holds no session for.
        NO_SESSION = "no_session";
        /// No account of this device reads as the one the request names, so nothing is posted for it.
        NO_READER = "no_reader";
        /// A live object over the most its track's mode carries in one object
        /// on the node's wire; the track goes on.
        TOO_LARGE = "too_large";
        /// No node is connected.
        NOT_CONNECTED = "not_connected";
        /// The node connection changed while the request waited.
        STALE_CONNECTION = "stale_connection";
        SESSION_LOCKED = "session_locked";
        /// Nothing reached the node: safe to send again.
        RPC_CLIENT = "rpc_client";
        /// The node failed the request, or its answer went missing: it may have
        /// run. Never on `op.submit`, whose missing answer is
        /// [`Submitted::InDoubt`](super::Submitted::InDoubt).
        NODE_FAILED = "node_failed";
        /// The host itself failed (its disk, its config), not the request.
        HOST_FAULT = "host_fault";
        /// The widget command does not apply to the tree the view shows now.
        INVALID_WIDGET_COMMAND = "invalid_widget_command";
        /// The widget refused the command.
        WIDGET_COMMAND_FAILED = "widget_command_failed";
        /// The command's target left the tree before it ran.
        WIDGET_UNMOUNTED = "widget_unmounted";
        /// The method needs a person's input (a press or a key) in the view, and
        /// there was none, or it was spent on an earlier request.
        NEEDS_GESTURE = "needs_gesture";
        /// This host makes no such invite, however often it is asked: it holds no access info to put in
        /// one (`invite.device`), or runs no validator of the network (`invite.create`). What may pass
        /// has a code of its own; an older host says this one of an `invite.create` that failed once too.
        INVITE_UNSUPPORTED = "invite_unsupported";
        /// The host closed the request with no answer; written on the view's
        /// side, by the SDK.
        REQUEST_CLOSED = "request_closed";
        /// The host has no live session with the connected node. It says
        /// nothing of the room, the grant or anyone in it: only the node's
        /// own refusal does. A host asks again by itself, on the network's
        /// next block or connection; one that does not ends the request with
        /// this, and the view opens it again once the node is heard.
        LIVE_UNAVAILABLE = "live_unavailable";
        /// A `live.send` onto a track this view does not publish (never, or no
        /// longer: its publication was refused or ended).
        LIVE_NOT_PUBLISHED = "live_not_published";
        /// The view's program took back the grant that let this account
        /// publish, subscribe to or watch this: the request's last item. An ask
        /// the program has not granted yet is not refused: it waits, and hears
        /// `Waiting` ([`super::Publishing::Waiting`]).
        NOT_GRANTED = "not_granted";
        /// The lane is another program's, whose view does not share it with the views of others
        /// ([`crate::manifest::shared_lanes`]).
        NOT_SHARED = "not_shared";
        /// A followed lane's stream broke before its far end finished, and not because the app lost the
        /// way it came by, which opens another ([`super::LaneHeard::Opened`]).
        LANE_BROKEN = "lane_broken";
        /// The node did not take the proof the host signed with the session's
        /// key, and opened no live session: the request's last item.
        BAD_PROOF = "bad_proof";
        /// Another account publishes this track, or another window of this app
        /// does.
        DUPLICATE_TRACK = "duplicate_track";
        /// A subscription to a track no one publishes: subscribe again when
        /// `live.tracks` announces it.
        UNKNOWN_TRACK = "unknown_track";
        /// The publisher ended the track.
        TRACK_ENDED = "track_ended";
        /// The track has no publisher any more: its connection went away with
        /// the track up, the same account published it again elsewhere, or the
        /// room's program took the publisher's grant back.
        PUBLISHER_GONE = "publisher_gone";
        UNDECLARED_HOST = "undeclared_host";
        NO_SECRET_STORE = "no_secret_store";
        SECRET_STORE_REFUSED = "secret_store_refused";
        /// Nobody hears the ask: no view embeds this one with an `on_ask` (`host.frame_ask`), or the program asked has no code that answers on a device (`device.ask`).
        UNHEARD = "unheard";
        /// The op needed the person's yes and they were never asked for it: another confirmation of
        /// this view still waits, or there is nowhere to ask. They know nothing of it, so a view
        /// tells them. `consent_refused` before `op.out`.
        NOT_ASKED = "not_asked";
        /// What was asked counts, and the account's keys that check their person first are all on
        /// other devices (`Guards` of identity). The message names them.
        GUARD_ELSEWHERE = "guard_elsewhere";
        /// Nothing was signed, since the person was not checked: nothing on this device checks who is there, or the check
        /// ended without them, by their own Cancel too. The message says which, and a view tells it.
        NO_CHECK = "no_check";
        /// Nothing was signed here: another device of the person signs it, and the request for it waits there. The message says
        /// where, and a view shows it as it stands.
        ASKED_ELSEWHERE = "asked_elsewhere";
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_says_which_nodes_it_draws_and_an_earlier_one_draws_what_its_level_has() {
        use crate::{NodeKind, WebCommandKind};
        let hosted = |level, kinds: &[&str]| Hosted {
            level,
            kinds: kinds.iter().map(|kind| (*kind).to_owned()).collect(),
        };
        let phone = hosted(crate::BODIES_LEVEL, &["node/Video", "web/Back"]);
        assert!(!phone.records_takes());
        assert!(hosted(crate::SOUND_LEVEL, &["mic/Take"]).records_takes());
        assert!(!hosted(crate::BODIES_LEVEL - 1, &[]).draws(NodeKind::Sound));
        assert!(phone.draws(NodeKind::Video));
        assert!(!phone.draws(NodeKind::Screen));
        assert!(phone.carries_out(WebCommandKind::Back));
        assert!(!phone.carries_out(WebCommandKind::Find));
        let earlier = hosted(32, &["link.press"]);
        assert!(earlier.draws(NodeKind::Screen));
        assert!(earlier.draws(NodeKind::Video));
        assert!(!earlier.draws(NodeKind::Embed));
        assert!(!earlier.carries_out(WebCommandKind::Back));
    }

    #[test]
    fn an_open_ask_is_answered_its_first_rows_again_only_when_they_move_until_it_closes() {
        let rows = |items: &[&str]| -> Vec<ListRow> {
            (items.iter())
                .map(|item| ListRow {
                    item: (*item).to_owned(),
                    title: format!("#{item}"),
                    only_here: false,
                })
                .collect()
        };
        let shown = |answers: Vec<ListAnswer>| -> Vec<(u64, Vec<String>, bool)> {
            (answers.into_iter())
                .map(|answer| match answer.listing {
                    Listing::Page(page) => {
                        let items = page.rows.into_iter().map(|row| row.item).collect();
                        (answer.ask, items, page.more)
                    }
                    other => panic!("not a page: {other:?}"),
                })
                .collect()
        };
        let mut asks = ListAsks::default();
        asks.heard(ListAsked::Open { ask: 1, limit: 2 });
        asks.heard(ListAsked::Open { ask: 2, limit: 3 });
        let list = rows(&["a", "b", "c"]);
        assert_eq!(
            shown(asks.answers(Ok(&list))),
            vec![
                (1, vec!["a".into(), "b".into()], true),
                (2, vec!["a".into(), "b".into(), "c".into()], false),
            ]
        );
        assert!(asks.answers(Ok(&list)).is_empty());
        let moved = rows(&["a", "b", "d"]);
        assert_eq!(
            shown(asks.answers(Ok(&moved))),
            vec![(2, vec!["a".into(), "b".into(), "d".into()], false)]
        );
        asks.heard(ListAsked::Closed { ask: 2 });
        let failed = asks.answers(Err("node_failed"));
        assert_eq!(
            failed,
            vec![ListAnswer {
                ask: 1,
                listing: Listing::Failed("node_failed".into()),
            }]
        );
        asks.heard(ListAsked::Closed { ask: 1 });
        assert!(asks.is_empty());
        assert!(asks.answers(Ok(&list)).is_empty());
    }

    #[test]
    fn an_open_level_ask_is_answered_its_own_levels_first_rows_again_only_when_they_move() {
        let item = |name: &str| {
            FolderRow::Item(ListRow {
                item: name.to_owned(),
                title: format!("#{name}"),
                only_here: false,
            })
        };
        let jobs = FolderRow::Folder {
            path: "jobs".into(),
            title: "jobs".into(),
            own: None,
        };
        let levels = |inside: &'static [&'static str]| {
            let (top, jobs) = (vec![jobs.clone(), item("general")], inside);
            move |folder: Option<&str>| match folder {
                None => top.clone(),
                Some("jobs") => jobs.iter().map(|name| item(name)).collect(),
                Some(_) => Vec::new(),
            }
        };
        let mut asks = FolderAsks::default();
        asks.heard(FolderAsked::Open {
            ask: 1,
            folder: None,
            limit: 1,
        });
        asks.heard(FolderAsked::Open {
            ask: 2,
            folder: Some("jobs".into()),
            limit: 5,
        });
        let first = levels(&["j-1", "j-2"]);
        assert_eq!(
            asks.answers(Ok(&first)),
            vec![
                FolderAnswer {
                    ask: 1,
                    listing: FolderListing::Page(FolderPage {
                        rows: vec![jobs.clone()],
                        more: true,
                    }),
                },
                FolderAnswer {
                    ask: 2,
                    listing: FolderListing::Page(FolderPage {
                        rows: vec![item("j-1"), item("j-2")],
                        more: false,
                    }),
                },
            ]
        );
        assert!(asks.answers(Ok(&first)).is_empty());
        let moved = levels(&["j-1", "j-3"]);
        let answered: Vec<u64> = (asks.answers(Ok(&moved)).iter())
            .map(|answer| answer.ask)
            .collect();
        assert_eq!(answered, vec![2], "only the level whose rows moved");
        asks.heard(FolderAsked::Closed { ask: 2 });
        assert_eq!(
            asks.answers(Err("node_failed")),
            vec![FolderAnswer {
                ask: 1,
                listing: FolderListing::Failed("node_failed".into()),
            }]
        );
        asks.heard(FolderAsked::Closed { ask: 1 });
        assert!(asks.is_empty());
    }

    #[test]
    fn an_open_title_ask_is_told_every_title_it_can_then_only_the_ones_that_move() {
        let titles = |known: &'static [(&'static str, &'static str)]| {
            move |item: &str| {
                let title = (known.iter()).find(|(of, _)| *of == item);
                title.map_or(TitleRead::Untitled, |(_, title)| {
                    TitleRead::Titled((*title).to_owned())
                })
            }
        };
        let row = |item: &str, title: &str| ListRow {
            item: item.to_owned(),
            title: title.to_owned(),
            only_here: false,
        };
        let mut asks = TitleAsks::default();
        asks.heard(TitleAsked::Open {
            ask: 1,
            items: vec!["7".into(), "8".into(), "9".into()],
        });
        let first = titles(&[("7", "Spec"), ("8", "Plans")]);
        assert_eq!(
            asks.answers(&first),
            vec![TitleAnswer {
                ask: 1,
                rows: vec![row("7", "Spec"), row("8", "Plans")],
            }]
        );
        assert!(asks.answers(&first).is_empty());
        let renamed = titles(&[("7", "Spec, shipped"), ("8", "Plans"), ("9", "Notes")]);
        assert_eq!(
            asks.answers(&renamed),
            vec![TitleAnswer {
                ask: 1,
                rows: vec![row("7", "Spec, shipped"), row("9", "Notes")],
            }],
            "only the titles that moved, and one now held"
        );
        asks.heard(TitleAsked::Open {
            ask: 2,
            items: vec!["7".into()],
        });
        assert_eq!(
            asks.answers(&renamed),
            vec![TitleAnswer {
                ask: 2,
                rows: vec![row("7", "Spec, shipped")],
            }],
            "an ask opened afresh, as one handed on to a new notifier is, is told every title"
        );
        asks.heard(TitleAsked::Closed { ask: 1 });
        asks.heard(TitleAsked::Closed { ask: 2 });
        assert!(asks.is_empty());
    }

    #[test]
    fn a_title_ask_is_first_told_once_all_its_items_are_read_though_none_has_a_title() {
        let mut asks = TitleAsks::default();
        asks.heard(TitleAsked::Open {
            ask: 1,
            items: vec!["7".into(), "8".into()],
        });
        let half = |item: &str| match item {
            "7" => TitleRead::Titled("Spec".into()),
            _ => TitleRead::Unread,
        };
        assert!(asks.answers(&half).is_empty(), "one item is not read yet");
        let whole = |item: &str| match item {
            "7" => TitleRead::Titled("Spec".into()),
            _ => TitleRead::Untitled,
        };
        let told = asks.answers(&whole);
        let items = told.iter().map(|answer| answer.rows.len());
        assert_eq!(items.collect::<Vec<_>>(), [1]);
        assert!(asks.answers(&whole).is_empty());
        assert!(asks.answers(&half).is_empty(), "nothing moved");

        asks.heard(TitleAsked::Open {
            ask: 2,
            items: vec!["9".into()],
        });
        let nothing = |_: &str| TitleRead::Untitled;
        let told = TitleAnswer {
            ask: 2,
            rows: Vec::new(),
        };
        assert_eq!(asks.answers(&nothing), [told], "said once, with no title");
        assert!(asks.answers(&nothing).is_empty());
    }

    #[test]
    fn an_items_of_ask_is_answered_whole_as_it_opens_and_not_as_it_closes() {
        let item_of = |address: &str| match address.split_once('/') {
            Some((page, _)) => page.to_owned(),
            None if address == "room" => String::new(),
            None => address.to_owned(),
        };
        let opened = TitleAsked::Open {
            ask: 4,
            items: vec!["7/2".into(), "7".into(), "room".into()],
        };
        let belongs = |address: &str, item: &str| ItemOf {
            address: address.into(),
            item: item.into(),
        };
        assert_eq!(
            ItemsOfAnswer::to(&opened, &item_of),
            Some(ItemsOfAnswer {
                ask: 4,
                rows: vec![belongs("7/2", "7"), belongs("7", "7"), belongs("room", "")],
            })
        );
        let closed = TitleAsked::Closed { ask: 4 };
        assert_eq!(ItemsOfAnswer::to(&closed, &item_of), None);
    }

    #[test]
    fn an_ending_ask_is_told_all_that_has_ended_once_each_is_read_and_again_as_it_moves() {
        let mut asks = EndingAsks::default();
        asks.heard(TitleAsked::Open {
            ask: 1,
            items: vec!["jobs".into(), "lobby".into()],
        });
        let told = |ask, items: &[&str]| {
            let items = items.iter().map(|item| (*item).to_owned()).collect();
            vec![EndedAnswer { ask, items }]
        };
        let half = |item: &str| (item == "jobs").then_some(true);
        assert!(asks.answers(&half).is_empty(), "one item is not read yet");
        let jobs = |item: &str| Some(item == "jobs");
        assert_eq!(asks.answers(&jobs), told(1, &["jobs"]));
        assert!(asks.answers(&jobs).is_empty(), "told once");
        assert_eq!(asks.answers(&|_| Some(true)), told(1, &["jobs", "lobby"]));
        assert_eq!(
            asks.answers(&|_| Some(false)),
            told(1, &[]),
            "what is there again is left out"
        );
        asks.heard(TitleAsked::Open {
            ask: 2,
            items: vec!["lobby".into()],
        });
        assert_eq!(
            asks.answers(&|_| Some(false)),
            told(2, &[]),
            "an ask opened afresh is answered though nothing has ended"
        );
        asks.heard(TitleAsked::Closed { ask: 1 });
        asks.heard(TitleAsked::Closed { ask: 2 });
        assert!(asks.is_empty());
    }

    #[test]
    fn a_capability_crosses_as_the_place_it_has_always_had() {
        let places = [
            "chain",
            "program",
            "op",
            "invite",
            "link",
            "blob",
            "host",
            "clock",
            "clipboard",
            "notify",
            "store",
            "web",
            "live",
            "camera",
            "microphone",
            "file",
            "artifact",
            "key",
            "voice",
            "sound",
            "perf",
            "screen",
            "browse",
            "recipient",
            "session",
            "lane",
            "code",
            "slot",
            "text",
            "recording",
            "spotlight",
            "device",
        ];
        assert_eq!(Capability::ALL.map(Capability::as_str), places);
        for (place, capability) in (0u32..).zip(Capability::ALL) {
            assert_eq!(crate::encode(&capability), crate::encode(&place));
        }
    }

    #[test]
    fn capabilities_are_exactly_the_prefixes_of_every_kind() {
        let mut prefixes: Vec<&str> = ALL
            .iter()
            .map(|kind| Capability::of_kind(kind).unwrap().0.as_str())
            .collect();
        prefixes.sort_unstable();
        prefixes.dedup();
        // `web`, `artifact`, `screen` and `sound` gate a node (`Node::Web`,
        // `Node::Artifact`, `Node::Screen`, `Node::Sound`), `recording` a
        // microphone's take, not a method, and `recipient`'s methods are gone
        let mut known: Vec<&str> = Capability::ALL
            .into_iter()
            .filter(|capability| {
                !matches!(
                    capability,
                    Capability::Web
                        | Capability::Artifact
                        | Capability::Screen
                        | Capability::Browse
                        | Capability::Recipient
                        | Capability::Recording
                        | Capability::Sound
                )
            })
            .map(Capability::as_str)
            .collect();
        known.sort_unstable();
        assert_eq!(prefixes, known);
        assert_eq!(Capability::parse("link"), Some(Capability::Link));
        assert_eq!(Capability::parse("web"), Some(Capability::Web));
        assert_eq!(Capability::parse("artifact"), Some(Capability::Artifact));
        assert_eq!(Capability::parse("screen"), Some(Capability::Screen));
        assert_eq!(Capability::parse("browse"), Some(Capability::Browse));
        for name in ["rpc", "chat", "program.query", "", "Chain"] {
            assert_eq!(Capability::parse(name), None, "{name:?}");
        }
        assert_eq!(
            Capability::of_kind("chain.status"),
            Some((Capability::Chain, "status"))
        );
        assert_eq!(Capability::of_kind("chain"), None);
    }

    struct Binary;
    impl Program for Binary {
        const NAME: &'static str = "binary";
        type Op = ();
        type Query = (u64, String);
        type Reply = Vec<u32>;

        fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
            unreachable!()
        }

        fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
            unreachable!()
        }
    }

    #[test]
    fn program_methods_address_their_program_and_carry_its_bytes() {
        let request = (42, "query".to_owned());
        let bytes = Query::<Binary>::encode_request(&request);
        let call: Call = crate::decode(&bytes).unwrap();
        assert_eq!(call.target, "binary");
        assert_eq!(call.body, encode(&request));
        assert_eq!(Query::<Binary>::decode_request(&bytes).unwrap(), request);
        let other = crate::encode(&Call {
            target: "other".into(),
            body: encode(&request),
        });
        assert!(Query::<Binary>::decode_request(&other).is_err());
        let reply = vec![1, 2, 3];
        assert_eq!(
            Query::<Binary>::decode_reply(&Query::<Binary>::encode_reply(&reply)).unwrap(),
            reply
        );
    }

    /// A host reads the places it knows and refuses any other byte, so a
    /// place a newer view names is `malformed_request` on an older host,
    /// never some other place.
    #[test]
    fn a_place_this_host_does_not_know_does_not_decode() {
        let account = HostShow::encode_request(&Place::Account);
        assert_eq!(account, [0]);
        assert_eq!(HostShow::decode_request(&account), Ok(Place::Account));
        assert_eq!(HostShow::decode_request(&[3]), Ok(Place::AddDevice));
        for hostile in [&[4][..], &[u8::MAX], &[], &[0, 0]] {
            assert!(HostShow::decode_request(hostile).is_err(), "{hostile:?}");
        }
    }

    #[test]
    fn every_kind_is_listed_once() {
        let mut kinds = ALL.to_vec();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds.len(), ALL.len());
        assert!(ALL.iter().all(|kind| kind.split_once('.').is_some()));
    }
}
