//! The role `encryption`: the keys that programs of this network keep things encrypted by. A program says
//! who opens a thing of its own by the trait `Encryption`, in `chain`, and its code on a device encrypts and
//! decrypts by the same trait, in `device`, by what the code of the program at the role answers there.
pub mod chain;
pub mod device;
pub mod examples;
#[cfg(feature = "view")]
mod in_view;
mod named;
mod noted;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use ::program::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
#[cfg(feature = "view")]
pub use in_view::{Answering, Waits, comes, decrypt, encrypt};
pub use named::{Named, in_thing};
pub use noted::Noted;
pub use resource_trait::Resource;
use serde::{Deserialize, Serialize};
pub use store::{PageRequest, PageRows};

pub const ROLE: &str = "encryption";
pub const TRAIT: &str = "encryption";
pub const NAME: usize = 128;

pub const NO_KEY: &str = "no_key";
pub const KEY_BEHIND: &str = "key_behind";
pub const NOT_ALLOWED: &str = "not_allowed";
pub const DAMAGED: &str = "damaged";

/// A text as its program keeps it: the version of the thing's key it is under, and bytes that only the
/// code of the program at the role reads.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct Sealed {
    pub version: u32,
    pub bytes: Vec<u8>,
}

/// What anybody encrypts for the openers of a thing with. Its scheme says how, and a client does nothing
/// with one it doesn't know.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Public {
    pub scheme: String,
    pub key: Vec<u8>,
}

/// How the key of a thing stands. `bound_to` is what its program is called in all that is encrypted for it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Key {
    pub version: u32,
    pub is_current: bool,
    pub bound_to: ProgramId,
    pub public: Option<Public>,
}

/// How the devices of one who opens a thing stand to its newest key. A program says those that can come
/// about in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum CopyState {
    /// They have it.
    Opens = 0,
    /// They had it by a key that their account has no more: another opener's device hands it over again.
    UnderEarlierKey = 1,
    /// Their account has no key that anything is handed to it by: its next device to run an app makes one.
    NoKey = 2,
    /// Nobody handed it to them yet: another opener's device does.
    NoCopy = 3,
    /// What they were handed did not open.
    Failed = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opener {
    pub account: AccountNumber,
    pub state: CopyState,
}

/// A key that the thing's texts were under before it had one here, by the name its program gave it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub name: String,
    pub by: AccountNumber,
    pub sealed: Sealed,
}

/// What a wait is for. Whoever encrypts needs the first, whoever decrypts the second, and either may come
/// without the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Until {
    /// A version after this one is current: what `Encrypt` refused with `KEY_BEHIND` is encrypted then,
    /// whether or not this device opens it.
    Next { after: Option<u32> } = 0,
    /// This version opens here: what `Decrypt` refused with `NO_KEY` opens then.
    Opens { version: u32 } = 1,
}

/// What a program's code asks that of the program at the role on the same device (`device.ask`). It is
/// about things of the asking program alone, which the app says and the ask does not.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Ask {
    /// Answered with a `Sealed`, which only the name `item` in this thing opens again.
    Encrypt {
        kind: String,
        id: String,
        item: String,
        plain: Vec<u8>,
    } = 0,
    /// Answered with the text.
    Decrypt {
        kind: String,
        id: String,
        item: String,
        sealed: Sealed,
    } = 1,
    /// Answered with the version (`u32`), once what is waited for is so. It is sent by `device.wait`, since
    /// that may take another device.
    Wait {
        kind: String,
        id: String,
        until: Until,
    } = 2,
    /// Answered with nothing: every opener has the key from then on.
    Bring {
        kind: String,
        id: String,
        name: String,
        key: [u8; 32],
    } = 3,
    /// Answered with a `Vec<[u8; 32]>`, each key of that name that opens.
    Brought {
        kind: String,
        id: String,
        name: String,
    } = 4,
    /// Answered with a `bool` once it is settled whether a text under this version opens on this device:
    /// true as it does, and false where the account's devices went on without its key, as one that was
    /// started without the others has none from before. It opens later only if a device that has it still
    /// is on again. It is sent by `device.wait`.
    Comes {
        kind: String,
        id: String,
        version: u32,
    } = 5,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A program has a key made for a thing of its own.
    #[tool_op(ends = at_once, description = "From a program, of a thing of its own, in the op that makes the thing: these accounts open it, and their devices make its key. kind and id are the thing's in links of that program, and id has no slash, since what is in the thing is named with one. For a thing that is here already it starts over: it opens for these accounts and no others, nothing is kept under the old key from this op on, and the next one hands nobody the one before. So a new thing of an old name hands no key to anybody. A program sends it by create_key of the trait Encryption, in the crate of this role.", example = crate::examples::create)]
    Create {
        kind: String,
        id: String,
        openers: Vec<AccountNumber>,
    } = 0,
    /// A program lets somebody into a thing of its own, or out.
    #[tool_op(ends = at_once, description = "From a program, of a thing of its own, in the op that lets somebody in or out: joined open it from now on, all that was kept there before too, and left no more. Nothing is kept under a key that one of left could have, from this op on, until a device of somebody who opens the thing has made the next. Who is in already, or out already, changes nothing. Refused for a thing that no Create made and for an account in both. A program sends it by change_openers of the trait Encryption.", example = crate::examples::openers_change)]
    Openers {
        kind: String,
        id: String,
        joined: Vec<AccountNumber>,
        left: Vec<AccountNumber>,
    } = 1,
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
    /// How a thing's key stands.
    #[ask(Reply::Key(Option<Key>))]
    #[tool_query(description = "How the key of one thing stands, by its program, kind and id, for anybody: its newest version, whether what is kept now goes under that one, and the public half with which anybody encrypts for its openers. version is 0 and public null until a device made the first. Null for a thing that no program made here.", example = crate::examples::key)]
    Key { thing: Resource } = 0,
    /// Who opens a thing.
    #[ask(Reply::Openers(Option<PageRows<Opener>>))]
    #[tool_query(description = "A page of those who open a thing, as its program said, each with how their devices stand to its newest key: opens, or why not. no_key is an account none of whose devices has a key that anything could be handed to it by, until one of them runs an app; no_copy was handed none yet, and under_earlier_key had it by a key that its account has no more, so both wait for a device of somebody who opens the thing; failed was handed one that does not open. For those who open it and its own program alone. Null for a thing that no program made here.", example = crate::examples::openers)]
    Openers { thing: Resource, page: PageRequest } = 1,
    /// The keys a thing had before it had one here.
    #[ask(Reply::Brought(PageRows<Brought>))]
    #[tool_query(description = "A page of the keys that a thing's texts were under before the thing had its key here, by the names its program gave them, each sealed under a version of it. Several accounts may have brought one of the same name. For those who open the thing and its own program alone, and empty for a thing that no program made here.", example = crate::examples::brought)]
    Brought { thing: Resource, page: PageRequest } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Key(Option<Key>) = 0,
    Openers(Option<PageRows<Opener>>) = 1,
    Brought(PageRows<Brought>) = 3,
}

/// The encryption role as its askers speak to it.
pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}
