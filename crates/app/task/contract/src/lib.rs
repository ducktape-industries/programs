//! The `task` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]
mod dealt;
mod discussed;
mod examples;
mod recommended;

pub use ::program::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use dealt::Dealt;
pub use discussed::{TASK, linked, resource};
pub use recommended::{AnswerPart, Recommendation, Recommended};
pub use store::progress::StageMark;
pub use store::sizes::Size;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/task";

pub type TaskId = u32;

/// Where a task stands; done and cancelled are finished, and a finished task's conversation is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Status {
    /// Opened, not started.
    Todo,
    /// Being worked on.
    Active,
    /// Held on something outside it; NOW says what.
    Waiting,
    /// Finished with its outcome.
    Done,
    /// Finished without it.
    Cancelled,
}

impl Status {
    pub fn is_finished(self) -> bool {
        matches!(self, Status::Done | Status::Cancelled)
    }

    pub fn tag(self) -> u8 {
        abi::encode(&self)[0]
    }

    pub fn word(self) -> &'static str {
        match self {
            Status::Todo => "todo",
            Status::Active => "active",
            Status::Waiting => "waiting",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
        }
    }

    fn mark(self) -> &'static str {
        match self {
            Status::Todo => "📝",
            Status::Active => "🛠️",
            Status::Waiting => "⏳",
            Status::Done => "🚢",
            Status::Cancelled => "🚫",
        }
    }
}

/// What a task is called on a line of its own, as its view's title and the lists that hold it are:
/// how it stands, then its number and title.
pub fn listed_title(status: Status, task: TaskId, title: &str) -> String {
    format!("{} T-{task} · {title}", status.mark())
}

#[test]
fn a_listed_title_leads_with_its_status() {
    let listed = |status| listed_title(status, 1111, "Op cards");
    assert_eq!(listed(Status::Todo), "📝 T-1111 · Op cards");
    assert_eq!(listed(Status::Active), "🛠️ T-1111 · Op cards");
    assert_eq!(listed(Status::Waiting), "⏳ T-1111 · Op cards");
    assert_eq!(listed(Status::Done), "🚢 T-1111 · Op cards");
    assert_eq!(listed(Status::Cancelled), "🚫 T-1111 · Op cards");
}

/// Who wrote something and when: account, block height, block time (ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub by: AccountNumber,
    pub height: u64,
    pub time: u64,
}

/// A task's brief, what it is for, and who wrote it last and when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BriefRow {
    pub text: String,
    pub at: Stamp,
}

/// What happened on a resource a task links, or in the task's own conversation.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Happened {
    /// A linked change opened at this head.
    Opened { head: String },
    /// A linked change's source moved to this head.
    Pushed { head: String },
    /// A linked change was reviewed with this verdict, heard before a review's id was kept.
    Reviewed { verdict: String },
    /// A linked change merged as this commit.
    Merged { commit: String },
    /// A linked change closed unmerged.
    Closed,
    /// A check on a linked change's head ended in this state.
    Checked {
        commit: String,
        context: String,
        state: String,
    },
    /// A message was posted at this seq, at the top or in the thread its first message's seq names.
    Said { seq: u64, thread: Option<u64> },
    /// A linked change was reviewed: the review's id on that change, and its verdict.
    Review { id: u64, verdict: String },
    /// What a linked address's own program announced there: its word, line, flags and own event; or, at
    /// the task's own address, what an op did to one of its waits (`Dealt`).
    Announced {
        address: String,
        kind: String,
        text: String,
        settles: bool,
        asks: bool,
        event: Vec<u8>,
    },
    /// Its owner was told nothing of what woke it, and why.
    Untold { refusal: String },
}

/// One task; its links and steps are tables of their own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TaskRow {
    pub id: TaskId,
    pub title: String,
    pub status: Status,
    pub owner: Option<AccountNumber>,
    pub requester: Option<AccountNumber>,
    pub now: String,
    pub created: Stamp,
    pub updated: Stamp,
    pub finished: Option<Stamp>,
    pub steps: u32,
}

/// The words of a question for its reader, leaving out only the address to that reader at the start.
pub fn question_lines(
    words: impl IntoIterator<Item = String>,
    reader: Option<&str>,
) -> impl Iterator<Item = String> {
    let mut words = words.into_iter().filter(|line| !line.trim().is_empty());
    let first = words.next().map(|line| {
        let address = reader.and_then(|name| addressed(line.trim_start(), name));
        match address {
            Some(rest) => rest.trim_start().to_owned(),
            None => line,
        }
    });
    first
        .filter(|line| !line.is_empty())
        .into_iter()
        .chain(words)
}

fn addressed<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    if let Some(tag) = line.strip_prefix('@') {
        let after = tag.strip_prefix(name)?;
        return match after.chars().next() {
            Some(':' | ',') => Some(&after[1..]),
            Some(c) if !c.is_whitespace() => None,
            _ => Some(after),
        };
    }
    let to = line.strip_prefix("For ").unwrap_or(line);
    to.strip_prefix(name)?.strip_prefix(':')
}

#[test]
fn only_the_opening_address_to_the_reader_is_left_out() {
    let said = |line: &str| {
        let words = ["", line, "Lee: keep this"].map(str::to_owned);
        question_lines(words, Some("Lee")).collect::<Vec<_>>()
    };
    for line in ["Lee: Send?", "For Lee: Send?", "@Lee Send?", "@Lee, Send?"] {
        assert_eq!(said(line), ["Send?", "Lee: keep this"]);
    }
    for line in ["For Jo: Send?", "@Lees Send?", "Cost: $2", "Ask @Lee"] {
        assert_eq!(said(line), [line, "Lee: keep this"]);
    }
    assert_eq!(said("@Lee"), ["Lee: keep this"]);
}

