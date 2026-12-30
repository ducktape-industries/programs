//! What the person pressed in the app itself for this network, which its sidebar's notifier does:
//! whom they can ask, each question they send one of them, and each report of a view that stopped.
//! The app draws both and names no program; it hands each under a key that a retry keeps, so what was
//! posted once is found and never posted again. An errand is the account's that pressed it, and ends
//! with its seat.
use std::collections::BTreeMap;

use agents_trait::Whom;
use messaging_trait::{Address, Block, Post, Resource, Said};
use profile_trait::Value;
use question_view::{Asked, Question, Talk};
use rooms_trait::RoomName;
use view::design::sentence;
use view::methods::{
    Call, EndSlotErrand, Session, SetSlotAskable, SlotAskable, SlotAskee, SlotDone, SlotEnd,
    SlotOp, SlotQuestion, SlotReport, SlotSend, Submitted, WatchSlotQuestions, WatchSlotReports,
    refusal,
};
use view::prelude::*;
use view::talk;

use crate::notifier::{SidebarNotices, log_refused};

/// The network's profile entry that names where its reports go.
const REPORTS: &str = "reports";
const QA: &str = "qa";

#[derive(Default)]
pub(crate) struct Errands {
    session: Session,
    is_asked: bool,
    askable: Option<Task<()>>,
    questions: Vec<SlotQuestion>,
    reports: Vec<SlotReport>,
    /// The errands taken up and still open in the app: none where another account took the seat.
    out: BTreeMap<String, Option<Task<()>>>,
}

pub(crate) fn follow(cx: &mut Context<SidebarNotices>) {
    cx.follow::<WatchSlotQuestions>((), |notices, asked, cx| match asked {
        Ok(asked) => {
            let is_first = !std::mem::replace(&mut notices.errands.is_asked, true);
            notices.errands.questions = asked.open;
            if is_first {
                notices.say_who_is_askable(cx);
            }
            notices.run_errands(cx);
        }
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
        Err(refused) => log_refused(cx, "what the person asks", &refused),
    })
    .detach();
    cx.follow::<WatchSlotReports>((), |notices, sent, cx| match sent {
        Ok(sent) => {
            notices.errands.reports = sent.open;
            notices.run_errands(cx);
        }
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
        Err(refused) => log_refused(cx, "what the person reports", &refused),
    })
    .detach();
}

impl SidebarNotices {
    pub(crate) fn errands_of(&mut self, session: &Session, cx: &mut Context<Self>) {
        let errands = &mut self.errands;
        let before = std::mem::replace(&mut errands.session, session.clone());
        let is_another = (&before.chain_id, before.account) != (&session.chain_id, session.account);
        if is_another {
            for (key, doing) in &mut errands.out {
                if doing.take().is_some() {
                    let (key, end) = (key.clone(), SlotEnd::InDoubt);
                    cx.host().notify::<EndSlotErrand>(SlotDone { key, end });
                }
            }
        }
        if is_another {
            self.say_who_is_askable(cx);
        }
        self.run_errands(cx);
    }

    fn say_who_is_askable(&mut self, cx: &mut Context<Self>) {
        let errands = &mut self.errands;
        if !errands.is_asked {
            return;
        }
        let Some(account) = errands.session.account else {
            errands.askable = None;
            cx.host().notify::<SetSlotAskable>(SlotAskable::Nobody);
            return;
        };
        errands.askable = Some(cx.keep(
            move |_, reading| askable(reading.host(), account),
            |_, read, cx| {
                let who = read.unwrap_or_else(|refused| SlotAskable::Unread(sentence(&refused)));
                cx.host().notify::<SetSlotAskable>(who);
            },
        ));
    }

