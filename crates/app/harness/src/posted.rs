//! Every post on the network, as whoever keeps the conversations announces it: the facts turn.rs
//! decides whose move it passes from, read here, with the place's last answerer and the agents that
//! handed each agent a turn there until that agent's answer there is over, kept here; an agent whose
//! tag no one can take is told. agents.rs delivers the move. A place whose access changed is
//! announced beside them, for given.rs.
use std::cell::RefCell;
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, all, invalid, unexpected_reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{AccountNumber, Kind, Known, Nature, Reference, Standing};
use messaging_trait::message::{RoomMention, Status, room_mentions};
use messaging_trait::{
    ACCESS_KIND, AccessChanged, Address, Hears, Message, POSTED_KIND, Posted, Resource, Which,
};
use store::{Map, PageRequest, Set};
use subscriber_trait::Announcement;

use crate::agents::Taker;
use crate::state::{FINAL_ERRORS, POST_ORIGINS, RETRIES, THREADS};
use crate::turn::{Answering, Place as _, Said, Turn, Who};
use crate::turns::say;
use crate::unheard::{Unheard, hear};
use crate::{Body, HarnessNotice, Op};

pub const LAST_ANSWERED: Map<(String, Option<u64>), (AccountNumber, u64)> =
    Map::new("last-answered/");
/// By the place and number of a person's message at a room's top level: the agent it went to and that
/// person, until the message's thread has a last answerer or another person speaks there.
pub const WENT_TO: Map<(String, u64), (AccountNumber, AccountNumber)> = Map::new("went-to/");
pub type Taking = (String, Option<u64>, AccountNumber, AccountNumber);
pub const HANDERS: Set<Taking> = Set::new("handers/");
pub type Handing = (AccountNumber, String, Option<u64>, AccountNumber);
pub const HANDED_BY: Set<Handing> = Set::new("handed-by/");
pub const STATUS_TOLD: Map<(u64, AccountNumber), String> = Map::new("status-told/");
pub const THE_ONE_HANDER_KEPT_BEFORE: Map<Handoff, AccountNumber> = Map::new("handed/");

pub(crate) type Part = (String, Option<u64>);
type Stopped = (AccountNumber, Standing);
pub type Handoff = (String, Option<u64>, AccountNumber);

pub(crate) fn watch_posts(ctx: &ExecCtx) -> Result<(), Error> {
    let everywhere = subscriptions_trait::Place::at_role::<messaging_trait::Op>(Vec::new());
    subscriptions_trait::subscribe(ctx, everywhere, subscriptions_trait::Hears::All)?;
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let program = activity.program().unwrap_or_default();
    if notifications_trait::seated(ctx).is_some_and(|seat| seat == program) {
        let concerns = borsh::from_slice(&activity.event)
            .map_err(|_| invalid("what concerns an account carries the notifier trait's Change"))?;
        return crate::agents::concerned(ctx, Box::new(concerns));
    }
    let of_the_keeper = messaging_trait::seated(ctx).is_some_and(|seat| seat == program);
    if !of_the_keeper {
        return Ok(());
    }
    if activity.kind == ACCESS_KIND {
        let changed: AccessChanged = borsh::from_slice(&activity.event)
            .map_err(|_| invalid("an access activity carries messaging's borsh AccessChanged"))?;
        return crate::given::place_changed(ctx, changed.resource);
    }
    if activity.kind != POSTED_KIND {
        return Ok(());
    }
    let posted: Posted = borsh::from_slice(&activity.event)
        .map_err(|_| invalid("a post's activity carries the messaging trait's borsh Posted"))?;
    let place = crate::place_names::resource(ctx, posted.resource.clone())?;
    match crate::listening::unsettled(ctx, &place)?.is_empty() {
        true => goes_to_who_hears(ctx, posted),
        false => hear(ctx, Unheard::Unsettled(Box::new(posted))),
    }
}

pub(crate) fn goes_to_who_hears(ctx: &ExecCtx, posted: Posted) -> Result<(), Error> {
    match passed(ctx, posted)? {
        Some(passed) => hear(ctx, Unheard::Post(Box::new(passed))),
        None => Ok(()),
    }
}

