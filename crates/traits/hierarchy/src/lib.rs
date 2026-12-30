//! The `hierarchy` trait: where the network's resources sit, whoever keeps it. Each program tells what
//! it makes, moves and removes, and asks whom one is kept for, since that account alone reads it then; a
//! screen asks where things sit and what sits at a place, files them, and makes, words and empties the
//! folders. An address is a resource's `duck://` path without the network, as `ducklink::path` spells it.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, call_of, filled_by};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
pub use store::{PageRequest, PageResponse};

program::within!("hierarchy");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// A resource the telling program has.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub address: String,
    /// The accounts it is for alone; none where it is everyone's.
    pub members: Vec<AccountNumber>,
    /// What it was made under, of any program. A part of a thing, as a message is of its room, stands
    /// for the thing.
    pub under: Option<String>,
    /// Who makes it in this very run. What they make under a thing kept for them alone is kept for
    /// them from its first moment, and where they may put nothing the making is refused with it.
    /// What they make for everyone under nothing goes last at the top level, where it is seen. With
    /// none, as when it is told again, it stays where it is, and a place that is refused leaves the
    /// resource without one.
    pub by: Option<AccountNumber>,
}

/// One thing that sits somewhere.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Child {
    /// A folder, by its number.
    Folder(u64) = 0,
    /// A resource, by its address.
    Resource(String) = 1,
}

/// Where somebody files something.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Place {
    /// Last in the folder these names lead to from the top, each folder made where it is not there.
    Folders(Vec<String>) = 0,
    /// Right under another thing, or at the top. Under a resource sits no folder.
    Under { above: Option<Child>, spot: Spot } = 1,
    /// Under nothing it sits under now. A folder always sits somewhere.
    Out = 2,
}

/// Where among what sits there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Spot {
    First = 0,
    Last = 1,
    Before(Child) = 2,
    After(Child) = 3,
}

/// Which folder is worded.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// One that is made with these words, last in another folder or at the top. One at the top may be
    /// its maker's alone, with all that comes to be in it.
    New { within: Option<u64>, kept: bool } = 0,
    /// The one of this number.
    Folder(u64) = 1,
}

/// Where something stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Stands {
    /// Where somebody put it.
    At(Sits) = 0,
    /// Its program told of it for everyone, and nobody put it anywhere.
    Loose = 1,
    /// Nowhere, and it is not loose either: it is over or gone, is for a few accounts alone, was never
    /// told of, or is not for the asker to read.
    Nowhere = 2,
}

impl Stands {
    pub fn sits(self) -> Option<Sits> {
        match self {
            Stands::At(sits) => Some(sits),
            Stands::Loose | Stands::Nowhere => None,
        }
    }
}

/// Where a thing sits.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sits {
    /// From the top down, what it sits right under last; empty for one at the top.
    pub within: Vec<Step>,
    /// Its place among what sits beside it: what sorts lower stands first.
    pub position: Vec<u8>,
}

/// One level something sits within.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Step {
    /// A folder, by its number, with its place among what sits beside it.
    Folder {
        folder: u64,
        name: String,
        position: Vec<u8>,
    } = 0,
    /// Another resource, by its address.
    Resource(String) = 1,
}

/// A place whose things are listed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Level {
    Top = 0,
    /// What sits right under one thing.
    Under(Child) = 1,
    /// What this program told of for everyone and nobody put anywhere, by address.
    Loose(String) = 2,
    /// What was told of for this account among a few alone, the newest first.
    Few(AccountNumber) = 3,
}

/// One thing a level lists.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Listed {
    Folder(Folder) = 0,
    /// A resource, by its address.
    Resource(String) = 1,
}

/// A folder as a level lists it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Folder {
    pub folder: u64,
    pub name: String,
    /// What belongs in it, in a line.
    pub description: String,
    /// The asker made it for themselves alone, with all that is in it. Nobody else is told of it.
    pub kept: bool,
}

/// One thing in a folder, or the folder itself, and what an account sends of it to delete the folder.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Leaving {
    pub child: Child,
    pub fate: Fate,
    /// Sent of it, in this order, to delete the folder with everything in it. None where it keeps the
    /// folder from being deleted that way.
    pub with_all: Option<Vec<Sends>>,
    /// Sent of it to delete the folder alone and keep every thing. None likewise.
    pub alone: Option<Vec<Sends>>,
}

/// What becomes of a thing as its folder is deleted with everything in it.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Fate {
    /// Deleted for good, as a folder is.
    Gone,
    /// Ended, as a task is cancelled and a room archived.
    Ended,
    /// Over already, and nothing more comes of it.
    OverAlready,
    /// Not that account's to take away, so it goes on.
    Stays,
    /// Deleted as a page is, which its own program can bring back.
    Recoverable,
}