    fn run_errands(&mut self, cx: &mut Context<Self>) {
        let errands = &mut self.errands;
        let is_seated = errands.session.account.is_some() & !errands.session.chain_id.is_empty();
        if !is_seated {
            return;
        }
        let Errands {
            session,
            questions,
            reports,
            out,
            ..
        } = errands;
        out.retain(|key, _| {
            let asked = questions.iter().map(|question| &question.key);
            asked
                .chain(reports.iter().map(|report| &report.key))
                .any(|open| open == key)
        });
        for question in questions {
            if !out.contains_key(&question.key) {
                let answer = ask(cx.host(), session.chain_id.clone(), question.clone());
                let doing = cx.hear(answer, Self::errand_done);
                out.insert(question.key.clone(), Some(doing));
            }
        }
        for report in reports {
            if !out.contains_key(&report.key) {
                let answer = post(cx.host(), session.chain_id.clone(), report.clone());
                let doing = cx.hear(answer, Self::errand_done);
                out.insert(report.key.clone(), Some(doing));
            }
        }
    }

    fn errand_done(&mut self, done: SlotDone, cx: &mut Context<Self>) {
        cx.host().notify::<EndSlotErrand>(done);
    }
}

async fn askable(host: Host, account: u64) -> Result<SlotAskable, Error> {
    match host.seat(questions_trait::NAME).await {
        Ok(_) => {}
        Err(refused) if refused.code == error::code::UNSUPPORTED => return Ok(SlotAskable::Nobody),
        Err(refused) => return Err(refused),
    }
    let agents = host.query_all(|page| agents_trait::ask::Askable {
        account,
        of: Whom::Anyone,
        page,
    });
    let agents = agents.await?.into_iter().map(|agent| SlotAskee {
        account: agent.agent,
        name: agent.name,
    });
    Ok(SlotAskable::These(agents.collect()))
}

/// Sends the one op of the errand of `key`. The app refuses a second (`needs_gesture`), as to a
/// notifier that took over from the one that sent it, and how the first went is not known then.
async fn send(
    host: &Host,
    key: &str,
    call: impl Future<Output = Result<Call, Error>>,
) -> Option<Result<Submitted, Error>> {
    let sent = match call.await {
        Ok(call) => {
            let key = key.to_owned();
            host.ask::<SlotSend>(SlotOp { key, call }).await
        }
        Err(nobody_takes_it) => Err(nobody_takes_it),
    };
    let is_out_already = matches!(&sent, Err(refused) if refused.code == refusal::NEEDS_GESTURE);
    (!is_out_already).then_some(sent)
}

async fn ask(host: Host, chain: String, question: SlotQuestion) -> SlotDone {
    let SlotQuestion { key, account, text } = question;
    let question = Question {
        message_id: format!("ask-{key}"),
        agent: account,
        text: text.trim().to_owned(),
    };
    let end = match asked(host, &key, &question).await {
        Asked::Opened(opened) => SlotEnd::Done {
            link: opened.link(&chain).unwrap_or_default(),
            place: String::new(),
        },
        Asked::Refused(why) => SlotEnd::Refused(why),
        Asked::InDoubt => SlotEnd::InDoubt,
    };
    SlotDone { key, end }
}

async fn asked(host: Host, key: &str, question: &Question) -> Asked {
    let sent = if question.text.is_empty() {
        let agent = question.agent;
        let opens = host.addressed(questions_trait::act::Open { agent });
        send(&host, key, opens).await
    } else {
        match question_view::put(&host, question.message_id.clone()).await {
            Ok(Some(opened)) => return Asked::Opened(opened),
            Ok(None) => {}
            Err(_) => return Asked::InDoubt,
        }
        let asks = host.addressed(question_view::act_of(question, Talk::Going));
        send(&host, key, asks).await
    };
    match sent {
        Some(sent) => question_view::settled(host, question, sent).await,
        None => Asked::InDoubt,
    }
}

async fn post(host: Host, chain: String, report: SlotReport) -> SlotDone {
    let key = report.key.clone();
    let end = match posted(&host, &chain, report).await {
        Ok(end) => end,
        Err(refused) => SlotEnd::Refused(sentence(&refused)),
    };
    SlotDone { key, end }
}

