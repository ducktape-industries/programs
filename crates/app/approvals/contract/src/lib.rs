//! The `approvals` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod examples;

use ::abi::bulk;
use ::abi::open::{Later, Open};
pub use ::program::preview::{LinkAction, LinkOp, LinkStatus, Preview, Tone};
pub use ::program::{AccountNumber, ProgramId};
use awaits_contract::AwaitedCall;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/approvals";

pub const OBJECT: &str = "approval";

pub const APPROVE: &str = "Approve";

pub const DECLINE: &str = "Decline";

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

impl Target {
    /// The program a signer sends to, and the op's bytes, for a request asked in block `asked_at`,
    /// whose asker knew the network as the block before left it.
    pub fn sent<E>(
        &self,
        asked_at: u64,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<(ProgramId, Vec<u8>), E> {
        match self {
            Target::Op { program, payload } => Ok((program.clone(), payload.clone())),
            Target::Choice {
                program, approve, ..
            } => Ok((program.clone(), approve.clone())),
            Target::Ops(ops) => Ok(as_one(ops.iter().cloned())),
            Target::Vote { role, op } => {
                let vote = valset_contract::Op::VoteSince {
                    motion: valset_contract::Motion::Role {
                        role: role.clone(),
                        op: op.clone(),
                    },
                    since: asked_at.saturating_sub(1),
                };
                Ok((validators()?, ::abi::encode(&vote)))
            }
        }
    }

    /// Whether a signer may hand the request to someone else: each casts their own vote, and who
    /// answers a choice is its program's to say.
    pub fn may_be_passed_on(&self) -> bool {
        match self {
            Target::Op { .. } | Target::Ops(_) => true,
            Target::Vote { .. } | Target::Choice { .. } => false,
        }
    }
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
    /// Retired: approvals once saw the op it sent apply, at this height.
    Applied { height: u64 },
    /// Retired: the op approvals once sent was refused, for this reason.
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
pub struct Answer {
    pub by: AccountNumber,
    pub height: u64,
    pub answered: Answered,
}

/// A request: who suggested whom run what and why, and how it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approval {
    pub n: u64,
    pub asker: AccountNumber,
    pub target: Target,
    pub why: String,
    pub signers: Vec<AccountNumber>,
    pub height: u64,
    pub state: State,
    pub answers: Vec<Answer>,
}

/// One account's own answer beside the request it answered, without the request's op.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AnsweredRequest {
    pub n: u64,
    pub asker: AccountNumber,
    pub why: String,
    pub height: u64,
    pub answered: Answered,
}

