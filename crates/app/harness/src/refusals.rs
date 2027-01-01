//! A turn the model refused (stop reason `refusal`) is not kept and is asked once more. Refused again, its conversation
//! compacts and the same input is asked once from there; refused there too, or with nothing to compact, the input is given up:
//! the model is sent a note in its place from then on (`leave_out`), and the conversation keeps it for the people who read there.
//! What is heard in between is no part of that input: it waits, and is asked once the refused one is over (`holds_what_comes`).
//! Whoever waits for its answer hears there that the conversation was shortened, or that none is coming; where no answer is
//! owed at all, the place the conversation lives in does.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::message::Status;
use messaging_trait::{Address, Notice};
use store::{LISTED, Map, Set};

use crate::gists::Toolbox;
use crate::owed::Waiting;
use crate::own_runs::{self, OwnRun};
use crate::state::{ACTIVITY_ORIGINS, FRAMES};
use crate::turns::{append, give_up, unseal, withheld};
use crate::{Body, Frame, HarnessNotice, HeardInput, Place, Said, Stop, ThreadRow, Via, wire};

pub(crate) const REFUSED_ONCE: Set<u64> = Set::new("refused-once/");
pub(crate) const STOP_DETAILS: Map<u64, String> = Map::new("stop-details/");
pub(crate) const FRESH_STARTS: Map<u64, FreshStart> = Map::new("fresh-start/");
/// The frames the model refused for good, each by its conversation.
pub(crate) const REFUSED: Set<(u64, u64)> = Set::new("refused-for-good/");

/// The one fresh start a conversation gets for an input the model refused twice in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize, BorshSchema)]
pub(crate) enum FreshStart {
    /// It compacts before the input is asked again.
    Due,
    /// It compacted, and the input is asked from there.
    Compacted,
}

pub(crate) const SHORTENED: &str = "the model would not answer here, so this conversation is being shortened and the last message is asked once more from there";
// `leave_out` finds what to leave out by this notice, and every network keeps frames that hold it word for word
pub(crate) const NOT_ANSWERED: &str = "the model would not answer the last message, so no answer to it is coming; the next message is answered as usual";
pub(crate) const LEFT_OUT: &str = "left out of your context: the model refused to answer with it there, and whoever waited for an answer was told that none is coming";
pub(crate) const KEPT_FROM_AGENTS: &str = "not shown to an agent: the model refused to answer with it there, and would refuse whoever reads it here as well. A person reads it whole";

pub(crate) struct Told {
    lives_in: Option<Place>,
    status: Status,
    detail: &'static str,
    /// The answers owed for what the model refused, by their records.
    owed: Vec<u64>,
}

impl Told {
    fn of(owed: Vec<u64>, no_answer_comes: bool) -> Told {
        let (status, detail) = match no_answer_comes {
            true => (Status::Failed, NOT_ANSWERED),
            false => (Status::Running, SHORTENED),
        };
        Told {
            lives_in: None,
            status,
            detail,
            owed,
        }
    }

    fn no_answer_comes(&self) -> bool {
        self.status == Status::Failed
    }
}

pub(crate) fn stopped(ctx: &ExecCtx, thread: u64, data: &[u8]) {
    if let Some(details) = wire::stop_details(data) {
        STOP_DETAILS.put(ctx, &thread, &details);
    }
}