async fn posted(host: &Host, chain: &str, report: SlotReport) -> Result<SlotEnd, Error> {
    let message_id = format!("report-{}", report.key);
    match posted_in(host, &message_id).await {
        Ok(Some(place)) => return Ok(reported(host, place).await),
        Ok(None) => {}
        Err(_) => return Ok(SlotEnd::InDoubt),
    }
    let place = where_reports_go(host, chain).await?;
    let post = Post {
        at: Address::of(place.clone()),
        message_id: message_id.clone(),
        said: Said::Blocks(vec![
            Block::paragraph(report.title),
            Block::Code {
                lang: None,
                text: report.details,
            },
        ]),
        author: None,
    };
    let posts = host.addressed(messaging_trait::act::Post(post));
    let undone = match send(host, &report.key, posts).await {
        Some(Ok(Submitted::Applied { .. })) => return Ok(reported(host, place).await),
        Some(Ok(Submitted::Refused { refusal, .. }) | Err(refusal)) => {
            SlotEnd::Refused(sentence(&refusal))
        }
        Some(Ok(Submitted::InDoubt { .. })) | None => SlotEnd::InDoubt,
    };
    match posted_in(host, &message_id).await {
        Ok(Some(place)) => Ok(reported(host, place).await),
        Ok(None) | Err(_) => Ok(undone),
    }
}

/// The conversation a message was posted in, once it is.
async fn posted_in(host: &Host, message_id: &str) -> Result<Option<Resource>, Error> {
    let asked = messaging_trait::ask::Message {
        message_id: message_id.to_owned(),
        reader: None,
    };
    let said = host.query(asked).await?;
    Ok(said.map(|said| said.at.resource))
}

/// A report that is there, and what the person knows its place by.
async fn reported(host: &Host, resource: Resource) -> SlotEnd {
    let rooms = host.seat(rooms_trait::NAME).await.ok();
    let is_room = rooms.is_some_and(|rooms| resource == rooms_trait::room(&rooms, &resource.id));
    let id = resource.id.clone();
    let label = talk::label(host, &Address::of(resource)).await;
    let title = label.ok().flatten().map_or(id, |label| label.title);
    SlotEnd::Done {
        link: String::new(),
        place: if is_room { format!("#{title}") } else { title },
    }
}

/// Where this network reads reports: the conversation its profile's `reports` links to, or without one
/// its room called qa.
async fn where_reports_go(host: &Host, chain: &str) -> Result<Resource, Error> {
    let names = vec![REPORTS.to_owned()];
    let entries = host.query(profile_trait::ask::Entries { names }).await?;
    match entries.into_iter().next().flatten() {
        None => the_qa_room(host).await,
        Some(Value::Text(link)) => the_linked(host, chain, &link).await,
        Some(Value::Blob { .. }) => Err(misplaced()),
    }
}

async fn the_linked(host: &Host, chain: &str, link: &str) -> Result<Resource, Error> {
    match talk::named(host, chain, link).await? {
        Some((at, None)) if at.anchor.is_empty() => Ok(at.resource),
        Some(_) | None => Err(misplaced()),
    }
}

async fn the_qa_room(host: &Host) -> Result<Resource, Error> {
    let rooms = host.query_all(|page| rooms_trait::ask::Named {
        starts: QA.to_owned(),
        page,
    });
    let is_qa = |room: &RoomName| room.name.rsplit('/').next() == Some(QA);
    let mut named_qa = rooms.await?.into_iter().filter(is_qa);
    match (named_qa.next(), named_qa.next()) {
        (Some(room), None) => {
            let keeper = host.seat(rooms_trait::NAME).await?;
            Ok(rooms_trait::room(&keeper, &room.id))
        }
        (None, _) => Err(nowhere(say!(this_network_has_no_open))),
        (Some(_), Some(_)) => Err(nowhere(say!(this_network_has_more_than))),
    }
}

fn misplaced() -> Error {
    nowhere(say!(what_this_network_says_of))
}

fn nowhere(why: &str) -> Error {
    Error::new(refusal::MALFORMED_REQUEST, why)
}

#[cfg(test)]
mod tests;