/// A post, named so that it is heard as it then reads, and whose move it passes the turn to there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Passed {
    author: Principal,
    message_id: String,
    room: String,
    takers: Vec<Taker>,
    not_taken: Option<NotTaken>,
}

impl Passed {
    pub(crate) fn hearers(&self) -> BTreeSet<AccountNumber> {
        let told = self.not_taken.iter().map(|told| told.tagger);
        let taking = self.takers.iter().map(|taker| taker.account);
        taking.chain(told).collect()
    }

    pub(crate) fn room(&self) -> &str {
        &self.room
    }

    pub(crate) async fn reach(self, ctx: &Ctx) -> Result<(), Error> {
        let said = crate::messages::said_by(ctx, &self.author, &self.message_id)?;
        let Some(row) = said.filter(|said| !said.deleted) else {
            return Ok(());
        };
        let mut hearings = crate::agents::posted(ctx, &row, &self.author, &self.takers)?;
        if let Some(told) = self.not_taken {
            hearings.extend(say_not_taken(ctx, &row, told)?);
        }
        let at_once = hearings
            .into_iter()
            .map(|one| crate::agents::settle(ctx, one));
        all(at_once).await.into_iter().collect()
    }
}

/// The agents a post tags that take no turn, and the agent that tagged them, who hears so.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct NotTaken {
    tagger: AccountNumber,
    part: Part,
    stopped: Vec<Stopped>,
}

/// The people a post of an agent is for who show a status, but for those who wait for its answer: they
/// have just written. The conversation hears each status once.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Statuses {
    agent: AccountNumber,
    part: Part,
    place: crate::Place,
    seq: u64,
    shown: Vec<StatusShown>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct StatusShown {
    account: AccountNumber,
    name: String,
    status: String,
}

impl Statuses {
    pub(crate) fn hearer(&self) -> AccountNumber {
        self.agent
    }

    pub(crate) async fn reach(self, ctx: &Ctx) -> Result<(), Error> {
        let (root_key, thread) = &self.part;
        let Some(mut thread) = crate::wakes::hearing(ctx, self.agent, root_key, *thread)? else {
            return Ok(());
        };
        let mut is_news = false;
        for StatusShown {
            account,
            name,
            status,
        } in self.shown
        {
            let told = (thread.id, account);
            if STATUS_TOLD.get(ctx, &told)?.as_ref() == Some(&status) {
                continue;
            }
            STATUS_TOLD.put(ctx, &told, &status);
            let notice = HarnessNotice::Status {
                account,
                name,
                status,
                place: Some(self.place.clone()),
                seq: self.seq,
            };
            say(ctx, &mut thread, Body::Harness { notice })?;
            is_news = true;
        }
        if !is_news {
            return Ok(());
        }
        THREADS.put(ctx, &thread.id, &thread);
        crate::agents::settle(ctx, crate::agents::Hearing::waking(thread.id)).await
    }
}

