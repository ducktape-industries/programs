//! What every program that runs storages speaks, whoever made it: a node's owner sets the place its
//! placement keeps bodies in, the placement says the label it found there, and the program carries
//! its words to blobs. A screen adds any kind of storage by this contract alone.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use abi::open::Open;
pub use blob::contract::storage::Label;
use program::answers::{Answers, Said};

mod examples;

/// One thing a person fills in for a place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Field {
    pub name: String,
    pub title: String,
    pub hint: String,
    /// Sealed to the node the storage runs on, and never answered back.
    pub secret: bool,
}

/// How a person adds a place of this kind. Its `fields` are all filled in; `note` is what they
/// should know of it first, and `lane` where a placed one answers. `on_the_node` says that the
/// bodies take the node's own disk, so one on a validator frees none of that validator's.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Form {
    pub title: String,
    pub note: String,
    pub lane: String,
    pub on_the_node: bool,
    pub fields: Vec<Open<Field>>,
}

impl Form {
    pub fn asks(&self) -> Vec<Field> {
        self.fields.iter().filter_map(Open::read).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Setting {
    Plain(String),
    /// The value as (this program's id, its bytes), sealed to the node's key.
    Sealed(Vec<u8>),
}

/// What a node's placement found of its place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// The placement has not tried these settings yet.
    Untried,
    /// It wrote, read and deleted there.
    Works,
    Fails(String),
}

/// The place one node keeps bodies in, as set at the block `set_at`: `state` is of those settings.
/// `label` stays through a change of them, which must lead to the same place; the secret settings
/// answer no value.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub node: Vec<u8>,
    pub by: u64,
    pub set_at: u64,
    pub label: Option<Label>,
    pub state: Open<State>,
    pub settings: Vec<(String, Option<String>)>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "The owner of a node sets the place this program keeps files' contents in there. Which settings there are differs by kind, so read Form first: a folder's one is folder, a bucket's are address, bucket, key_id and secret_key. One that Form calls secret comes sealed to the node's key, which the app's Storage screen does as the owner types it there: never ask for one in a message, which all can read. Every other comes plain, so where Form names no secret nobody goes to a screen: send the op, and where the node is someone else's the refusal says whom to ask to sign it. A field left out keeps what it was set to before. The placement tries the place and says its label or why it does not work; settings changed later must lead to the same place, and no settings at all try it again. Ends when the placement has tried them, or when newer settings or a drop take their place first; Place says what came of it.", example = crate::examples::set)]
    Set {
        node: Vec<u8>,
        settings: Vec<(String, Setting)>,
    } = 0,
    #[tool_op(ends = at_once, description = "The owner of a node drops its place's settings and label. What the place has stays there. Refused while the network's list has it, which is the validators' to change first.", example = crate::examples::drop_place)]
    Drop { node: Vec<u8> } = 1,
    #[tool_op(ends = at_once, description = "Sent by a node's own placement, never by an account. It says what it found with the settings of this sha256: the label written in the place, or why it does not work.", example = crate::examples::tried)]
    Tried {
        settings: [u8; 32],
        label: Option<Label>,
        why: Option<String>,
    } = 2,
    #[tool_op(ends = at_once, description = "Sent by a node's own placement, never by an account. It says why it stopped, or null as it starts working; the program carries it to blobs. Only the node the network lists this label on.", example = crate::examples::stand)]
    Stand {
        label: Label,
        stopped: Option<String>,
    } = 3,
    #[tool_op(ends = at_once, description = "Goes on by itself as a network takes this program, so nobody has to send it: opens its lane on halo and offers its kind of storage on blobs. Any account, or a node an account claimed.", example = crate::examples::offer)]
    Offer = 4,
    #[tool_op(ends = at_once, description = "Goes on by itself, so nobody has to send it: halo tells this program the block after a node stops running it, and the same is done then. Where the network keeps files there, blobs hears that the storage stopped, and once the computer is off halo's list, gone for good, the place's settings and label go with it. A node that still runs the program changes nothing. Any account, or a node an account claimed, may send it: it reads halo for all of it. limit is halo's page, and one node has one place.", example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 5,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[tool_query(description = "How a person adds a place of this kind: its title, what to know first, each field to fill in and the lane a placed one answers on.", example = crate::examples::form)]
    Form = 0,
    #[tool_query(description = "The place a node keeps bodies in: its label, whether it works, and its settings, a secret one with no value; null for none.", example = crate::examples::place)]
    Place { node: Vec<u8> } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Form(Open<Form>) = 0,
    Place(Option<Open<Place>>) = 1,
}

impl Query {
    /// Which reply answers each query, for a program's `ANSWERS`.
    pub const ANSWERS: Answers<Query, Reply> = Answers {
        said: |query| {
            Some(match query {
                Query::Form => Said {
                    route: "Form Form",
                    answers: |reply| matches!(reply, Reply::Form(_)),
                },
                Query::Place { .. } => Said {
                    route: "Place Place",
                    answers: |reply| matches!(reply, Reply::Place(_)),
                },
            })
        },
        routes: b"Form Form\nPlace Place\n",
    };
}
