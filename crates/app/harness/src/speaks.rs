//! Which conversation of an agent a thread belongs to, so that whoever writes there keeps talking
//! with the same one: the one bound to the thread, else the first open one that wrote there. It hears
//! what is said there, and no other of the agent's writes there or takes the thread from it: it, or the
//! agent's manager, passes the thread on. What another has to say goes to the top level with the
//! thread's link, which counts as its answer in the thread, and harness leaves a line there that opens
//! it. A part of a resource that keeps no threads, such as a page's block, goes by the same rule.
use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use messaging_trait::message::Status;
use messaging_trait::{Address, Block, Message, Notice};
use store::Map;

use crate::agents::{keeps_one, running};
use crate::conversations::{bound_at, heir};
use crate::state::{POST_ORIGINS, THREADS};
use crate::threads::lasting;
use crate::tools::saying::saying;
use crate::{Op, Place, ThreadRow};

/// The first conversation of the agent to write in a thread, by the thread's place, until none of its
/// line is open and another writes there. Its rows are named for what they said before: who wrote last.
pub(crate) const SPEAKS: Map<(AccountNumber, String), u64> = Map::new("spoke-last/");

/// The line that opens what another conversation of the agent said at the top level.
pub const SAID_ELSEWHERE: &str = "said-elsewhere";
const LINE_CHARS: usize = 120;

fn key_of(thread: &Address) -> String {
    Place::of(thread.clone(), thread.thread()).key()
}

/// What a post at the top level of a whole resource says is in no thread.
fn is_a_thread(at: &Address) -> bool {
    !at.anchor.is_empty()
}

pub(crate) fn wrote(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    said: &Message,
) -> Result<(), Error> {
    let at = crate::posted::beside(said);
    if !is_a_thread(&at) {
        return Ok(());
    }
    let key = (agent, key_of(&at));
    if first_open(ctx, &key)?.is_none() {
        SPEAKS.put(ctx, &key, &writer);
    }
    Ok(())
}

fn first_open(ctx: &QueryCtx, key: &(AccountNumber, String)) -> Result<Option<ThreadRow>, Error> {
    let Some(id) = SPEAKS.get(ctx, key)? else {
        return Ok(None);
    };
    match THREADS.get(ctx, &id)?.filter(|row| !row.closed) {
        Some(row) => Ok(Some(row)),
        None => heir(ctx, id),
    }
}

fn keeps_many(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    Ok(running(ctx, agent)?.is_some_and(|agent| !keeps_one(ctx, &agent.path)))
}

/// The open conversation that spoke first at a place, by the place's key.
pub(crate) fn at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: &str,
) -> Result<Option<ThreadRow>, Error> {
    let Some(first) = first_open(ctx, &(agent, place.to_owned()))? else {
        return Ok(None);
    };
    Ok(keeps_many(ctx, agent)?.then_some(first))
}

/// The open conversation a thread belongs to.
pub(crate) fn having(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: &Address,
) -> Result<Option<ThreadRow>, Error> {
    if !is_a_thread(thread) {
        return Ok(None);
    }
    let Some(has) = holding(ctx, agent, thread)? else {
        return Ok(None);
    };
    Ok(keeps_many(ctx, agent)?.then_some(has))
}

/// The open conversation a place belongs to: the one bound there, else, in a thread, the first that
/// wrote there.
pub(crate) fn holding(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
) -> Result<Option<ThreadRow>, Error> {
    let key = key_of(at);
    if let Some((bound, _)) = bound_at(ctx, agent, std::slice::from_ref(&key))? {
        return Ok(Some(bound));
    }
    match is_a_thread(at) {
        true => first_open(ctx, &(agent, key)),
        false => Ok(None),
    }
}

/// A thread passed on to a conversation is that one's as if it had written there first.
pub(crate) fn passed_on(ctx: &ExecCtx, to: &ThreadRow, at: &Address) {
    if is_a_thread(at) {
        SPEAKS.put(ctx, &(to.agent, key_of(at)), &to.id);
    }
}

/// The open conversation a thread belongs to, where that is another than the one that writes.
pub(crate) fn another_has(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    thread: &Address,
) -> Result<Option<ThreadRow>, Error> {
    let has = having(ctx, agent, thread)?;
    not_the_writers(ctx, writer, has)
}

