//! The `task` program: one row per piece of work (title, status, owner, requester, NOW), the
//! duck:// resources it links, its append-only steps, and its conversation at `task/<n>`, which
//! conversations opens by asking task's hooks (README.md).
mod attributed;
mod discussed;
mod examples;
mod filed;
mod heard;
mod kept;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_kept;

pub use ::program::AccountNumber;
pub use attributed::{REQUESTER, relations};
pub use discussed::{TASK, resource};
pub use program::Task;
pub use store::{PageRequest, PageResponse};

pub mod tables {
    pub use crate::state::{BRIEFS, COUNTS, LINK_KINDS, LINKS, PARTICIPANTS, STEPS, TASKS};
}

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    pub task: TaskId,
    pub seq: u32,
    pub at: Stamp,
    pub what: What,
}

/// What a ranker reads of a task, in rank's item shape: its number, title, status, and its NOW as the note.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TaskLine {
    pub id: TaskId,
    pub title: String,
    pub status: Status,
    pub note: String,
}

/// The program's params: the number the first task takes (1 if none).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Params {
    pub first: TaskId,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Where decided work is tracked, so people and agents both see who does what and where it stands. Use it to record work someone asked for, hand it to an agent or a person, and keep its status and NOW current. Tasks: a shared list of the work people and agents do together. Each task has a number, a title saying what should be done, a status (todo, active, waiting, done or cancelled), an owner who does it, a requester who asked for it, and NOW, one plain line saying where it stands. Link the pages, chats and code changes it concerns, and talk about it in its own conversation at task/<n>; everything that happens to it is kept in order as its steps. Give a task to an agent by opening it for the agent or assigning it to the agent, and the agent starts on it in a conversation of its own, with no one tagging it. Done or cancelled closes it. Anyone may open or change any task, save one filed in a Personal Workspace: that workspace's owner alone reads and changes it, every op and query naming it refuses anyone else, listings leave it out, its link reads as nothing and its conversation is the owner's alone."
)]
pub enum Op {
    #[tool_op(description = "Open a task: its title, owner, requester, first NOW and duck:// links. It takes the next number and its first step; owner and requester follow its conversation, and when it is opened for an agent, by anyone or by that agent itself, the agent starts on it in a conversation of its own (harness Give). Returns its number. A blank title, or a link that is not a duck:// address, is refused. It files nothing in the workspace: OpenUnder does. Anyone.", returns = u32, example = crate::examples::create)]
    Create {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
    },
    #[tool_op(description = "Set a task's NOW, the one line saying what is being done on it now; each change is a step. Write it for the task's requester, in their language: one or two plain sentences saying what is being handled and what comes next, with no commit, change, run or check numbers or block heights (guide: Writing a task). Writes nothing when it is unchanged. Anyone.", example = crate::examples::set_now)]
    SetNow { task: TaskId, now: String },
    #[tool_op(description = "Set a task's status; each change is a step. Moving it to done or cancelled finishes it: its conversation takes no more posts and harness closes every conversation bound there. Reopening it starts an agent owner on it again in a conversation of its own (harness Give), whoever reopens it. Writes nothing when it is unchanged. Anyone.", example = crate::examples::set_status)]
    SetStatus { task: TaskId, status: Status },
    #[tool_op(description = "Set a task's owner, or none; the new owner follows its conversation, and an agent made owner, by anyone or by itself, starts on it in a conversation of its own (harness Give). A step. Anyone.", example = crate::examples::assign)]
    Assign {
        task: TaskId,
        owner: Option<AccountNumber>,
    },
    #[tool_op(description = "Rename a task; a step. A blank title is refused. Anyone.", example = crate::examples::retitle)]
    Retitle { task: TaskId, title: String },
    #[tool_op(description = "Link a duck:// resource to a task (a page, a file, a change, another task): only its address is kept, and the linked side stores nothing. A step; linking one already linked writes nothing. Anyone.", example = crate::examples::link)]
    Link { task: TaskId, link: String },
    #[tool_op(description = "Unlink a duck:// address from a task; a step. One not linked writes nothing. Anyone.", example = crate::examples::unlink)]
    Unlink { task: TaskId, link: String },
    #[tool_op(description = "Add a note to a task's steps, written plainly for a person reading the task. A linked change's events land as steps by themselves, so a note does not repeat them, and detail between agents goes in the task's conversation (guide: Writing a task). A blank note is refused. Anyone.", example = crate::examples::note)]
    Note { task: TaskId, text: String },
    #[tool_op(description = "Open a task with its brief, what it is for: its title, owner, requester, first NOW, duck:// links and brief. It takes the next number and its first step; owner and requester follow its conversation, and every agent involved is woken but whoever opened it, save the agent it is opened for: that agent starts on it in a conversation of its own (harness Give), even when it opened the task itself. Returns its number. A blank title, or a link that is not a duck:// address, is refused. It files nothing in the workspace: OpenUnder does. Anyone.", returns = u32, example = crate::examples::open)]
    Open {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
    },
    #[tool_op(description = "Set a task's brief, what it is for, as its requester would put it; each change is a step (guide: Writing a task). Writes nothing when it is unchanged. Anyone.", example = crate::examples::set_brief)]
    SetBrief { task: TaskId, brief: String },
    #[tool_op(description = "From forge only: a change event (opened, pushed, reviewed, merged, closed, or a check on its head ended), written as a step on every open task that links the change, waking every agent involved in each but whoever acted.", example = crate::examples::forged)]
    Forged(forge::Watched),
    #[tool_op(description = "From conversations only: a post at any resource, written as a step on every open task that links the resource (or whose own conversation it is). The post is its own message, so task sends no notice of it. Notices are not steps.", example = crate::examples::posted)]
    Posted(conversations::Posted),
    #[tool_op(description = "Register task's hearing with conversations, tell the program filling the hierarchy role its keep hooks (alone, kept), subscribe task to forge's and conversations' events, and index up to limit more kept links by the resource each names, from where the last call stopped; it writes only what the links already hold. Returns whether every link is indexed: send it again until it answers true. Anyone.", returns = bool, example = crate::examples::hear)]
    Hear { limit: u32 },
    #[tool_op(description = "Report to attribution, as the task program and from where the last call stopped, up to limit open tasks (todo, then active, then waiting) with an owner or requester that attribution holds nothing for yet; it writes no step and wakes no one. Returns whether the walk has passed every open task: send it again until it answers true, and the call after that starts a new walk. Anyone.", returns = bool, example = crate::examples::index)]
    Index { limit: u32 },
    #[tool_op(description = "Mark a link of a task with a kind, any short name such as Specification or Related chat: it links the address first when it is not linked yet, and a blank kind clears the mark. Each change is a step; unchanged writes nothing. Unlinking drops the kind. A link that is not a duck:// address is refused. Anyone.", example = crate::examples::set_link_kind)]
    SetLinkKind {
        task: TaskId,
        link: String,
        kind: String,
    },
    #[tool_op(description = "File up to limit more tasks, from where the last call stopped, in each status's newest-first listing and its count, skipping a task filed already; it writes no step and wakes no one. Returns whether the walk has passed every task: send it again until it answers true, and the call after that starts a new walk. Anyone.", returns = bool, example = crate::examples::file_by_status)]
    FileByStatus { limit: u32 },
    #[tool_op(description = "Turn thread replies in every task's conversation on or off, a setting of task's own: task tells conversations (Switch threads), which then refuses a reply in a thread at task/<n> and the app offers none; threads already there stay readable. task turns threads off when it is installed, so they stay off until this turns them on. Only the validators' vote or an account holding task's name (programs Owner).", example = crate::examples::set_threads)]
    SetThreads { on: bool },
    #[tool_op(description = "Hand a task to its owner and the conversation of theirs that works on it, in one update: task sends harness BindFor so that conversation, by harness's number for it, is bound to the task's conversation, then sets the owner as Assign sets it, so harness gives the owner no second conversation there. harness judges the sender of this op as Bind judges its own sender (the conversation's agent, or whom its lists admit, such as its manager), and a refusal there refuses the whole update. A finished task is refused. An account.", example = crate::examples::hand)]
    Hand {
        task: TaskId,
        owner: AccountNumber,
        conversation: u64,
    },
    #[tool_op(description = "Delete, as task and from where the last call stopped, the notices task once sent for posts: of up to limit more steps, each one that records a post has its notice at task/<n> deleted in conversations, where one still stands; no other notice is touched and no step is written. Returns whether the walk has passed every step: send it again until it answers true, and the call after that starts a new walk. Anyone.", returns = bool, example = crate::examples::withdraw_post_notices)]
    WithdrawPostNotices { limit: u32 },
    #[tool_op(description = "Open a task as Open does and file it in the workspace under the resource it was made in. parent is that resource's address as the workspace files it: its duck:// path on this network without duck:// and the network, such as chat/<room id>, @ducktape-industries/pages/<id> or @ducktape-industries/task/<n>. task registers the new task with the program filling the hierarchy role, as itself, with parent as what it goes under: the workspace files it last under parent where it holds a filing there and leaves it Ungrouped where it does not (a direct room, a removed resource). Everyone on the network reads a task opened under a private page or in any Personal Workspace, title and NOW included, as it is left Ungrouped there: to keep one to yourself, open it yourself as its requester and owner and move it into your own Personal Workspace, which takes it only while no other account has changed it, so never one opened for you by another account. Otherwise the task sits wherever its parent sits and moves with it, and a parent filed nowhere yet holds it in Ungrouped. A parent not in its one spelling refuses the whole open; on a network that fills no hierarchy role the task opens and nothing is told. Returns its number. Anyone.", returns = u32, example = crate::examples::open_under)]
    OpenUnder {
        title: String,
        owner: Option<AccountNumber>,
        requester: Option<AccountNumber>,
        now: String,
        links: Vec<String>,
        brief: String,
        parent: String,
    },
    #[tool_op(description = "Register with the program filling the hierarchy role the tasks opened before task registered each task it opens: a walk over every task in number order, list.limit tasks a call (the store's page when null), each registered for everyone; the call that reaches the end also says task registers every task of its own. Answers the cursor to pass as list.after for the next call, null once every task is walked. Anyone: it says only what task already holds.", returns = Option<Vec<u8>>, example = crate::examples::register_existing)]
    RegisterExisting { list: PageRequest },
    #[tool_op(description = "From the program filling the hierarchy role alone: a task, by the rest of its address, went into or came out of a Personal Workspace, so task tells conversations again who reads it.", example = crate::examples::kept)]
    Kept { rest: String },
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
#[ask(Task)]
pub enum Query {
    #[ask(Reply::Task(Option<TaskRow>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "One task by number; null for none.", example = crate::examples::task)]
    Task { task: TaskId },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[reads(state::TASKS, state::BY_STATUS)]
    #[tool_query(description = "A page of the tasks in one status, by number.", example = crate::examples::tasks)]
    Tasks { status: Status, page: PageRequest },
    #[ask(Reply::Links(PageResponse<String>))]
    #[reads(state::LINKS)]
    #[tool_query(description = "A page of the duck:// addresses a task links, in address order.", example = crate::examples::links)]
    Links { task: TaskId, page: PageRequest },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[reads(state::STEPS)]
    #[tool_query(description = "A page of a task's steps, oldest first.", example = crate::examples::steps)]
    Steps { task: TaskId, page: PageRequest },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[reads(state::TASKS, state::NEWEST)]
    #[tool_query(description = "The river: a page of every task, newest first, each with when it was opened and finished.", example = crate::examples::river)]
    River { page: PageRequest },
    #[ask(Reply::Lines(PageResponse<TaskLine>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "What a ranker reads of each task, a page at a time by number, in rank's item shape: id, title, status, and the NOW as note.", example = crate::examples::lines)]
    Lines { page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[reads(state::TASKS)]
    #[tool_query(description = "Labels of task links, a page at a time: a link [n] reads as task n's title; null for a task that does not exist. An omitted limit returns one reference.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<conversations::Access>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "For conversations: a task's access, open to anyone and closed to posts once it is finished; none where there is no such task.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<conversations::Label>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "For conversations: a task's title and its link path, [n].", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[reads(state::TASKS, state::INVOLVED)]
    #[tool_query(description = "A page of the open tasks an account owns or asked for, by number: what its sidebar lists.", example = crate::examples::involved)]
    Involved {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Steps(PageResponse<Step>))]
    #[reads(state::TASKS, state::STEPS)]
    #[tool_query(description = "A page of a task's steps, newest first: the latest of its history without reading the rest.", example = crate::examples::newest_steps)]
    NewestSteps { task: TaskId, page: PageRequest },
    #[ask(Reply::Brief(Option<BriefRow>))]
    #[reads(state::BRIEFS)]
    #[tool_query(description = "A task's brief and who wrote it last and when; null for none.", example = crate::examples::brief)]
    Brief { task: TaskId },
    #[ask(Reply::LinkStamps(PageResponse<(String, Option<Stamp>)>))]
    #[reads(state::LINKS, state::LINKED_AT)]
    #[tool_query(description = "A page of the duck:// addresses a task links, in address order, each with who linked it and when; null for a link kept before links carried it.", example = crate::examples::link_stamps)]
    LinkStamps { task: TaskId, page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<AccountNumber>))]
    #[reads(state::PARTICIPANTS)]
    #[tool_query(description = "A page of the accounts in a task, by number: its owner, its requester and everyone who changed it.", example = crate::examples::participants)]
    Participants { task: TaskId, page: PageRequest },
    #[ask(Reply::LinkKinds(PageResponse<(String, String)>))]
    #[reads(state::LINK_KINDS)]
    #[tool_query(description = "A page of a task's links marked with a kind, in address order, each with its kind.", example = crate::examples::link_kinds)]
    LinkKinds { task: TaskId, page: PageRequest },
    #[ask(Reply::Hearing(Option<conversations::Hearing>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "For conversations: who hears a task's conversation by default, its owner hearing all of it; none where there is no such task.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String },
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[reads(state::TASKS, state::NEWEST_BY_STATUS)]
    #[tool_query(description = "A page of the tasks in one status, newest first.", example = crate::examples::newest_in_status)]
    NewestInStatus { status: Status, page: PageRequest },
    #[ask(Reply::Counts(Vec<(Status, u64)>))]
    #[reads(state::COUNTS)]
    #[tool_query(description = "How many tasks each status holds, every status in order, zero included.", example = crate::examples::counts)]
    Counts,
    #[ask(Reply::Tasks(PageResponse<TaskRow>))]
    #[reads(state::TASKS)]
    #[tool_query(description = "The tasks of the numbers given, in their order, a page at a time; a number with no task is left out. What a reader asks for the tasks a block wrote.", example = crate::examples::numbered)]
    Numbered {
        tasks: Vec<TaskId>,
        page: PageRequest,
    },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[reads(state::LINKS, state::LINK_KINDS)]
    #[tool_query(description = "A page of the duck:// addresses a task links, in address order, each with its kind; null for a link marked with none.", example = crate::examples::kinded_links)]
    KindedLinks { task: TaskId, page: PageRequest },
    #[ask(Reply::KindedLinks(PageResponse<(String, Option<String>)>))]
    #[reads(state::LINKS, state::LINK_KINDS)]
    #[tool_query(description = "Of the duck:// addresses given, the ones a task links, in the order asked, each with its kind (null for none), a page at a time. What a reader asks for the links a block wrote.", example = crate::examples::kinded_links_of)]
    KindedLinksOf {
        task: TaskId,
        links: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Alone(bool))]
    #[reads(state::TASKS, state::PARTICIPANTS)]
    #[tool_query(description = "For the program filling the hierarchy role: whether a task, by the rest of its address, is this account's alone, so it may go into the account's Personal Workspace: the account asked for it, owns it and is the only account that changed it. False where there is no such task.", example = crate::examples::alone)]
    Alone {
        rest: String,
        account: AccountNumber,
    },
    #[ask(Reply::MayPost(bool))]
    #[reads(state::TASKS)]
    #[tool_query(description = "For conversations: whether a sender may post on a task whose conversation asks, which is a task kept in a Personal Workspace: its keeper alone.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: ::program::Principal,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[reads(state::TASKS)]
    #[tool_query(description = "How the tasks a reader's links [n] name stand, a page at a time: not started, under way (waiting on its owner when a person owns it), done or cancelled, each with when it got there; null for a task that does not exist. An omitted limit returns one reference.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Link(Option<conversations::Linked>))]
    #[tool_query(description = "For conversations: the task a task link's tail, [n], names.", example = crate::examples::linked)]
    Link { tail: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Task(Option<TaskRow>),
    Tasks(PageResponse<TaskRow>),
    Links(PageResponse<String>),
    Steps(PageResponse<Step>),
    Lines(PageResponse<TaskLine>),
    LinkPreviews(::store::labels::Labels),
    Discussable(Option<conversations::Access>),
    Label(Option<conversations::Label>),
    Brief(Option<BriefRow>),
    LinkStamps(PageResponse<(String, Option<Stamp>)>),
    Accounts(PageResponse<AccountNumber>),
    LinkKinds(PageResponse<(String, String)>),
    Hearing(Option<conversations::Hearing>),
    Counts(Vec<(Status, u64)>),
    KindedLinks(PageResponse<(String, Option<String>)>),
    Alone(bool),
    MayPost(bool),
    LinkStandings(::store::standings::Standings),
    Link(Option<conversations::Linked>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Create { title, links, .. } => (
            format!("Open task {title:?}"),
            vec![field("links", Value::count(links.len() as u64))],
        ),
        Op::SetNow { task, now } => (
            format!("Set task {task}'s NOW"),
            vec![field("now", Value::text(now.clone()))],
        ),
        Op::SetStatus { task, status } => (format!("Set task {task} {status:?}"), Vec::new()),
        Op::Assign { task, .. } => (format!("Assign task {task}"), Vec::new()),
        Op::Retitle { task, title } => (
            format!("Rename task {task}"),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Link { task, link } => (
            format!("Link to task {task}"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Unlink { task, link } => (
            format!("Unlink from task {task}"),
            vec![field("link", Value::text(link.clone()))],
        ),
        Op::Note { task, text } => (
            format!("Note on task {task}"),
            vec![field("note", Value::text(text.clone()))],
        ),
        Op::Open { title, links, .. } => (
            format!("Open task {title:?}"),
            vec![field("links", Value::count(links.len() as u64))],
        ),
        Op::SetBrief { task, brief } => (
            format!("Set task {task}'s brief"),
            vec![field("brief", Value::text(brief.clone()))],
        ),
        Op::Forged(_) => ("Tell tasks of a change event".to_owned(), Vec::new()),
        Op::Posted(_) => ("Tell tasks of a post".to_owned(), Vec::new()),
        Op::Hear { limit } => (
            "Hear events for linked resources".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::Index { limit } => (
            "Report open tasks to attribution".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::SetLinkKind { task, link, kind } => (
            format!("Mark a link of task {task}"),
            vec![
                field("link", Value::text(link.clone())),
                field("kind", Value::text(kind.clone())),
            ],
        ),
        Op::FileByStatus { limit } => (
            "File tasks by status".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::SetThreads { on: true } => (
            "Turn threads on in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::SetThreads { on: false } => (
            "Turn threads off in task conversations".to_owned(),
            Vec::new(),
        ),
        Op::Hand {
            task,
            owner,
            conversation,
        } => (
            format!("Hand task {task} to account {owner}, conversation {conversation}"),
            vec![
                field("task", Value::count(u64::from(*task))),
                field("conversation", Value::count(*conversation)),
            ],
        ),
        Op::WithdrawPostNotices { limit } => (
            "Delete the notices once sent for posts".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::OpenUnder {
            title,
            links,
            parent,
            ..
        } => (
            format!("Open task {title:?} under {parent}"),
            vec![
                field("links", Value::count(links.len() as u64)),
                field("parent", Value::text(parent.clone())),
            ],
        ),
        Op::RegisterExisting { .. } => (
            "Register the tasks opened before with the workspace".to_owned(),
            Vec::new(),
        ),
        Op::Kept { rest } => (format!("Retell who reads task {rest}"), Vec::new()),
    };
    describe::Description { title, fields }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Create",
            "SetNow",
            "SetStatus",
            "Assign",
            "Retitle",
            "Link",
            "Unlink",
            "Note",
            "Open",
            "SetBrief",
            "Forged",
            "Posted",
            "Hear",
            "Index",
            "SetLinkKind",
            "FileByStatus",
            "SetThreads",
            "Hand",
            "WithdrawPostNotices",
            "OpenUnder",
            "RegisterExisting",
            "Kept"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Task",
            "Tasks",
            "Links",
            "Steps",
            "River",
            "Lines",
            "LinkPreviews",
            "Discussable",
            "Label",
            "Involved",
            "NewestSteps",
            "Brief",
            "LinkStamps",
            "Participants",
            "LinkKinds",
            "Hearing",
            "NewestInStatus",
            "Counts",
            "Numbered",
            "KindedLinks",
            "KindedLinksOf",
            "Alone",
            "MayPost",
            "LinkStandings",
            "Link"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Task",
            "Tasks",
            "Links",
            "Steps",
            "Lines",
            "LinkPreviews",
            "Discussable",
            "Label",
            "Brief",
            "LinkStamps",
            "Accounts",
            "LinkKinds",
            "Hearing",
            "Counts",
            "KindedLinks",
            "Alone",
            "MayPost",
            "LinkStandings",
            "Link"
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
            "Opened", "Now", "Status", "Owner", "Title", "Linked", "Unlinked", "Note", "Brief",
            "Happened", "Kind"
        ]
    );
}
