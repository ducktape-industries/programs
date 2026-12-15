//! Every post on the network, as conversations tells harness: the facts turn.rs decides whose move
//! it passes from, read here, the place's last answerer it keeps, and what the post answers by
//! being said where it is. agents.rs delivers the move and ends the waits the post matches.
use std::cell::RefCell;

use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, unauthorized, unexpected_reply};
use conversations::{Hearer, Hears, MsgRow, Posted, Resource};
use identity_contract::{AccountNumber, Kind};
use store::{Map, PageRequest};

use crate::turn::{Answering, Place as _, Said, Turn, Who};

pub const LAST_ANSWERED: Map<(String, Option<u64>), (AccountNumber, u64)> =
    Map::new("last-answered/");

pub(crate) async fn posted(ctx: Ctx, posted: Posted) -> Result<(), Error> {
    if ctx.sent_by(::conversations::PROGRAM).is_err() {
        return Err(unauthorized("only conversations tells harness of a post"));
    }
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
    if let (Some(agent), Who::Agent(_)) = (author, by) {
        answered(ctx, agent, &row, threads)?;
    }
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
        calls_agents: ::conversations::attributed::calls_agents(&row),
    };
    let turn = crate::turn::passed(&said, &place)?;
    if let (true, Turn::Tagged(agent)) = (said.by_person, &turn) {
        hold(ctx, &row, discussion(&row, threads), *agent)?;
    }
    crate::agents::posted(ctx, &row, &posted.author, turn.takers())
}

pub(crate) fn said(
    ctx: &QueryCtx,
    reader: Principal,
    message_id: &str,
) -> Result<Option<MsgRow>, Error> {
    let by_id = ::conversations::Query::MessageById {
        message_id: message_id.to_owned(),
    };
    let asked = ::conversations::Query::As {
        reader,
        query: abi::encode(&by_id),
    };
    match crate::place_names::ask(ctx, &asked)? {
        ::conversations::Reply::Message(row) => Ok(row),
        other => Err(unexpected_reply(
            ::conversations::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn answered(ctx: &ExecCtx, agent: AccountNumber, row: &MsgRow, threads: bool) -> Result<(), Error> {
    hold(ctx, row, discussion(row, threads), agent)?;
    if row.thread.is_none() && threads {
        hold(ctx, row, None, agent)?;
    }
    crate::owed::answered(ctx, agent, &row.root_key, row.thread, row.seq)
}

fn discussion(row: &MsgRow, threads: bool) -> Option<u64> {
    threads.then(|| row.thread.unwrap_or(row.seq))
}

fn hold(
    ctx: &ExecCtx,
    row: &MsgRow,
    thread: Option<u64>,
    agent: AccountNumber,
) -> Result<(), Error> {
    let part = (row.root_key.clone(), thread);
    let newest = (LAST_ANSWERED.get(ctx, &part)?).is_none_or(|(_, seq)| seq < row.seq);
    if newest {
        LAST_ANSWERED.put(ctx, &part, &(agent, row.seq));
    }
    Ok(())
}

struct Gathered<'a> {
    ctx: &'a QueryCtx,
    row: &'a MsgRow,
    resource: &'a Resource,
    hearers: RefCell<Option<Vec<Hearer>>>,
}

impl crate::turn::Place for Gathered<'_> {
    fn who(&self, account: AccountNumber) -> Result<Who, Error> {
        let Some(profile) = crate::agents::profile(self.ctx, account)? else {
            return Ok(Who::Other);
        };
        Ok(match profile.kind {
            Kind::User => Who::Person,
            Kind::Program { .. } => Who::Agent(self.hears(account)?),
            _ => Who::Other,
        })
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
        Ok(agents)
    }

    fn answering(&self) -> Result<Answering, Error> {
        crate::answering::at(self.ctx, &self.row.root_key, self.row.thread)
    }
}

impl Gathered<'_> {
    fn hears(&self, account: AccountNumber) -> Result<Hears, Error> {
        let asked = ::conversations::Query::Hears {
            resource: self.resource.clone(),
            accounts: vec![account],
        };
        let heard = match crate::place_names::ask(self.ctx, &asked)? {
            ::conversations::Reply::Hears(heard) => heard,
            other => return Err(unexpected_reply(::conversations::PROGRAM, "Hears", &other)),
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
            let asked = ::conversations::Query::Hearers {
                resource: self.resource.clone(),
                page: PageRequest { after, limit: None },
            };
            let page = match crate::place_names::ask(self.ctx, &asked)? {
                ::conversations::Reply::Hearers(page) => page,
                other => {
                    return Err(unexpected_reply(
                        ::conversations::PROGRAM,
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

// until harness watches every post (from TakeOverTurns' first page, as a Set runs no init), each
// post's relations from attribution stand in for the Posted conversations could not send yet: the
// first whose recipient reads the post hears it, once
pub(crate) fn before_watching(
    ctx: &ExecCtx,
    change: &attribution::Change,
) -> Result<Option<Vec<crate::agents::Hearing>>, Error> {
    let reaction = matches!(
        &change.reason,
        attribution::Reason::Defined(name) if name == ::conversations::attributed::REACTION
    );
    let of_a_post = ctx.same_program(&change.source.program, ::conversations::PROGRAM)?
        && change.source.object.kind == ::conversations::attributed::MESSAGE
        && !reaction;
    let from_attribution = ctx.sent_by(attribution::PROGRAM).is_ok();
    if !of_a_post || !from_attribution || crate::take_over::watching(ctx)? {
        return Ok(None);
    }
    let message_id = change.source.object.id.clone();
    if crate::take_over::BRIDGED.has(ctx, &message_id) {
        return Ok(Some(Vec::new()));
    }
    let reader = Principal::Account(change.recipient);
    let Ok(Some(row)) = said(ctx, reader, &message_id) else {
        return Ok(Some(Vec::new()));
    };
    crate::take_over::BRIDGED.insert(ctx, &message_id);
    let Some(resource) = Resource::of_key(&row.root_key) else {
        return Ok(Some(Vec::new()));
    };
    let posted = Posted {
        resource,
        seq: row.seq,
        message_id,
        author: row.author.clone(),
        thread: row.thread,
        mentions: ::conversations::attributed::mentioned(&row.blocks).collect(),
        notice: row.notice().is_some(),
    };
    passed(ctx, posted).map(Some)
}
