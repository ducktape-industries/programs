//! Every post on the network, as conversations tells harness: the facts turn.rs decides whose move
//! it passes from, read here, with the place's last answerer and the agent that handed each agent
//! its turn there, kept here. agents.rs delivers the move and ends the waits the post matches.
use std::cell::RefCell;

use ::program::{
    Ctx, Error, ExecCtx, Principal, QueryCtx, invalid, unauthorized, unexpected_reply,
};
use conversations_contract::{Hearer, Hears, MsgRow, Posted, Resource};
use identity_contract::{AccountNumber, Being};
use store::{Map, PageRequest, Set};
use subscriptions_contract::Announcement;

use crate::turn::{Answering, Place as _, Said, Turn, Who};

pub const LAST_ANSWERED: Map<(String, Option<u64>), (AccountNumber, u64)> =
    Map::new("last-answered/");
pub const HANDED: Map<(String, Option<u64>, AccountNumber), AccountNumber> = Map::new("handed/");
pub type Handing = (AccountNumber, String, Option<u64>, AccountNumber);
pub const HANDED_BY: Set<Handing> = Set::new("handed-by/");

type Part = (String, Option<u64>);
pub(crate) type Handoff = (String, Option<u64>, AccountNumber);

pub(crate) fn watch_posts(ctx: &ExecCtx) {
    let unwatch = ::conversations_contract::Op::WatchPosts {
        deliver: Vec::new(),
    };
    ctx.emit(
        ::conversations_contract::PROGRAM,
        &unwatch,
        ::program::Reply::None,
    );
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
}

pub(crate) fn posted(_posted: Posted) -> Result<(), Error> {
    Err(unauthorized(
        "harness hears each post from the subscriptions role (Announced), not as Posted",
    ))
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
    for hearing in passed(&ctx, posted)? {
        crate::agents::settle(&ctx, hearing).await?;
    }
    Ok(())
}