fn not_the_writers(
    ctx: &QueryCtx,
    writer: u64,
    has: Option<ThreadRow>,
) -> Result<Option<ThreadRow>, Error> {
    let Some(has) = has else {
        return Ok(None);
    };
    let is_the_writers = has.id == writer || heir(ctx, writer)?.is_some_and(|to| to.id == has.id);
    Ok((!is_the_writers).then_some(has))
}

/// Refuses an op that says something in a thread that belongs to another conversation of the agent, or
/// takes such a thread or another place from it, sent now or booked for later.
pub(crate) fn refused(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    target: &str,
    payload: &[u8],
) -> Result<(), Error> {
    if let Some(said) = saying(ctx, target, payload)? {
        return match another_has(ctx, agent, writer, &said.at)? {
            Some(has) => Err(wrong_state(format!(
                "nothing was sent: {}",
                instead(ctx, writer, &has, &said.at)?
            ))),
            None => Ok(()),
        };
    }
    let is_to_harness = ctx.same_program(target, &ctx.env().program)?;
    let Some(op) = is_to_harness
        .then(|| abi::decode::<Op>(payload).ok())
        .flatten()
    else {
        return Ok(());
    };
    if let Some((target, payload)) = op.books() {
        return refused(ctx, agent, writer, target, payload);
    }
    let takes_from_whoever_is_bound = matches!(op, Op::Bind { .. } | Op::OpenWork { .. });
    let (of, to, place) = match op {
        Op::Bind { thread, place } => match lasting(ctx, thread)? {
            Some(one) => (one.agent, Some(thread), place),
            None => return Ok(()),
        },
        Op::OpenThread { agent: of, place } => (of, None, place),
        Op::OpenWork { place, .. } => (agent, None, place),
        _ => return Ok(()),
    };
    let is_among_its_own = of == agent && keeps_many(ctx, agent)?;
    if !is_among_its_own {
        return Ok(());
    }
    let at = crate::place_names::address(ctx, place.thread_address(place.root()))?;
    let has = match takes_from_whoever_is_bound {
        true => holding(ctx, agent, &at)?,
        false => having(ctx, agent, &at)?,
    };
    match not_the_writers(ctx, writer, has)? {
        Some(has) if to != Some(has.id) => Err(wrong_state(format!(
            "nothing was sent: {} belongs to your {}, and whoever writes there is talking with that \
             one, so it alone passes that place on, by the same op. {}",
            place.words(),
            has.title,
            crate::conversations::handing(writer, has.id)
        ))),
        Some(_) | None => Ok(()),
    }
}

pub(crate) fn instead(
    ctx: &QueryCtx,
    writer: u64,
    has: &ThreadRow,
    thread: &Address,
) -> Result<String, Error> {
    Ok(format!(
        "{} belongs to your {}, and whoever writes there is talking with that one, which alone \
         knows the talk. Say yours at the top level, in words that stand by themselves: {}. That \
         counts as your answer in that thread, and harness leaves a line there that opens it. If it \
         is a word in that talk, let that one say it. {}",
        Place::of(thread.clone(), thread.thread()).words(),
        has.title,
        crate::buried::above(ctx, thread)?,
        crate::conversations::handing(writer, has.id)
    ))
}

/// The threads that a post of a conversation's at the top level speaks for: those it links that are
/// buried or belong to another conversation of the agent.
pub(crate) fn spoken_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    at: &Address,
    blocks: &[Block],
) -> Result<Vec<Address>, Error> {
    let mut threads = Vec::new();
    for thread in crate::buried::linked(ctx, at, blocks) {
        let is_buried = crate::buried::is_buried(ctx, agent, &thread, None).unwrap_or(false);
        if is_buried || another_has(ctx, agent, writer, &thread)?.is_some() {
            threads.push(thread);
        }
    }
    Ok(threads)
}

pub(crate) fn is_a_line(said: &Message) -> bool {
    said.notice()
        .is_some_and(|notice| notice.kind == SAID_ELSEWHERE)
}

/// The posts a conversation sends, by any way it has to send them, known as its own from before they
/// go out: whoever hears one then reads which conversation wrote it (`POST_ORIGINS`).
pub(crate) struct Sending {
    agent: AccountNumber,
    writer: u64,
    call: String,
    posts: Vec<String>,
}

