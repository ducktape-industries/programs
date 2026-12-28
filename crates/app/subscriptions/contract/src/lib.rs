//! The subscriptions role's interface: a program announces what happened at its own addresses,
//! and every program subscribed to one of them, to one above it or to one the activity names as
//! related is handed it once. Whatever program a network seats at the role speaks it.
mod examples;

pub use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::{Env, ProgramId};
use program::{Error, QueryCtx};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/subscriptions";

pub const ROLE: &str = "subscriptions";

/// What this program's own screen, Now, says it shows, and so the name every link to it holds. The
/// app looks for a window of it, open or closed, under this name alone.
pub const NOW: &str = "now";

pub fn seated(env: impl std::ops::Deref<Target = Env>) -> Option<ProgramId> {
    env.role(ROLE).ok().cloned()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Announced {
    pub addresses: Vec<String>,
    pub kind: String,
    pub by: Option<AccountNumber>,
    pub text: String,
    pub settles: bool,
    pub asks: bool,
    pub closed: bool,
    pub related: Vec<String>,
    pub event: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Announcement {
    pub n: u64,
    pub addresses: Vec<String>,
    pub kind: String,
    pub by: Option<AccountNumber>,
    pub height: u64,
    pub text: String,
    pub settles: bool,
    pub asks: bool,
    pub closed: bool,
    pub related: Vec<String>,
    pub event: Vec<u8>,
}

/// How something one party asked another for goes (README, "What was asked for").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Went {
    /// It was asked for, and whoever asked waits.
    Asked,
    /// Whoever does it took it up, again each time it changes hands.
    Started,
    /// Whoever asked has what they asked for or an answer to it, a no and a red test included.
    Ended,
    /// It is over and could not be done.
    Errored,
    /// Whoever asked took it back, or nobody needs it any more.
    Withdrawn,
}

impl Went {
    pub const ALL: [Went; 5] = [
        Went::Asked,
        Went::Started,
        Went::Ended,
        Went::Errored,
        Went::Withdrawn,
    ];

    pub fn of(kind: &str) -> Option<Went> {
        Went::ALL.into_iter().find(|went| went.word() == kind)
    }

    pub fn word(self) -> &'static str {
        match self {
            Went::Asked => "asked",
            Went::Started => "started",
            Went::Ended => "ended",
            Went::Errored => "errored",
            Went::Withdrawn => "withdrawn",
        }
    }

    pub fn is_over(self) -> bool {
        match self {
            Went::Asked | Went::Started => false,
            Went::Ended | Went::Errored | Went::Withdrawn => true,
        }
    }

    pub fn at(self, address: String, text: String) -> Announced {
        Announced {
            addresses: vec![address],
            kind: self.word().to_owned(),
            by: None,
            text,
            settles: self.is_over(),
            asks: false,
            closed: self.is_over(),
            related: Vec::new(),
            event: Vec::new(),
        }
    }
}

impl Announcement {
    pub fn payload(deliver: &[u8], activity: &Announcement) -> Vec<u8> {
        let mut payload = deliver.to_vec();
        payload.extend(abi::encode(activity));
        payload
    }

    pub fn program(&self) -> Option<String> {
        self.addresses.first().and_then(|first| program_of(first))
    }

    pub fn reaches(&self, address: &str) -> bool {
        let above = self.addresses.iter().filter_map(|at| lineage(at));
        above.flatten().any(|named| named == address)
    }

    pub fn concerns(&self, address: &str) -> bool {
        let related = self.related.iter().filter_map(|named| lineage(named));
        let related_reaches = related.flatten().any(|named| named == address);
        self.reaches(address) || related_reaches
    }
}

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