pub(crate) fn refused(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    reply: &wire::Reply,
) -> Result<Option<Told>, Error> {
    crate::tallies::turned(ctx, thread.id, &reply.usage)?;
    let refusal = described(ctx, thread, reply)?;
    let had_its_fresh_start = FRESH_STARTS.has(ctx, &thread.id);
    let first_in_a_row = !had_its_fresh_start && !REFUSED_ONCE.has(ctx, &thread.id);
    if first_in_a_row {
        REFUSED_ONCE.insert(ctx, &thread.id);
        let text = format!(
            "{refusal}: what it said is left out of the conversation, and harness asks it once more"
        );
        asks_again(ctx, thread, text)?;
        return Ok(None);
    }
    if crate::model_change::active(ctx, thread.id)? {
        let text = format!("{refusal}, again after harness asked it once more");
        give_up(ctx, thread, text)?;
        return Ok(None);
    }
    let lives_in = lives_in(ctx, thread)?;
    let owed = owed_for(&unproven(ctx, thread)?.after);
    let compacts = !had_its_fresh_start && crate::turns::has_a_settled_prefix(ctx, thread)?;
    match compacts {
        true => {
            FRESH_STARTS.put(ctx, &thread.id, &FreshStart::Due);
            let text = format!(
                "{refusal}, again after harness asked it once more: harness compacts the conversation and asks its input once from there"
            );
            asks_again(ctx, thread, text)?;
        }
        false => {
            append(ctx, thread, Body::Notice { text: refusal })?;
            give_up(ctx, thread, NOT_ANSWERED.to_owned())?;
            leave_out(ctx, thread)?;
        }
    }
    let told = Told::of(owed, !compacts);
    Ok(Some(Told { lives_in, ..told }))
}

fn asks_again(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    append(ctx, thread, Body::Notice { text: text.clone() })?;
    crate::usage::model_retried(ctx, thread, &crate::talks::without_sealed(&text))
}

/// Whether an input the model refused is asked again. What is heard meanwhile waits: asked along with it, it
/// would be given up with it, though the model never refused it.
pub(crate) fn holds_what_comes(ctx: &QueryCtx, thread: &ThreadRow) -> bool {
    let was_refused = REFUSED_ONCE.has(ctx, &thread.id) || FRESH_STARTS.has(ctx, &thread.id);
    was_refused && thread.due()
}

pub(crate) fn compacts(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    Ok(FRESH_STARTS.get(ctx, &thread)? == Some(FreshStart::Due))
}

pub(crate) fn compacted(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    if compacts(ctx, thread)? {
        FRESH_STARTS.put(ctx, &thread, &FreshStart::Compacted);
    }
    Ok(())
}

pub(crate) fn cleared(ctx: &ExecCtx, thread: u64) {
    REFUSED_ONCE.remove(ctx, &thread);
    STOP_DETAILS.remove(ctx, &thread);
    FRESH_STARTS.remove(ctx, &thread);
}

pub(crate) fn gave_up(notice: &str) -> bool {
    notice == NOT_ANSWERED
}

/// The last turn the model ended itself and what came after it, newest first. That turn shows that the
/// model takes all that stands before it. Which of these it refuses, when it refuses, nothing says, and the
/// turn is one of them: the model wrote it, and was never asked with it since.
struct Unproven {
    turn: Option<Frame>,
    after: Vec<Frame>,
}