fn passed(ctx: &ExecCtx, posted: Posted) -> Result<Option<Passed>, Error> {
    let author = posted.author;
    let Some(row) = crate::messages::said_by(ctx, &author, &posted.message_id)? else {
        return Ok(None);
    };
    let resource = row.at.resource.clone();
    let threads = row.takes_threads();
    let place = Gathered {
        ctx,
        row: &row,
        resource: &resource,
        listening: RefCell::new(None),
    };
    let account = match author {
        Principal::Account(account) => Some(account),
        _ => None,
    };
    let by = match account {
        Some(account) => place.who(account)?,
        None => Who::Other,
    };
    let part = (row.root_key(), discussion(&row, threads));
    let by_agent = match by {
        Who::Agent(_) => account,
        _ => None,
    };
    let answering = by_agent.filter(|_| !says_the_work_goes_on(&row));
    let mut carried = Vec::new();
    let mut answers = Vec::new();
    if let Some(agent) = answering {
        let is_an_answer = !says_no_answer_comes(&row);
        let names = crate::light::names(ctx, agent, &posted.message_id)?;
        carried = buried_threads(ctx, agent, &row);
        let written_for = carried.first().map_or_else(|| part.clone(), part_of);
        hear_statuses(ctx, agent, written_for, &row)?;
        answers_above(ctx, agent, &row, &carried)?;
        let answered_in = answered_in(ctx, agent, &row, &carried)?;
        for AnsweredIn { at, of, .. } in &answered_in {
            let its_part = part_of(at);
            let held = match *of {
                Some(writer) => Some(crate::owed::held_there(ctx, writer, &its_part)?),
                None => None,
            };
            let answered = match (&names, &held) {
                (Some(names), _) => names.clone(),
                (None, Some(held)) => held.iter().map(|(id, _)| *id).collect(),
                (None, None) => Vec::new(),
            };
            let answers_all = is_an_answer && names.is_none() && of.is_none();
            let still_waiting = match answers_all {
                true => Vec::new(),
                false => crate::owed::still_waiting(ctx, agent, &its_part, &answered)?,
            };
            let asked_another = |hander: AccountNumber| {
                (held.as_ref()).is_some_and(|held| held.iter().all(|(_, by)| *by != Some(hander)))
            };
            for hander in took(ctx, &its_part, agent)? {
                match still_waiting.contains(&hander) || asked_another(hander) {
                    true => hand(ctx, its_part.clone(), agent, hander),
                    false => answers.push((hander, at.clone())),
                }
            }
        }
        spoke_last(ctx, agent, &row, threads)?;
        match names {
            Some(answered) => crate::owed::mark(ctx, agent, &answered)?,
            None if is_an_answer => {
                for AnsweredIn { at, posted_in, of } in &answered_in {
                    match *of {
                        Some(writer) => crate::owed::answered_by(ctx, agent, writer, &part_of(at))?,
                        None => {
                            let its_place = at.root_key();
                            let reply = crate::Settlement::Replied {
                                time: ctx.env().time,
                            };
                            crate::owed::answered(
                                ctx, agent, &its_place, *posted_in, row.seq, reply,
                            )?;
                        }
                    }
                }
            }
            None => {}
        }
    }
    let mut tags = Vec::new();
    for account in posted.mentions {
        if !tags.contains(&account) {
            tags.push(account);
        }
    }
    if let Some(agent) = by_agent {
        crate::asked::wrote(ctx, agent, &row, &tags)?;
    }
    let handers: Vec<AccountNumber> = answers.iter().map(|(hander, _)| *hander).collect();
    let said = Said {
        author: account,
        by_person: by == Who::Person,
        in_room: row.thread().is_none() && threads,
        tags: &tags,
        calls_agents: room_mentions(&row.blocks).any(RoomMention::calls_agents),
        calls_people: room_mentions(&row.blocks).any(RoomMention::calls_people),
        handed_the_turn_by: &handers,
    };
    let turn = crate::turn::passed(&said, &place)?;
    let first_a_person_tagged = match &turn {
        Turn::Tagged(agents) if said.by_person => agents.first(),
        _ => None,
    };
    if let Some(&until_one_answers) = first_a_person_tagged {
        hold(ctx, &part, row.seq, until_one_answers)?;
    }
    if let Some(hander) = by_agent {
        hand_on(ctx, &part, hander, &turn);
    }
    if said.by_person {
        let_go(ctx, &part, &turn)?;
    }
    if let (true, Some(person)) = (said.by_person, account) {
        keep_whom_it_went_to(ctx, &row, person, said.in_room, &turn)?;
    }
    let takers = takers(ctx, turn, &carried, &answers)?;
    let not_taken = match by_agent {
        Some(tagger) => {
            let stopped = stopped(&place, &tags)?;
            let written_for = carried.first().map_or(part, part_of);
            (!stopped.is_empty()).then_some(NotTaken {
                tagger,
                part: written_for,
                stopped,
            })
        }
        None => None,
    };
    let reaches_no_one = takers.is_empty() && not_taken.is_none();
    if reaches_no_one {
        return Ok(None);
    }
    Ok(Some(Passed {
        author,
        message_id: posted.message_id,
        room: crate::timelines::room(&row),
        takers,
        not_taken,
    }))
}

