//! The `encryption` program's contract: what the role `encryption` is asked (`encryption_role`), at the
//! role's tags, and beside it what a device of somebody who opens things sends and reads.
mod examples;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use encryption_role::{
    AccountNumber, Brought, CopyState, KEY_BEHIND, Key, NAME, Opener, PageRequest, PageRows,
    ProgramId, Public, ROLE, Resource, Sealed,
};

pub const PROGRAM: &str = "ducktape-industries/encryption";
pub const SCHEME: &str = "hpke-x-wing-06";
pub const PUBLIC: usize = 1216;
pub const COPY: usize = 1168;
pub const UNDER_A_KEY: usize = 72;
pub const COPIES_IN_AN_OP: usize = 50;

/// The key of a thing sealed to one account that opens it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyCopy {
    pub account: AccountNumber,
    pub under: u32,
    pub sealed: Vec<u8>,
}

/// One version of a thing's key, as an opener's device reads it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Version {
    pub version: u32,
    pub public: Public,
    pub copy: Option<KeyCopy>,
    pub backs: Vec<Vec<u8>>,
}

/// A thing that the asking account opens, with its newest key as the account's devices stand to it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub thing: Resource,
    pub bound_to: ProgramId,
    pub version: u32,
    pub public: Public,
    pub state: CopyState,
    pub copy: Option<KeyCopy>,
}