impl Sending {
    /// An id that has an origin is a message's already, so the op that names it again is refused.
    pub(crate) fn begun(
        ctx: &ExecCtx,
        agent: AccountNumber,
        writer: u64,
        call: &str,
        posts: Vec<String>,
    ) -> Sending {
        let begun = Sending {
            agent,
            writer,
            call: call.to_owned(),
            posts: posts
                .into_iter()
                .filter(|message_id| !POST_ORIGINS.has(ctx, message_id))
                .collect(),
        };
        for message_id in &begun.posts {
            POST_ORIGINS.put(ctx, message_id, &begun.origin());
        }
        begun
    }

    fn origin(&self) -> (u64, String) {
        (self.writer, self.call.clone())
    }

    pub(crate) fn refused(self, ctx: &ExecCtx) {
        for message_id in &self.posts {
            POST_ORIGINS.remove(ctx, message_id);
        }
    }

    /// Once they stand, each thread they are in is the conversation's where it was nobody's, and a line
    /// opens each that one at the top level links in the thread of another conversation of the agent.
    /// Answers what kept a line from its thread.
    pub(crate) async fn stands(self, ctx: &Ctx) -> Option<String> {
        let mut lines = Vec::new();
        for message_id in &self.posts {
            let Ok(Some(said)) = crate::messages::said_to(ctx, self.agent, message_id) else {
                continue;
            };
            let _ = wrote(ctx, self.agent, self.writer, &said);
            let _ = crate::public_activity::posted(ctx, self.writer, &said);
            lines.extend(lines_of(ctx, self.agent, self.writer, &said).unwrap_or_default());
        }
        let mut unsaid = Vec::new();
        for (thread, line) in lines {
            let message_id = line.message_id.clone();
            POST_ORIGINS.put(ctx, &message_id, &self.origin());
            if let Err(refused) = messaging_trait::post_as(ctx, self.agent, line).await {
                POST_ORIGINS.remove(ctx, &message_id);
                let why = crate::calls::refusal(&refused);
                unsaid.push(format!("{} ({why})", thread.words()));
            }
        }
        let unsaid = unsaid.join(", ");
        (!unsaid.is_empty())
            .then(|| format!("harness could not leave the line that opens this post in {unsaid}"))
    }
}

fn lines_of(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    said: &Message,
) -> Result<Vec<(Place, messaging_trait::Post)>, Error> {
    let at = crate::rooms::thread_at(crate::rooms::address(said), said.thread());
    let mut lines = Vec::new();
    let linked = crate::buried::linked(ctx, &at, &said.blocks);
    for (nth, thread) in linked.into_iter().enumerate() {
        if another_has(ctx, agent, writer, &thread)?.is_none() {
            continue;
        }
        let notice = Notice {
            kind: SAID_ELSEWHERE.into(),
            group: said.message_id.clone(),
            subject: first_words(ctx, said)?,
            link: crate::messages::link(ctx, said),
            status: Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        };
        let place = Place::of(thread.clone(), thread.thread());
        let message_id = format!("{SAID_ELSEWHERE}-{nth}-{}", said.message_id);
        let line = crate::messages::notice(ctx, &thread, message_id, notice)?;
        lines.push((place, line));
    }
    Ok(lines)
}

fn first_words(ctx: &QueryCtx, said: &Message) -> Result<String, Error> {
    let named = messaging_trait::naming_mentions(ctx, &said.blocks)?;
    let without_links = |block: &Block| {
        let line = messaging_trait::first_line(std::slice::from_ref(block));
        let words = line.split_whitespace();
        let said: Vec<&str> = words.filter(|word| !word.starts_with("duck://")).collect();
        said.join(" ")
    };
    let mut lines = named.iter().map(without_links);
    let line = lines.find(|line| !line.is_empty()).unwrap_or_default();
    let whole = line.chars().count() <= LINE_CHARS;
    Ok(match whole {
        true => line,
        false => {
            let cut: String = line.chars().take(LINE_CHARS).collect();
            let at_a_word = cut
                .rsplit_once(' ')
                .map_or(cut.as_str(), |(words, _)| words);
            format!("{}…", at_a_word.trim_end())
        }
    })
}