/// Who takes over what a person wrote at a room's top level from `by`, which can't answer it: none of the
/// agents that took it themselves.
pub(crate) fn who_takes_over(
    ctx: &QueryCtx,
    row: &Message,
    by: AccountNumber,
    begun: bool,
) -> Result<Option<AccountNumber>, Error> {
    if room_mentions(&row.blocks).any(RoomMention::calls_agents) {
        return Ok(None);
    }
    let place = Gathered {
        ctx,
        row,
        resource: &row.at.resource,
        listening: RefCell::new(None),
    };
    let mut passed_over = crate::hearing::tagged(row);
    passed_over.push(by);
    for listener in place.listening()? {
        if !can_take_over(ctx, listener, row, begun)? {
            passed_over.push(listener);
        }
    }
    crate::turn::left_to(row.author.account(), &place, &passed_over)
}

/// Whether somebody runs the agent, it answers the message's author, and its own conversation there doesn't
/// stand failed. One that runs outside harness hears no notice, so it would do again what was begun already.
fn can_take_over(
    ctx: &QueryCtx,
    agent: AccountNumber,
    row: &Message,
    begun: bool,
) -> Result<bool, Error> {
    let is_told_why = crate::agents::running(ctx, agent)?.is_some();
    let runs_outside = crate::external::open_one(ctx, agent)?.is_some();
    let is_run = is_told_why || (runs_outside && !begun);
    let heard = crate::hearing::Heard::Turn;
    if !is_run || !crate::asked::is_its_to_hear(ctx, agent, Some(row), &row.author, heard, &[])? {
        return Ok(false);
    }
    let discussion = discussion(row, row.takes_threads());
    let hears = crate::wakes::hearing(ctx, agent, &row.root_key(), discussion)?;
    let stands_failed = hears.is_some_and(|hears| FINAL_ERRORS.has(ctx, &(agent, hears.id)));
    Ok(!stands_failed)
}

/// What its author adds under the message goes where the message went on to.
pub(crate) fn went_on_to(
    ctx: &ExecCtx,
    row: &Message,
    by: AccountNumber,
    to: AccountNumber,
) -> Result<(), Error> {
    let part = (row.root_key(), discussion(row, row.takes_threads()));
    match LAST_ANSWERED.get(ctx, &part)? {
        Some((holder, seq)) if holder == by => LAST_ANSWERED.put(ctx, &part, &(to, seq)),
        Some(_) => {}
        None => {
            let over_it = (row.root_key(), row.seq);
            if let Some((_, author)) = WENT_TO.get(ctx, &over_it)? {
                WENT_TO.put(ctx, &over_it, &(to, author));
            }
        }
    }
    Ok(())
}

fn says_the_work_goes_on(row: &Message) -> bool {
    row.notice()
        .is_some_and(|notice| notice.status == Status::Running)
}

// harness's own words as the agent, about one message there: the agent's other answers there stand
fn says_no_answer_comes(row: &Message) -> bool {
    let of_one_message = [crate::agents::UNDELIVERED, crate::owed::ENDED_UNANSWERED];
    row.notice().is_some_and(|notice| {
        of_one_message.contains(&notice.kind.as_str()) || crate::refusals::gave_up(&notice.detail)
    })
}

fn takers(
    ctx: &QueryCtx,
    turn: Turn,
    carried: &[Address],
    answers: &[(AccountNumber, Address)],
) -> Result<Vec<Taker>, Error> {
    let agents = match turn {
        Turn::HandedBack(agents) => agents,
        turn => {
            let heard_first_at: Vec<String> = carried.iter().map(place_key).collect();
            let takers = turn.takers().into_iter().map(|account| Taker {
                account,
                heard_first_at: heard_first_at.clone(),
            });
            return Ok(takers.collect());
        }
    };
    let mut takers = Vec::new();
    let mut told = Vec::new();
    for (hander, at) in answers {
        let (root_key, thread) = part_of(at);
        let waiting = crate::wakes::hearing(ctx, *hander, &root_key, thread)?.map(|row| row.id);
        let conversation = (*hander, waiting);
        if !agents.contains(hander) || told.contains(&conversation) {
            continue;
        }
        told.push(conversation);
        takers.push(Taker {
            account: *hander,
            heard_first_at: vec![place_key(at)],
        });
    }
    Ok(takers)
}