/// What has to be over before a task is finished, and who said so when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptOpen {
    pub until: String,
    pub at: Stamp,
}

/// The account whose next word at a link a task keeps still for, asking it nothing, and who said so when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub link: String,
    pub until: AccountNumber,
    pub at: Stamp,
}

/// What kind of work is left in a task: as it was first said, the highest it ever was, and as it stands, with who said
/// that when. It goes down as work gets done, so first is told wrong by most alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sizing {
    pub first: Size,
    pub most: Size,
    pub now: Size,
    pub at: Stamp,
}

/// The words every task asks its agent to follow, and whether they are the defaults.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rules {
    pub text: String,
    pub own: bool,
}

/// The stages a task goes through, and the one under way: counted from 0, past the last once all are behind it.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stages {
    pub all: Vec<StageMark>,
    pub at: u32,
}

impl Stages {
    pub fn share(&self) -> f32 {
        store::progress::share(self.at, self.all.len())
    }
}

/// What one step records.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    /// The task was opened with this title.
    Opened(String),
    /// NOW became this line.
    Now(String),
    /// The status became this.
    Status(Status),
    /// The owner became this account, or none.
    Owner(Option<AccountNumber>),
    /// The title became this.
    Title(String),
    /// This duck:// address was linked.
    Linked(String),
    /// This duck:// address was unlinked.
    Unlinked(String),
    /// A note.
    Note(String),
    /// The brief became this.
    Brief(String),
    /// Something happened on this linked address, or in the task's own conversation (none).
    Happened {
        link: Option<String>,
        happened: Happened,
    },
    /// This link was marked with this kind, or its kind cleared when it is empty.
    Kind { link: String, kind: String },
    /// The task waits on this link, for this account's own act there or for its end.
    Awaits {
        link: String,
        awaited: Option<AccountNumber>,
    },
    /// The task stopped waiting on this link.
    Unawaited(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    pub task: TaskId,
    pub seq: u32,
    pub at: Stamp,
    pub what: What,
}

/// What a waiting task waits on: one of its links, the account whose own act there ends it, where
/// it stands, and who marked it when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wait {
    pub link: String,
    pub awaited: Option<AccountNumber>,
    pub state: WaitState,
    pub at: Stamp,
}

/// Where a wait stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WaitState {
    /// Nothing at its link ended it yet.
    Waiting,
    /// It ended, and its owner was being told, as builds before this one kept it.
    Telling,
    /// It ended and nobody was told: it stays for a person to see.
    Unwoken,
}