fn unproven(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Unproven, Error> {
    let mut back = FRAMES.back_from(thread.id, thread.frames);
    let mut after = Vec::new();
    while let Some(frame) = back.next(ctx)? {
        if frame.seq < thread.base {
            break;
        }
        if ended_by_the_model(&frame.body) {
            let turn = Some(frame);
            return Ok(Unproven { turn, after });
        }
        after.push(frame);
    }
    Ok(Unproven { turn: None, after })
}

fn owed_for(refused: &[Frame]) -> Vec<u64> {
    let heard = refused.iter().filter_map(|frame| match &frame.body {
        Body::Heard { items } => Some(items),
        _ => None,
    });
    let owed = heard.flatten().filter_map(|told| match told.via {
        Via::Owed { owed, .. } => Some(owed),
        _ => None,
    });
    owed.collect()
}

pub(crate) fn is_given_up(body: &Body) -> bool {
    matches!(body, Body::Notice { text } if gave_up(text))
}

/// Marks what the model refused for good, as an input is given up and before a request is made of the
/// conversation: all it was asked after its last turn, up to the newest input given up as refused, and that
/// turn itself. An input that is what the turn's calls brought goes without the turn's words from the fresh
/// start on, so that only the input is left to refuse.
pub(crate) fn leave_out(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let Unproven { turn, after } = unproven(ctx, thread)?;
    let after = after.into_iter();
    let given_up: Vec<Frame> = after
        .skip_while(|frame| !is_given_up(&frame.body))
        .collect();
    let gives_up = !given_up.is_empty();
    let starts_afresh = FRESH_STARTS.get(ctx, &thread.id)? == Some(FreshStart::Compacted);
    let doubted = turn.filter(|turn| {
        gives_up || (starts_afresh && goes_on_from_its_calls(ctx, thread, &turn.body))
    });
    let left_out = given_up.into_iter().chain(doubted);
    for frame in left_out.filter(|frame| may_be_refused(&frame.body)) {
        let key = (thread.id, frame.seq);
        if REFUSED.has(ctx, &key) {
            continue;
        }
        REFUSED.insert(ctx, &key);
        if frame.seq < thread.tail_from {
            unseal(thread);
        }
    }
    Ok(())
}

/// Whether the turn was a step of the agent's work. One it ended on, by its text or by a post, is its answer,
/// and what a person says next often speaks of it.
fn goes_on_from_its_calls(ctx: &QueryCtx, thread: &ThreadRow, turn: &Body) -> bool {
    match turn {
        Body::Turn { said, stop, .. } => !Toolbox::of_agent(ctx, thread).ends(said, *stop),
        _ => false,
    }
}

fn ended_by_the_model(body: &Body) -> bool {
    matches!(body, Body::Turn { stop, .. } if !matches!(stop, Stop::Pause | Stop::Refusal))
}

fn may_be_refused(body: &Body) -> bool {
    match body {
        Body::Harness { notice } => {
            let is_its_notes = matches!(notice, HarnessNotice::Notes { .. });
            !(is_its_notes || crate::resting::tells_what_it_runs_on(notice))
        }
        Body::Receipt { .. } | Body::Notice { .. } | Body::Compaction { .. } => false,
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Light { .. }
        | Body::Turn { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Heard { .. } => true,
    }
}

/// The frame as its agent may read it, whether it is sent to the model or looked up by it.
pub(crate) fn readable(ctx: &QueryCtx, thread: u64, frame: Frame) -> Frame {
    match REFUSED.has(ctx, &(thread, frame.seq)) {
        true => left_out(frame, LEFT_OUT),
        false => frame,
    }
}

pub(crate) fn left_out(frame: Frame, note: &str) -> Frame {
    let body = match frame.body {
        Body::Heard { items } => {
            let items = items.into_iter().map(|told| without_its_words(told, note));
            Body::Heard {
                items: items.collect(),
            }
        }
        Body::Turn {
            model,
            config,
            said,
            stop,
            usage,
        } => match only_its_calls(said) {
            said if said.is_empty() => Body::Notice {
                text: note.to_owned(),
            },
            said => Body::Turn {
                model,
                config,
                said,
                stop,
                usage,
            },
        },
        body => withheld(body, note.to_owned()),
    };
    Frame { body, ..frame }
}

fn without_its_words(mut told: HeardInput, note: &str) -> HeardInput {
    told.envelope.text = note.to_owned();
    told.envelope.names = None;
    told.via = match told.via {
        Via::Owed { wait, .. } => wait.map_or(Via::Heard, |wait| Via::Wait { wait }),
        via => via,
    };
    told
}

// each call has its result in the frames that follow, which a request holds only together
fn only_its_calls(said: Vec<Said>) -> Vec<Said> {
    let calls = said.into_iter().filter_map(|said| match said {
        Said::ToolUse { id, name, .. } => Some(Said::ToolUse {
            id,
            name,
            input: "{}".to_owned(),
        }),
        Said::Text(_)
        | Said::Thinking { .. }
        | Said::RedactedThinking(_)
        | Said::ServerToolUse { .. }
        | Said::ServerToolResult(_)
        | Said::Cited { .. } => None,
    });
    calls.collect()
}

pub(crate) fn copied(ctx: &ExecCtx, from: u64, to: u64, seq: u64) {
    if REFUSED.has(ctx, &(from, seq)) {
        REFUSED.insert(ctx, &(to, seq));
    }
}

pub(crate) fn refused_after_calls(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    refusal: String,
) -> Result<(), Error> {
    let text = format!(
        "{refusal} after its tool calls had started: the turn keeps its whole blocks for their results, and the conversation goes on from them"
    );
    append(ctx, thread, Body::Notice { text })
}

pub(crate) async fn tell(ctx: &Ctx, id: u64, told: Option<Told>) {
    let Some(told) = told else {
        return;
    };
    let Ok(row) = crate::agents::thread(ctx, id) else {
        return;
    };
    let owes = crate::owed::waited_for(ctx, id).unwrap_or_default();
    if owes.is_empty() {
        return tell_where_it_lives(ctx, &row, told).await;
    }
    let mut places = who_hears(owes, &told).unwrap_or_default().into_values();
    for asked in places.by_ref().take(LISTED as usize) {
        tell_there(ctx, &row, &told, asked).await;
    }
    if let Some(rest) = left(id, places, &told) {
        own_runs::apart(ctx, rest).await;
    }
}

/// Tells one of the places behind the page that heard at once, and has the next one follow.
pub(crate) async fn tell_the_rest(
    ctx: &Ctx,
    id: u64,
    owed: Vec<u64>,
    no_answer_comes: bool,
) -> Result<(), Error> {
    let row = crate::agents::thread(ctx, id)?;
    let told = Told::of(owed, no_answer_comes);
    let mut places = who_hears(crate::owed::waited_for(ctx, id)?, &told)?.into_values();
    if let Some(asked) = places.next() {
        tell_there(ctx, &row, &told, asked).await;
    }
    if let Some(rest) = left(id, places, &told) {
        own_runs::apart(ctx, rest).await;
    }
    Ok(())
}

/// Goes on behind a place whose run was refused, and lets go of what was waited for there.
pub(crate) fn untold(
    ctx: &ExecCtx,
    id: u64,
    owed: Vec<u64>,
    no_answer_comes: bool,
) -> Result<(), Error> {
    let told = Told::of(owed, no_answer_comes);
    let mut places = who_hears(crate::owed::waited_for(ctx, id)?, &told)?.into_values();
    let unheard = places.next().filter(|_| no_answer_comes);
    if let Some(asked) = unheard {
        crate::owed::never_came(ctx, &asked.answers)?;
        crate::owed::untold(ctx, &asked.answers)?;
    }
    if let Some(rest) = left(id, places, &told) {
        own_runs::follow(ctx, rest);
    }
    Ok(())
}

fn left(thread: u64, places: impl Iterator<Item = Asked>, told: &Told) -> Option<OwnRun> {
    let answers = places.flat_map(|asked| asked.answers);
    let owed: Vec<u64> = answers.map(|answer| answer.id).collect();
    (!owed.is_empty()).then(|| OwnRun::Refused {
        thread,
        owed,
        no_answer_comes: told.no_answer_comes(),
    })
}

async fn tell_there(ctx: &Ctx, row: &ThreadRow, told: &Told, asked: Asked) {
    let no_answer_comes = told.no_answer_comes();
    let first = asked.answers.first().map_or(0, |answer| answer.id);
    let message_id = format!("harness-refused-{}-{}-{first}", row.id, ctx.env().height);
    let notice = notice(ctx, row, told, asked.people);
    let post = crate::messages::notice(ctx, &asked.at, message_id, notice);
    if no_answer_comes && crate::owed::never_came(ctx, &asked.answers).is_err() {
        return;
    }
    let sent = match post {
        Ok(post) => messaging_trait::post_as(ctx, row.agent, post).await,
        Err(error) => Err(error),
    };
    if no_answer_comes && sent.is_err() {
        let _ = crate::owed::untold(ctx, &asked.answers);
    }
}

struct Asked {
    at: Address,
    people: Vec<AccountNumber>,
    answers: Vec<Waiting>,
}

/// Each place an answer to what the model refused is waited for in; what else the conversation owes
/// stands. An agent hears a post there as a turn of its own, which it has a use for only once no
/// answer is coming: it may ask someone else. Words to say are asked for once more as the conversation
/// rests, and nobody where they were for waits for them.
fn who_hears(
    owes: Vec<Waiting>,
    told: &Told,
) -> Result<BTreeMap<(String, Option<u64>), Asked>, Error> {
    let no_answer_comes = told.no_answer_comes();
    let mut places = BTreeMap::new();
    for answer in owes {
        let waits_for_it = !answer.record.is_to_say();
        let hears_it = waits_for_it && (answer.person.is_some() || no_answer_comes);
        let was_refused = told.owed.contains(&answer.id);
        if !(hears_it && was_refused) {
            continue;
        }
        let record = &answer.record;
        let at = crate::timelines::address_of(&record.channel)?;
        let at = crate::timelines::thread_at(at, record.discussion);
        let place = (record.channel.clone(), record.discussion);
        let asked = places.entry(place).or_insert(Asked {
            at,
            people: Vec::new(),
            answers: Vec::new(),
        });
        let another = answer
            .person
            .filter(|person| !asked.people.contains(person));
        asked.people.extend(another);
        asked.answers.push(answer);
    }
    Ok(places)
}

async fn tell_where_it_lives(ctx: &Ctx, row: &ThreadRow, told: Told) {
    let Some(place) = &told.lives_in else {
        return;
    };
    let at = place.thread_address(place.root());
    let message_id = format!("harness-refused-{}-{}", row.id, ctx.env().height);
    let notice = notice(ctx, row, &told, Vec::new());
    if let Ok(post) = crate::messages::notice(ctx, &at, message_id, notice) {
        let _ = messaging_trait::posted(ctx, post).await;
    }
}

fn notice(ctx: &Ctx, row: &ThreadRow, told: &Told, concerns: Vec<AccountNumber>) -> Notice {
    let agent = row.agent.to_string();
    let mut tail = vec![agent.as_str()];
    tail.extend(row.place.split('/').filter(|part| !part.is_empty()));
    Notice {
        kind: "turn".into(),
        group: format!("refused {}", row.id),
        subject: format!("conversation {}", row.id),
        link: ducklink::path(&ctx.env().program, &tail),
        status: told.status,
        detail: told.detail.to_owned(),
        concerns,
    }
}

pub(crate) fn described(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    reply: &wire::Reply,
) -> Result<String, Error> {
    let streamed = STOP_DETAILS.get(ctx, &thread.id)?;
    STOP_DETAILS.remove(ctx, &thread.id);
    let mut told = vec!["stop reason refusal".to_owned()];
    if let Some(details) = reply.stop_details.clone().or(streamed) {
        told.push(format!("stop details {details}"));
    }
    let said: Vec<&str> = reply
        .said
        .iter()
        .filter_map(|said| match said {
            Said::Text(text) | Said::Cited { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let said = said.join("\n");
    if !said.is_empty() {
        told.push(format!("it said: {said}"));
    }
    Ok(format!(
        "the model ({}) refused the turn ({})",
        reply.model,
        told.join("; ")
    ))
}

fn lives_in(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Option<Place>, Error> {
    match crate::conversations::binding(ctx, thread)? {
        Some(bound) => Ok(Some(bound)),
        None => ACTIVITY_ORIGINS.get(ctx, &thread.id),
    }
}