fn place_key(at: &Address) -> String {
    crate::Place::of(at.clone(), at.thread()).key()
}

fn part_of(at: &Address) -> Part {
    (at.root_key(), at.thread())
}

/// Where a post of an agent answers: its own thread, or a buried one that it links.
struct AnsweredIn {
    at: Address,
    posted_in: Option<u64>,
    /// The conversation whose answers alone it gives there: the one that wrote it, where the thread
    /// belongs to another of the agent's, which still owes its own.
    of: Option<u64>,
}

fn answered_in(
    ctx: &QueryCtx,
    agent: AccountNumber,
    row: &Message,
    buried: &[Address],
) -> Result<Vec<AnsweredIn>, Error> {
    let writer = POST_ORIGINS
        .get(ctx, &row.message_id)?
        .map(|(writer, _)| writer);
    let linked = buried.iter().map(|at| (at.clone(), at.thread()));
    let mut answered_in = Vec::new();
    for (at, posted_in) in linked.chain([(beside(row), row.thread())]) {
        let of = match writer {
            Some(writer) => {
                let another = crate::speaks::another_has(ctx, agent, writer, &at)?;
                another.map(|_| writer)
            }
            None => None,
        };
        answered_in.push(AnsweredIn { at, posted_in, of });
    }
    Ok(answered_in)
}

pub(crate) fn buried_threads(ctx: &QueryCtx, agent: AccountNumber, row: &Message) -> Vec<Address> {
    let at = crate::timelines::thread_at(crate::timelines::address(row), row.thread());
    let links = crate::messages::links_in(row);
    crate::buried::spoken_for(ctx, agent, &at, &links, Some(row))
}

fn stopped(place: &Gathered, tags: &[AccountNumber]) -> Result<Vec<Stopped>, Error> {
    let mut stopped = Vec::new();
    for &agent in tags {
        if let Who::Stopped(standing) = place.who(agent)? {
            stopped.push((agent, standing));
        }
    }
    Ok(stopped)
}

fn hear_statuses(
    ctx: &ExecCtx,
    agent: AccountNumber,
    part: Part,
    row: &Message,
) -> Result<(), Error> {
    let mut shown = shown_by_whom_it_is_for(ctx, row)?;
    if shown.is_empty() {
        return Ok(());
    }
    let Some(conversation) = crate::wakes::hearing(ctx, agent, &part.0, part.1)? else {
        return Ok(());
    };
    if crate::external::is_external(ctx, conversation.id) {
        return Ok(());
    }
    let waiting = crate::owed::to_people(ctx, conversation.id)?;
    shown.retain(|shown| waiting.iter().all(|(waits, _)| *waits != shown.account));
    if shown.is_empty() {
        return Ok(());
    }
    let statuses = Statuses {
        agent,
        part,
        place: crate::Place::at(&crate::timelines::room(row), row.thread())?,
        seq: row.seq,
        shown,
    };
    hear(ctx, Unheard::Statuses(Box::new(statuses)))
}

fn shown_by_whom_it_is_for(ctx: &QueryCtx, row: &Message) -> Result<Vec<StatusShown>, Error> {
    use identity_role::{Query, Reply};
    let is_in_its_own_words = row.notice().is_none();
    if !is_in_its_own_words {
        return Ok(Vec::new());
    }
    let mut to = crate::asked::peers(ctx, &crate::timelines::room(row))?;
    to.extend(crate::hearing::tagged(row));
    if to.is_empty() {
        return Ok(Vec::new());
    }
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let are = to.into_iter().map(Reference::Account).collect();
    let known = match ctx.query::<Query, Reply>(identity, &Query::Who { are })? {
        Reply::Known(known) => known,
        other => return Err(unexpected_reply(identity, "Known", &other)),
    };
    let known = known.into_iter().flatten().filter_map(|known| known.read());
    let people = known.filter(|known: &Known| matches!(known.kind(), Some(Kind::User)));
    let shown = people.filter_map(|known| {
        Some(StatusShown {
            account: known.number,
            name: known.name,
            status: known.status?.text,
        })
    });
    Ok(shown.collect())
}