/// A task as one of many to choose from: its number, its title with its status, and its NOW.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Candidate {
    pub key: String,
    pub name: String,
    pub text: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Who is doing what for whom here, and how far along it is. Look here first when someone asks how something is going, who has it, what holds it up, what waits for them or what was done: {\"search\": {\"text\": \"invoice\"}} finds a task by a word or two of its title, and its NOW says how it stands. Open one (open_sized) for work somebody decided on that outlasts this turn, waits for something or goes to someone else; an agent named as its owner starts on it by itself, and what it waits for wakes it (await). A question or an undecided idea is no task. Everyone on the network reads a task, so nothing secret goes in one, and you cannot make one only one person sees: they make it themselves in the app. It keeps no time (harness books a post or a wake-up for later) and watches no figure (promises does). Guide: ## Take on a piece of work, ## Ask a person to decide, ## Finish."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Set a task's NOW, the line its requester reads to know how it stands: one or two plain sentences in their language, on what is being handled and what they will see next, with no ids, run numbers or heights in it (guide: Say where it stands). It is the task's state, shown under its title, and no message: what you post to somebody is not said again here. It is written as a message is: [words](duck://…) is a link, <@18> a name. Each change is a step; unchanged writes nothing. Any account.", example = crate::examples::set_now)]
    SetNow { task: TaskId, now: String } = 1,
    #[tool_op(ends = at_once, description = "Set a task's status: todo, active, waiting, done or cancelled. done and cancelled finish it: its conversation takes no more posts and each agent's conversation opened for it closes, so nothing you call after it runs; one opened for a room that took the task on beside it goes on. Tell whoever asked for it first (guide: Finish). They are refused while something keeps it open (kept_open). A finished task leaves the workspace with everything filed under it, open tasks too; reopened, it is back in its place with all of it. waiting set here names nothing that would end it: use await. Reopening one starts an agent owner on it again in a conversation of its own, whoever reopens it. Each change is a step; unchanged writes nothing. Any account.", example = crate::examples::set_status)]
    SetStatus { task: TaskId, status: Status },
    #[tool_op(ends = at_once, description = "Set a task's owner, or none. An agent made owner, by anyone or by itself, starts on it in a conversation of its own, with no tag, and knows only what the task holds: finish the brief first. To go on with it in a conversation that is open already, bind that conversation to the task first (harness bind), and it is given no second one. A person made owner finds it in their list, and no phone rings. A step; unchanged writes nothing. Any account.", example = crate::examples::assign)]
    Assign {
        task: TaskId,
        owner: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Rename a task; a step. A blank title is refused. Any account.", example = crate::examples::retitle)]
    Retitle { task: TaskId, title: String },
    #[tool_op(ends = at_once, description = "Link a duck:// resource to a task (a message, a page, a file, a change, another task) by its whole link, its network's name and salt included. While the task is open, what happens there is a step of it, and the conversation that works on it hears that place and may post there. In a room with people in it, and in a thread its agent talks in already, the conversation that talks there goes on hearing what is said, and says there what the one that works on the task writes for it, such as the result. The linked side is told nothing. A step; one linked already writes nothing. Any account.", example = crate::examples::link)]
    Link { task: TaskId, link: String },
    #[tool_op(ends = at_once, description = "Unlink a duck:// address from a task, and drop a wait on it. A step; one not linked writes nothing. Any account.", example = crate::examples::unlink)]
    Unlink { task: TaskId, link: String },
    #[tool_op(ends = at_once, description = "Add a note to a task's steps, for whoever reads the task later: a decision and why, something found, what was checked and how. What happens at its links is a step already, so a note does not repeat it, and what agents say to each other goes in the task's conversation. A blank note is refused. Any account.", example = crate::examples::note)]
    Note { task: TaskId, text: String },
    #[tool_op(ends = at_once, description = "The older way to open one: open_sized with parent null does the same and says what kind of work it is. Open a task that nobody asked for in a message or a page, such as one you set yourself: as open_under does, whose description says what each field is, but it goes last at the workspace's top level, where everyone sees it at once and anyone moves it. Where somebody asked, use open_under, which files it where it was asked. Returns its number. Any account.", returns = u32, example = crate::examples::open)]
    Open {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
    },
    #[tool_op(ends = at_once, description = "Set a task's brief whatever stands there now, so what someone else wrote since you read it is gone: write_brief tells you of that instead. A step; unchanged writes nothing. Any account.", example = crate::examples::set_brief)]
    SetBrief { task: TaskId, brief: String },
    #[tool_op(ends = at_once, description = "Mark a link of a task with a kind, any short name such as Specification, so a reader knows what it is for. It links the address first where it is not linked yet; a blank kind clears the mark, and unlinking drops it. A link that is not whole is refused, as link refuses it. A step; unchanged writes nothing. Any account.", example = crate::examples::set_link_kind)]
    SetLinkKind {
        task: TaskId,
        link: String,
        kind: String,
    } = 14,
    #[tool_op(ends = at_once, description = "Only the validators' vote or an account holding task's name (programs' owner): turn thread replies in every task's conversation on or off. Off, as task starts, a reply in a thread there is refused and the app offers none; threads already there stay readable.", example = crate::examples::set_threads)]
    SetThreads { on: bool } = 16,
    #[tool_op(ends = at_once, description = "Always refused: a task says who does it, and not in which of their conversations. An agent that goes on with a task in the conversation it is in binds that conversation to the task first (harness bind) and then has it assigned to itself, so it is given no second one there. Kept so that a sender built when it did both is told what does it now.")]
    #[deprecated(
        note = "bind the conversation to the task (harness bind), then assign the task to its agent"
    )]
    Hand {
        task: TaskId,
        owner: AccountNumber,
        conversation: u64,
    },
    #[tool_op(ends = at_once, description = "The older way to open one: open_sized takes the same and says what kind of work it is. Open a task under the message or the page it was asked in. title is what should be true at the end; requester who asked; owner who does it; now its first NOW; links what it concerns, each a whole duck:// link, its network's name and salt included; brief all that whoever does it has to know (guide: Write a brief). parent is where it was asked: the duck:// path, without duck:// and the network, of the message (@ducktape-industries/chat/<room id>/<seq>), else of the page, room or task it came from (@ducktape-industries/pages/<id>). That message then shows the task, and the task links it by itself. In the workspace it goes under the place it was asked in, or to the end of the top level where that place never stands there, as a quickchat, or into Ungrouped where it is private, and is listed nowhere there while that place is over, archived or done: everyone on the network reads the task all the same, title and NOW too. An agent named as owner starts on it at once in a conversation of its own, even when it opened the task itself; to do it in the conversation you are in, leave owner null and hand it to yourself. It opens as todo. Returns its number. Refused for a blank title, a link that is not whole, and a parent spelled another way. Look for one that covers it first (search). Any account.", returns = u32, example = crate::examples::open_under)]
    OpenUnder {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
        parent: String,
    } = 19,
    #[tool_op(ends = at_once, description = "Only the program filling the hierarchy role sends it: a task went into a Personal Workspace, or came out of one.", example = crate::examples::kept)]
    Kept { rest: String } = 21,
    #[tool_op(ends = at_once, description = "Make a task wait on a link, in place of all it waited on (await_also adds one), linking it first. The task becomes waiting; as the wait ends its owner is told, an agent in its conversation on the task, and once nothing is left to wait for the task is active again by itself. So send it, set NOW and end your turn. A wait ends when what one waits for at that link came, whoever brought it: a change merged or closed, a check or a run over, a task done or cancelled, a request in approvals settled, a branch or a file moved. awaited, when given, is the account whose own act there ends it too: a reply, a review, which ends no wait that does not name the reviewer. For a decision, make the message enough on its own: the choice first, what happens today, what yes changes and no leaves, what can be undone, and your recommendation and why. Wait on that message, with them as awaited (guide: Ask a person to decide): it stands on their list of what waits on them until they answer, there or in the task's own conversation, or clear it. Where they only told you to hold on, nothing is asked of them, so send hold instead. Refused for a finished task, another network's address, and a wait nothing would end, saying which: it came already (go on from what the refusal says came), only somebody's act ends one there and awaited names nobody, nothing is announced at that address (guide: Wait for something, for the links), awaited cleared that very question before, and a new one goes in a message of its own, or the task asks awaited something in another message already: it asks a person one thing at a time, so put both into one (await_instead). Moving the task out of waiting, or unlinking the link, drops the wait. Where the owner is an agent that is not at work, the wait stays, marked unwoken, for a person to see. A step. Answers, where awaited is a person, that they are asked now, else null. Any account.", returns = Option<String>, example = crate::examples::await_on)]
    Await {
        task: TaskId,
        link: String,
        awaited: Option<AccountNumber>,
    },
    #[tool_op(
        ends = at_once,
        description = "Only the subscriptions role sends it: something happened at an address an open task links, or in a task's own conversation."
    )]
    Announced(subscriber_trait::Announcement),
    #[tool_op(ends = at_once, description = "Set the stages a task goes through whatever stands there now, so what someone else set since you read them is gone: write_stages tells you of that instead. at is the one under way, counted from 0; an empty list clears them. Any account.", example = crate::examples::set_stages)]
    SetStages {
        task: TaskId,
        stages: Vec<StageMark>,
        at: u32,
    },
    #[tool_op(ends = at_once, description = "Say which of a task's stages is under way by its place alone, counted from 0, in whatever list stands there now: reach_named_stage tells you when that is another than you read. Any account.", example = crate::examples::reach_stage)]
    ReachStage { task: TaskId, at: u32 },
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next page of what an upgrade began over older rows, which task books by itself. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Write a task's brief: what is true at the end and for whom, what is known, what was decided, what to leave alone, what will show that it works (guide: Write a brief). over names the brief you wrote it over: at.height of the brief you read, null where there was none. Where someone wrote or cleared it since, this is refused stale, saying who and when: read brief again, put your change into what it says now and send that over its at.height. Empty clears it. A step; unchanged writes nothing. Any account.", example = crate::examples::write_brief)]
    WriteBrief {
        task: TaskId,
        brief: String,
        over: Option<u64>,
    },
    #[tool_op(ends = at_once, description = "Write the few stages a task goes through, so its requester sees how far along it is, on the task and on a card on their lock screen. Each is a word or two in their language, such as Reading, Draft and Check, with an emoji (icon) and a colour of six hex digits, like 6d3fd0, where that helps; at is the one under way, counted from 0. They replace the stages there, and over is what stages answered you, whole (null for none): where someone changed the list or moved on since, this is refused stale, saying what stands now. An empty list clears them. A blank name or icon, or an at past the end, is refused. No step; unchanged writes nothing. Any account.", example = crate::examples::write_stages)]
    WriteStages {
        task: TaskId,
        stages: Vec<StageMark>,
        at: u32,
        over: Option<Stages>,
    },
    #[tool_op(ends = at_once, description = "Say which of a task's stages is under way now: at, its place counted from 0, and name, what you read there. at as many as there are, with no name, says all are behind it; done says so by itself. Where another stage has that place by now this is refused stale, saying what stands. Refused on a task with no stages (write_stages names them). No step; unchanged writes nothing. Any account.", example = crate::examples::reach_named_stage)]
    ReachNamedStage {
        task: TaskId,
        at: u32,
        name: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Make a task wait on one more link beside those it waits on, as await does: each wait ends by itself, its owner told each time what is left, and the task is active again once the last is over. On a link it waits on already, this takes that wait's place. The first is the one a list of tasks shows. Refused where await is, for a second question to the same person too (await_instead). Answers as await does. Any account.", returns = Option<String>, example = crate::examples::await_also)]
    AwaitAlso {
        task: TaskId,
        link: String,
        awaited: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Say what you would have someone answer to the question a task waits on, so that they answer with one press on the card at the head of their list. Send it right after await, on the same task and link. The message itself must explain today, yes, no, reversibility and why you recommend this answer, without making them read the task. answer is the whole answer in their words and language: the button says it, and pressing it posts exactly that as their own message, which ends the wait. They can still write something else. parts are for an answer they may give in part, each ticked or left out: the post then lists every part, ✓ before one they took and ✗ before one they left out, so do what has ✓ alone. can_be_undone is false for an answer, or a part, nobody can take back once you act on it (something deleted, sent outside, paid): that answer is slid rather than pressed, and that part starts left out. recommended null takes it back. over is what recommendations answered you, whole (null for none): where someone wrote another since, this is refused stale, saying who and what. It goes as its wait ends or is made anew. Refused where the task waits at that link for nobody's answer (await it with awaited first), for a blank answer or part, two parts of one name, and a link where the task would not hear an answer, such as another task's. No step; unchanged writes nothing. Any account.", example = crate::examples::recommend)]
    Recommend {
        task: TaskId,
        link: String,
        recommended: Option<Recommended>,
        over: Option<Recommended>,
    },
    #[tool_op(ends = at_once, description = "The account a task waits for: give the answer recommended to its question, whole, in one op. It is posted as your own message in the task's conversation, in the words recommendations answers, which ends the wait. recommended is that answer as you read it, whole: where another stands by now this is refused stale, saying what stands. takes names the parts you take of an answer in parts, one at least; the others are said as left out. Refused once it was answered, and where the question was asked outside the task's own conversation: it is answered there. To answer in words of your own, post them where it was asked.", example = crate::examples::answer)]
    Answer {
        task: TaskId,
        link: String,
        recommended: Recommended,
        takes: Vec<String>,
    },
    #[tool_op(ends = at_once, description = "Keep a task open until what a link names is over, whoever holds it: set_status to done or cancelled is refused, saying why, while that link's own program answers that its end is still to come, asked anew each time (a change not merged or closed, a run not ended, a broken promise not back). until is the whole duck:// link, and null lifts it: whoever set it and the task's requester do either at any time, anyone else once it keeps nothing any more. Refused for a finished task, and for a link that only somebody's act ends, that is over already or that names nothing here. It is no wait: await the link too if the owner should hear of it. No step; unchanged writes nothing. Any account.", example = crate::examples::keep_open)]
    KeepOpen { task: TaskId, until: Option<String> },
    #[tool_op(ends = at_once, description = "Keep a task still until a person speaks: send it when they told you to hold on, to wait or to leave it for now. It asks them nothing, so it stands on no list of what waits on them; to ask them something, post the question and await them at that message. until is that person and link where they said it, a duck:// address of this network, or a message of the task's own conversation: the task becomes waiting, and their next act at that place ends the hold, the owner being told as at the end of any wait. It stands beside whatever else the task waits on, and at a link the task waits on already it takes that wait's place, a question there leaving their list. Setting the task active goes on before they speak. Refused where await is, but for a question they cleared. A step; where it holds there for them already it writes nothing. Any account.", example = crate::examples::hold)]
    Hold {
        task: TaskId,
        link: String,
        until: AccountNumber,
    },
    #[tool_op(ends = at_once, description = "Take a question off an account's list of what waits on them, unanswered: what Clear beside it sends for them, and what you send when they ask you to clear it. It is no answer and no yes. The wait is over; the task's owner is told once, to go on with what can be undone, to leave undone what nobody can take back, costs money or sends words out, and not to ask that again, and the task is active unless it waits on something else. It does not come back: from then on await naming that account at that link is refused, so a new question goes in a message of its own. link and asked are the wait's link and at.height as Waits answers them: where it was asked anew since, this is refused stale, so nobody clears what they did not read. Refused where the task asks that account nothing there; cleared already, it writes nothing. A step. Any account.", example = crate::examples::clear)]
    Clear {
        task: TaskId,
        link: String,
        account: AccountNumber,
        asked: u64,
    },
    #[tool_op(ends = at_once, description = "Open a task and say what kind of work it is: small, middle or large. Everything else is as open_under says, or, with parent null, as open does. An agent named as owner starts on it at once, on the model its settings name for that answer, so say it here and not after. Answer by looking, never by estimating how big it is. large: the design is still to be made. middle: the design is settled or plain, and it has to be built. small: only landing, checking, telling or waiting is left, or a known one-line repair. It is no word on how careful the work has to be (guide: Say what kind of work it is). Returns its number. Any account.", returns = u32, example = crate::examples::open_sized)]
    OpenSized {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
        parent: Option<String>,
        size: Size,
    },
    #[tool_op(ends = at_once, description = "Say what kind of work is left in a task, small, middle or large as open_sized has it. An agent that works on it goes on with the model its settings name for that from its next answer, with all that was said. So say it as you start on a task that has none, and again as the kind changes: middle once the design is settled, large where building shows it has to be made again, small once its change is approved and only landing it and telling people are left. A conversation somebody chose a model for keeps that one. sizes keeps what was said first beside it. No step; unchanged writes nothing. Any account.", example = crate::examples::set_size)]
    SetSize { task: TaskId, size: Size },
    #[tool_op(ends = at_once, description = "Write what every task asks of whoever does it, which an agent is told as it starts on one and again as it changes (guide: What every task asks). It begins with a word in the task before the work, in task's own words until you write others. rules is the text; empty asks nothing, and null goes back to task's own words. Each agent pays for it at every answer in every task, so it stays short and says what each line is for. over is the text you wrote it over, as rules answered it: what somebody else changed since stands beside yours. What only one task asks goes in its brief, which task says wins over these words and over the room's, and what the tasks of one room ask goes in that room's rules. No step; unchanged writes nothing. A member of the network's owners group or the validators' vote.", example = crate::examples::set_rules)]
    SetRules { rules: Option<String>, over: String },
    #[tool_op(ends = at_once, description = "Ask a person one question in place of the one a task has open for them, when you need something more from them before they answered. A task asks a person one thing at a time, and await and await_also refuse a second question. So read the open one again, post one message that puts both as a single decision, thought through anew and not one pasted under the other, and send this at once: link is that message, awaited the person, instead_of the link of every question it takes the place of, as waits answers them. They leave the person's list in the same act as this one goes on it, and every other wait stays. Then recommend its answer, with a part for each thing they may take or leave. Refused unless link names a message the task does not already wait on and instead_of names at least one open question. Refused stale where one named in instead_of is not open any more: they answered or cleared it, so read what they said and ask only what is left; and refused where await is. A step. Answers as await does. Any account.", returns = Option<String>, example = crate::examples::await_instead)]
    AwaitInstead {
        task: TaskId,
        link: String,
        awaited: AccountNumber,
        instead_of: Vec<String>,
    },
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
    #[ask(Reply::Task(Option<TaskRow>))]
    #[tool_query(description = "One task by its number: title, status, owner, requester, NOW, and when it was opened, last changed and finished. null where there is none.", example = crate::examples::task)]
    Task { task: TaskId },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[tool_query(description = "A task's steps, oldest first, a page at a time: everything that happened to it. newest_steps has the latest first.", example = crate::examples::steps)]
    Steps { task: TaskId, page: PageRequest } = 3,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "Every task, newest first, a page at a time. To find one, ask search; for those not finished, unfinished.", example = crate::examples::river)]
    River { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "What task links read as, a page at a time: [n] as task n's title, and [n, seq] as message seq of its conversation, with that title, its author and its words. null for what does not exist or is not the reader's to read. An omitted limit answers one.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 6,
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: who reads and posts in a task's conversation, anyone while it is open and nobody once it is finished; for a task in a Personal Workspace, its keeper alone.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: a task's title and its link path, [n].", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The open tasks an account owns or asked for, by number, a page at a time.", example = crate::examples::involved)]
    Involved {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[tool_query(description = "A task's steps, newest first, a page at a time: what happened to it lately.", example = crate::examples::newest_steps)]
    NewestSteps { task: TaskId, page: PageRequest },
    #[ask(Reply::Brief(Option<BriefRow>))]
    #[tool_query(description = "A task's brief, who wrote it last and when; null for none. Its at.height is what write_brief takes as over.", example = crate::examples::brief)]
    Brief { task: TaskId },
    #[ask(Reply::LinkStamps(PageResponse<(String, Option<Stamp>)>))]
    #[tool_query(description = "The duck:// addresses a task links, in address order, a page at a time, each with who linked it and when; null for a link from before that was kept.", example = crate::examples::link_stamps)]
    LinkStamps { task: TaskId, page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<AccountNumber>))]
    #[tool_query(description = "The accounts in a task, by number, a page at a time: its owner, its requester and everyone who changed it.", example = crate::examples::participants)]
    Participants { task: TaskId, page: PageRequest },
    #[ask(Reply::Hearing(Option<resource_trait::Hearing>))]
    #[tool_query(description = "For conversations: who hears a task's conversation by default, which is its owner, all of it.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 15,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks in one status, newest first, a page at a time.", example = crate::examples::newest_in_status)]
    NewestInStatus { status: Status, page: PageRequest },
    #[ask(Reply::Counts(Vec<(Status, u64)>))]
    #[tool_query(description = "How many tasks each status holds, every status in order, zero included.", example = crate::examples::counts)]
    Counts,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks of the numbers given, in their order, a page at a time; a number no task has is left out.", example = crate::examples::numbered)]
    Numbered {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[tool_query(description = "What a task links, in address order, a page at a time, each with the kind it was marked with; null for one marked with none.", example = crate::examples::kinded_links)]
    KindedLinks { task: TaskId, page: PageRequest },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[tool_query(description = "Of the duck:// addresses given, the ones a task links, in the order asked, each with its kind (null for none), a page at a time.", example = crate::examples::kinded_links_of)]
    KindedLinksOf {
        task: TaskId,
        links: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Alone(bool))]
    #[tool_query(description = "For the program filling the hierarchy role: whether a task, by the rest of its address, may go into this account's Personal Workspace, which it may when the account asked for it, owns it and is the only one that changed it.", example = crate::examples::alone)]
    Alone {
        rest: String,
        account: AccountNumber,
    },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post on a task kept in a Personal Workspace, which its keeper alone may.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: ::program::Principal,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the tasks that links [n] name stand, a page at a time: not started, under way (held by what its wait names, or by its owner when a person owns it), done or cancelled, each with when it got there; null for a task that does not exist. An omitted limit answers one.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Link(Option<resource_trait::before::Linked>))]
    #[tool_query(description = "For conversations: the task a task link's tail names, [n], or [n, seq] for message seq of its conversation.", example = crate::examples::linked)]
    Link { tail: Vec<String> },
    #[ask(Reply::Waits(PageResponse<(TaskId, Wait)>))]
    #[tool_query(description = "What the tasks given wait on, in their order, a page of tasks at a time, a task's waits together: the link, the account whose own act there ends it (asked something, or only held for, which holds says), who made it wait and when, and where it stands: waiting, telling (its owner is being told), or unwoken (it ended and its owner could not be told, so somebody has to take it up). A task that waits on nothing is left out, and one whose status is waiting all the same will not go on by itself.", example = crate::examples::waits)]
    Waits {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks that ask an account something it has yet to give, an answer or a review, by number, a page at a time: what is waiting for them, each task once (waits says what). A task only kept still until they speak is not among them (holds).", example = crate::examples::awaited_by)]
    AwaitedBy {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Candidates(PageResponse<Open<Candidate>>))]
    #[tool_query(description = "Every task as one of many to choose from, for a program that ranks them all: key is the number, name the title with the status, text the NOW, a page at a time by number, those whose status skip names left out. A page may hold few or none and still have next. To find a task by its words, ask search.", example = crate::examples::candidates)]
    Candidates {
        skip: Option<Vec<Status>>,
        page: PageRequest,
    },
    #[ask(Reply::Panels(Vec<Open<notifier_trait::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for: what a phone's home screen shows of its tasks, those agents have from it (agents), those it has to do itself (own) and what was done for it in the last day (finished).", example = crate::examples::panels)]
    Panels(notifier_trait::PanelsFor),
    #[ask(Reply::Stages(Option<Open<Stages>>))]
    #[tool_query(description = "The stages a task goes through, each with its name, icon and colour, and the one under way, counted from 0; null for a task with none. Whole, it is what write_stages takes as over.", example = crate::examples::stages)]
    Stages { task: TaskId },
    #[ask(Reply::LinkProgress(::store::progress::Progresses))]
    #[tool_query(description = "How far along the tasks that links [n] name are, a page at a time, for a card outside the app: title, owner, NOW as plain words, stages and the one under way, and how it ended; for one link alone also how it looks in each size (drawn). null for a task that does not exist. An omitted limit answers one.", example = crate::examples::link_progress)]
    LinkProgress(::store::progress::LinkProgress),
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks an account owned or asked for that were done or cancelled at or after since, in milliseconds, the last first, a page at a time.", example = crate::examples::finished)]
    Finished {
        account: AccountNumber,
        since: u64,
        page: PageRequest,
    },
    #[ask(Reply::AccountsOf(PageResponse<(TaskId, Vec<AccountNumber>)>))]
    #[tool_query(description = "Who takes part in each of the tasks given, in their order, a page of tasks at a time: the first each accounts of each, by number.", example = crate::examples::participants_of)]
    ParticipantsOf {
        tasks: Vec<TaskId>,
        each: u32,
        page: PageRequest,
    },
    #[ask(Reply::Linking(PageRows<Open<resource_trait::Linking>>))]
    #[tool_query(description = "For conversations: the tasks that link messages of the conversation at names, between the seqs given. Ask conversations' own linking instead, which has every program's.", example = crate::examples::linking)]
    Linking {
        at: resource_trait::Address,
        between: Vec<resource_trait::Between>,
        page: PageRequest,
    },
    #[ask(Reply::LinkSaid(::store::said::Said))]
    #[tool_query(description = "Every NOW the task a link [n] names ever had, newest first, a page at a time, each with who wrote it, when and its step's number: its story in plain words. Nothing for a task that does not exist.", example = crate::examples::link_said)]
    LinkSaid(::store::said::LinkSaid),
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "For a list that shows a few words beside each program: with an empty path, how many things tasks wait on the reader for; null for every other path and when none does. awaited_by lists the tasks.", example = crate::examples::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::FinishedAt(PageResponse<(TaskId, Status, u64)>))]
    #[tool_query(description = "Every task that was done or cancelled at or after from and before until, in milliseconds, whoever's: its number, which of the two, and when, the last first, a page at a time. numbered reads them.", example = crate::examples::finished_between)]
    FinishedBetween {
        from: u64,
        until: u64,
        page: PageRequest,
    },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "Find a task: those whose number, title and NOW hold every word of a text, finished ones too, newest first, a page at a time. Ask it first when someone names a piece of work, and before you open a task for one. Give the one or two words its title would hold, in the language titles are written in here, and try others when none fits: every word must be there, so a sentence finds nothing. The last word may be only begun, and a number finds its task (12, #12 or T-12). A page may hold few or none and still have next. Finding none says nothing of what other programs keep.", example = crate::examples::search)]
    Search { text: String, page: PageRequest },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the task links [n] given, a page at a time: comes while the task is open, came once it is done or cancelled, null where nothing ends one, as for a task in a Personal Workspace. An omitted limit answers one.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Recommendations(PageResponse<(TaskId, Open<Recommendation>)>))]
    #[tool_query(description = "What is recommended answering to the questions the tasks given wait on, in their order, a page of tasks at a time: the link the question waits at, the answer with its parts, who wrote it and when. A wait nothing is recommended for, or that is over, is left out.", example = crate::examples::recommendations)]
    Recommendations {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "For a search over every program: the tasks whose number and title hold every word of a text, the last maybe only begun, each as its link, its number and title, and its status; then those whose NOW holds it, each as what NOW says from the word found on. search answers the tasks themselves. A page may hold few or none and still have next.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::Asks(Vec<Open<notifier_trait::PanelRow>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for: what tasks wait on the account for, the newest first: the question in text with the task title and explanation in line, or the title and NOW for another act. A wait at the reader’s own message is marked Waits, the others Due. Each says who asks and carries the presses it offers to answer or clear it. awaited_by lists the same tasks for anyone.", example = crate::examples::asks)]
    Asks(notifier_trait::PanelsFor),
    #[ask(Reply::KeptOpen(PageResponse<(TaskId, Open<KeptOpen>)>))]
    #[tool_query(description = "What keeps the tasks given from being finished, in their order, a page of tasks at a time: the link that has to be over first, and who said so when. A task somebody may finish now is left out.", example = crate::examples::kept_open)]
    KeptOpen {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::Holds(PageResponse<(TaskId, Open<Held>)>))]
    #[tool_query(description = "Which of the tasks given are kept still until someone speaks, in their order, a page of tasks at a time: the link, the account and who said so when. Each is among the task's waits too (Waits), and asks that account nothing. A task that holds for nobody is left out.", example = crate::examples::holds)]
    Holds {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "The task each link into tasks is in, as a line of a list keeps it for whoever asks, a page at a time: a task and what is said on it answer that task, called by its status, number and title. A finished task keeps its line. One kept in another account's Personal Workspace leaves lists. Null for a task there is none by; a link that names no task leads to no one thing.", example = crate::examples::link_things)]
    LinkThings(::store::things::LinkThings),
    #[ask(Reply::LinksListed(::store::things::Listed))]
    #[tool_query(description = "The tasks that are not finished, for whoever asks, the newest first, a page at a time: each called by its status, number and title. A page may hold fewer than its limit, or none, and still have next. Unfinished answers the same tasks whole.", example = crate::examples::links_listed)]
    LinksListed(::store::things::LinksListed),
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "Every task nobody has finished yet, whatever its status (todo, active or waiting), newest first, a page at a time: what a list of the work still to do shows. NewestInStatus answers those of one status.", example = crate::examples::unfinished)]
    Unfinished { page: PageRequest },
    #[ask(Reply::LinkSizes(::store::sizes::Sizes))]
    #[tool_query(description = "What kind of work is left in the tasks that links [n] name, a page at a time, for whoever gives the work to somebody by it: small, middle or large, null for a task nobody sized and for one that does not exist. An omitted limit answers one.", example = crate::examples::link_sizes)]
    LinkSizes(::store::sizes::LinkSizes),
    #[ask(Reply::Sizes(PageResponse<(TaskId, Open<Sizing>)>))]
    #[tool_query(description = "What kind of work is left in the tasks given (small, middle or large), in their order, a page of tasks at a time: as it was first said, the highest it ever was in that order, as it stands now, and who said that when. It goes down as work gets done; where most is above first, a task thought settled needed design after all. A task nobody sized is left out.", example = crate::examples::sizes)]
    Sizes {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::Rules(Open<Rules>))]
    #[tool_query(
        description = "What every task asks of whoever does it: the text, and whether it is task's own (own) or this network's owners wrote it. Its text is what set_rules takes as over. The rules of the room a task was opened in hold in it as well, and its brief goes before both."
    )]
    Rules,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Task(Option<TaskRow>),
    Tasks(PageResponse<TaskRow>),
    Steps(PageResponse<Step>) = 3,
    LinkPreviews(::store::labels::Labels) = 5,
    Discussable(Option<resource_trait::before::Access>),
    Label(Option<resource_trait::Label>),
    Brief(Option<BriefRow>),
    LinkStamps(PageResponse<(String, Option<Stamp>)>),
    Accounts(PageResponse<AccountNumber>),
    Hearing(Option<resource_trait::Hearing>) = 12,
    Counts(Vec<(Status, u64)>),
    KindedLinks(PageResponse<(String, Option<String>)>),
    Alone(bool),
    MayPost(bool),
    LinkStandings(::store::standings::Standings),
    Link(Option<resource_trait::before::Linked>),
    Waits(PageResponse<(TaskId, Wait)>),
    Candidates(PageResponse<Open<Candidate>>),
    Panels(Vec<Open<notifier_trait::Panel>>),
    Stages(Option<Open<Stages>>),
    LinkProgress(::store::progress::Progresses),
    AccountsOf(PageResponse<(TaskId, Vec<AccountNumber>)>),
    Linking(PageRows<Open<resource_trait::Linking>>),
    LinkSaid(::store::said::Said),
    LinkGlances(::store::glance::Glances),
    FinishedAt(PageResponse<(TaskId, Status, u64)>),
    LinkEnds(::store::ends::Endings),
    Recommendations(PageResponse<(TaskId, Open<Recommendation>)>),
    LinksFound(::store::found::Found),
    Asks(Vec<Open<notifier_trait::PanelRow>>),
    KeptOpen(PageResponse<(TaskId, Open<KeptOpen>)>),
    Holds(PageResponse<(TaskId, Open<Held>)>),
    LinkThings(::store::things::Things),
    LinksListed(::store::things::Listed),
    LinkSizes(::store::sizes::Sizes),
    Sizes(PageResponse<(TaskId, Open<Sizing>)>),
    Rules(Open<Rules>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "SetNow",
            "SetStatus",
            "Assign",
            "Retitle",
            "Link",
            "Unlink",
            "Note",
            "Open",
            "SetBrief",
            "-",
            "-",
            "-",
            "-",
            "SetLinkKind",
            "-",
            "SetThreads",
            "Hand",
            "-",
            "OpenUnder",
            "-",
            "Kept",
            "Await",
            "Announced",
            "SetStages",
            "ReachStage",
            "CarryOn",
            "WriteBrief",
            "WriteStages",
            "ReachNamedStage",
            "AwaitAlso",
            "Recommend",
            "Answer",
            "KeepOpen",
            "Hold",
            "Clear",
            "OpenSized",
            "SetSize",
            "SetRules",
            "AwaitInstead",
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Task",
            "-",
            "-",
            "Steps",
            "River",
            "-",
            "LinkPreviews",
            "Discussable",
            "Label",
            "Involved",
            "NewestSteps",
            "Brief",
            "LinkStamps",
            "Participants",
            "-",
            "Hearing",
            "NewestInStatus",
            "Counts",
            "Numbered",
            "KindedLinks",
            "KindedLinksOf",
            "Alone",
            "MayPost",
            "LinkStandings",
            "Link",
            "Waits",
            "AwaitedBy",
            "Candidates",
            "Panels",
            "Stages",
            "LinkProgress",
            "Finished",
            "ParticipantsOf",
            "Linking",
            "LinkSaid",
            "LinkGlances",
            "FinishedBetween",
            "Search",
            "LinkEnds",
            "Recommendations",
            "LinksFound",
            "Asks",
            "KeptOpen",
            "Holds",
            "LinkThings",
            "LinksListed",
            "Unfinished",
            "LinkSizes",
            "Sizes",
            "Rules",
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Task",
            "Tasks",
            "-",
            "Steps",
            "-",
            "LinkPreviews",
            "Discussable",
            "Label",
            "Brief",
            "LinkStamps",
            "Accounts",
            "-",
            "Hearing",
            "Counts",
            "KindedLinks",
            "Alone",
            "MayPost",
            "LinkStandings",
            "Link",
            "Waits",
            "Candidates",
            "Panels",
            "Stages",
            "LinkProgress",
            "AccountsOf",
            "Linking",
            "LinkSaid",
            "LinkGlances",
            "FinishedAt",
            "LinkEnds",
            "Recommendations",
            "LinksFound",
            "Asks",
            "KeptOpen",
            "Holds",
            "LinkThings",
            "LinksListed",
            "LinkSizes",
            "Sizes",
            "Rules",
        ]
    );
}

#[test]
fn status_and_what_variants_only_append() {
    assert_eq!(
        describe::variants::<Status>(),
        ["Todo", "Active", "Waiting", "Done", "Cancelled"]
    );
    assert_eq!(
        describe::variants::<What>(),
        [
            "Opened",
            "Now",
            "Status",
            "Owner",
            "Title",
            "Linked",
            "Unlinked",
            "Note",
            "Brief",
            "Happened",
            "Kind",
            "Awaits",
            "Unawaited"
        ]
    );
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
