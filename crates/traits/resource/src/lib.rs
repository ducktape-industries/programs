//! The `resource` trait: what a program answers of the things it keeps, so any other may show one, talk about
//! it or keep to who reads it without knowing the program, and what it is told when one has another owner.
//! An address names the program that is asked, so none registers; one without it has nothing others talk about.
pub mod address;
pub mod before;
mod said;

pub use abi::AccountNumber;
pub use address::{Address, Part, Resource};
pub use program::Principal;
pub use said::{
    Access, Between, Described, Hearing, Label, Level, Linking, Posting, Readers, To, What, called,
};

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{asked_of, wanted_of};
use program::{Error, ExecCtx, Origin, ProgramId, QueryCtx, unexpected_reply};
use store::{PageRequest, PageRows};

program::within!("resource", of_an_address);

/// The trait as a view asks it, of the program an address names.
pub type Asked = program::within::ByTrait<Op>;

/// What a program is told of the things it keeps.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Told);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Told {
    /// Somebody else owns the thing the program keeps at this key of its own.
    ChangedHands { key: Vec<u8> } = 0,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Access(Option<crate::Access>))]
    Access { kind: String, id: String } = 0,
    #[ask(Reply::Admits(Vec<Principal>))]
    Admits {
        kind: String,
        id: String,
        to: To,
        who: Vec<Principal>,
    } = 1,
    #[ask(Reply::Described(Option<Described>))]
    Describe { what: What } = 2,
    #[ask(Reply::Links(PageRows<Open<Linking>>))]
    Links {
        at: Address,
        between: Vec<Between>,
        page: PageRequest,
    } = 3,
    #[ask(Reply::TakenIn(Vec<(Address, Resource)>))]
    TakenIn { at: Vec<Address> } = 4,
    /// Each thing by the rest of its link, as `What::Link` names one.
    #[ask(Reply::Removals(Vec<Option<Removal>>))]
    Removals {
        tails: Vec<Vec<String>>,
        by: AccountNumber,
    } = 5,
    /// Resources whose rules hold here too: theirs win over this one's own, and none over another of them.
    #[ask(Reply::KeepsTo(Vec<Resource>))]
    KeepsTo { kind: String, id: String } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Access(Option<Access>) = 0,
    Admits(Vec<Principal>) = 1,
    Described(Option<Described>) = 2,
    Links(PageRows<Open<Linking>>) = 3,
    TakenIn(Vec<(Address, Resource)>) = 4,
    Removals(Vec<Option<Removal>>) = 5,
    KeepsTo(Vec<Resource>) = 6,
}

/// How an account takes a thing away.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Removal {
    /// The op of the program's own, as its bytes.
    pub op: Vec<u8>,
    pub leaves: Leaves,
}

/// What there is of a thing once it was taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Leaves {
    /// The thing, which is only over, as a task cancelled or a room archived, and stays filed where it was.
    Itself = 0,
    /// Nothing, for good.
    Nothing = 1,
    /// Nothing anywhere, until someone brings it back where its program lists what was deleted.
    AWayBack = 2,
}

/// What a program answers of its resources.
pub trait Resources {
    /// None where the program has no such resource: an asker takes it for a thing anyone reads. So of
    /// one kept to some readers every program that asks for itself is told (`asked_by_a_program`), and
    /// None is the answer to a stranger alone.
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error>;

    /// Those of `who` that are let do it. By default every one of this network's posts where
    /// anyone does, takes part and may be named.
    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let access = Self::access(ctx, kind, id)?;
        Ok(match (access, to) {
            (None, _) => Vec::new(),
            (Some(access), To::Post) if access.posting != Posting::Anyone => Vec::new(),
            (Some(_), To::BeNamed) => who.into_iter().filter(is_of_this_network).collect(),
            (Some(_), To::Post | To::TakePart | To::Answer) => who,
        })
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error>;

    /// The links the program keeps to what is said at `at`. Asked while the words are being read, so
    /// it answers from what it keeps.
    fn links(
        _ctx: &QueryCtx,
        _at: &Address,
        _between: &[Between],
        _page: &PageRequest,
    ) -> Result<PageRows<Open<Linking>>, Error> {
        Ok(PageRows {
            items: Vec::new(),
            next: None,
        })
    }

    /// The program's resources that take what is said at each address for said to them too, as a
    /// piece of work does the talk it came from: whoever works at one hears it there, but in a room
    /// people talk in, where one voice of an agent's answers them. None by default.
    fn taken_in(_ctx: &QueryCtx, _at: &[Address]) -> Result<Vec<(Address, Resource)>, Error> {
        Ok(Vec::new())
    }

    fn keeps_to(_ctx: &QueryCtx, _kind: &str, _id: &str) -> Result<Vec<Resource>, Error> {
        Ok(Vec::new())
    }

    /// Whoever fills the ownership role recorded another owner for the thing the program keeps at
    /// `key`. The key says nothing that the role doesn't answer already, so a program that keeps
    /// something by the owner reads it there again, whoever told it. Nothing to do by default.
    fn changed_hands(_ctx: &ExecCtx, _key: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    /// The op of the program's own by which `by` takes the thing away: what can be
    /// deleted is deleted, and what only comes to an end is ended. `by` signs and sends it, so this
    /// lets nobody do more than they may. None where it is not `by`'s to take away, or gone or over
    /// already, and by default.
    fn removal(
        _ctx: &QueryCtx,
        _tail: &[String],
        _by: AccountNumber,
    ) -> Result<Option<Removal>, Error> {
        Ok(None)
    }
}

/// Whether a program asks for itself, to keep to who reads the thing, and not for an account it runs.
pub fn asked_by_a_program(ctx: &QueryCtx) -> bool {
    let is_a_program = matches!(ctx.env().origin, Origin::Program(_));
    is_a_program && ctx.reads_for().is_none()
}

pub fn is_of_this_network(who: &Principal) -> bool {
    who.account()
        .is_none_or(|account| account & abi::FOREIGN == 0)
}

pub fn take<R: Resources>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {
        Told::ChangedHands { key } => R::changed_hands(ctx, &key),
    }
}