pub fn spelled(address: &str) -> Option<String> {
    let (program, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(&program, &tail)
}

pub fn lineage(address: &str) -> Option<Vec<String>> {
    let (program, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    (0..=tail.len())
        .map(|depth| ducklink::path(&program, &tail[..depth]))
        .collect()
}

pub fn program_of(address: &str) -> Option<String> {
    ducklink::program_of(address)
}

pub fn canonical(ctx: &QueryCtx, address: &str) -> Result<Option<String>, Error> {
    match ducklink::program_of(address) {
        Some(program) => Ok(under(address, &ctx.runs_as(&program)?)),
        None => Ok(None),
    }
}

pub fn under(address: &str, program: &str) -> Option<String> {
    let (_, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail)
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How one program hears what happens to another program's resources. A program subscribes to a duck:// address, and every activity the program that owns that address announces there, below it, or naming it as related is handed to the subscriber. Use it to see what each account did last, who listens to an address and which activities a subscriber refused. The subscriptions role: an address is a duck:// path without the network (@ducktape-industries/forge/programs/change/12); a program subscribes to one and is handed, through the head it named, each activity announced at it or below it, or naming it as related, in a frame of its own per subscribing program in the announcer's block, whose refusal undoes only that frame, so a subscriber's refusal never fails the program that announced; a refusal is kept as undelivered and is not tried again, and a program that no longer runs loses its subscription at the first activity it would have been handed. All of it spends the fuel of the announcer's op, so a program whose op must stand whatever its subscribers spend announces from a run of its own (scheduler_contract::run_apart). Only an address's own program announces at it. Of each account it keeps the newest activity that account caused, heard by a subscriber or not, and where only some may read one, the newest that anyone may beside it: Newest lists for each reader the newest they may read, so a reader sees what the network's people and agents are doing, and the Now screen, which shows a person who works at this moment and the last act of everyone else, comes with it."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a program: be handed every activity announced at address (a duck:// path without the network, like @ducktape-industries/forge/programs/change/12), below it or naming it as related, each as an op of your own whose bytes are deliver followed by the borsh Announcement. Subscribing again replaces deliver. An account is refused: what wakes an agent when something happens is in the guide of the program that runs it.", example = examples::subscribe)]
    Subscribe { address: String, deliver: Vec<u8> } = 0,
    #[tool_op(ends = at_once, description = "From a program: stop being handed what is announced at address. An activity already announced is still handed.", example = examples::unsubscribe)]
    Unsubscribe { address: String } = 1,
    #[tool_op(ends = at_once, description = "From a program, about its own addresses only (every one of addresses, the event's direct addresses, and every related one must name the sending program): what happened there, as kind (the announcer's own word, or, of something one party asked another for, the word every program says it by: asked, started, then one of ended, errored and withdrawn), by (the account that caused it), text, settles (something one could wait on ended), asks (the owner should look), closed (the resource at addresses is over once this applied, so nothing more one could wait on happens there until an activity there says otherwise) and event (the announcer's own bytes, which its contract documents). Each program subscribed to one of addresses, to an address above one or to a related one is handed it once, however many of them it subscribed to, in a frame of its own in this block. Newest tells it to everyone: what only some may read is announced with AnnounceTo. Returns the activity's number, or nothing when no one subscribes.", returns = Option<u64>, example = examples::announce)]
    Announce(Announced) = 2,
    #[tool_op(ends = at_once, description = "Announce, of what readers alone may read, such as a post in a direct room. Its subscribers are handed it as any other, save those that subscribed with SubscribeToPublic. Newest tells it to those readers alone, and to everyone else the newest that anyone may read of the same account. A subscriber's refusal of it is kept without where it was, who caused it and what it said. No readers make it no one's newest: another activity says what was done, or nothing is left there to read.", returns = Option<u64>, example = examples::announce_to)]
    AnnounceTo {
        announced: Announced,
        readers: Vec<AccountNumber>,
    } = 3,
    #[tool_op(ends = at_once, description = "Subscribe, of what anyone may read alone: an activity only some may read (AnnounceTo) is not handed. It is how a program subscribes that shows what it hears where others read it, such as a room. Subscribing with Subscribe hears all again, and Unsubscribe ends either. Where the program is subscribed at several addresses an activity is at, it hears one that only some may read by any of them that hears all.", example = examples::subscribe_to_public)]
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
    #[tool_query(description = "The programs subscribed to exactly this address, a page at a time. Those subscribed above it hear it too.", example = examples::subscribers)]
    Subscribers { address: String, page: PageRequest } = 0,
    #[ask(Reply::Undelivered(PageResponse<Undelivered>))]
    #[tool_query(description = "The activities a subscriber refused, oldest first, each with its refusal. One that only some may read (AnnounceTo) says its number, its kind, its block and the refusal, and nothing of where it was or who caused it.", example = examples::undelivered)]
    Undelivered {
        subscriber: ProgramId,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Newest(PageResponse<Open<Newest>>))]
    #[tool_query(description = "The newest activity each account caused that the reader may read, one an account, newest first: who (by), the activity's number (n), its block, the first of its addresses, the announcer's word for it (kind), its text, its own event, for a reader that knows the program, and its block's time in milliseconds (null for one kept before subscriptions recorded it). An activity no account caused is in none, and one that only some may read (AnnounceTo) is in their answers alone. A place may be closed or gone since, so a reader shows only what the address's program lets them read now (its LinkPreviews).", example = examples::newest)]
    Newest { page: PageRequest } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Subscribers(PageResponse<ProgramId>) = 0,
    Undelivered(PageResponse<Undelivered>) = 1,
    Newest(PageResponse<Open<Newest>>) = 2,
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
