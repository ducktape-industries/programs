//! The `approvals` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod decision;
pub use decision::*;
pub mod examples;
mod guards;
mod requests;
pub use requests::*;

use ::abi::bulk;
use ::abi::open::{Later, Open};
pub use ::program::preview::{LinkAction, LinkOp, LinkStatus, Preview, Tone};
pub use ::program::{AccountNumber, ProgramId};
use awaits_role::AwaitedCall;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use guards::counts;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/approvals";

pub const OBJECT: &str = "approval";

pub const APPROVE: &str = "Approve";

pub const DECLINE: &str = "Decline";

/// Approves this one and has whatever else its asker asks of the signer go through unasked from then on.
/// What it sends first is identity's `AgreeAheadTo`, which names that asker.
pub const ALWAYS_APPROVE: &str = "Always approve";

pub const WITHDRAW: &str = "Withdraw";

/// The words `LinkStatus` says of a request that takes no more answers.
pub mod ended {
    pub const APPROVED: &str = "Approved";
    pub const DECLINED: &str = "Declined";
    /// What older code says of a vote that passed, which reads as `APPROVED` now.
    pub const PASSED: &str = "Passed";
    pub const REFUSED: &str = "Refused";
    pub const ANSWERED: &str = "Answered";
    pub const WITHDRAWN: &str = "Withdrawn";
    /// Done without its signer being asked, as they agreed ahead (identity's `AgreeAhead`).
    pub const DONE: &str = "Done";
}

/// One op of a program, as a request of several ops holds each of them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgramOp {
    pub program: ProgramId,
    pub payload: Vec<u8>,
}

/// What a request suggests its signers send.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Target {
    /// One op of a program, which a signer sends themself.
    Op {
        program: ProgramId,
        payload: Vec<u8>,
    },
    /// An op of the program bound to a role, through the validators' vote: each signer casts their own vote. `op` is that program's op as it stands, never a Vote around it.
    Vote { role: String, op: Vec<u8> },
    /// Two ops of the program that asked, which a signer sends one of and that program settles.
    Choice {
        program: ProgramId,
        key: String,
        approve: Vec<u8>,
        decline: Vec<u8>,
    },
    /// Several ops of any programs, which a signer sends themself as one: run in order, kept all or none.
    Ops(Vec<ProgramOp>),
}

/// Several ops as the one op of the kernel's `$bulk` that runs them in order, kept all or none.
pub fn as_one(ops: impl IntoIterator<Item = ProgramOp>) -> (ProgramId, Vec<u8>) {
    let steps = ops.into_iter().map(|op| bulk::Step {
        target: op.program,
        payload: op.payload,
        fills: Vec::new(),
    });
    let bulk = bulk::Bulk {
        steps: steps.collect(),
    };
    (bulk::PROGRAM.to_owned(), ::abi::encode(&bulk))
}

/// A request's why as its reader meets it, a line at a time.
pub fn lines(why: &str) -> impl Iterator<Item = &str> {
    why.lines().map(str::trim).filter(|line| !line.is_empty())
}

/// The first line of a request's why, which names the request wherever one line of it is shown.
pub fn headline(why: &str) -> &str {
    lines(why).next().unwrap_or_default()
}

/// Whether a request still takes answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// It takes answers.
    Open,
    /// Its answers are in: the first for an op, every signer's for a vote.
    Closed,
    /// Its asker took it back.
    Withdrawn,
    /// The vote it asked for passed, whoever cast it, and the role's program applied its op or
    /// refused it with this reason.
    Decided { refused: Option<String> },
}

/// One signer's answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answered {
    /// Retired: approvals once sent the op itself and waited on its answer.
    Sent,
    /// The signer agreed ahead to whatever the asker asks (identity's `AgreeAhead`), so nobody asked them:
    /// it was done as them, and applied at this height.
    Applied { height: u64 },
    /// As `Applied`, but it was refused, for this reason, and nothing was done.
    Failed { why: String },
    /// Declined.
    Declined,
    /// The signer says they ran the op: approvals does not see it, so the asker checks their frame.
    Ran,
    /// The program that asked a choice says the signer's approve op applied.
    Approved,
}

/// A signer's request handed to those whose signature its op needs, who are asked in their place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PassedOn {
    pub by: AccountNumber,
    pub height: u64,
    pub to: Vec<AccountNumber>,
}

/// What a thing an op names was called as a signer read it, by the program that keeps the thing and
/// the thing's path in it, as its duck:// link has them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Called {
    pub program: ProgramId,
    pub path: Vec<String>,
    pub name: String,
}

