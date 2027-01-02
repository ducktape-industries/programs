//! The triggers program's contract: conditions people and agents set on the network's figures, each time one
//! was met, who was asked and what it was found to be. A trigger is `7`, and the second time it was met
//! is `7-2`. That one was set or ended is announced at `<trigger>`, and that one was met, and how that
//! was over, at `<trigger>-<n>`.
pub mod examples;
mod terms;

pub use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_role::RunRefused;
use store::ends::Endings;
use store::labels::Labels;
use store::standings::Standings;
pub use store::{PageRequest, PageResponse, PageRows};
pub use terms::{Asks, Is, Layer, MILLION, Part, Question, Span, Terms, Than};

pub const PROGRAM: &str = "ducktape-industries/triggers";

pub type TriggerId = u64;

/// The kind of resource the conversation about one time a trigger was met is at, at `<trigger>-<n>`.
pub const FIRING: &str = "firing";

/// What is announced at a trigger, as an announcement's `kind`.
pub const SET: &str = "set";
/// At a trigger, and at a time it was met that it ended in.
pub const ENDED: &str = "ended";
/// At a time a trigger was met.
pub const CROSSED: &str = "crossed";
pub const BACK: &str = "back";

/// The step of an address that names one time a trigger was met.
pub fn firing_step(trigger: TriggerId, n: u64) -> String {
    format!("{trigger}-{n}")
}

pub fn firing_named(step: &str) -> Option<(TriggerId, u64)> {
    let (trigger, n) = step.split_once('-')?;
    Some((ducklink::number(trigger)?, ducklink::number(n)?))
}

/// Where the conversation about one time a trigger was met is, `program` being the id triggers runs
/// under.
pub fn resource(program: &str, trigger: TriggerId, n: u64) -> resource_trait::Resource {
    resource_trait::Resource::new(program, FIRING, &firing_step(trigger, n))
}

/// Who did a thing, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub by: AccountNumber,
    pub height: u64,
    pub time: u64,
}

/// How a trigger came to stand no more, and the one that stands in its place if one does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    pub at: Stamp,
    pub replaced_by: Option<TriggerId>,
}

/// Why a trigger that stands is not judged now, so that it watches nothing. When it was judged last is
/// its `judged`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Silent {
    /// This figure it reads ended, and no other ever gets its id.
    Ended { figure: String } = 0,
    /// This figure it reads is not read now, by what metrics says of it.
    Unread { figure: String, why: String } = 1,
    /// Its judging was refused the last time.
    Refused { why: String } = 2,
}

/// A trigger as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Trigger {
    pub id: TriggerId,
    pub terms: Terms,
    pub set: Stamp,
    /// The one it was set in place of.
    pub in_place_of: Option<TriggerId>,
    pub ended: Option<Ended>,
    /// When it was judged last, and until then when it was set.
    pub judged: u64,
    /// Why its judging was refused, where it was the last time.
    pub stuck: Option<String>,
    /// Those of the things it names of which there was no value as it was looked at last.
    pub absent: Vec<String>,
    /// How often it was met, and which of those times is not over.
    pub firings: u64,
    pub open: Option<u64>,
}

/// What comes back as one is set: its number, and those of the things it names of which there is no value
/// now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WasSet {
    pub trigger: TriggerId,
    pub absent: Vec<String>,
}

/// How a time a trigger was met was over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Over {
    /// Everything that had crossed it is back.
    Back { time: u64 },
    /// The trigger itself ended.
    Ended { time: u64 },
}

/// What it was, in the words of who found it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Found {
    pub what: String,
    pub at: Stamp,
}

/// One time a trigger was met: from the first thing that crossed it until the last is back. What crosses it
/// after that belongs to it still, and it is over no more, until what it was is written down.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Firing {
    pub trigger: TriggerId,
    pub n: u64,
    /// The first reading that said so.
    pub since: u64,
    /// How many things crossed it, and how many of them are not back.
    pub crossed: u64,
    pub still: u64,
    /// Who was asked last, whether or not they answered.
    pub holder: AccountNumber,
    pub over: Option<Over>,
    pub found: Option<Found>,
    /// How many notices of it were posted in its conversation.
    pub said: u64,
}

impl Firing {
    /// Nothing is left to come of it: it is over, and what it was is written down.
    pub fn is_settled(&self) -> bool {
        self.over.is_some() && self.found.is_some()
    }
}

/// One thing that crossed a trigger.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Crossing {
    /// The thing as its figure names it; empty for a figure of the whole network.
    pub thing: String,
    /// The first reading that said so.
    pub since: u64,
    /// For each part of the trigger, what stood as it was taken for crossed, and the limit it was
    /// held against.
    pub stood: Vec<Stood>,
    /// The first reading that said it is back.
    pub back: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    pub value: u64,
    pub limit: u64,
}

