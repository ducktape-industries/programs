//! What every program asks of whichever program fills the role `blobs`: contents put on the network and
//! let go of, and where the network's storages keep them.
pub mod examples;

use ::program::{Feature, Interface};
use abi::BlobId;
use abi::open::Open;
use abi::stowed::Stowed;
pub use blob::contract::{Bundle, Custody, Entry, Holding, Released, quorum, storage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Has the network keep a bundle of blobs until its putter ends that.
    #[tool_op(ends = later, returns = u64, description = "Put a bundle of one or more blobs, each by id, framed length and kind (one word, such as program or chunk). It says what the network is to keep; the bytes come beside it, so send the entry an agent's blob_put answers as it is, and let `ducktape blob put` send it for a file. The framed length counts what the id is the hash of: the kind, a space, the content's length in decimal, a zero byte and then the content, so 5 bytes of kind part are 12. A bundle that names another length is never held. Returns the bundle's number, and its end comes once a quorum of the validators holds it or its putter lets it go; where they hold every blob of it already, it is held as it lands.", example = crate::examples::put)]
    Put { blobs: Vec<Entry> } = 0,
    /// A validator's node holds every blob of this bundle.
    #[tool_op(ends = at_once, description = "A current validator's node key alone, whose node sends it by itself: its node holds every blob of bundle. The receipt that brings the validators' receipts to a quorum marks the bundle held from this height. A key that receipted it already is taken again only when validators left since and the receipts of those who stay are a quorum.", example = crate::examples::receipt)]
    Receipt { bundle: u64 } = 1,
    /// Ends the sender's own custody of each blob a program holds by now.
    #[tool_op(ends = at_once, returns = u64, description = "End your own uploads of blobs a program holds by now, which is the safe way to clean up: from then on the program alone keeps each, and one no program holds stays as it is. A bundle left naming nothing is deleted. Send a long list whole and once: it is ended a few blobs a block, by itself, over the blocks after this one, and so is a blob that many of your bundles name. Returns how many blobs left your bundles as the op landed, 0 where no program held any of those; Bundle says what one of your bundles names still. Only the account that put a bundle ends it.", example = crate::examples::taken)]
    Taken { blobs: Vec<BlobId> } = 2,
    /// Ends the sender's own custody of one kind, whether or not a program holds the blobs.
    #[tool_op(ends = at_once, returns = Released, description = "Drop your own uploads of one kind for good, whether or not a program holds them: over your bundles numbered from up to but not including to. For one blob ask Held, which answers its bundle n and its kind, and release from n to n + 1. A blob nothing else holds is then dropped by every node, so leave kind program and chunk to Taken: running code or a file may stand on that upload alone. Only the account that put a bundle may, so for a person's ask them to sign. One op ends about a page of 1024 and returns released, how many it dropped, and next, the bundle to send as from to go on, or null once the range is walked.", example = crate::examples::release)]
    Release { from: u64, to: u64, kind: String } = 3,
    /// The next page of the pass over what was held before the first storage, as one validator found it.
    #[tool_op(ends = at_once, description = "A current validator's node key alone, whose node sends it by itself: the next page of the pass over what programs held before the network's first storage, as that node found it: the blobs past after, which is where stowing in Storages stands, up to last (null for the end), at most 64, each with the kind and length of its body, that a holder says no block reads. Once a quorum of the validators said the same page, those bodies may be in storages alone.", example = crate::examples::stow)]
    Stow { page: storage::Page } = 8,
    /// Why a listed storage stopped, or none as it starts working.
    #[tool_op(ends = at_once, description = "The program a storage is listed with alone: why the storage of this label stopped taking and giving bodies, or null as it starts working.", example = crate::examples::stand)]
    Stand {
        label: storage::Label,
        stopped: Option<String>,
    } = 9,
    /// Says the sender is a program that runs storages, under this title.
    #[tool_op(ends = at_once, description = "A program that runs storages alone, as itself: offer them under this title, which people choose by where they add one; null takes it back.", example = crate::examples::offer)]
    Offer { title: Option<String> } = 10,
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
    /// The first bundle the validators hold that names a blob.
    #[ask(Reply::Held(Option<Holding>))]
    #[tool_query(description = "Whether an upload has arrived: the first bundle the validators hold that names the blob, with its framed length, its kind and the height it was held since. null while none is held, and for what the tool blob_put put, which a later op may name all the same.", example = crate::examples::held)]
    Held { blob: BlobId } = 0,
    /// One upload, and who holds it yet.
    #[ask(Reply::Bundle(Option<Bundle>))]
    #[tool_query(description = "One upload by its number: who put it and when, its blobs, and which validators hold it yet or since when a quorum does; null for no such bundle. For one that never arrives, the validators missing here are off or lack room.", example = crate::examples::bundle)]
    Bundle { n: u64 } = 1,
    /// The storages, and how each does.
    #[ask(Reply::Storages(Open<storage::Storages>))]
    #[tool_query(description = "The storages this network keeps contents in, each with whether it works: null where its program said nothing yet, else since which block, and why it stopped if it did. copies is how many must have a body before a validator deletes its own (0 for never), and stowing how far the pass over what was held before the first storage is (null where none was ever listed). Empty on a new network, whose validators keep everything.", example = crate::examples::storages)]
    Storages = 2,
    /// What the network keeps of each of these blobs.
    #[ask(Reply::Stowed(Vec<Option<Open<Stowed>>>))]
    #[tool_query(description = "What the network keeps of each blob, at most 64 a query: its kind, its length, the block its custody began (since) and who holds it (Unread where no block reads it, Read where one does, Uploaded where only a bundle names it); null for a blob a block may read as any other.", example = crate::examples::stowed)]
    Stowed { blobs: Vec<BlobId> } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Held(Option<Holding>) = 0,
    Bundle(Option<Bundle>) = 1,
    Storages(Open<storage::Storages>) = 2,
    /// In the order asked, none for a blob that is not stowed.
    Stowed(Vec<Option<Open<Stowed>>>) = 3,
}

/// The blobs role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::BLOBS);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[Feature {
        name: "storages",
        without: "every validator keeps every file whole here, and none is kept in a folder or a bucket",
        asked: &[
            "op Offer",
            "op Stand",
            "op Stow",
            "query Storages",
            "query Stowed",
        ],
    }];
}