fn passed(ctx: &ExecCtx, posted: Posted) -> Result<Vec<crate::agents::Hearing>, Error> {
    let Some(row) = said(ctx, posted.author.clone(), &posted.message_id)? else {
        return Ok(Vec::new());
    };
    let resource = crate::place_names::resource(ctx, posted.resource.clone())?;
    let threads = crate::agents::takes_threads(ctx, &resource.program)?;
    let place = Gathered {
        ctx,
        row: &row,
        resource: &resource,
        hearers: RefCell::new(None),
    };
    let author = match posted.author {
        Principal::Account(account) => Some(account),
        _ => None,
    };
    let by = match author {
        Some(account) => place.who(account)?,
        None => Who::Other,
    };
    let part = (row.root_key.clone(), discussion(&row, threads));
    let by_agent = match by {
        Who::Agent(_) => author,
        _ => None,
    };
    let handed_the_turn_by = match by_agent {
        Some(agent) => {
            answered(ctx, agent, &row, threads)?;
            took(ctx, &part, agent)?
        }
        None => None,
    };
    let mut tags = Vec::new();
    for account in posted.mentions {
        if !tags.contains(&account) {
            tags.push(account);
        }
    }
    let said = Said {
        author,
        by_person: by == Who::Person,
        top_level: row.thread.is_none(),
        in_room: row.thread.is_none() && threads,
        tags: &tags,
        calls_agents: ::conversations_contract::attributed::calls_agents(&row),
        handed_the_turn_by,
    };
    let turn = crate::turn::passed(&said, &place)?;
    if let (true, Turn::Tagged(agent)) = (said.by_person, &turn) {
        hold(ctx, &part, row.seq, *agent)?;
    }
    handed(ctx, &part, by_agent, &turn)?;
    crate::agents::posted(ctx, &row, &posted.author, turn.takers())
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

fn answered(ctx: &ExecCtx, agent: AccountNumber, row: &MsgRow, threads: bool) -> Result<(), Error> {
    hold(
        ctx,
        &(row.root_key.clone(), discussion(row, threads)),
        row.seq,
        agent,
    )?;
    if row.thread.is_none() && threads {
        hold(ctx, &(row.root_key.clone(), None), row.seq, agent)?;
    }
    crate::owed::answered(ctx, agent, &row.root_key, row.thread, row.seq)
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
    agent: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let handing = HANDED.get(ctx, &(part.0.clone(), part.1, agent))?;
    let_go(ctx, part, agent)?;
    Ok(handing)
}

pub(crate) fn handed(
    ctx: &ExecCtx,
    part: &Part,
    by_agent: Option<AccountNumber>,
    turn: &Turn,
) -> Result<(), Error> {
    if let (Turn::Tagged(taker), Some(agent)) = (turn, by_agent) {
        let_go(ctx, part, *taker)?;
        HANDED.put(ctx, &(part.0.clone(), part.1, *taker), &agent);
        HANDED_BY.insert(ctx, &(agent, part.0.clone(), part.1, *taker));
        return Ok(());
    }
    for taker in turn.clone().takers() {
        let_go(ctx, part, taker)?;
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, part: &Part, taker: AccountNumber) -> Result<(), Error> {
    let key = (part.0.clone(), part.1, taker);
    if let Some(hander) = HANDED.get(ctx, &key)? {
        HANDED_BY.remove(ctx, &(hander, part.0.clone(), part.1, taker));
    }
    HANDED.remove(ctx, &key);
    Ok(())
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
    hearers: RefCell<Option<Vec<Hearer>>>,
}

impl crate::turn::Place for Gathered<'_> {
    fn who(&self, account: AccountNumber) -> Result<Who, Error> {
        who_is(being(self.ctx, account)?, || self.hears(account))
    }

    fn listening(&self) -> Result<Vec<AccountNumber>, Error> {
        let hearers = self.hearers()?;
        let listening = hearers.into_iter().filter(|hearer| hearer.listening);
        Ok(listening.map(|hearer| hearer.account).collect())
    }

    fn last_responder(&self) -> Result<Option<AccountNumber>, Error> {
        let part = (self.row.root_key.clone(), self.row.thread);
        Ok(LAST_ANSWERED.get(self.ctx, &part)?.map(|(agent, _)| agent))
    }

    fn agents(&self) -> Result<Vec<AccountNumber>, Error> {
        let mut agents = Vec::new();
        for hearer in self.hearers()? {
            if matches!(self.who(hearer.account)?, Who::Agent(_)) {
                agents.push(hearer.account);
            }
        }
        let asked = ::conversations_contract::Query::Members {
            resource: self.resource.clone(),
            accounts: agents,
        };
        match crate::place_names::ask(self.ctx, &asked)? {
            ::conversations_contract::Reply::Members(members) => Ok(members),
            other => Err(unexpected_reply(
                ::conversations_contract::PROGRAM,
                "Members",
                &other,
            )),
        }
    }

    fn answering(&self) -> Result<Answering, Error> {
        crate::answering::at(self.ctx, &self.row.root_key, self.row.thread)
    }
}

fn who_is(
    being: Option<Being>,
    hears: impl FnOnce() -> Result<Hears, Error>,
) -> Result<Who, Error> {
    Ok(match being {
        Some(Being::Person) => Who::Person,
        Some(Being::Agent { .. }) => Who::Agent(hears()?),
        Some(Being::Program) | None => Who::Other,
    })
}

fn being(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Being>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Being { number })? {
        Reply::Being(being) => Ok(being),
        other => Err(unexpected_reply(identity, "Being", &other)),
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

    fn hearers(&self) -> Result<Vec<Hearer>, Error> {
        if let Some(hearers) = self.hearers.borrow().as_ref() {
            return Ok(hearers.clone());
        }
        let mut hearers = Vec::new();
        let mut after = None;
        loop {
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
            hearers.extend(page.items);
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        *self.hearers.borrow_mut() = Some(hearers.clone());
        Ok(hearers)
    }
}

#[cfg(test)]
mod tests;