/// A trigger as it stands now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Card {
    pub trigger: Trigger,
    /// The time it was met last, if it ever was.
    pub last: Option<Firing>,
    /// Why it is not judged now, where it is not.
    pub silent: Option<Silent>,
    /// The question it answers, where whoever set it said.
    pub question: Later<Option<Question>>,
    /// Where it is filed, once anybody put it in a group.
    pub filed: Later<Option<Filed>>,
}

/// How many letters the name of a group has at most.
pub const LONGEST_GROUP: usize = 80;

/// The group a trigger is in, none once it was taken out of one: who filed it there and when, and the group
/// it was in until then, for whoever puts it back.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filed {
    pub group: Option<String>,
    pub before: Option<String>,
    pub at: Stamp,
}

/// A trigger that stands, in a line: what a list of all of them is parted, counted and searched by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Line {
    pub trigger: TriggerId,
    pub words: String,
    pub group: Option<String>,
    pub question: Option<Question>,
    pub when: Vec<Part>,
    pub wake: Vec<AccountNumber>,
    /// When it was set.
    pub set: u64,
    /// The time it is met now, where it is.
    pub met: Option<Met>,
    /// Why it is not judged now, where it is not.
    pub stopped: Option<Stopped>,
}

/// The time a trigger is met now: which, since when, and who was asked last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Met {
    pub n: u64,
    pub since: u64,
    pub holder: AccountNumber,
}

/// Why a trigger is judged no more, and when it was the last time.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stopped {
    pub why: Silent,
    pub judged: u64,
}

