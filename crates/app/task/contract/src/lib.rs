//! The `task` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod dealt;
mod discussed;
mod examples;
mod recommended;

pub use ::program::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use dealt::Dealt;
pub use discussed::{TASK, resource, task_talked_in};
pub use recommended::{AnswerPart, Recommendation, Recommended};
pub use store::progress::StageMark;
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
    /// harness told the owner nothing of what woke it, with its refusal.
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
    /// It ended, and harness is being asked to tell the owner.
    Telling,
    /// It ended and harness told no one: it stays for a person to see.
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
    "Where decided work is tracked, so people and agents both see who does what and where it stands. Use it to record work someone asked for, hand it to an agent or a person, and keep its status and NOW current. Look here too when someone names a piece of work, or asks who has it, how it stands, what holds it up or what was done: search finds a task by the words of its number, title and NOW, and it is changed there rather than opened anew. Tasks: a shared list of the work people and agents do together. Each task has a number, a title saying what should be done, a status (todo, active, waiting, done or cancelled), an owner who does it, a requester who asked for it, and NOW, one plain line saying where it stands; one whose work goes in parts has stages, which show how far along it is (write_stages, reach_named_stage). Link the pages, chats and code changes it concerns, and talk about it in its own conversation at task/<n>; everything that happens to it is kept in order as its steps. Give a task to an agent by opening it for the agent or assigning it to the agent, and the agent starts on it in a conversation of its own, with no one tagging it. Done or cancelled closes it. Anyone may open or change any task, save one filed in a Personal Workspace: that workspace's owner alone reads and changes it, every op and query naming it refuses anyone else, listings leave it out, its link reads as nothing and its conversation is the owner's alone. An agent cannot put one there for a person: everyone reads what it opens, and what it asks of them in approvals, so a person who wants a task nobody else sees makes it themselves, in the app."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Set a task's NOW, the one line saying what is being done on it now; each change is a step. Write it for the task's requester, in their language: one or two plain sentences saying what is being handled and what comes next, with no commit, change, run or check numbers or block heights (guide: Writing a task). Writes nothing when it is unchanged. Any account.", example = crate::examples::set_now)]
    SetNow { task: TaskId, now: String } = 1,
    #[tool_op(ends = at_once, description = "Set a task's status; each change is a step. Moving it to done or cancelled finishes it: its conversation takes no more posts and harness closes every conversation bound there, where nothing called after it runs: tell whoever asked for the task first. Reopening it starts an agent owner on it again in a conversation of its own (harness Give), whoever reopens it. Writes nothing when it is unchanged. Any account.", example = crate::examples::set_status)]
    SetStatus { task: TaskId, status: Status },
    #[tool_op(ends = at_once, description = "Set a task's owner, or none; the new owner follows its conversation, and an agent made owner, by anyone or by itself, starts on it in a conversation of its own (harness Give); one that goes on with it where it is Hands it to itself and that conversation instead. A step. Any account.", example = crate::examples::assign)]
    Assign {
        task: TaskId,
        owner: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Rename a task; a step. A blank title is refused. Any account.", example = crate::examples::retitle)]
    Retitle { task: TaskId, title: String },
    #[tool_op(ends = at_once, description = "Link a duck:// resource to a task (a page, a file, a change, another task) by its whole link, its network's name and salt included: only its address is kept, and the linked side stores nothing. A step; linking one already linked writes nothing. Any account.", example = crate::examples::link)]
    Link { task: TaskId, link: String },
    #[tool_op(ends = at_once, description = "Unlink a duck:// address from a task; a step. One not linked writes nothing. Any account.", example = crate::examples::unlink)]
    Unlink { task: TaskId, link: String },
    #[tool_op(ends = at_once, description = "Add a note to a task's steps, written plainly for a person reading the task. A linked change's events land as steps by themselves, so a note does not repeat them, and detail between agents goes in the task's conversation (guide: Writing a task). A blank note is refused. Any account.", example = crate::examples::note)]
    Note { task: TaskId, text: String },
    #[tool_op(ends = at_once, description = "Open a task, which everyone on the network reads from then on, with its brief, what it is for: its title, owner, requester, first NOW, duck:// links and brief. It takes the next number and its first step; owner and requester follow its conversation, and every agent involved is woken but whoever opened it, save the agent it is opened for: that agent starts on it in a conversation of its own (harness Give), even when it opened the task itself. An agent that does it where it is opens it with no owner, then Hands it to itself and the conversation it is in. Returns its number. A blank title, or a link that is not a whole duck:// link, its network's name and salt included, is refused. It files nothing in the workspace: OpenUnder does. Any account.", returns = u32, example = crate::examples::open)]
    Open {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
    },
    #[tool_op(ends = at_once, description = "Set a task's brief whatever stands there now, so it puts away what someone else wrote since you read it: use WriteBrief, which tells you of that instead. Each change is a step; it writes nothing when it is unchanged. Any account.", example = crate::examples::set_brief)]
    SetBrief { task: TaskId, brief: String },
    #[tool_op(ends = at_once, description = "Mark a link of a task with a kind, any short name such as Specification or Related chat: it links the address first when it is not linked yet, and a blank kind clears the mark. Each change is a step; unchanged writes nothing. Unlinking drops the kind. A link that is not a whole duck:// link, its network's name and salt included, is refused. Any account.", example = crate::examples::set_link_kind)]
    SetLinkKind {
        task: TaskId,
        link: String,
        kind: String,
    } = 14,
    #[tool_op(ends = at_once, description = "Turn thread replies in every task's conversation on or off, a setting of task's own: task tells conversations (Switch threads), which then refuses a reply in a thread at task/<n> and the app offers none; threads already there stay readable. task turns threads off when it is installed, so they stay off until this turns them on. Only the validators' vote or an account holding task's name (programs Owner).", example = crate::examples::set_threads)]
    SetThreads { on: bool } = 16,
    #[tool_op(ends = at_once, description = "Hand a task to its owner and the conversation of theirs that works on it, in one update: task sends harness BindFor so that conversation, by harness's number for it, works at the task, then sets the owner as Assign sets it, so harness gives the owner no second conversation there. harness judges the sender of this op as Bind judges its own sender (the conversation's agent, or whom its lists admit, such as its manager), and a refusal there refuses the whole update. It is refused while another conversation of that agent is open at the task, one Assign or Open gave it: close that one first. A conversation bound to a place is bound to the task's too, and closes when the task finishes, as every one bound there does; the one an agent has in direct rooms, bound to no place, stays as it is and open. A finished task is refused. An account.", example = crate::examples::hand)]
    Hand {
        task: TaskId,
        owner: AccountNumber,
        conversation: u64,
    },
    #[tool_op(ends = at_once, description = "Open a task as Open does and file it in the workspace under the resource it was made in. parent is where it was asked for: the duck:// path, without duck:// and the network, of the message that asked for it (@ducktape-industries/chat/<room id>/<seq>, or another resource's message as LinkedAt reads its link), or, where no message did, of the resource it was made in as the workspace files it (@ducktape-industries/chat/<room id>, @ducktape-industries/pages/<id>, @ducktape-industries/task/<n>). A task whose parent is a message links that message, so the conversation shows the task under it with nobody writing its link there, and goes under the resource the message was said in; links need not repeat it. task registers the new task with the program filling the hierarchy role, as itself, with that resource as what it goes under: the workspace files it last under it where it holds a filing there and leaves it Ungrouped where it does not (a direct room, a removed resource). Everyone on the network reads a task opened under a private page or in any Personal Workspace, title and NOW included, as it is left Ungrouped there: to keep one to yourself, open it yourself as its requester and owner and move it into your own Personal Workspace, which takes it only while no other account has changed it, so never one opened for you by another account. Otherwise the task sits wherever its parent sits and moves with it, and a parent filed nowhere yet holds it in Ungrouped. A parent not in its one spelling refuses the whole open; on a network that fills no hierarchy role the task opens and nothing is told. Returns its number. Any account.", returns = u32, example = crate::examples::open_under)]
    OpenUnder {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
        parent: String,
    } = 19,
    #[tool_op(ends = at_once, description = "From the program filling the hierarchy role alone: a task, by the rest of its address, went into or came out of a Personal Workspace, so task tells conversations again who reads it.", example = crate::examples::kept)]
    Kept { rest: String } = 21,
    #[tool_op(ends = at_once, description = "Make a task wait on one of its links, linking it first: a duck:// address of this network, and awaited, when given, the account whose own act there (a reply in a linked thread or page, a review) ends the wait. Awaiting a person asks them something: the task stands on their list of what waits on them until they answer. Where they only told you to hold on, to wait or to leave it for now, nothing is asked of them: send hold in its place. The task becomes waiting, on this in place of all it waited on; await_also adds one beside those. The wait ends when the link's own program announces that what one waits for there came (a change merged or closed, a check or run ended, every check of a commit ended, a task finished, a branch or file moved), whoever did it, or when awaited acts there. A review, or a change that leaves its merge line, is told to the owner of a task that links the change and ends no wait: name the reviewer as awaited to wait for the review itself. To ask a person something and have them answer inside the task, write the question in the task's own conversation, say it in NOW, which is what their list of tasks shows them, and wait on that message's link with them as awaited: their next post anywhere in that conversation ends the wait. Then recommend says what you would have them answer, so one press on the card their list of tasks shows them answers it. Such a link stays out of the task's links, and without awaited it is refused. A question they cleared off their list (clear) is not asked again: naming them at that link is refused from then on, and a new question goes in a message of its own. Once its wait ends the task is active again by itself, unless it still waits on something else: at once where its owner is a person or it has none, and where its owner is an agent once harness has taken what tells it (harness Tell); when harness takes nothing the wait stays, marked unwoken, for a person to see. Moving the task out of waiting, or unlinking the link, drops the wait there. A finished task and an address of another network are refused, and so is a wait nothing would end, saying why: what one waits for there came already (the refusal says what came, so go on from it), only an account's act ends a wait there and awaited names nobody (a chat message, a page), or the link's program announces nothing at that address (its link_ends query says at which it does: forge at <repo>/change/<n>, at <repo>/commit/<commit> for all its checks and at <repo>/commit/<commit>/check/<context> for one, forge-ci at check/<n>, compute at run/<n>). Each change is a step. Returns, where awaited is a person, that they are asked now and how to hold instead, and null otherwise. Any account.", returns = Option<String>, example = crate::examples::await_on)]
    Await {
        task: TaskId,
        link: String,
        awaited: Option<AccountNumber>,
    },
    #[tool_op(
        ends = at_once,
        description = "From the subscriptions role only: an activity announced at an address an open task links (at it, below it, or naming it as related) or in a task's own conversation, written as a step on each such task; one no account caused that neither settles nor asks is no step. It tells an agent owner through harness Tell when it ends the task's wait (it settles the waited link, whoever caused it, or the awaited account did it there, a post included), or when it asks and the owner did not cause it; any other post tells no one through task, since harness decides whom a post gives its turn. A link whose own address it names closed cannot be waited on until an activity there is not closed or the link is made anew."
    )]
    Announced(subscriptions_contract::Announcement),
    #[tool_op(ends = at_once, description = "Set the stages a task goes through whatever stands there now, so it puts away the list or the stage someone else set since you read them: use WriteStages, which tells you of that instead. at is the one under way, counted from 0; none clears them. A blank name or icon, or an at past the end, is refused. No step: writes nothing when it is unchanged. Any account.", example = crate::examples::set_stages)]
    SetStages {
        task: TaskId,
        stages: Vec<StageMark>,
        at: u32,
    },
    #[tool_op(ends = at_once, description = "Say which of a task's stages is under way now, counted from 0 in whatever list stands there, which may be another than you read: use ReachNamedStage, which tells you of that instead. As many as there are says all are behind it. One past that, or on a task with no stages, is refused. No step: writes nothing when it is unchanged. Any account.", example = crate::examples::reach_stage)]
    ReachStage { task: TaskId, at: u32 },
    #[tool_op(
        ends = at_once,
        description = "The next page of what task's rows from earlier builds need. An upgrade starts it and task books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Write a task's brief, what it is for, as its requester would put it (guide: Writing a task). over names the brief you wrote it over: at.height of the Brief you read, null where there was none. Where someone wrote or cleared it since, this is refused stale, saying who and when: read Brief again, put your change into what it says now and send that, over its at.height. Empty clears it. Each change is a step; the words that stand there already write nothing. Any account.", example = crate::examples::write_brief)]
    WriteBrief {
        task: TaskId,
        brief: String,
        over: Option<u64>,
    },
    #[tool_op(ends = at_once, description = "Write the stages a task goes through, so a person sees how far along it is, on the task and on a card they put on their phone's lock screen. Each is a short name in the requester's language, a word or two such as Reading, Draft and Check, in order, with an emoji and a colour of its own where that helps; at is the one under way, counted from 0. Write them once the work's shape is known, and ReachNamedStage as it moves; NOW says the rest in words. They replace the stages there, and over is what you read there, whole, as Stages answered it (null for none): where someone changed the list or moved on to another stage since, this is refused stale, saying what stands now. None clears them. A blank name or icon, or an at past the end, is refused. No step: writes nothing when it is unchanged. Any account.", example = crate::examples::write_stages)]
    WriteStages {
        task: TaskId,
        stages: Vec<StageMark>,
        at: u32,
        over: Option<Stages>,
    },
    #[tool_op(ends = at_once, description = "Say which of a task's stages is under way now: at, its place counted from 0, and name, what you read there. at as many as there are, with no name, says all are behind it; Done says so by itself. Where another stage has that place by now this is refused stale, saying what stands, so you never move a list someone else put there. On a task with no stages it is refused. No step: writes nothing when it is unchanged. Any account.", example = crate::examples::reach_named_stage)]
    ReachNamedStage {
        task: TaskId,
        at: u32,
        name: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Make a task wait on one more of its links beside those it waits on, as await does: each wait ends by itself, its owner told each time what is left, and the task is active again once the last is over. On a link it waits on already, this takes that wait's place. The first of them is the one a task's row shows. Returns what await does. Any account.", returns = Option<String>, example = crate::examples::await_also)]
    AwaitAlso {
        task: TaskId,
        link: String,
        awaited: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Say what you recommend answering to a question a task waits on, so the account it waits for answers with one press on the card at the head of their list of tasks. Send it right after await, on the same task and link. answer is the whole answer in their words and their language, as they would write it: the button says it, and pressing it posts exactly that, as their own message, where an answer at that link is said, which ends the wait as if they had typed it. NOW asks the question, the card shows the pictures the message at the link carries, and they can still write something else. parts are for an answer they may give in part, such as several things to go ahead with at once: each is ticked or left out on the card, and the post is then the answer and under it every part on a line of its own, ✓ before a part they took and ✗ before one they left out, so do what is marked ✓ alone. can_be_undone is false for an answer, or a part, that nobody can take back once you act on it (something deleted, sent outside, paid): such an answer is slid rather than pressed, and such a part stands apart and left out until they tick it. recommended null takes it back. over is what you read there, whole, as recommendations answered it (null for none): where someone wrote another since, this is refused stale, saying who and what stands, so nobody's part is lost. It goes as its wait ends or is made anew. Refused where the task waits at that link for nobody's answer, for a blank answer or part, for two parts of one name, and at a link where the task would not hear an answer posted there, such as another task's: wait on the message that asks. No step: writes nothing when it is unchanged. Any account.", example = crate::examples::recommend)]
    Recommend {
        task: TaskId,
        link: String,
        recommended: Option<Recommended>,
        over: Option<Recommended>,
    },
    #[tool_op(ends = at_once, description = "Give the answer recommended to a question a task waits on for you, whole and in one op: it is posted as your own message in the task's conversation, in the words Recommendations answers, which ends the wait. recommended is that answer as you read it, whole: where another is recommended by now this is refused stale, saying what stands, so nobody says words they didn't see. takes names the parts you take of an answer in parts, one at least; the others are said as left out. Refused where the task waits there for nobody's answer or another account's, once it was answered, and at a link outside the task's own conversation, whose question is answered where it was asked. To answer in words of your own, post them in the task's conversation. The account the task waits for.", example = crate::examples::answer)]
    Answer {
        task: TaskId,
        link: String,
        recommended: Recommended,
        takes: Vec<String>,
    },
    #[tool_op(ends = at_once, description = "Keep a task open until what a link names is over, whoever holds it and whatever they say: from then on SetStatus done or cancelled is refused, saying why, while the link's own program answers that its end is still to come (its link_ends query: a change not merged or closed yet, a run not ended, a broken promise not back). It is asked anew each time somebody finishes the task, so a link whose program is gone or refuses to answer keeps nothing. until is the whole duck:// link, and null lifts it: the account that set it and whoever asked for the task do either at any time, and anyone once it keeps nothing any more, such as when that account was revoked. A link that ends by an account's act alone, is over already or names nothing here is refused. It links nothing and is no step; the owner may still wait there with await. Writes nothing when it is unchanged.", example = crate::examples::keep_open)]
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
    #[tool_query(description = "One task by number; null for none.", example = crate::examples::task)]
    Task { task: TaskId },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[tool_query(description = "A page of a task's steps, oldest first.", example = crate::examples::steps)]
    Steps { task: TaskId, page: PageRequest } = 3,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The river: a page of every task, newest first, each with when it was opened and finished.", example = crate::examples::river)]
    River { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of task links, a page at a time: a link [n] reads as task n's title, and [n, seq] as the message seq of its conversation: that title, its author and its words, or a program's own notice by its words alone. Null for a task that does not exist, or a message that is gone or not the reader's to read. An omitted limit returns one reference.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 6,
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a task's access, open to anyone and closed to posts once it is finished; none where there is no such task. A task kept in a Personal Workspace is open to its keeper alone, and answers none to any reader but its keeper, conversations and the chain.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: a task's title and its link path, [n]; none where there is no such task, and for a task kept in a Personal Workspace to any reader but its keeper, conversations and the chain.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "A page of the open tasks an account owns or asked for, by number: what its sidebar lists.", example = crate::examples::involved)]
    Involved {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[tool_query(description = "A page of a task's steps, newest first: the latest of its history without reading the rest.", example = crate::examples::newest_steps)]
    NewestSteps { task: TaskId, page: PageRequest },
    #[ask(Reply::Brief(Option<BriefRow>))]
    #[tool_query(description = "A task's brief and who wrote it last and when; null for none. Its at.height is what WriteBrief takes as over.", example = crate::examples::brief)]
    Brief { task: TaskId },
    #[ask(Reply::LinkStamps(PageResponse<(String, Option<Stamp>)>))]
    #[tool_query(description = "A page of the duck:// addresses a task links, in address order, each with who linked it and when; null for a link kept before links carried it.", example = crate::examples::link_stamps)]
    LinkStamps { task: TaskId, page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<AccountNumber>))]
    #[tool_query(description = "A page of the accounts in a task, by number: its owner, its requester and everyone who changed it.", example = crate::examples::participants)]
    Participants { task: TaskId, page: PageRequest },
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a task's conversation by default, its owner hearing all of it; none where there is no such task, and for a task kept in a Personal Workspace to any reader but its keeper, conversations and the chain.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 15,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "A page of the tasks in one status, newest first.", example = crate::examples::newest_in_status)]
    NewestInStatus { status: Status, page: PageRequest },
    #[ask(Reply::Counts(Vec<(Status, u64)>))]
    #[tool_query(description = "How many tasks each status holds, every status in order, zero included.", example = crate::examples::counts)]
    Counts,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks of the numbers given, in their order, a page at a time; a number with no task is left out. What a reader asks for the tasks a block wrote.", example = crate::examples::numbered)]
    Numbered {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[tool_query(description = "A page of the duck:// addresses a task links, in address order, each with its kind; null for a link marked with none.", example = crate::examples::kinded_links)]
    KindedLinks { task: TaskId, page: PageRequest },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[tool_query(description = "Of the duck:// addresses given, the ones a task links, in the order asked, each with its kind (null for none), a page at a time. What a reader asks for the links a block wrote.", example = crate::examples::kinded_links_of)]
    KindedLinksOf {
        task: TaskId,
        links: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Alone(bool))]
    #[tool_query(description = "For the program filling the hierarchy role: whether a task, by the rest of its address, is this account's alone, so it may go into the account's Personal Workspace: the account asked for it, owns it and is the only account that changed it. False where there is no such task, and for a task kept there already to any reader but its keeper, that program and the chain.", example = crate::examples::alone)]
    Alone {
        rest: String,
        account: AccountNumber,
    },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post on a task whose conversation asks, which is a task kept in a Personal Workspace: its keeper alone.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: ::program::Principal,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the tasks a reader's links [n] name stand, a page at a time: not started, under way (waiting on what its wait names, or on its owner when a person owns it), done or cancelled, each with when it got there; null for a task that does not exist. An omitted limit returns one reference.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Link(Option<conversations_contract::Linked>))]
    #[tool_query(description = "For conversations: the task a task link's tail names, [n], or [n, seq] for the message seq of its conversation.", example = crate::examples::linked)]
    Link { tail: Vec<String> },
    #[ask(Reply::Waits(PageResponse<(TaskId, Wait)>))]
    #[tool_query(description = "The waits of the tasks given, in their order, a page of tasks at a time, each task's together with the one a reader is shown first: the link each waits on, the account whose own act there ends it (asked something there, or, where Holds answers the same link, only held for), where it stands (waiting, telling the owner, or unwoken) and who marked it when; a task that waits on nothing is left out.", example = crate::examples::waits)]
    Waits {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks that ask an account something it has yet to answer, by number, a page at a time: those whose wait names it as awaited. One only kept still until it speaks is not among them (Holds).", example = crate::examples::awaited_by)]
    AwaitedBy {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Candidates(PageResponse<Open<Candidate>>))]
    #[tool_query(description = "Every task as one of many to choose from, for a reader that picks among them all, such as a ranking model: key is the number, name the title with the status, and text the NOW, a page at a time by number, those whose status skip names left out. A page may hold few tasks or none and still have next. To find a task by its words, ask search.", example = crate::examples::candidates)]
    Candidates {
        skip: Option<Vec<Status>>,
        page: PageRequest,
    },
    #[ask(Reply::Panels(Vec<Open<notifications_contract::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for: what stands for the account at a glance, as a phone's home screen draws it. The panel agents holds the tasks agents have from it, the ones that moved last first; own holds those it has to do itself, the ones waiting on it first, with how many there are, then its own that wait on someone or something else, and then what it finished last. A task kept in another account's Personal Workspace is left out.", example = crate::examples::panels)]
    Panels(notifications_contract::PanelsFor),
    #[ask(Reply::Stages(Option<Open<Stages>>))]
    #[tool_query(description = "The stages a task goes through, each with its name, icon and colour, and the one under way, counted from 0; null for a task with none.", example = crate::examples::stages)]
    Stages { task: TaskId },
    #[ask(Reply::LinkProgress(::store::progress::Progresses))]
    #[tool_query(description = "How far along the tasks a reader's links [n] name are, a page at a time: title, owner, NOW, stages and the one under way, and how it ended; null for a task that does not exist. What a card outside the app shows, and, where one link alone is asked, how it looks in each size there (drawn). task announces at a task's own address whatever changes it. An omitted limit returns one reference.", example = crate::examples::link_progress)]
    LinkProgress(::store::progress::LinkProgress),
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks an account owned or asked for that finished (done or cancelled, as each row's status says) at or after since, in milliseconds: the last to finish first, a page at a time.", example = crate::examples::finished)]
    Finished {
        account: AccountNumber,
        since: u64,
        page: PageRequest,
    },
    #[ask(Reply::AccountsOf(PageResponse<(TaskId, Vec<AccountNumber>)>))]
    #[tool_query(description = "Who takes part in each of the tasks given, in their order, a page of tasks at a time: the first each accounts of its participants, by number (Participants reads every one of a task's). A list of tasks asks this once instead of Participants for every row.", example = crate::examples::participants_of)]
    ParticipantsOf {
        tasks: Vec<TaskId>,
        each: u32,
        page: PageRequest,
    },
    #[ask(Reply::Linking(PageRows<Open<conversations_contract::Linking>>))]
    #[tool_query(description = "What conversations asks task for its own Linking: the tasks that link messages of the conversation at names, finished ones too, stretch by stretch of between in the order asked and by root and seq in each, with the message's root (the one its thread opened on, or itself) and seq and the task's duck:// link. A task kept in a Personal Workspace is left out. Ask conversations Linking instead, which has every program's.", example = crate::examples::linking)]
    Linking {
        at: conversations_contract::Address,
        between: Vec<conversations_contract::Between>,
        page: PageRequest,
    },
    #[ask(Reply::LinkSaid(::store::said::Said))]
    #[tool_query(description = "What was said in the NOW of the task a link [n] names, every line it ever held, newest first and a page at a time, each with who wrote it, when and its step's number; nothing for a task that does not exist. Its story in plain words, without the steps between.", example = crate::examples::link_said)]
    LinkSaid(::store::said::LinkSaid),
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "What stands now, for whoever reads it, at what a reader's links name, a page at a time: with an empty path, the tasks that wait on the reader, as the few words that fit beside this program's name, whether a person's hand is wanted (due), something goes on (works) or neither (rests), and the accounts the words count; null for every other path and when there is nothing to say. An omitted limit returns one reference.", example = crate::examples::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::FinishedAt(PageResponse<(TaskId, Status, u64)>))]
    #[tool_query(description = "Every task that finished at or after from and before until, in milliseconds: its number, whether it is done or cancelled, and when it finished, the last first, a page at a time. What a reader counts by the hour; Numbered reads the ones it shows.", example = crate::examples::finished_between)]
    FinishedBetween {
        from: u64,
        until: u64,
        page: PageRequest,
    },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[tool_query(description = "The tasks whose number, title and NOW hold every word of a text, finished ones too, a page at a time. Ask it before opening a task, to see whether one covers the work already, and first when someone names a piece of work. Give the one or two words its title would hold, in the language titles are written in here, and ask again with other words when none fits: every word must be there, so a whole sentence finds nothing. The last word may be only begun, and a number finds its task (2089, #2089, task 2089 or T-2089). Finding none says nothing of what other programs keep, such as a change in a repository. Newest first among the tasks one word finds; a page may hold few or none and still have next.", example = crate::examples::search)]
    Search { text: String, page: PageRequest },
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each of the link paths given, for whoever is about to wait there, a page at a time: <n> Comes while the task is open and Came once it is done or cancelled. Null for a path where nothing ends a wait. An omitted limit answers one path. A task kept in a Personal Workspace is announced nowhere and answers null.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Recommendations(PageResponse<(TaskId, Open<Recommendation>)>))]
    #[tool_query(description = "What is recommended answering to the questions the tasks given wait on, in their order, a page of tasks at a time: the link the question waits at, the answer with its parts, and who wrote it when. A wait nothing is recommended for, or that is over, is left out.", example = crate::examples::recommendations)]
    Recommendations {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "The tasks that text finds, for whoever looks for something without saying which program keeps it: each whose number and title hold every word of it, the last maybe only begun, finished ones too, as its link, its number and title and its status, newest first among those of one word. Search reads what a task's NOW says as well. A page may hold fewer than its limit, or none, and still have next.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::Asks(Vec<Open<notifications_contract::PanelRow>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for among what waits on it in every program (its Asks): the questions tasks wait on the account to answer, the newest first, each with its task's title, the NOW that asks it, who asks and since when, where it is answered, the recommended answer where one press can give it, and the press that clears it unanswered. AwaitedBy lists the same tasks for anyone.", example = crate::examples::asks)]
    Asks(notifications_contract::PanelsFor),
    #[ask(Reply::KeptOpen(PageResponse<(TaskId, Open<KeptOpen>)>))]
    #[tool_query(description = "What keeps the tasks given open, in their order, a page of tasks at a time: the link that has to be over before one is finished, and who said so when. A task somebody may finish now is left out.", example = crate::examples::kept_open)]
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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Task(Option<TaskRow>),
    Tasks(PageResponse<TaskRow>),
    Steps(PageResponse<Step>) = 3,
    LinkPreviews(::store::labels::Labels) = 5,
    Discussable(Option<conversations_contract::Access>),
    Label(Option<conversations_contract::Label>),
    Brief(Option<BriefRow>),
    LinkStamps(PageResponse<(String, Option<Stamp>)>),
    Accounts(PageResponse<AccountNumber>),
    Hearing(Option<conversations_contract::Hearing>) = 12,
    Counts(Vec<(Status, u64)>),
    KindedLinks(PageResponse<(String, Option<String>)>),
    Alone(bool),
    MayPost(bool),
    LinkStandings(::store::standings::Standings),
    Link(Option<conversations_contract::Linked>),
    Waits(PageResponse<(TaskId, Wait)>),
    Candidates(PageResponse<Open<Candidate>>),
    Panels(Vec<Open<notifications_contract::Panel>>),
    Stages(Option<Open<Stages>>),
    LinkProgress(::store::progress::Progresses),
    AccountsOf(PageResponse<(TaskId, Vec<AccountNumber>)>),
    Linking(PageRows<Open<conversations_contract::Linking>>),
    LinkSaid(::store::said::Said),
    LinkGlances(::store::glance::Glances),
    FinishedAt(PageResponse<(TaskId, Status, u64)>),
    LinkEnds(::store::ends::Endings),
    Recommendations(PageResponse<(TaskId, Open<Recommendation>)>),
    LinksFound(::store::found::Found),
    Asks(Vec<Open<notifications_contract::PanelRow>>),
    KeptOpen(PageResponse<(TaskId, Open<KeptOpen>)>),
    Holds(PageResponse<(TaskId, Open<Held>)>),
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