fn say_not_taken(
    ctx: &ExecCtx,
    row: &Message,
    told: NotTaken,
) -> Result<Option<crate::agents::Hearing>, Error> {
    let NotTaken {
        tagger,
        part,
        stopped,
    } = told;
    let Some(mut thread) = crate::wakes::hearing(ctx, tagger, &part.0, part.1)? else {
        return Ok(None);
    };
    if crate::external::is_external(ctx, thread.id) {
        return Ok(None);
    }
    for (agent, standing) in stopped {
        let notice = HarnessNotice::NotTaken {
            agent,
            name: crate::agents::profile(ctx, agent)?
                .map(|who| who.name)
                .unwrap_or_default(),
            standing,
            place: Some(crate::Place::at(
                &crate::timelines::room(row),
                row.thread(),
            )?),
            seq: row.seq,
        };
        say(ctx, &mut thread, Body::Harness { notice })?;
    }
    THREADS.put(ctx, &thread.id, &thread);
    Ok(Some(crate::agents::Hearing::waking(thread.id)))
}

fn spoke_last(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &Message,
    threads: bool,
) -> Result<(), Error> {
    hold(
        ctx,
        &(row.root_key(), discussion(row, threads)),
        row.seq,
        agent,
    )?;
    if row.thread().is_none() && threads {
        hold(ctx, &(row.root_key(), None), row.seq, agent)?;
    }
    Ok(())
}

/// The words of an agent's own that a message answers, where none of its conversations wrote them: they
/// stand in no transcript of its.
pub(crate) fn unwritten(
    ctx: &QueryCtx,
    agent: AccountNumber,
    said: &Message,
) -> Result<Option<Message>, Error> {
    let part = (said.root_key(), said.thread());
    let newest = LAST_ANSWERED.get(ctx, &part)?;
    let spoke_there = newest.filter(|(by, seq)| *by == agent && *seq < said.seq);
    let Some(seq) = spoke_there.map(|(_, seq)| seq).or(said.thread()) else {
        return Ok(None);
    };
    let own = crate::messages::said_at(ctx, agent, &said.at.resource, seq);
    Ok(own.filter(|own| {
        let is_its_words = own.author == Principal::Account(agent) && own.notice().is_none();
        is_its_words && !own.deleted && !POST_ORIGINS.has(ctx, &own.message_id)
    }))
}

/// An agent's post at the top level answers a buried thread that it links where the thread was its to
/// answer: it owes there, was handed a turn there, or the message over it went to it. Any other link
/// only cites.
fn answers_above(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &Message,
    linked: &[Address],
) -> Result<(), Error> {
    for at in linked {
        let part @ (root_key, discussion) = &part_of(at);
        let handed = (root_key.clone(), *discussion, agent);
        let went_to = match discussion {
            Some(root) => WENT_TO.get(ctx, &(root_key.clone(), *root))?,
            None => None,
        };
        let is_its_to_answer = went_to.is_some_and(|(to, _)| to == agent)
            || !HANDERS.scan(ctx, HANDERS.prefix_of(&handed))?.is_empty()
            || !crate::owed::still_waiting(ctx, agent, part, &[])?.is_empty();
        if is_its_to_answer {
            hold(ctx, part, row.seq, agent)?;
        }
    }
    Ok(())
}

fn keep_whom_it_went_to(
    ctx: &ExecCtx,
    row: &Message,
    person: AccountNumber,
    in_room: bool,
    turn: &Turn,
) -> Result<(), Error> {
    match (row.thread(), turn) {
        (None, &Turn::One(agent)) if in_room => {
            WENT_TO.put(ctx, &(row.root_key(), row.seq), &(agent, person));
        }
        (Some(root), _) => {
            let over_it = (row.root_key(), root);
            let went_to = WENT_TO.get(ctx, &over_it)?;
            if went_to.is_some_and(|(_, its_author)| its_author != person) {
                WENT_TO.remove(ctx, &over_it);
            }
        }
        (None, _) => {}
    }
    Ok(())
}

/// Where what is said beside `row` belongs: its thread, or the whole place where none are kept.
pub(crate) fn beside(row: &Message) -> Address {
    let discussion = discussion(row, row.takes_threads());
    crate::timelines::thread_at(crate::timelines::address(row), discussion)
}