/// What an account's devices are to do for a thing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Work {
    /// Make the next version (`NewKey`), and seal the newest one under it where `takes_back` and the
    /// device opens that. One whose own copy `Failed` is asked for it too, whatever others are asked.
    NewKey { takes_back: bool } = 0,
    /// Seal the newest key to each opener whose state is `NoCopy` or `UnderEarlierKey` (`Copies`).
    Copies = 1,
    /// Bring the key of the version before for each of these that lacks it, where the device opens both
    /// (`Copies`, with `back` alone), and pass over the others.
    Backs { versions: Vec<u32> } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Owed {
    pub thing: Resource,
    pub bound_to: ProgramId,
    pub newest: Option<u32>,
    pub work: Work,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Which keys open what programs here keep encrypted, and whose devices have them. Reach for it when somebody can't open something that others can, when a program is to keep something encrypted, or to see who holds the key of a mailbox. A program says who opens a thing of its own; those people's devices make the thing's key, seal it to each opener's account and keep the copies here, so a new phone opens all of it once it is let into its person's account. It never has a key itself, and nobody reads one here. The app and `ducktape-sealed` do all of it with nobody asked for anything: there is no op for a person or an agent to send. Who may open a thing is changed in the program that keeps it, such as a mailbox's readers in email. The guide has ## Somebody can't open something, ## Keep something encrypted in a program of your own and ## A client of your own."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, role = encryption_role::Op)]
    Create {
        kind: String,
        id: String,
        openers: Vec<AccountNumber>,
    } = 0,
    #[tool_op(ends = at_once, role = encryption_role::Op)]
    Openers {
        kind: String,
        id: String,
        joined: Vec<AccountNumber>,
        left: Vec<AccountNumber>,
    } = 1,
    #[tool_op(ends = at_once, description = "From a device of one who opens the thing, signed with that device's own key and sent in person: the next version of its key, 32 random bytes that the op holds sealed and nowhere in the clear. Owed says when one is due, over which version, and whether it takes back. The first to come stands, and another over the same version is refused. public is its public half and the scheme it is sealed to by. copies holds the key sealed to each opener who has a key in the program at the role `mls` (its Keys), the sender's own among them, 50 at most in an op: Copies brings the rest. back is the key of the version before sealed under this one, where the sender opens it, so whoever comes later reads what was kept before. Refused for a copy to somebody who doesn't open the thing now, one named twice, and one under another version than the one that account has now.", example = crate::examples::new_key)]
    NewKey {
        thing: Resource,
        over: Option<u32>,
        public: Public,
        copies: Vec<KeyCopy>,
        back: Option<Vec<u8>>,
    } = 2,
    #[tool_op(ends = at_once, description = "From a device of one who opens the thing, in person: copies of the newest key for openers who have none under the key their account has now, refused as key_behind while that version is not current. A copy that is there under that same key is passed over, unless its reader said that it doesn't open (CopyFailed). With back, the key of the version before under this one, for any version that lacks it; copies may then be empty and version an earlier one. The rest is as NewKey says.", example = crate::examples::copies)]
    Copies {
        thing: Resource,
        version: u32,
        copies: Vec<KeyCopy>,
        back: Option<Vec<u8>>,
    } = 3,
    #[tool_op(ends = at_once, description = "From a device, in person, whose account has a copy of the newest key that doesn't open, though the device has the account key it is under. The account's state is failed from then on, and its own devices are asked for the thing's next key, for which no other opener has to be there. In a row of versions made that way each account is asked for one, so clients that open nothing of each other's, or of their own, stop.", example = crate::examples::copy_failed)]
    CopyFailed { thing: Resource, version: u32 } = 4,
    #[tool_op(ends = at_once, description = "From a device of one who opens the thing, in person: a key that the thing's program kept texts under before the thing had a key here, by a name that program chooses, sealed under the version that is current. So whoever opens the thing opens what is older. What several accounts bring under one name stands side by side, so a false one keeps nobody from the right one.", example = crate::examples::bring)]
    Bring {
        thing: Resource,
        name: String,
        sealed: Sealed,
    } = 5,
    #[tool_op(ends = at_once, description = "Nobody has to send it: encryption starts to hear when an account's own key moves, and looks again at what that account opens, some of it in each run, all of which it books by itself. It changes nothing once that is done. Any account.")]
    CarryOn = 6,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Key(Option<Key>))]
    #[tool_query(role = encryption_role::Query)]
    Key { thing: Resource } = 0,
    #[ask(Reply::Openers(Option<PageRows<Opener>>))]
    #[tool_query(role = encryption_role::Query)]
    Openers { thing: Resource, page: PageRequest } = 1,
    #[ask(Reply::Versions(PageRows<Version>))]
    #[tool_query(description = "A page of the versions of a thing's key, the newest first: each with its public half, the asking account's own copy and the key of the version before under it. A device opens the copy of the version it needs, or of a later one and goes back from there. For those who open the thing and its own program alone, and empty for a thing that no program made here.", example = crate::examples::versions)]
    Versions { thing: Resource, page: PageRequest } = 2,
    #[ask(Reply::Brought(PageRows<Brought>))]
    #[tool_query(role = encryption_role::Query)]
    Brought { thing: Resource, page: PageRequest } = 3,
    #[ask(Reply::Owed(PageRows<Owed>))]
    #[tool_query(description = "A page of what the devices of the asking account are to do so that others open what it opens: make a thing's next key, seal the newest one to those who have none, or bring earlier keys that later ones lack. A page may hold none and still have next. Empty for whoever acts for no account.", example = crate::examples::owed)]
    Owed { page: PageRequest } = 4,
    #[ask(Reply::Things(PageRows<Held>))]
    #[tool_query(description = "A page of the things that the asking account opens, each with its newest version, the account's own copy of that key and how its devices stand to it. A thing with no key yet is left out, so a page may hold none and still have next. Empty for whoever acts for no account.", example = crate::examples::things)]
    Things { page: PageRequest } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Key(Option<Key>) = 0,
    Openers(Option<PageRows<Opener>>) = 1,
    Versions(PageRows<Version>) = 2,
    Brought(PageRows<Brought>) = 3,
    Owed(PageRows<Owed>) = 4,
    Things(PageRows<Held>) = 5,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Create",
            "Openers",
            "NewKey",
            "Copies",
            "CopyFailed",
            "Bring",
            "CarryOn"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    let asked = ["Key", "Openers", "Versions", "Brought", "Owed", "Things"];
    assert_eq!(describe::variants::<Query>(), asked);
    assert_eq!(describe::variants::<Reply>(), asked);
    assert_eq!(describe::variants::<Work>(), ["NewKey", "Copies", "Backs"]);
}