/// One signer's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answer<A = Answered> {
    pub by: AccountNumber,
    pub height: u64,
    pub answered: A,
}

/// A request: who suggested whom run what and why, and how it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approval<T = Target, A = Answered> {
    pub n: u64,
    pub asker: AccountNumber,
    pub target: T,
    pub why: String,
    pub signers: Vec<AccountNumber>,
    pub height: u64,
    pub state: State,
    pub answers: Vec<Answer<A>>,
}

/// One account's own answer beside the request it answered, without the request's op.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AnsweredRequest<A = Answered> {
    pub n: u64,
    pub asker: AccountNumber,
    pub why: String,
    pub height: u64,
    pub answered: A,
}

/// What a list draws of a request beside its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Suggestion {
    pub n: u64,
    pub target: Subject,
    pub from: Option<String>,
    pub moved: Option<Moved>,
    /// What the first signer to say so read the things its ops name as.
    pub called: Later<Vec<Called>>,
    /// Who was asked first and handed it on, in that order.
    pub passed_on: Later<Vec<PassedOn>>,
}

/// The block a request last moved in, and that block's time in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Moved {
    pub height: u64,
    pub time: u64,
}

/// An open request as a list says it, without its op: `Numbered` reads that.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenRequest {
    pub n: u64,
    pub asker: AccountNumber,
    pub why: String,
    pub height: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Ask a person to decide with ask_decision: the question, both outcomes, your recommendation and the original post. It runs no op. Guide: ## Ask a person to decide. Or ask them to do what only their signature can do: a person's own name, file or key, a change under a name somebody else holds, the validators' vote. Never write an op out for a person to send. Ask here with AskFrom: they read what changes and why, open what it came from with one press, approve with one tap in their app, and you hear how it ended. Ops that belong together go in one request, approved once and kept all or none. It gives nobody a right: each op runs as the one who approves it, or at once as whoever agreed ahead to whatever that asker asks of them (identity's guide, ## Have nobody ask me). A program asks a yes or no on something of its own here too. The guide has how a request is written, ## Ask somebody to sign, and ## What only an owner of the network can sign."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "From a program, for a person's yes or no on something of its own: target is {choice: {program, key, approve, decline}}, as program itself, for two of its own ops, of which a signer sends one and the program settles it; one open choice per key. why says what is asked. For ops and votes use AskFrom; for decisions use AskDecision. Returns the request's number. Ends when a signer has answered it or the program settled or withdrew it.", returns = u64, example = crate::examples::ask)]
    Ask {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Say no to request n, which ends it; for a vote it is your answer alone. A signer who has not answered, while it is open. Where the op was fine but the signature it needs is somebody else's, PassOn hands it to them instead. One you declined already stays as it is. Refused once the request is over, saying who ended it and how, and for a program's choice, which that program settles.", example = crate::examples::decline)]
    Decline { n: u64 } = 2,
    #[tool_op(ends = at_once, description = "Take back request n while it is open: its asker alone. Do it as soon as what it asked is wrong or no longer needed, and ask the right one anew, since an op in a request never changes. Refused once it was answered or its vote passed, saying who answered and how, and while it is being done as a signer who agreed to it ahead. One taken back already stays as it is.", example = crate::examples::withdraw)]
    Withdraw { n: u64 },
    #[tool_op(ends = at_once, description = "Record that you ran request n's op and it applied. It sends nothing and is no yes by itself: the app's Approve sends the op and this as one, and the guide's ## Answer a request without the app has the steps by hand. Recorded without the op, it tells the asker of a change nobody made. A signer who has not answered, while the request is open, or decided by a vote. Refused once another signer answered it or its asker took it back: sent as one with the op, that refusal undoes the op, so two signers never run it twice. Refused for a program's choice.", example = crate::examples::ran)]
    Ran { n: u64 },
    #[tool_op(ends = at_once, description = "From the program that asked choice key, in the frame where a signer's own approve or decline op applied to it: record by's answer, which closes the request. Refused from any other sender, and for a by who is no signer still to answer. A key with no open choice is settled already and changes nothing.", example = crate::examples::settle)]
    Settle {
        key: String,
        by: AccountNumber,
        approved: bool,
    } = 6,
    #[tool_op(ends = at_once, description = "From the program that asked choice key: take it back while it is open, as Withdraw does for an asker. A key with no open choice is taken back already and changes nothing.", example = crate::examples::withdraw_choice)]
    WithdrawChoice { key: String },
    #[tool_op(ends = at_once, description = "From an earlier build of the program that fills the validators role, which announces it now, once a vote passed and its op was answered: every open request for that vote closes as decided, and its asker hears whether the op applied or why it was refused. It closes a page of requests and books itself for the rest in the next block.", example = crate::examples::decided)]
    Decided {
        role: String,
        op: Vec<u8>,
        refused: Option<String>,
    },
    #[tool_op(
        ends = at_once,
        description = "For approvals itself after an upgrade: the next page of moving older rows. Nobody has to send it."
    )]
    CarryOn,
    #[tool_op(ends = later, description = "Ask people to sign one op, or several as one. Send the op yourself first: its refusal names whose signature it needs, and harness writes this very request out with it, ready to send. target is {op: {program, payload}}; or {ops: [{program, payload}, ..]}, run in order and kept all or none; or {vote: {role, op}} for an op of the program that fills role, through the validators' vote, with the people who manage the validators' accounts as signers. In network_call write payload, and a vote's op, as the op's JSON; elsewhere it is the op's bytes in hex. An op that waits on another program's answer (an egress request, a compute run) is asked alone: among several it makes the whole refused as it is approved. What the validators decide of their own (a member, the door, the web app, a limit) is an op of valset, whose guide says how it is asked. why is all a signer knows of your work. In their language, in plain words with no numbers of things and no markdown: the first line says what changes once they approve and heads the request everywhere; the lines under it say why it is needed, what happens if they don't approve, and how it can be undone. from is the duck:// link of the message that asked for it, else of the task or page it came from. Any account asks. Refused where an op does not read as one of its program, for a from that links nothing, for a signer nobody signs for, for a vote's signer who casts none, and for an op of approvals. Whether the program takes the op is judged only as it is approved. Returns the request's number n: give the signer its link, duck://<network>/@ducktape-industries/approvals/<n>. Ends when the request is over, and says how; Approval says how it stands. Approving sends the op as the signer, so nobody sends it again. A signer who agreed ahead to whatever you ask is not asked: it is done as them at once, you hear that it is or why it was refused, and only what wants their own key waits for them as any other request does. Sent by the asker itself, never as somebody else.", returns = u64, example = crate::examples::ask_from)]
    AskFrom {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
        from: String,
    },
    #[tool_op(ends = at_once, description = "From an earlier build of the program that fills the validators role, which announces it now, of a vote that did not end as Decided says. goes_on: its op applied and its work goes on, so every open request for that vote closes as decided and its asker's call ends as that work does. dropped, with why: the vote can no longer pass, so each request every signer had answered ends there. It takes a page of requests and books itself for the rest in the next block.", example = crate::examples::voted)]
    Voted {
        role: String,
        op: Vec<u8>,
        came: VoteCame,
    },
    #[tool_op(ends = at_once, description = "Hand request n on to those whose signature its op needs, once your own approving was refused for want of it: that refusal names them. They are asked in your place, by the same request with its op and why. A signer who has not answered, while it is open. Refused for a vote, which each signer casts themselves, for a program's choice, and for a to that names nobody, yourself, an account nobody signs for or somebody who handed it on before you.", example = crate::examples::pass_on)]
    PassOn { n: u64, to: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "As Ran, and keeps what each thing the op names was called as you read it, since an op may rename the very thing it names. called holds, for each, its program, its path as its duck:// link has it (an account's is identity and its number), and its name. The first signer's are kept, and none that comes after a vote's op applied.", example = crate::examples::ran_as)]
    RanAs { n: u64, called: Vec<Called> },
    #[tool_op(ends = later, description = "Ask somebody to decide, not to sign. Any account as itself. asks is the whole question on one line. from must link the exact original post on this network, not just the task or room. decision.about links the work, such as the task itself; without work use the post. Give a point for each independent choice, with its own asks if several. Say what happens today, what each button says and does, any cost, what cannot be undone and why or how to undo it, and what you recommend and why. Empty words are refused. One open decision per work and person: its asker alone can replace it with instead_of, keeping everyone still waiting, or ask again after an answer in words. Returns its number. Link it where you are talking; a task awaits that link without naming a person. The first answer ends it for everyone and comes back here, even through a replacement. Read Request for the answer. A reply where it began or on the work can also end it: act only on a clear yes. Guide: ## Ask a person to decide.", returns = u64, example = crate::examples::ask_decision)]
    AskDecision {
        asks: String,
        decision: Decision,
        signers: Vec<AccountNumber>,
        from: String,
    },
    #[tool_op(ends = at_once, description = "Give your own answer to decision n while it waits on you. points.yes lists the points you agree to, counting from zero; the others are no. Or give words in text (public), or clear it without an answer. All three end it for everyone. No other op runs. Refused if answered, withdrawn, replaced, or not put to you. Read Request before answering.", example = crate::examples::answer_decision)]
    AnswerDecision { n: u64, answer: DecisionAnswer },
    #[tool_op(ends = at_once, description = "As the asker, record an answer given elsewhere or to one of several decisions from a thread. Give the exact message link at. Refused unless its author was asked, the message follows the question and it is still open. Ends it as answered in words, not as a yes. Read Request for the link.", example = crate::examples::answered_at)]
    AnsweredAt { n: u64, at: String },
    #[tool_op(ends = at_once, description = "For approvals itself: tell waiters on a replaced decision how its successor ended, and go on to the one before it.")]
    TellEarlier { n: u64 },
}