/// What a list draws of a request beside its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Suggestion {
    pub n: u64,
    pub target: Target,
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
    "How you get a person to do what only their signature can do. When an op needs an account you don't act as (a person's own file, key or name, a deploy under a name someone else holds, a validators' vote), ask it here with ask_from: the signer reads what it changes and why, opens what it came from with one press, sees the exact op in their app and approves it with one tap, and you hear ran or declined. Post the request's link in a message that mentions them. Several ops that belong together go in one request, approved once and kept all or none, so never ask the same person many requests in a row where one says it. Approval requests: an account suggests one exact op, or several run as one, kept as they were asked, for named people to run themselves; a signer runs it from the link and records it with ran, or declines it, and each request keeps every answer. A program asks a choice for a person's yes or no on something of its own: two of its own ops, of which the person sends one, and it settles the request as that op applies. approvals sends no op. Its links are duck://<network>/@ducktape-industries/approvals/<n>."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "From a program, for a person's yes or no on something of its own: target is {choice: {program, key, approve, decline}}, as program itself, for two of its own ops, of which a signer sends one and the program settles it; one open choice per key. why says what is asked. Refused for any other target: ask_from asks those, with what they came from. Returns the request's number. Ends when a signer has answered it or the program that asked settled or withdrew it.", returns = u64, example = crate::examples::ask)]
    Ask {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Decline request n: only a signer who has not answered, while it is open. It closes a request for an op or several. One declined already stays as it is, with no error and nobody told again. Refused once it was approved, passed or was taken back, saying who did that and at which block. Refused for a choice, which its program settles.", example = crate::examples::decline)]
    Decline { n: u64 } = 2,
    #[tool_op(ends = at_once, description = "Take back request n while it is open: its asker only. Answers already given stay. One taken back already stays as it is, with no error. Refused once it was answered or its vote passed, saying who answered and how.", example = crate::examples::withdraw)]
    Withdraw { n: u64 },
    #[tool_op(ends = at_once, description = "Record that you ran request n's op and it applied. This sends nothing and is no yes by itself: read the op first (Approval has its bytes, which network_encode reads with payload), send it yourself as the request has it, and only once it applied record it here, else the asker is told of a change nobody made. Only a signer who has not answered, while it is open. Refused once another signer answered it or its asker took it back, saying who and how: sent as one with the op, that refusal undoes the op, so two signers never run it twice. Refused for a choice, which its program settles. approvals does not see the op itself, so the asker checks the signer's frame. The first answer closes a request for an op or several; a vote closes once every signer answered or it passes, and one it passed by still takes its signers' ran.", example = crate::examples::ran)]
    Ran { n: u64 },
    #[tool_op(ends = at_once, description = "From the program that asked choice key, in the frame where a signer's own approve or decline op applied to it: record by's answer (approved, or declined), which closes the request. Refused from any other sender, or for a by who is no signer still to answer it. A key with no open choice is already settled: nothing is written and it answers Ok.", example = crate::examples::settle)]
    Settle {
        key: String,
        by: AccountNumber,
        approved: bool,
    } = 6,
    #[tool_op(ends = at_once, description = "From the program that asked choice key: take it back while it is open, as withdraw does for an asker. Refused from any sender but a program. A key with no open choice is already taken back: nothing is written and it answers Ok.", example = crate::examples::withdraw_choice)]
    WithdrawChoice { key: String },
    #[tool_op(ends = at_once, description = "From the program that fills the validators role, once a vote passed and the role's program answered its op: every open request for that vote closes as decided, and its asker hears whether the op applied or why it was refused. Refused from any other sender. It closes a page of requests and books itself for the rest in the next block.", example = crate::examples::decided)]
    Decided {
        role: String,
        op: Vec<u8>,
        refused: Option<String>,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what approvals' rows from earlier builds need. An upgrade starts it and approvals books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
    CarryOn,
    #[tool_op(ends = later, description = "Use it whenever an op needs someone else's signature, instead of asking them to send it by hand. Suggest one op, or several as one, for signers to run themselves: target is {op: {program, payload}} for an op of a program, {ops: [{program, payload}, ..]} for several ops of any programs that a signer approves once, run in order and kept all or none (each is an op a signer sends and that finishes in its own block: one that waits on another program's answer, such as an egress request or a compute run, makes the whole refused when it is sent, so ask it alone), or {vote: {role, op}} for an op of the program that fills role (programs Roles names it) through the validators' vote, each signer casting their own: its signers are the people who manage the validators' node accounts, never the node accounts themselves, and one who casts no vote is refused, naming who does. What the validators decide of their own (a member, the door, the web app, a limit) is no role's op: ask it as an op of valset, whose Vote it is. payload, and a vote's op, is the op itself: through harness's network_call write it there as JSON, as you would send it, and harness packs it into the bytes its program reads; elsewhere give those bytes in hex, which ducktape encode writes on the command line. One that does not read as an op of that program is refused, saying what did not read. why is all a signer knows of your work, so write it for someone who has seen none of it, in their language, in plain words with no ids and no markdown, since it is shown as it stands: its first line, the request's headline everywhere, says what changes once they approve; the lines under it say why it is needed, what happens if they don't approve, and whether it can be undone and how. from is the duck:// link of the message, task or page this came from, the person's own message where someone asked for it: it stands on the request and one press opens it. Any account; refused for a from that is no duck:// link to something in a program, for an op of approvals itself, for ops naming none, for a role no program fills or a program that does not run, for no signers, for a signer nobody signs for, or for a vote's signer who casts none. signers are those the op needs: send it yourself first and ask whom its refusal names, since a request to anyone else ends in the same refusal when they approve. Returns the request's number. Ends when the request is over, and says how: what the signers did, how the vote it was for came out, or that it was withdrawn. A signer's yes sends the op, as the signer: nobody sends it again.", returns = u64, example = crate::examples::ask_from)]
    AskFrom {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
        from: String,
    },
    #[tool_op(ends = at_once, description = "From the program that fills the validators role, of a vote whose end is not Decided: its op applied and goes on (goes_on, the call it was sent as), so every open request for that vote closes as decided and its asker's call ends as that one does; or the motion is gone with no vote passed (dropped, with why), so each request every signer had already answered ends there. Refused from any other sender. It takes a page of requests and books itself for the rest in the next block.", example = crate::examples::voted)]
    Voted {
        role: String,
        op: Vec<u8>,
        came: VoteCame,
    },
    #[tool_op(ends = at_once, description = "Hand request n on to those whose signature its op needs, once yours was refused for want of it: the refusal names them. They are asked in your place, by the same request with its op and why, which stays open and waits for you no more. Only a signer who has not answered, while it is open. Refused for a vote, which each signer casts themselves, and for a choice, whose program says who answers; for naming nobody, yourself, someone who handed it on before you, or an account nobody signs for.", example = crate::examples::pass_on)]
    PassOn { n: u64, to: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "As ran, and keeps what each thing the op names was called as you read it: an op may rename the very thing it names, and whoever reads the request later would meet the new name alone. called holds, for each, its program, its path as its duck:// link has it (an account's is identity and its number), and its name. The first signer's are kept, and none that comes after the op applied.", example = crate::examples::ran_as)]
    RanAs { n: u64, called: Vec<Called> },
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
    #[tool_query(description = "One request: its asker, target op or ops, why, signers, state and every answer; null for none. An op is its bytes, in hex: network_encode with the program and that payload reads it, and what it says, not the why, is what a signer agrees to.", example = crate::examples::approval)]
    Approval { n: u64 },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[tool_query(description = "A page of the open requests a signer has not answered, oldest first, each whole with its op's bytes; waiting_for lists them without.", example = crate::examples::waiting)]
    Waiting {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[tool_query(description = "A page of the requests an account asked, oldest first, whatever their state.", example = crate::examples::asked)]
    Asked {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Plain-text labels of request links (each path [n]), a page at a time; null for a path that names no request. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkPreview(Option<Preview>))]
    #[tool_query(description = "A preview of the link to request [n]: its why's first line as title, who asked it and how it stands as caption, and its op as the body a reader describes by the target program's schema, or for several ops how many and of which programs; null for none.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[tool_query(description = "What reader may do from the link to request [n] now: for a signer who has not answered an open request, Approve (its op sent to its program, then ran here; several ops and that ran as one op of $bulk, kept all or none) and Decline, or for a choice Approve and Decline each sending one of its program's two ops; Withdraw for its asker while open; none otherwise.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    },
    #[ask(Reply::LinkStatus(Option<LinkStatus>))]
    #[tool_query(description = "How the request a link names [n] stands once answered: Approved (good) or Declined (danger) for a request for ops or a choice, Passed (good) for a vote that passed and whose op applied, Refused (danger) for one whose op was refused, Answered (quiet) for a vote every signer answered that has not passed, Withdrawn (quiet); null while it is open or for none.", example = crate::examples::link_status)]
    LinkStatus { path: Vec<String> },
    #[ask(Reply::History(PageResponse<AnsweredRequest>))]
    #[tool_query(description = "A page of the answers an account gave, newest first by the block of the answer and then by the greater request number: each with its request's number, asker and why, and the block and kind of that account's own answer. It says what the account recorded, whatever became of the request since; approval reads the request itself, with its op, state and every answer.", example = crate::examples::history)]
    History {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How the requests links name (each path [n]) stand now, a page at a time: waiting on the signers still to answer, or over in LinkStatus's word, and the time (ms) it was asked, last answered or withdrawn, whichever came last; null for a path that names none, or a request that has not moved since approvals keeps that time.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings),
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a request to answer, or its answer to who asked: whose it is, why, and its link); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
    #[ask(Reply::Requests(PageRows<OpenRequest>))]
    #[tool_query(description = "A page of the open requests a signer has not answered, oldest first: each one's number, asker, why and block. It carries no op, which numbered reads for many requests and approval for one.", example = crate::examples::waiting_for)]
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
    #[ask(Reply::Panels(Vec<Open<notifications_contract::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for: the open requests the account has not answered, newest first, as a phone's home screen shows them, each linking the request, whose op a signer reads before they send it. No panel while there are none.", example = crate::examples::panels)]
    Panels(notifications_contract::PanelsFor),
    #[ask(Reply::Asks(Vec<Open<notifications_contract::PanelRow>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to the account it is for among what waits on it in every program (its Asks): the open requests the account has not answered, newest first, each with who asks and since when, the first line of why it is asked as its title and the rest of it under that, linking the request, whose op a signer reads before they send it, and with the press that declines it, but for a choice. Waiting lists the same requests.", example = crate::examples::asks)]
    Asks(notifications_contract::PanelsFor),
    #[ask(Reply::LinkEnds(::store::ends::Endings))]
    #[tool_query(description = "What ends a wait at each request of paths (each path [n]), a page at a time: comes while the request is open, came with how it stands once nobody is waited on for it any more, and null for a path that names no request. It is what a task's wait on a request asks.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds),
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
    Words(Option<Box<notifications_contract::Words>>),
    Requests(PageRows<OpenRequest>),
    LinkOrigins(::store::labels::Labels),
    Suggestions(PageRows<Open<Suggestion>>),
    LinkGlances(::store::glance::Glances),
    Choice(Option<u64>),
    Panels(Vec<Open<notifications_contract::Panel>>),
    Asks(Vec<Open<notifications_contract::PanelRow>>),
    LinkEnds(::store::ends::Endings),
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