/// Tells `program` that somebody else owns what it keeps at `key`. One that implements no `resource`,
/// or was built before this was told, refuses, which undoes nothing: the refusal comes to the caller's
/// own `reply`.
pub fn changed_hands(ctx: &ExecCtx, program: ProgramId, key: Vec<u8>) {
    wanted_of(ctx, program, &Op(Told::ChangedHands { key }));
}

pub fn answer<R: Resources>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Access { kind, id } => Reply::Access(R::access(ctx, &kind, &id)?),
        Query::Admits { kind, id, to, who } => Reply::Admits(R::admits(ctx, &kind, &id, to, who)?),
        Query::Describe { what } => Reply::Described(R::describe(ctx, what)?),
        Query::Links { at, between, page } => Reply::Links(R::links(ctx, &at, &between, &page)?),
        Query::TakenIn { at } => Reply::TakenIn(R::taken_in(ctx, &at)?),
        Query::Removals { tails, by } => {
            let removals = tails.iter().map(|tail| R::removal(ctx, tail, by));
            Reply::Removals(removals.collect::<Result<_, _>>()?)
        }
        Query::KeepsTo { kind, id } => Reply::KeepsTo(R::keeps_to(ctx, &kind, &id)?),
    })
}

fn other(asked: &str, reply: &Reply) -> Error {
    unexpected_reply(NAME, asked, reply)
}

pub fn access(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Access>, Error> {
    Ok(access_said(ctx, resource)?.flatten())
}

/// As [`access`], and none outside where the program implements no `resource`.
pub fn access_said(ctx: &QueryCtx, of: &Resource) -> Result<Option<Option<Access>>, Error> {
    let query = Query::Access {
        kind: of.kind.clone(),
        id: of.id.clone(),
    };
    match asked_of::<Op>(ctx, of.program.clone(), &query)? {
        None => Ok(None),
        Some(Reply::Access(access)) => Ok(Some(access)),
        Some(reply) => Err(other("Access", &reply)),
    }
}

pub fn admits(
    ctx: &QueryCtx,
    of: &Resource,
    to: To,
    who: Vec<Principal>,
) -> Result<Option<Vec<Principal>>, Error> {
    let query = Query::Admits {
        kind: of.kind.clone(),
        id: of.id.clone(),
        to,
        who,
    };
    match asked_of::<Op>(ctx, of.program.clone(), &query)? {
        None => Ok(None),
        Some(Reply::Admits(admitted)) => Ok(Some(admitted)),
        Some(reply) => Err(other("Admits", &reply)),
    }
}

/// None outside where the program implements no `resource`, and inside where it has no such thing.
pub fn describe(
    ctx: &QueryCtx,
    program: &ProgramId,
    what: What,
) -> Result<Option<Option<Described>>, Error> {
    match asked_of::<Op>(ctx, program.clone(), &Query::Describe { what })? {
        None => Ok(None),
        Some(Reply::Described(described)) => Ok(Some(described)),
        Some(reply) => Err(other("Describe", &reply)),
    }
}

pub fn links(
    ctx: &QueryCtx,
    program: &ProgramId,
    at: Address,
    between: Vec<Between>,
    page: PageRequest,
) -> Result<Option<PageRows<Open<Linking>>>, Error> {
    match asked_of::<Op>(ctx, program.clone(), &Query::Links { at, between, page })? {
        None => Ok(None),
        Some(Reply::Links(links)) => Ok(Some(links)),
        Some(reply) => Err(other("Links", &reply)),
    }
}

/// Those `program` answers of its own: what it says of another's is not its to say.
pub fn taken_in(
    ctx: &QueryCtx,
    program: &ProgramId,
    at: Vec<Address>,
) -> Result<Vec<(Address, Resource)>, Error> {
    match asked_of::<Op>(ctx, program.clone(), &Query::TakenIn { at })? {
        None => Ok(Vec::new()),
        Some(Reply::TakenIn(taken)) => {
            let mut its_own = Vec::new();
            for (at, resource) in taken {
                if ctx.same_program(&resource.program, program)? {
                    its_own.push((at, resource));
                }
            }
            Ok(its_own)
        }
        Some(reply) => Err(other("TakenIn", &reply)),
    }
}

/// For each thing, in the order asked, the op by which `by` takes it away; none of any where
/// `program` was built with no answer to this.
pub fn removals(
    ctx: &QueryCtx,
    program: &ProgramId,
    tails: Vec<Vec<String>>,
    by: AccountNumber,
) -> Result<Vec<Option<Removal>>, Error> {
    let named = tails.len();
    match asked_of::<Op>(ctx, program.clone(), &Query::Removals { tails, by })? {
        None => Ok(vec![None; named]),
        Some(Reply::Removals(removals)) if removals.len() == named => Ok(removals),
        Some(reply) => Err(other("Removals", &reply)),
    }
}

pub fn keeps_to(ctx: &QueryCtx, of: &Resource) -> Result<Vec<Resource>, Error> {
    let query = Query::KeepsTo {
        kind: of.kind.clone(),
        id: of.id.clone(),
    };
    match asked_of::<Op>(ctx, of.program.clone(), &query)? {
        None => Ok(Vec::new()),
        Some(Reply::KeepsTo(others)) => Ok(others),
        Some(reply) => Err(other("KeepsTo", &reply)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