pub(crate) fn discussed_at(row: &Message) -> String {
    place_key(&beside(row))
}

fn discussion(row: &Message, threads: bool) -> Option<u64> {
    threads.then(|| row.thread().unwrap_or(row.seq))
}

fn hold(ctx: &ExecCtx, part: &Part, seq: u64, agent: AccountNumber) -> Result<(), Error> {
    if let (root_key, Some(root)) = part {
        WENT_TO.remove(ctx, &(root_key.clone(), *root));
    }
    let newest = (LAST_ANSWERED.get(ctx, part)?).is_none_or(|(_, held)| held < seq);
    if newest {
        LAST_ANSWERED.put(ctx, part, &(agent, seq));
    }
    Ok(())
}

pub(crate) fn took(
    ctx: &ExecCtx,
    part: &Part,
    taker: AccountNumber,
) -> Result<Vec<AccountNumber>, Error> {
    let taking = (part.0.clone(), part.1, taker);
    if let Some(hander) = THE_ONE_HANDER_KEPT_BEFORE.get(ctx, &taking)? {
        THE_ONE_HANDER_KEPT_BEFORE.remove(ctx, &taking);
        hand(ctx, part.clone(), taker, hander);
    }
    let mut handers = Vec::new();
    for row in HANDERS.scan(ctx, HANDERS.prefix_of(&taking))? {
        HANDERS.remove(ctx, &row);
        let (root_key, thread, taker, hander) = row;
        HANDED_BY.remove(ctx, &(hander, root_key, thread, taker));
        handers.push(hander);
    }
    Ok(handers)
}

/// Ends the turns `taker` was handed in these parts of a place, and wakes each conversation that
/// waited for one of them once.
pub(crate) fn over(
    ctx: &ExecCtx,
    root_key: &str,
    discussions: impl IntoIterator<Item = Option<u64>>,
    taker: AccountNumber,
) -> Result<bool, Error> {
    let mut ended_one = false;
    let mut waited = BTreeSet::new();
    for discussion in discussions {
        let part = (root_key.to_owned(), discussion);
        for hander in took(ctx, &part, taker)? {
            ended_one = true;
            let waits = crate::wakes::hearing(ctx, hander, root_key, discussion)?;
            waited.extend(waits.map(|row| row.id));
        }
    }
    for thread in waited {
        let row = crate::agents::thread(ctx, thread)?;
        let waits_on_its_failed_ask =
            RETRIES.has(ctx, &thread) || crate::failures::unresolved(ctx, &row)?;
        if !waits_on_its_failed_ask {
            let resume = Op::Resume { thread };
            ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
        }
    }
    Ok(ended_one)
}

fn hand_on(ctx: &ExecCtx, part: &Part, hander: AccountNumber, turn: &Turn) {
    if let Turn::Tagged(takers) = turn {
        for &taker in takers {
            hand(ctx, part.clone(), taker, hander);
        }
    }
}

fn let_go(ctx: &ExecCtx, part: &Part, turn: &Turn) -> Result<(), Error> {
    for taker in turn.clone().takers() {
        took(ctx, part, taker)?;
    }
    Ok(())
}

fn hand(ctx: &ExecCtx, part: Part, taker: AccountNumber, hander: AccountNumber) {
    let (root_key, thread) = part;
    HANDERS.insert(ctx, &(root_key.clone(), thread, taker, hander));
    HANDED_BY.insert(ctx, &(hander, root_key, thread, taker));
}

pub(crate) fn handers_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = moves::take(ctx, &[THE_ONE_HANDER_KEPT_BEFORE.prefix()], after, limit);
    for (_, row) in &page.rows {
        let (root_key, thread, taker) = THE_ONE_HANDER_KEPT_BEFORE.key_of(&row.key)?;
        let hander = ::program::decoded("harness", "who handed a turn", &row.value)?;
        hand(ctx, (root_key, thread), taker, hander);
    }
    Ok(page.next)
}