/// What came of a vote that is not decided by its op's answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum VoteCame {
    /// It passed, and the op it sent as this call goes on.
    GoesOn(AwaitedCall),
    /// The motion is gone with no vote passed; `after` is the last request told so.
    Dropped { why: String, after: Option<Vec<u8>> },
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
    #[ask(Reply::Approval(Option<Approval>))]
    #[tool_query(description = "One signature request (not a decision; Request reads either): who asked, its op or ops, why, its signers, how it stands and every answer; null for none. An op is its bytes in hex: network_encode with the program and that payload reads it, and what it says, not the why, is what a signer agrees to.", example = crate::examples::approval)]
    Approval { n: u64 },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[tool_query(description = "The open signature requests a signer has not answered, oldest first, each whole with its op's bytes. WaitingFor lists them without.", example = crate::examples::waiting)]
    Waiting {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[tool_query(description = "The signature requests an account asked, oldest first, whatever became of them, a page at a time: where to look for what you still wait on.", example = crate::examples::asked)]
    Asked {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text labels of request links (each path [n]), and of the two buttons of a decision with one point ([n, \"yes\"] or [n, \"no\"]: the words on that button), a page at a time; null for any other path. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkPreview(Option<Preview>))]
    #[tool_query(description = "A preview of the link to request [n]: its why's first line as title, who asked it and how it stands as caption, and its op as the body a reader describes by the target program's schema, or for several ops how many and of which programs; null for none.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[tool_query(description = "What reader may do from the link to request [n] now: for a signer who has not answered an open request, Approve (its op sent to its program, then ran here; several ops and that ran as one op of $bulk, kept all or none) and Decline, or for a choice Approve and Decline each sending one of its program's two ops; after them Always approve, where an agent of the signer's or of the network's owners asks what a yes given ahead would answer: identity's AgreeAheadTo with that agent, then what Approve sends; on one reversible decision point the two answers, never a signature; Withdraw for its asker while open; none otherwise.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    },
    #[ask(Reply::LinkStatus(Option<LinkStatus>))]
    #[tool_query(description = "How the request a link names [n] stands once answered: Approved (good) or Declined (danger) for a request for ops or a choice, Done (good) or Refused (danger) for one done as a signer who agreed to it ahead, Passed (good) for a vote that passed and whose op applied, Refused (danger) for one whose op was refused, Answered (quiet) for a vote every signer answered that has not passed, Withdrawn (quiet); for a decision Yes, No, how many yes, Answered or Cleared; null while it is open or for none.", example = crate::examples::link_status)]
    LinkStatus { path: Vec<String> },
    #[ask(Reply::History(PageResponse<AnsweredRequest>))]
    #[tool_query(description = "The answers to signature requests an account gave (Answers also includes decisions), newest first, a page at a time: each with its request's number, asker and why, and the block and kind of the account's own answer, whatever became of the request since. Among them, as applied or failed with the reason, is what was done as the account with nobody asked, since it agreed ahead to what that asker asks (identity's AgreeAhead).", example = crate::examples::history)]
    History {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the requests links name (each path [n]) stand now, a page at a time: waiting on the signers still to answer, under way while it is done as one who agreed to it ahead, or over in LinkStatus's word, and the time (ms) it was asked, last answered or withdrawn, whichever came last; null for a path that names none, or a request that has not moved since approvals keeps that time.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a request to answer, or its answer to who asked: whose it is, why, and its link); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::Requests(PageRows<OpenRequest>))]
    #[tool_query(description = "What waits for somebody's signature or decision: the open requests they have not answered, oldest first a page at a time, each one's number, asker, why and block. Its target is in Request. Not all that waits for them: a task that asks them something is in task's awaited_by, and code they are asked to review in forge's review_requests.", example = crate::examples::waiting_for)]
    WaitingFor {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkOrigins(::store::labels::Labels))]
    #[tool_query(description = "What the requests links name (each path [n]) came from, a page at a time: the duck:// link of the message, task or page each was asked from; null for a path that names no request, or one asked with no from, as a program's own choice and every request before approvals kept it. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_origins)]
    LinkOrigins(::store::labels::LinkPreviews),
    #[ask(Reply::Suggestions(PageRows<Open<Suggestion>>))]
    #[tool_query(description = "What each request of the numbers given suggests, in their order, a page at a time: its op or ops, the duck:// link it came from (null for one asked with none), what its first signer read the things those ops name as (called, empty where none said), who was asked and handed it on to someone else (passed_on), and the block it last moved in with that block's time in ms (null for one taken back or decided, whose block no answer says, and one that has not moved since approvals keeps that time). A number with no request is left out. What a reader asks once for the requests waiting_for and history list, whose ops never change.", example = crate::examples::numbered)]
    Numbered {
        requests: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "What stands now, for whoever reads it, at what a reader's links name, a page at a time: with an empty path, the requests that wait on the reader, as the few words that fit beside this program's name, whether a person's hand is wanted (due), something goes on (works) or neither (rests), and the accounts the words count; null for every other path and when there is nothing to say. An omitted limit returns one reference.", example = crate::examples::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::Choice(Option<u64>))]
    #[tool_query(description = "The number of the open request in which program asks its choice key, the key it gave the choice as it asked: what links a reader from the thing being decided to the request itself. Null for a key it asked nothing under, and once that request is settled or withdrawn.", example = crate::examples::choice)]
    Choice { program: ProgramId, key: String },
    #[ask(Reply::Panels(Vec<Open<notifier_trait::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for: the open requests the account has not answered, newest first, as a phone's home screen shows them, each linking the request, whose op a signer reads before they send it. No panel while there are none.", example = crate::examples::panels)]
    Panels(notifier_trait::PanelsFor),
    #[ask(Reply::Asks(Vec<Open<notifier_trait::PanelRow>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for among what waits on it in every program (its Asks): the open requests the account has not answered, newest first, each with who asks and since when, the first line of why it is asked as its title and the rest of it under that, linking the request, whose op a signer reads before they send it, and with the press that declines it, but for a choice. A decision gives its question, work title and explanation, Clear and, for one reversible point, the recommended answer. Waiting lists the same requests.", example = crate::examples::asks)]
    Asks(notifier_trait::PanelsFor),
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each request of paths (each path [n]), a page at a time: comes while the request is open, came with how it stands once nobody is waited on for it any more, and null for a path that names no request. It is what a task's wait on a request asks.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
    #[ask(Reply::Context(DecisionContext))]
    #[tool_query(description = "The live title of the work a decision belongs to and the number of the decision asked in its place or after its answer in words. Each null where there is none. Read the new Request before answering.", example = crate::examples::decision_context)]
    DecisionContext { n: u64 },
    #[ask(Reply::Request(Option<Open<Request>>))]
    #[tool_query(description = "One decision or signature request by number: who asked whom, the words they answered, how it stands and each answer. Read DecisionContext for the work and any replacement. A reply in words is not a yes: read the words at the link.", example = crate::examples::request)]
    Request { n: u64 },
    #[ask(Reply::Answers(PageRows<Open<PastAnswer>>))]
    #[tool_query(description = "Each decision or signature the account answered, newest answer first, a page at a time. Request reads the whole question.", example = crate::examples::answers)]
    Answers {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::SentBy(PageRows<Open<Request>>))]
    #[tool_query(description = "The decisions and signatures an account asked for, oldest first, and how each stands, a page at a time.", example = crate::examples::sent_by)]
    SentBy {
        by: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Approval(Option<Approval>),
    Approvals(PageResponse<Approval>),
    LinkPreviews(::store::labels::Labels),
    LinkPreview(Option<Preview>),
    LinkActions(Vec<LinkAction>),
    LinkStatus(Option<LinkStatus>),
    History(PageResponse<AnsweredRequest>),
    LinkStandings(::store::standings::Standings),
    Words(Option<Box<notifier_trait::Words>>),
    Requests(PageRows<OpenRequest>),
    LinkOrigins(::store::labels::Labels),
    Suggestions(PageRows<Open<Suggestion>>),
    LinkGlances(::store::glance::Glances),
    Choice(Option<u64>),
    Panels(Vec<Open<notifier_trait::Panel>>),
    Asks(Vec<Open<notifier_trait::PanelRow>>),
    LinkEnds(::store::ends::Endings),
    Context(DecisionContext),
    Request(Option<Open<Request>>),
    Answers(PageRows<Open<PastAnswer>>),
    SentBy(PageRows<Open<Request>>),
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("approvals");
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
