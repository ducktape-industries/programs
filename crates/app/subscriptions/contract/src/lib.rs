//! The subscriptions role's interface: a program announces what happened at its own addresses,
//! and every program subscribed to one of them, to one above it or to one the activity names as
//! related is handed it once. Whatever program a network seats at the role speaks it.
mod examples;

pub use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::{Env, ProgramId};
pub use store::{PageRequest, PageResponse};
pub use subscriber_trait::{Announcement, canonical, lineage, program_of, spelled, under};
pub use subscriptions_trait::{Announced, Went};

pub const PROGRAM: &str = "ducktape-industries/subscriptions";

pub const ROLE: &str = "subscriptions";

/// What this program's own screen, Now, says it shows, and so the name every link to it holds. The
/// app looks for a window of it, open or closed, under this name alone.
pub const NOW: &str = "now";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Newest {
    pub by: AccountNumber,
    pub n: u64,
    pub height: u64,
    pub address: String,
    pub kind: String,
    pub text: String,
    pub event: Vec<u8>,
    pub time: Later<Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Undelivered {
    pub activity: Announcement,
    pub refusal: String,
}

/// How often each word of `Went` came of a program: these only grow.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Tally {
    pub asked: u64,
    pub started: u64,
    pub ended: u64,
    pub errored: u64,
    pub withdrawn: u64,
}