pub(crate) fn handed_by(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<Handoff>, Error> {
    let handing = HANDED_BY.scan(ctx, HANDED_BY.prefix_of(&agent))?;
    Ok(handing
        .into_iter()
        .map(|(_, root_key, thread, taker)| (root_key, thread, taker))
        .collect())
}

pub(crate) fn respell(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = LAST_ANSWERED.range(ctx, page)?;
    for ((key, thread), (agent, seq)) in batch.items {
        let spelled = crate::place_names::root_key(ctx, &key)?;
        if spelled == key {
            continue;
        }
        LAST_ANSWERED.remove(ctx, &(key, thread));
        hold(ctx, &(spelled, thread), seq, agent)?;
    }
    Ok(batch.next)
}

struct Gathered<'a> {
    ctx: &'a QueryCtx,
    row: &'a Message,
    resource: &'a Resource,
    listening: RefCell<Option<Vec<AccountNumber>>>,
}

impl crate::turn::Place for Gathered<'_> {
    fn who(&self, account: AccountNumber) -> Result<Who, Error> {
        who_is(nature(self.ctx, account)?, || self.hears(account))
    }

    fn listening(&self) -> Result<Vec<AccountNumber>, Error> {
        if let Some(listening) = self.listening.borrow().as_ref() {
            return Ok(listening.clone());
        }
        let listening = self.those(Which::Listening)?;
        *self.listening.borrow_mut() = Some(listening.clone());
        Ok(listening)
    }

    fn last_responder(&self) -> Result<Option<AccountNumber>, Error> {
        let part = (self.row.root_key(), self.row.thread());
        Ok(LAST_ANSWERED.get(self.ctx, &part)?.map(|(agent, _)| agent))
    }

    fn heard_its_author(&self) -> Result<Option<AccountNumber>, Error> {
        let Some(root) = self.row.thread() else {
            return Ok(None);
        };
        let went_to = WENT_TO.get(self.ctx, &(self.row.root_key(), root))?;
        let author = self.row.author.account();
        Ok(went_to.and_then(|(agent, its_author)| (author == Some(its_author)).then_some(agent)))
    }

    fn reached(&self) -> Result<Vec<AccountNumber>, Error> {
        let which = Which::Reached {
            message_id: self.row.message_id.clone(),
        };
        self.those(which)
    }

    fn answering(&self) -> Result<Answering, Error> {
        crate::answering::at(self.ctx, &self.row.root_key(), self.row.thread())
    }
}

fn who_is(
    nature: Option<Nature>,
    hears: impl FnOnce() -> Result<Hears, Error>,
) -> Result<Who, Error> {
    Ok(match nature {
        Some(Nature::Person) => Who::Person,
        Some(Nature::Agent {
            standing: Standing::Active,
        }) => Who::Agent(hears()?),
        Some(Nature::Agent { standing }) => Who::Stopped(standing),
        Some(Nature::Program | Nature::Node { .. } | Nature::Resource { .. }) | None => Who::Other,
    })
}

pub(crate) fn takes_turns(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let active = Nature::Agent {
        standing: Standing::Active,
    };
    Ok(nature(ctx, account)? == Some(active))
}

pub(crate) fn is_person(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(nature(ctx, account)? == Some(Nature::Person))
}

pub(crate) fn is_a_program(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(nature(ctx, account)? == Some(Nature::Program))
}

fn nature(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Nature>, Error> {
    use identity_role::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Crossing { number })? {
        Reply::Crossing(card) => Ok(card.and_then(|card| card.read()?.nature.read())),
        other => Err(unexpected_reply(identity, "Crossing", &other)),
    }
}

impl Gathered<'_> {
    fn hears(&self, account: AccountNumber) -> Result<Hears, Error> {
        let which = Which::These(vec![account]);
        let heard = crate::messages::hearers(self.ctx, self.resource, which)?;
        let hears = heard.into_iter().find(|(asked, _)| *asked == account);
        Ok(hears.map_or(Hears::Unchosen, |(_, hears)| hears))
    }

    fn those(&self, which: Which) -> Result<Vec<AccountNumber>, Error> {
        let hearers = crate::messages::hearers(self.ctx, self.resource, which)?;
        Ok(hearers.into_iter().map(|(account, _)| account).collect())
    }
}

#[cfg(test)]
mod tests;
