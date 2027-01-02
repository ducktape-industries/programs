//! The `updates` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

use ::program::abi::open::Open;
pub use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/updates";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Named {
    pub height: u64,
    pub program: ProgramId,
    pub code: BlobId,
}

/// A change by what it puts under a name, for a sender who cannot know its block yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub program: ProgramId,
    pub code: BlobId,
}

/// An app ducktape offers that this network does not have: the link Software opens at it, without the
/// network, and whether it is scheduled already and comes with no more done.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offer {
    pub address: String,
    pub title: String,
    pub does: String,
    pub coming: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The Software page: what this network runs beside the newest version there is of it, from its computers' own core to each app, and the vote that brings what is new. Reach for it when somebody asks for an app this network doesn't have, whether there is something new, or why an update stands still. A person adds and updates what the catalog offers there with a press, which starts one vote, and you send them its link: nothing an agent sends brings in an app that the page offers. For an app of the network’s own, a person can choose its .wasm file in Software. Programs decides whether they can add it directly or need approval. What runs and what changes is programs', which also has the way to build an app nobody offers, and versions that come from another network are release's. The guide has ## Add an app, ## Add an app from a file, ## Look after the apps this network made and ## Say what is new, or why it stands still. Its own ops are only what older versions of the page need."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Only for an older Software page, which sends it last in a $bulk of several changes. It refuses unless every change named is scheduled for its block with its code, or none is, so that core undoes the bulk whole. Where one waits already for another block it refuses naming who scheduled that. It writes nothing, and any account may send it. For several changes in one vote have the validators asked (valset ask) for schedule_together of programs.", example = crate::examples::whole)]
    Whole { changes: Vec<Named> },
    #[tool_op(ends = at_once, description = "Only for the Software page, on a network whose valset or programs is from before ask and schedule_together. It goes last in a $bulk of votes that each schedule one change some blocks after they pass, and refuses unless all changes named wait for one block, so that core undoes the bulk whole. With passes, said where the sender's votes pass every one, it refuses too where none waits, since programs then refused them; without it, that is fine, as votes are still being counted. It writes nothing, and any account may send it.", example = crate::examples::whole_now)]
    WholeNow { changes: Vec<Brought>, passes: bool },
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
pub enum Query {
    #[ask(Reply::Scheduled(Vec<Named>))]
    #[tool_query(description = "Which of the changes asked stand scheduled, each for its block with its code, in the order asked. For a page that sends whole; how any change stands is in programs' scheduled, landed and unlanded.", example = crate::examples::scheduled)]
    Scheduled { changes: Vec<Named> },
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "For a search over every program: the apps this network does not have and could, whose title, or then whose line on what it is for, holds every word of a text, the last maybe only begun. Each is the link that opens Software at that app, where a person adds it. It knows the apps ducktape offered as this program was built, which may differ from what a node offers now. An app that runs is not among them: programs lists those.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::Offered(::store::PageResponse<Open<Offer>>))]
    #[tool_query(description = "Every app this network does not have and could, a page at a time: the link that opens Software at it, where a person adds it, its title, what it is for, and whether it is on its way here already. For somebody who asks what there is to add; one they describe is found by its words with links_found. It knows the apps ducktape offered as this program was built, which may differ from what a node offers now.", example = crate::examples::offered)]
    Offered { page: ::store::PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Scheduled(Vec<Named>),
    LinksFound(::store::found::Found),
    Offered(::store::PageResponse<Open<Offer>>),
}

#[test]
fn every_enum_only_appends() {
    assert_eq!(describe::variants::<Op>(), ["Whole", "WholeNow"]);
    let asked = ["Scheduled", "LinksFound", "Offered"];
    assert_eq!(describe::variants::<Query>(), asked);
    assert_eq!(describe::variants::<Reply>(), asked);
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