/// How what was asked of a program went, by its own words. What happens at an address counts from its
/// `asked` until it is over, so what nobody asked for is not among them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asks {
    pub program: ProgramId,
    pub went: Tally,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "What everyone here did last, and how one program hears what happens in another. {\"newest\": {\"page\": {\"after\": null, \"limit\": 20}}} answers what people and agents did last (who is at work right now is harness's at_work), and undelivered why a task or a room never heard of something that did happen. An account cannot subscribe: to be woken when a change merges, a run ends or somebody answers, have a task of yours await its link. A program of your own is heard, waited on and counted once it announces here. Guide: ## When something was not heard, ## What was asked for, ## Announce what your own program does."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Only a program sends it: be handed every activity announced at address (a duck:// path without the network, like @ducktape-industries/forge/billing/change/7), below it or naming it as related, each as an op of your own whose bytes are deliver followed by the borsh Announcement. Subscribing again replaces deliver. What only some may read is handed too: subscribe_to_public leaves it out. An account is refused: task's await wakes an agent.", example = examples::subscribe)]
    Subscribe { address: String, deliver: Vec<u8> } = 0,
    #[tool_op(ends = at_once, description = "Only a program sends it: stop being handed what is announced at address. An activity already announced is still handed.", example = examples::unsubscribe)]
    Unsubscribe { address: String } = 1,
    #[tool_op(ends = at_once, description = "Only a program sends it, about its own addresses (each of addresses, the event's own, and of related): what happened there. kind is the announcer's own word or, of something one party asked another for, the word every program says it by: asked, started, then one of ended, errored and withdrawn. by is the account that caused it; settles, that something one could wait on ended; asks, that the owner of a task that links it should look; closed, that nothing more one could wait on happens there until an activity there says otherwise; event, the announcer's own bytes, which its contract documents, or none where kind says it all. Each program subscribed to one of addresses, to one above it or to a related one is handed it once, in a frame of its own in this block, whose refusal undoes nothing of yours; what they spend is your op's fuel. newest tells it to everyone: what only some may read is announced with announce_to. Returns the activity's number, or nothing when no one subscribes.", returns = Option<u64>, example = examples::announce)]
    Announce(Announced) = 2,
    #[tool_op(ends = at_once, description = "Only a program sends it: announce what readers alone may read, such as a post in a direct room. Subscribers are handed it as any other, save those that subscribed with subscribe_to_public. newest tells it to those readers alone, and to everyone else the newest that anyone may read of the same account. A subscriber's refusal of it is kept without where it was, who caused it and what it said. No readers make it no one's newest.", returns = Option<u64>, example = examples::announce_to)]
    AnnounceTo {
        announced: Announced,
        readers: Vec<AccountNumber>,
    } = 3,
    #[tool_op(ends = at_once, description = "Only a program sends it: subscribe to what anyone may read alone, for one that shows what it hears where others read it, such as a room. subscribe hears all again, and unsubscribe ends either. A program subscribed at several addresses hears one that only some may read by any of them that hears all.", example = examples::subscribe_to_public)]
    SubscribeToPublic { address: String, deliver: Vec<u8> } = 4,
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
    #[ask(Reply::Subscribers(PageResponse<ProgramId>))]
    #[tool_query(description = "The programs subscribed to exactly this address, a page at a time, and with the first page those that asked for it by a role its program fills now, whichever program fills it. Those subscribed above it hear it too, so ask the addresses above as well.", example = examples::subscribers)]
    Subscribers { address: String, page: PageRequest } = 0,
    #[ask(Reply::Undelivered(PageResponse<Undelivered>))]
    #[tool_query(description = "The activities a subscriber refused, oldest first, a page at a time, each with its refusal; none is sent again. One whose refusal says that the subscriber changed code while its frame awaited did reach it, and an update of it cut its work on that off: look at what it did before you tell it again. One that only some may read says its number, its kind, its block and the refusal alone.", example = examples::undelivered)]
    Undelivered {
        subscriber: ProgramId,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Newest(PageResponse<Open<Newest>>))]
    #[tool_query(description = "The last thing each account did that the reader may read, one an account, newest first: who (by), the block and its time in milliseconds, the first of its addresses, the announcer's word for it (kind), its text and its own event. What no account caused is not in it. A place may be closed or gone since, so say of it only what its program lets the reader read now (its link_previews).", example = examples::newest)]
    Newest { page: PageRequest } = 2,
    #[ask(Reply::Asks(PageResponse<Open<Asks>>))]
    #[tool_query(description = "How what was asked of each program went, for those that announce it (a build, an answer, an approval, a task, a packet to another network): how many times something was asked for, started, ended, could not be done (errored) and was withdrawn. What it says of things nobody asked for is left out, so never more ended than was asked for. These only grow: what came of an hour is the difference, which metrics keeps.", example = examples::asks)]
    Asks { page: PageRequest } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Subscribers(PageResponse<ProgramId>) = 0,
    Undelivered(PageResponse<Undelivered>) = 1,
    Newest(PageResponse<Open<Newest>>) = 2,
    Asks(PageResponse<Open<Asks>>) = 3,
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Subscribe",
            "Unsubscribe",
            "Announce",
            "AnnounceTo",
            "SubscribeToPublic"
        ]
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(address: &str, related: &[&str]) -> Announcement {
        Announcement {
            n: 1,
            addresses: vec![address.into()],
            kind: "checked".into(),
            by: None,
            height: 1,
            text: String::new(),
            settles: true,
            asks: false,
            closed: false,
            related: related.iter().map(|named| (*named).to_owned()).collect(),
            event: Vec::new(),
        }
    }

    #[test]
    fn what_was_asked_for_ends_its_address_as_it_is_over_and_only_then() {
        let said = Went::ALL.map(|went| {
            let said = went.at("compute/run/7".into(), String::new());
            assert_eq!(Went::of(&said.kind), Some(went));
            (said.kind, said.settles, said.closed)
        });
        let said = said.each_ref();
        let words = said.map(|(kind, settles, closed)| (kind.as_str(), *settles, *closed));
        assert_eq!(
            words,
            [
                ("asked", false, false),
                ("started", false, false),
                ("ended", true, true),
                ("errored", true, true),
                ("withdrawn", true, true),
            ]
        );
        assert_eq!(Went::of("merged"), None);
    }

    #[test]
    fn a_lineage_runs_from_the_program_down_to_the_address() {
        assert_eq!(
            lineage("forge/programs/change/7"),
            Some(vec![
                "forge".to_owned(),
                "forge/programs".to_owned(),
                "forge/programs/change".to_owned(),
                "forge/programs/change/7".to_owned(),
            ])
        );
        assert_eq!(lineage("forge//7"), None);
    }

    #[test]
    fn an_activity_reaches_its_address_and_those_above_it_and_concerns_its_related_too() {
        let checked = activity(
            "forge/programs/commit/abc/check/lint",
            &["forge/programs/change/7"],
        );
        assert!(checked.reaches("forge/programs/commit/abc"));
        assert!(!checked.reaches("forge/programs/change/7"));
        assert!(checked.concerns("forge/programs/change/7"));
        assert!(!checked.concerns("forge/programs/change/8"));
    }

    #[test]
    fn an_activity_at_several_addresses_reaches_each_of_them_and_those_above_them() {
        let changed = Announcement {
            addresses: vec![
                "files/home/ada/notes".to_owned(),
                "files/shared/plan".to_owned(),
            ],
            ..activity("files/home/ada/notes", &[])
        };
        assert!(changed.reaches("files/shared"));
        assert!(changed.reaches("files/home/ada"));
        assert!(!changed.reaches("files/tmp"));
        assert_eq!(changed.program().as_deref(), Some("files"));
    }
}
