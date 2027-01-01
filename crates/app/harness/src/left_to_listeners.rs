//! What a person asked at a room's top level of an agent whose conversation gave up on its model for good
//! (`failures.rs`). It went to nobody then, so it goes on to the agent that listens there, the one a word that
//! calls nobody goes to (`turn.rs`), which hears beside it why and whether the first had begun. One whose own
//! conversation there stands failed takes nothing over, so a message goes round no circle of agents.
//!
//! The work goes on with the message: the one that gave up owes it no more, reads in its own conversation who
//! has it now, and isn't asked it again once its model answers (`failures::picked_up`).
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, all};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AccountNumber;
use messaging_trait::Message;

use crate::gists::Toolbox;
use crate::owed::Waiting;
use crate::state::{FRAMES, READ_LATER};
use crate::turns::append;
use crate::unheard::{Unheard, hear};
use crate::{
    Body, Envelope, Frame, HarnessNotice, HeardInput, HeardWhy, Said, Stop, ThreadRow, Via,
};

/// What a conversation keeps once all it was asked went on.
const ALL_WENT_ON: &str =
    "all it was asked went on to whoever answers it now, so Retry asks none of it again";

const WAS_BEGUN: &str = "may have done part of it: read what stands in its conversation";

/// A message, named so that it is heard as it then reads, whom it went to and in which conversation, whether
/// that one may have done part of it, who takes it over and why.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Left {
    author: Principal,
    message_id: String,
    room: String,
    by: AccountNumber,
    conversation: u64,
    begun: bool,
    to: AccountNumber,
    why: String,
}

impl Left {
    pub(crate) fn hearer(&self) -> AccountNumber {
        self.to
    }

    pub(crate) fn room(&self) -> &str {
        &self.room
    }

    pub(crate) async fn reach(self, ctx: &Ctx) -> Result<(), Error> {
        let said = crate::messages::said_by(ctx, &self.author, &self.message_id)?;
        let Some(row) = said.filter(|said| !said.deleted) else {
            return Ok(());
        };
        let told = self.told(ctx, row.seq);
        let why = crate::agents::notice_on(ctx, &row, self.by, told);
        let heard = crate::agents::left_to(ctx, &row, &self.author, self.to, why)?;
        let at_once = heard.into_iter().map(|one| crate::agents::settle(ctx, one));
        all(at_once).await.into_iter().collect()
    }

    fn told(&self, ctx: &QueryCtx, seq: u64) -> String {
        let name = crate::agents::bare_name(ctx, &Principal::Account(self.by));
        let (conversation, why) = (self.conversation, &self.why);
        let begun = format!(
            " {name} {WAS_BEGUN} {conversation} since (harness Frames) before you act, so that nothing is done twice."
        );
        let begun = Some(begun).filter(|_| self.begun).unwrap_or_default();
        format!(
            "{}{name}, which can't answer it: {why}. You listen here, so it is yours to answer now, and no longer {name}'s.{begun}",
            went_to(seq)
        )
    }
}

fn went_to(seq: u64) -> String {
    format!("Message {seq} here went to ")
}

/// What the model itself refused to answer goes to no other agent: whoever waits for it is told so.
pub(crate) fn pass_on(ctx: &ExecCtx, gave_up: &mut ThreadRow, why: &str) -> Result<(), Error> {
    if gave_up.closed || crate::refusals::gave_up(why) {
        return Ok(());
    }
    let asked = crate::owed::asked_in_a_room(ctx, gave_up.id)?;
    if asked.is_empty() {
        return Ok(());
    }
    let why = crate::talks::without_sealed(why);
    let why = why.trim_end_matches('.');
    let since = since_it_rested(ctx, gave_up)?;
    let mut something_went_on = false;
    for waiting in asked {
        let begun = may_have_begun(ctx, gave_up, &since, &waiting);
        if let Some(notice) = one(ctx, gave_up, waiting, begun, why)? {
            append(ctx, gave_up, notice)?;
            something_went_on = true;
        }
    }
    if something_went_on && !is_asked_more(ctx, gave_up.id, &since)? {
        let text = ALL_WENT_ON.to_owned();
        append(ctx, gave_up, Body::Notice { text })?;
    }
    Ok(())
}

/// Whether the conversation has nothing left to ask its model, for all it was asked went on.
pub(crate) fn leaves_nothing(body: &Body) -> bool {
    matches!(body, Body::Notice { text } if text == ALL_WENT_ON)
}