/// When a trigger that stands was judged last. It says only what triggers itself keeps: metrics' `Try`
/// reads the longest ago of them within a query, and until that is answered metrics can be asked nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waited {
    pub trigger: TriggerId,
    pub judged: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Wakes an agent the moment a figure of the network crosses a limit somebody set. Reach for it when somebody says that you should have noticed something yourself, wants to hear when something gets slow, dear, full or stops, asks what is watched here and what isn't, or when you have just mended what will come again: set a trigger on the figure that would have shown it. Any figure metrics has will do, so any program that runs, one put up a minute ago among them, with nobody preparing anything in it. The agent it names is woken in a conversation of its own with what crossed, how it went and what went live around then, finds the cause, and mends what its own account may. firings says what happened lately and what it was. A sentence the network's owners agree to keep is a promise (promises), and what is to be reached once is a task. It reads no figure itself: where there is none for what you mean, make one first (metrics). Guide: ## What to ask, ## Set one, ## When you are woken, ## Find what no trigger watches."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "As set_for, with no question, for whoever set triggers before there was one to say. The trigger goes on answering the question of the one it stands in for; where there is none, listed names none for it, and nobody sees which gap it closes. Any account.", returns = WasSet, example = crate::examples::set)]
    Set {
        terms: Terms,
        in_place_of: Option<TriggerId>,
    } = 0,
    #[tool_op(ends = at_once, description = "End a trigger: it is judged no more, and what had crossed it is over. Each time it was met stays to be read. Whoever set it, an account it wakes, or a member of the network's owners group. To move a limit, set it anew with in_place_of naming this one.", example = crate::examples::end)]
    End { trigger: TriggerId } = 1,
    #[tool_op(ends = at_once, description = "Write down what one time a trigger was met came of, and what you did about it, for whoever is woken the next time: they see the start of your note, so put the cause first. Send it last, when nothing is left for you to do about it, whether the figure is back or not: what crosses before that comes into the same conversation, once the figure is back too it closes, and the next time opens another. Send it again where it turned out otherwise. Any account.", example = crate::examples::found)]
    Found {
        trigger: TriggerId,
        firing: u64,
        what: String,
    } = 2,
    #[tool_op(ends = at_once, description = "Nobody has to send it: triggers books it each time a figure was read, to judge the triggers on it, one in each run. Nothing where none is due. Any account.", example = crate::examples::judge)]
    Judge { figure: String } = 3,
    #[tool_op(ends = at_once, description = "Only the scheduler sends it: judging a trigger was refused, so why stands on it and the next one's turn comes.", example = crate::examples::judge_refused)]
    JudgeRefused { figure: String, refused: RunRefused } = 4,
    #[tool_op(ends = at_once, description = "Set a trigger. question says what it answers, one of four of one of four layers, and listed names it, so that a question nobody answers is found. layer: program, what a program does and the agents, calls and builds that go through it; app, the app people open and what its screens wait for; node, one computer; network, all computers together and what goes to others and comes from them. asks: alive, whether it is there and does anything at all; in_time, whether it comes before somebody waited too long; fails, whether it goes wrong; room, whether enough is left of what it uses up. Look first at what answers that question already: one more needs another cause or somebody else to mend it. terms.words says in one line what has happened once it is met, in the language of those who read it, and terms.why what that means and why the limits are where they are: whoever is woken reads both and nothing else of yours. Each part of terms.when names a figure of metrics by its id there, as text (17 for one somebody made, acme.orders:waiting for one the code of acme/orders says, ops for one the computers count, op-time@95 for what 95 of 100 stayed under of one that takes a spread), which value of it (span: reading, the newest one; hour or day, over the one up to it) and what that is over or under: number, in the figure's own unit; week_before, millionths of the same hour or day a week before, so 2000000 is twice as much; share_of, millionths of another figure, by its id, of the same things over the same span, so 200000 is a fifth. All parts have to be so of one and the same thing. Beside a week_before or a share_of add a number that says from where on it matters, for twice nothing is nothing. terms.things names the things it is about as metrics' standings spells them, and left empty it is about each one there is and each still to come; terms.except leaves some out. terms.readings is for how many readings in a row, five minutes apart, it has to be so, and then not so to be back. terms.wake names whom to ask in order, starting with the first who acts and hears you. While it stands, after 15 minutes without a reply or work in that conversation the next judging asks the next available account, finally you. A reply by the holder or a finding stops that handoff. in_place_of ends the one it stands in for, whose group it stays in; any other goes into a group by group, once it is set. Look at metrics lines before you choose a limit, and set it where the figure does not go by itself. It is judged from the next reading on, and what stands beyond it already crosses it. Returns its number, and as absent those of terms.things of which metrics has no value now: right for one still to come and for one of which nothing came in days, and a slip of the pen for any other. Refused, naming what there is instead, for a figure there is none of, figures of different things, a week_before of a single reading, and an account that is revoked or, being an agent narrowed to some, does not hear both this program and you, for your words are what it is woken with. Any account.", returns = WasSet, example = crate::examples::set_for)]
    SetFor {
        question: Question,
        terms: Terms,
        in_place_of: Option<TriggerId>,
    } = 5,
    #[tool_op(ends = at_once, description = "Put triggers in a group, or with group null take them out of theirs. People find a trigger on the screen by its group, so name one after what those who look for it call that part of their work, in their language. A trigger is in one group or in none, and a group is there as long as a trigger is in it. listed names the group of each: look there first and spell one that is there letter for letter. To rename a group, send every trigger of it with the new name. Nothing a trigger is held against, nor whom it wakes, changes by it. One that ended is moved too and listed nowhere. trigger says in filed who moved it last and when, and as before the group it was in until then, by which you put back what was moved by mistake. Refused, and none is moved, for a number no trigger has and for a name that is blank, has a line break or is longer than 80 letters. Any account.", example = crate::examples::group)]
    Group {
        triggers: Vec<TriggerId>,
        group: Option<String>,
    } = 6,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Triggers(PageResponse<Open<Card>>))]
    #[tool_query(description = "Every trigger that stands, the newest first, a page at a time: its terms, the question it answers (layer and asks, null where nobody said), its group with who filed it there and the one before, who set it, when it was judged last (when it was set, before the first), and the time it was met last, with who was asked last. silent says why one is not judged now and so watches nothing: a figure it reads ended or is not read, or its judging was refused. absent names those of its things of which there was no value as it was judged. listed says all of them in a line each.", example = crate::examples::triggers)]
    Triggers { page: PageRequest } = 0,
    #[ask(Reply::Triggers(PageResponse<Open<Card>>))]
    #[tool_query(description = "The triggers that ended, the newest first, each with who ended it and what stands in its place.", example = crate::examples::ended)]
    Ended { page: PageRequest } = 1,
    #[ask(Reply::Trigger(Option<Open<Card>>))]
    #[tool_query(description = "One trigger, as triggers answers it, also once it ended; null where there is none.", example = crate::examples::trigger)]
    Trigger { trigger: TriggerId } = 2,
    #[ask(Reply::Firings(PageResponse<Open<Firing>>))]
    #[tool_query(description = "Each time a trigger was met, the last first: since when, how many things crossed it, who was asked last (holder, not proof of an answer), how it was over and what it was found to be. With trigger null, of all of them: what went wrong on this network lately, and what was done about it.", example = crate::examples::firings)]
    Firings {
        trigger: Option<TriggerId>,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Firing(Option<Open<Firing>>))]
    #[tool_query(description = "One time a trigger was met, as firings answers it, or null.", example = crate::examples::firing)]
    Firing { trigger: TriggerId, firing: u64 } = 4,
    #[ask(Reply::Crossings(PageResponse<Open<Crossing>>))]
    #[tool_query(description = "Each thing that crossed a trigger one time it was met: since when, what stood against which limit, part by part, and when it was back.", example = crate::examples::crossings)]
    Crossings {
        trigger: TriggerId,
        firing: u64,
        page: PageRequest,
    } = 5,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a link to a trigger (<n>), or to a time it was met (<n>-<m>), is called: its words.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 6,
    #[ask(Reply::LinkStandings(Standings))]
    #[tool_query(description = "How what a link names stands: a trigger watches, is met, is stuck where it is not judged now, or ended; a time it was met is under way until it is back, waits on who has it until what it was is written down, and is over then.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings) = 7,
    #[ask(Reply::LinkEnds(Endings))]
    #[tool_query(description = "What ends a wait at a link: at a time a trigger was met, that everything is back or the trigger ended; at a trigger, that it ended.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 8,
    #[ask(Reply::LongestUnjudged(Option<Open<Waited>>))]
    #[tool_query(description = "Of the triggers that stand, the one that was judged the longest ago: its number, and when it was judged last (when it was set, before the first). Null where none stands. trigger with that number says in silent why it is not judged now. Ask it once a trigger on this program's own figure is met, and again once you mended what it named, until it names one judged minutes ago.", example = crate::examples::longest_unjudged)]
    LongestUnjudged = 9,
    #[ask(Reply::Listed(PageRows<Open<Line>>))]
    #[tool_query(description = "Every trigger that stands, in a line each, the newest first: its words, the group it is in, the question it answers (layer and asks, null where nobody said), its limits, whom it wakes and when it was set. met says since when it is met now and who was asked last, stopped why it is not judged now and when it was last. Look here before you set one, for what is watched already, which of the questions nobody answers, and how the groups here are spelled. trigger says all of one, why it was set among it.", example = crate::examples::listed)]
    Listed { page: PageRequest } = 10,
    #[ask(Reply::Judged(Vec<(TriggerId, Option<u64>)>))]
    #[tool_query(description = "When each of these triggers was judged last (when it was set, before the first), in the order asked; null for one that stands no more. Ask it of the few somebody looks at: every trigger is judged every five minutes, so the answer for all of them is another one all the time.", example = crate::examples::judged)]
    Judged { triggers: Vec<TriggerId> } = 11,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Triggers(PageResponse<Open<Card>>) = 0,
    Trigger(Option<Open<Card>>) = 1,
    Firings(PageResponse<Open<Firing>>) = 2,
    Firing(Option<Open<Firing>>) = 3,
    Crossings(PageResponse<Open<Crossing>>) = 4,
    LinkPreviews(Labels) = 5,
    LinkStandings(Standings) = 6,
    LinkEnds(Endings) = 7,
    LongestUnjudged(Option<Open<Waited>>) = 8,
    Listed(PageRows<Open<Line>>) = 9,
    Judged(Vec<(TriggerId, Option<u64>)>) = 10,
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

