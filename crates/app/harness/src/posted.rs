//! Every post on the network, as conversations tells harness: the facts turn.rs decides whose move
//! it passes from, read here, with the place's last answerer and the agents that handed each agent
//! a turn there until that agent's answer there is over, kept here; an agent whose tag no one can
//! take is told. agents.rs delivers the move.
use std::cell::RefCell;
use std::collections::BTreeSet;

use ::program::{
    Ctx, Error, ExecCtx, Principal, QueryCtx, all, invalid, unauthorized, unexpected_reply,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::attributed::{calls_agents, room_mentions};
use conversations_contract::{Address, Hears, MsgRow, Posted, Resource, RoomMention};
use identity_contract::{AccountNumber, Nature, Standing};
use store::{Map, PageRequest, Set};
use subscriptions_contract::Announcement;

use crate::agents::Taker;
use crate::state::{RETRIES, THREADS};
use crate::turn::{Answering, Place as _, Said, Turn, Who};
use crate::turns::say;
use crate::unheard::{Unheard, hear};
use crate::{Body, HarnessNotice, Op};

pub const LAST_ANSWERED: Map<(String, Option<u64>), (AccountNumber, u64)> =
    Map::new("last-answered/");
pub type Taking = (String, Option<u64>, AccountNumber, AccountNumber);
pub const HANDERS: Set<Taking> = Set::new("handers/");
pub type Handing = (AccountNumber, String, Option<u64>, AccountNumber);
pub const HANDED_BY: Set<Handing> = Set::new("handed-by/");
pub const THE_ONE_HANDER_KEPT_BEFORE: Map<Handoff, AccountNumber> = Map::new("handed/");

pub(crate) type Part = (String, Option<u64>);
type Stopped = (AccountNumber, Standing);
pub type Handoff = (String, Option<u64>, AccountNumber);

#[allow(deprecated)]
pub(crate) fn watch_posts(ctx: &ExecCtx) {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
    let Some(address) = ducklink::path(::conversations_contract::PROGRAM, &[]) else {
        return;
    };
    let subscribe = subscriptions_contract::Op::Subscribe {
        address,
        deliver: crate::announced_as(),
    };
    ctx.emit(subscriptions, &subscribe, ::program::Reply::None);
    let unwatch = ::conversations_contract::Op::DropWatches;
    let conversations = ::conversations_contract::PROGRAM;
    ctx.emit(conversations, &unwatch, ::program::Reply::None);
}

pub(crate) async fn announced(ctx: Ctx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match subscriptions_contract::seated(ctx.env()) {
        Some(seat) => ctx.sent_by(&seat).is_ok(),
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands harness an activity",
        ));
    }
    let program = activity.program().unwrap_or_default();
    let of_conversations = ctx.same_program(&program, ::conversations_contract::PROGRAM)?;
    let a_post = activity.kind == ::conversations_contract::POSTED_KIND;
    let hears = of_conversations && a_post;
    if !hears {
        return Ok(());
    }
    let posted: Posted = borsh::from_slice(&activity.event)
        .map_err(|_| invalid("a post's activity carries conversations' borsh Posted"))?;
    match passed(&ctx, posted)? {
        Some(passed) => hear(&ctx, Unheard::Post(Box::new(passed))).await,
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
        let said = said(ctx, self.author.clone(), &self.message_id)?;
        let Some(row) = said.filter(|row| !row.deleted) else {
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

fn passed(ctx: &ExecCtx, posted: Posted) -> Result<Option<Passed>, Error> {
    let author = posted.author;
    let Some(row) = said(ctx, author.clone(), &posted.message_id)? else {
        return Ok(None);
    };
    let resource = crate::place_names::resource(ctx, posted.resource.clone())?;
    let threads = crate::agents::takes_threads(ctx, &resource.program)?;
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
    let part = (row.root_key.clone(), discussion(&row, threads));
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
        carried = carried_on(ctx, agent, &row)?;
        let here = crate::rooms::thread_at(crate::rooms::address(&row)?, part.1);
        for at in carried.iter().chain([&here]) {
            let its_part = part_of(at);
            let answered = names.as_deref().unwrap_or_default();
            let answers_all = is_an_answer && names.is_none();
            let still_waiting = match answers_all {
                true => Vec::new(),
                false => crate::owed::still_waiting(ctx, agent, &its_part, answered)?,
            };
            for hander in took(ctx, &its_part, agent)? {
                match still_waiting.contains(&hander) {
                    true => hand(ctx, its_part.clone(), agent, hander),
                    false => answers.push((hander, at.clone())),
                }
            }
        }
        spoke_last(ctx, agent, &row, threads)?;
        match names {
            Some(answered) => crate::owed::mark(ctx, agent, &answered)?,
            None if is_an_answer => {
                crate::owed::answered(ctx, agent, &row.root_key, row.thread, row.seq)?;
                for thread in &carried {
                    let (root_key, root) = part_of(thread);
                    crate::owed::answered(ctx, agent, &root_key, root, row.seq)?;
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
    let handers: Vec<AccountNumber> = answers.iter().map(|(hander, _)| *hander).collect();
    let said = Said {
        author: account,
        by_person: by == Who::Person,
        in_room: row.thread.is_none() && threads,
        tags: &tags,
        calls_agents: calls_agents(&row),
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
    handed(ctx, &part, by_agent, &turn)?;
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
        room: crate::rooms::room(&row),
        takers,
        not_taken,
    }))
}

fn says_the_work_goes_on(row: &MsgRow) -> bool {
    let running = conversations_contract::message::Status::Running;
    row.notice().is_some_and(|notice| notice.status == running)
}

// harness's own words as the agent, about one message there: the agent's other answers there stand
fn says_no_answer_comes(row: &MsgRow) -> bool {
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

fn carried_on(ctx: &QueryCtx, agent: AccountNumber, row: &MsgRow) -> Result<Vec<Address>, Error> {
    let at = crate::rooms::thread_at(crate::rooms::address(row)?, row.thread);
    crate::buried::carried_on(ctx, agent, &at, &row.blocks, Some(row.seq))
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

fn say_not_taken(
    ctx: &ExecCtx,
    row: &MsgRow,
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
            place: Some(crate::Place::at(&crate::rooms::room(row), row.thread)?),
            seq: row.seq,
        };
        say(ctx, &mut thread, Body::Harness { notice })?;
    }
    THREADS.put(ctx, &thread.id, &thread);
    Ok(Some(crate::agents::Hearing::waking(thread.id)))
}

fn said(ctx: &QueryCtx, reader: Principal, message_id: &str) -> Result<Option<MsgRow>, Error> {
    let by_id = ::conversations_contract::Query::MessageById {
        message_id: message_id.to_owned(),
    };
    let asked = ::conversations_contract::Query::As {
        reader,
        query: abi::encode(&by_id),
    };
    match crate::place_names::ask(ctx, &asked)? {
        ::conversations_contract::Reply::Message(row) => Ok(row),
        other => Err(unexpected_reply(
            ::conversations_contract::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn spoke_last(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &MsgRow,
    threads: bool,
) -> Result<(), Error> {
    hold(
        ctx,
        &(row.root_key.clone(), discussion(row, threads)),
        row.seq,
        agent,
    )?;
    if row.thread.is_none() && threads {
        hold(ctx, &(row.root_key.clone(), None), row.seq, agent)?;
    }
    Ok(())
}

fn discussion(row: &MsgRow, threads: bool) -> Option<u64> {
    threads.then(|| row.thread.unwrap_or(row.seq))
}

fn hold(ctx: &ExecCtx, part: &Part, seq: u64, agent: AccountNumber) -> Result<(), Error> {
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

pub(crate) fn over(ctx: &ExecCtx, part: &Part, taker: AccountNumber) -> Result<bool, Error> {
    let handers = took(ctx, part, taker)?;
    for &hander in &handers {
        let Some(thread) = crate::wakes::hearing(ctx, hander, &part.0, part.1)? else {
            continue;
        };
        let waits_on_its_failed_ask =
            RETRIES.has(ctx, &thread.id) || crate::failures::unresolved(ctx, &thread)?;
        if !waits_on_its_failed_ask {
            let resume = Op::Resume { thread: thread.id };
            ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
        }
    }
    Ok(!handers.is_empty())
}

pub(crate) fn handed(
    ctx: &ExecCtx,
    part: &Part,
    by_agent: Option<AccountNumber>,
    turn: &Turn,
) -> Result<(), Error> {
    match (turn, by_agent) {
        (Turn::Tagged(takers), Some(hander)) => {
            for &taker in takers {
                hand(ctx, part.clone(), taker, hander);
            }
        }
        (Turn::HandedBack(_), _) => {}
        (turn, _) => {
            for taker in turn.clone().takers() {
                took(ctx, part, taker)?;
            }
        }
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
    row: &'a MsgRow,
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
        let listening = self.listeners()?;
        *self.listening.borrow_mut() = Some(listening.clone());
        Ok(listening)
    }

    fn last_responder(&self) -> Result<Option<AccountNumber>, Error> {
        let part = (self.row.root_key.clone(), self.row.thread);
        Ok(LAST_ANSWERED.get(self.ctx, &part)?.map(|(agent, _)| agent))
    }

    fn reached(&self) -> Result<Vec<AccountNumber>, Error> {
        let asked = ::conversations_contract::Query::Reached {
            message_id: self.row.message_id.clone(),
            page: PageRequest::every(),
        };
        match crate::place_names::ask(self.ctx, &asked)? {
            ::conversations_contract::Reply::Reached(page) => Ok(page.items),
            other => Err(unexpected_reply(
                ::conversations_contract::PROGRAM,
                "Reached",
                &other,
            )),
        }
    }

    fn answering(&self) -> Result<Answering, Error> {
        crate::answering::at(self.ctx, &self.row.root_key, self.row.thread)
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

fn nature(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Nature>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Crossing { number })? {
        Reply::Crossing(card) => Ok(card.and_then(|card| card.read()?.nature.read())),
        other => Err(unexpected_reply(identity, "Crossing", &other)),
    }
}

impl Gathered<'_> {
    fn hears(&self, account: AccountNumber) -> Result<Hears, Error> {
        let asked = ::conversations_contract::Query::Hears {
            resource: self.resource.clone(),
            accounts: vec![account],
        };
        let heard = match crate::place_names::ask(self.ctx, &asked)? {
            ::conversations_contract::Reply::Hears(heard) => heard,
            other => {
                return Err(unexpected_reply(
                    ::conversations_contract::PROGRAM,
                    "Hears",
                    &other,
                ));
            }
        };
        let hears = heard.into_iter().find(|(asked, _)| *asked == account);
        Ok(hears.map_or(Hears::Unchosen, |(_, hears)| hears))
    }

    fn listeners(&self) -> Result<Vec<AccountNumber>, Error> {
        let mut listeners = Vec::new();
        let mut after = None;
        loop {
            let read = listeners.len();
            let asked = ::conversations_contract::Query::Hearers {
                resource: self.resource.clone(),
                page: PageRequest { after, limit: None },
            };
            let page = match crate::place_names::ask(self.ctx, &asked)? {
                ::conversations_contract::Reply::Hearers(page) => page,
                other => {
                    return Err(unexpected_reply(
                        ::conversations_contract::PROGRAM,
                        "Hearers",
                        &other,
                    ));
                }
            };
            let asked = page.items.len();
            let listening = page.items.into_iter().take_while(|hearer| hearer.listening);
            listeners.extend(listening.map(|hearer| hearer.account));
            after = page.next;
            if (listeners.len() < read + asked) | after.is_none() {
                return Ok(listeners);
            }
        }
    }
}

#[cfg(test)]
mod tests;