/// What the conversation that gave up reads of a message that went on, or none where it stays.
fn one(
    ctx: &ExecCtx,
    gave_up: &ThreadRow,
    asked: Waiting,
    begun: bool,
    why: &str,
) -> Result<Option<Body>, Error> {
    let by = gave_up.agent;
    let author = asked.record.envelope.author.clone();
    let message_id = asked.record.message_id.clone();
    let said = crate::messages::said_by(ctx, &author, &message_id)?;
    let Some(row) = said.filter(|said| !said.deleted) else {
        return Ok(None);
    };
    let Some(to) = crate::posted::who_takes_over(ctx, &row, by, begun)? else {
        return Ok(None);
    };
    crate::owed::never_came(ctx, &[asked])?;
    crate::posted::went_on_to(ctx, &row, by, to)?;
    let left = Left {
        author,
        message_id,
        room: crate::timelines::room(&row),
        by,
        conversation: gave_up.id,
        begun,
        to,
        why: why.to_owned(),
    };
    hear(ctx, Unheard::Left(Box::new(left)))?;
    Ok(Some(went_on(ctx, &row, to)))
}

fn went_on(ctx: &QueryCtx, said: &Message, to: AccountNumber) -> Body {
    let name = crate::agents::bare_name(ctx, &Principal::Account(to));
    let seq = said.seq;
    let told = format!(
        "Message {seq} here went on to {name} while your model gave no answer, and is {name}'s to answer now: do nothing more for it, also where you had begun."
    );
    crate::agents::notice_on(ctx, said, to, told)
}

/// What the conversation was told and did since it last came to rest, newest first, and with it what came while
/// its last turn was being written, which that turn never read.
fn since_it_rested(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Vec<Frame>, Error> {
    let mut toolbox = Toolbox::of_agent(ctx, thread);
    let mut back = FRAMES.back_from(thread.id, thread.frames);
    let mut since = Vec::new();
    let mut has_rested = false;
    while let Some(frame) = back.next(ctx)? {
        if has_rested && frame.seq <= thread.seen {
            break;
        }
        let comes_to_rest = match &frame.body {
            Body::Turn { stop, said, .. } => match stop {
                Stop::Refusal | Stop::MaxTokens => false,
                Stop::Pause | Stop::ToolUse => toolbox.ends(said, *stop),
                Stop::EndTurn | Stop::StopSequence => true,
            },
            body => leaves_nothing(body),
        };
        match comes_to_rest {
            true => has_rested = true,
            false => since.push(frame),
        }
    }
    Ok(since)
}

/// Whether it called a tool since it was told this, or took it over from one that had. What an agent of
/// somebody else's making does in its turn shows on its own computer alone.
fn may_have_begun(ctx: &QueryCtx, thread: &ThreadRow, since: &[Frame], asked: &Waiting) -> bool {
    let calls = |said: &Said| matches!(said, Said::ToolUse { .. });
    let after_it = since
        .iter()
        .take_while(|frame| !crate::owed::asks_for(&frame.body).contains(&asked.id));
    let its_start = went_to(asked.record.seq);
    let says_so = |told: &HeardInput| {
        let Envelope { why, text, .. } = &told.envelope;
        *why == HeardWhy::Notice && text.starts_with(&its_start) && text.contains(WAS_BEGUN)
    };
    let mut shown = after_it.map(|frame| match &frame.body {
        Body::Turn { said, .. } => said.iter().any(calls),
        Body::Heard { items } => items.iter().any(says_so),
        _ => false,
    });
    crate::whole_turns::asks(ctx, thread.id) || shown.any(|begun| begun)
}

/// Whether anything it was told since gives it a turn still: an answer it owes, or what asks for none, such as
/// its own note come due.
fn is_asked_more(ctx: &QueryCtx, thread: u64, since: &[Frame]) -> Result<bool, Error> {
    for frame in since {
        for owed in crate::owed::asks_for(&frame.body) {
            if crate::owed::is_held_by(ctx, thread, owed)? {
                return Ok(true);
            }
        }
        let asks_for_no_answer = match &frame.body {
            body @ Body::Post { .. } => !crate::output_limit::is_notice(ctx, body)?,
            Body::Heard { items } => items
                .iter()
                .any(|told| !matches!(told.via, Via::Owed { .. })),
            Body::Harness {
                notice: HarnessNotice::Unanswered { .. },
            } => false,
            Body::Harness { notice } => !crate::resting::asks_nothing(notice),
            _ => false,
        };
        if asks_for_no_answer && !READ_LATER.has(ctx, &(thread, frame.seq)) {
            return Ok(true);
        }
    }
    Ok(false)
}