#[test]
fn variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Set",
            "End",
            "Found",
            "Judge",
            "JudgeRefused",
            "SetFor",
            "Group"
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Triggers",
            "Ended",
            "Trigger",
            "Firings",
            "Firing",
            "Crossings",
            "LinkPreviews",
            "LinkStandings",
            "LinkEnds",
            "LongestUnjudged",
            "Listed",
            "Judged"
        ]
    );
    assert_eq!(
        describe::variants::<Silent>(),
        ["Ended", "Unread", "Refused"]
    );
    assert_eq!(describe::variants::<Span>(), ["Reading", "Hour", "Day"]);
    assert_eq!(
        describe::variants::<Layer>(),
        ["Program", "App", "Node", "Network"]
    );
    assert_eq!(
        describe::variants::<Asks>(),
        ["Alive", "InTime", "Fails", "Room"]
    );
    assert_eq!(describe::variants::<Is>(), ["Over", "Under"]);
    assert_eq!(
        describe::variants::<Than>(),
        ["Number", "WeekBefore", "ShareOf"]
    );
}

#[test]
fn a_time_it_was_met_has_one_spelling() {
    assert_eq!(firing_named(&firing_step(7, 2)), Some((7, 2)));
    for spelled in ["7", "7-", "-2", "07-2", "7-2-1", "7-+2"] {
        assert_eq!(firing_named(spelled), None, "{spelled}");
    }
}