/// An op as its bytes, and the program it goes to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sends {
    pub program: String,
    pub payload: Vec<u8>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Told again, a resource's members are these, and its program is asked anew whether it
    /// is over, finished (`store::standings`) or put away (`store::things`): what is over is listed
    /// nowhere until it is told of again as it goes on.
    Made(Vec<crate::Made>) = 0,
    /// Each is gone, and all beneath its address.
    Ended(Vec<String>) = 1,
    /// Each goes by its second address from now on, and all beneath it.
    Moved(Vec<(String, String)>) = 2,
    /// The telling program has told every resource it has, so an address it did not tell names none.
    ToldAll = 3,
    /// The one that ended is there again, where it was and with what it held.
    BroughtBack(String) = 4,
    /// Somebody puts a thing somewhere. A place where others would read what they keep for themselves
    /// alone is refused, unless they said that it is to be `shown`.
    File {
        child: Child,
        place: Place,
        shown: bool,
    } = 5,
    /// Somebody makes a folder or words one anew. What is none is left as it is; a new one has a name.
    Word {
        folder: Which,
        name: Option<String>,
        description: Option<String>,
    } = 6,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The account each is kept for, which alone reads and changes it, in the order asked; none for
    /// one that is not kept.
    #[ask(Reply::Kept(Vec<Option<AccountNumber>>))]
    Kept { addresses: Vec<String> } = 0,
    /// Where each stands, in the order asked.
    #[ask(Reply::Located(Vec<Stands>))]
    Located { children: Vec<Child> } = 1,
    /// What each level lists, in its order there: a page of each, in the order asked, empty under a
    /// resource the asker may not read. What is over is left out. A page that goes on is of one level
    /// alone. A first page of one says whether it holds anything.
    #[ask(Reply::Beneath(Vec<PageResponse<Listed>>))]
    Beneath {
        levels: Vec<Level>,
        page: PageRequest,
    } = 2,
    /// How an account deletes a folder: everything in it, whatever stands under another before that one,
    /// and the folder itself last.
    #[ask(Reply::Emptying(PageResponse<Leaving>))]
    Emptying {
        folder: u64,
        by: AccountNumber,
        page: PageRequest,
    } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Kept(Vec<Option<AccountNumber>>) = 0,
    Located(Vec<Stands>) = 1,
    Beneath(Vec<PageResponse<Listed>>) = 2,
    Emptying(PageResponse<Leaving>) = 3,
}

/// What a program tells is of its own resources alone; `file` and `word` are an account's acts, on what
/// it may change.
pub trait Hierarchy {
    fn made(ctx: &ExecCtx, made: Vec<Made>) -> Result<(), Error>;

    fn ended(ctx: &ExecCtx, addresses: Vec<String>) -> Result<(), Error>;

    fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) -> Result<(), Error>;

    fn told_all(ctx: &ExecCtx) -> Result<(), Error>;

    fn brought_back(ctx: &ExecCtx, address: String) -> Result<(), Error>;

    fn file(ctx: &ExecCtx, child: Child, place: Place, shown: bool) -> Result<(), Error>;

    fn word(
        ctx: &ExecCtx,
        folder: Which,
        name: Option<String>,
        description: Option<String>,
    ) -> Result<(), Error>;

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error>;

    fn located(ctx: &QueryCtx, children: Vec<Child>) -> Result<Vec<Stands>, Error>;

    fn beneath(
        ctx: &QueryCtx,
        levels: Vec<Level>,
        page: PageRequest,
    ) -> Result<Vec<PageResponse<Listed>>, Error>;

    fn emptying(
        ctx: &QueryCtx,
        folder: u64,
        by: AccountNumber,
        page: PageRequest,
    ) -> Result<PageResponse<Leaving>, Error>;
}

pub fn take<H: Hierarchy>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Made(made) => H::made(ctx, made),
        Op::Ended(addresses) => H::ended(ctx, addresses),
        Op::Moved(moves) => H::moved(ctx, moves),
        Op::ToldAll => H::told_all(ctx),
        Op::BroughtBack(address) => H::brought_back(ctx, address),
        Op::File {
            child,
            place,
            shown,
        } => H::file(ctx, child, place, shown),
        Op::Word {
            folder,
            name,
            description,
        } => H::word(ctx, folder, name, description),
    }
}

pub fn answer<H: Hierarchy>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Kept { addresses } => H::kept(ctx, addresses).map(Reply::Kept),
        Query::Located { children } => H::located(ctx, children).map(Reply::Located),
        Query::Beneath { levels, page } => H::beneath(ctx, levels, page).map(Reply::Beneath),
        Query::Emptying { folder, by, page } => {
            H::emptying(ctx, folder, by, page).map(Reply::Emptying)
        }
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

pub fn tell(ctx: &ExecCtx, op: &Op) {
    if let Some(seat) = seated(ctx) {
        call_of(ctx, seat, op);
    }
}

pub fn made(ctx: &ExecCtx, made: Vec<Made>) {
    if !made.is_empty() {
        tell(ctx, &Op::Made(made));
    }
}

pub fn ended(ctx: &ExecCtx, addresses: Vec<String>) {
    if !addresses.is_empty() {
        tell(ctx, &Op::Ended(addresses));
    }
}

pub fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) {
    if !moves.is_empty() {
        tell(ctx, &Op::Moved(moves));
    }
}

pub fn told_all(ctx: &ExecCtx) {
    tell(ctx, &Op::ToldAll);
}

pub fn brought_back(ctx: &ExecCtx, address: String) {
    tell(ctx, &Op::BroughtBack(address));
}

pub fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
    let asked = addresses.len();
    let reply = ask::<Op>(ctx, &Query::Kept { addresses })?;
    match reply {
        Reply::Kept(kept) if kept.len() == asked => Ok(kept),
        other => Err(unexpected_reply(NAME, "Kept", &other)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
