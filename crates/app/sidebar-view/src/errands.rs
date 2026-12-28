//! What the person pressed in the app itself for this network, which its sidebar's notifier does:
//! whom they can ask, each question they send one of them, and each report of a view that stopped.
//! The app draws both and names no program; it hands each under a key that a retry keeps, so what was
//! posted once is found and never posted again. An errand is the account's that pressed it, and ends
//! with its seat.
use std::collections::BTreeMap;

use chat_contract::RoomName;
use conversations_contract::{Address, Block, Resource};
use harness_contract::PageRequest;
use profile_contract::Value;
use quickchat_ask::{Asked, Question};
use view::design::sentence;
use view::methods::{
    Call, EndSlotErrand, Session, SetSlotAskable, SlotAskable, SlotAskee, SlotDone, SlotEnd,
    SlotOp, SlotQuestion, SlotReport, SlotSend, Submitted, WatchSlotQuestions, WatchSlotReports,
    refusal,
};
use view::prelude::*;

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
        if is_another | (before.runs_as != session.runs_as) {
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
        let quickchat = errands.session.runs_as(quickchat_contract::PROGRAM);
        let quickchat = quickchat.to_owned();
        errands.askable = Some(cx.keep(
            move |_, reading| askable(reading.host(), account, quickchat.clone()),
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
        let chat = session.runs_as(chat_contract::PROGRAM);
        let quickchat = session.runs_as(quickchat_contract::PROGRAM);
        out.retain(|key, _| {
            let asked = questions.iter().map(|question| &question.key);
            asked
                .chain(reports.iter().map(|report| &report.key))
                .any(|open| open == key)
        });
        for question in questions {
            if !out.contains_key(&question.key) {
                let chain = session.chain_id.clone();
                let answer = ask(cx.host(), chain, quickchat.to_owned(), question.clone());
                let doing = cx.hear(answer, Self::errand_done);
                out.insert(question.key.clone(), Some(doing));
            }
        }
        for report in reports {
            if !out.contains_key(&report.key) {
                let answer = post(cx.host(), chat.to_owned(), report.clone());
                let doing = cx.hear(answer, Self::errand_done);
                out.insert(report.key.clone(), Some(doing));
            }
        }
    }

    fn errand_done(&mut self, done: SlotDone, cx: &mut Context<Self>) {
        cx.host().notify::<EndSlotErrand>(done);
    }
}

async fn askable(host: Host, account: u64, quickchat: String) -> Result<SlotAskable, Error> {
    let (_, running, _) = host.query(programs_contract::ask::Roster).await?;
    let takes_questions = running.iter().any(|entry| entry.program == quickchat);
    if !takes_questions {
        return Ok(SlotAskable::Nobody);
    }
    let agents =
        host.query_all(|page: PageRequest| harness_contract::ask::Askable { account, page });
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
    target: &str,
    op: &impl borsh::BorshSerialize,
) -> Option<Result<Submitted, Error>> {
    let call = Call {
        target: target.to_owned(),
        body: abi::encode(op),
    };
    let op = SlotOp {
        key: key.to_owned(),
        call,
    };
    let sent = host.ask::<SlotSend>(op).await;
    let is_out_already = matches!(&sent, Err(refused) if refused.code == refusal::NEEDS_GESTURE);
    (!is_out_already).then_some(sent)
}

async fn ask(host: Host, chain: String, runs_as: String, question: SlotQuestion) -> SlotDone {
    let SlotQuestion { key, account, text } = question;
    let question = Question {
        message_id: format!("ask-{key}"),
        agent: account,
        text: text.trim().to_owned(),
    };
    let end = match asked(host, &runs_as, &key, &question).await {
        Asked::Opened(quickchat) => SlotEnd::Done {
            link: link_to(&chain, quickchat).unwrap_or_default(),
            place: String::new(),
        },
        Asked::Refused(why) => SlotEnd::Refused(why),
        Asked::InDoubt => SlotEnd::InDoubt,
    };
    SlotDone { key, end }
}

async fn asked(host: Host, runs_as: &str, key: &str, question: &Question) -> Asked {
    let op = if question.text.is_empty() {
        let agent = question.agent;
        quickchat_contract::Op::Open { agent }
    } else {
        match quickchat_ask::posted(&host, runs_as, question.message_id.clone()).await {
            Ok(Some(quickchat)) => return Asked::Opened(quickchat),
            Ok(None) => quickchat_ask::op(question),
            Err(_) => return Asked::InDoubt,
        }
    };
    match send(&host, key, quickchat_contract::PROGRAM, &op).await {
        Some(sent) => quickchat_ask::settled(host, runs_as, question, sent).await,
        None => Asked::InDoubt,
    }
}

fn link_to(chain: &str, quickchat: u64) -> Option<String> {
    ducklink::mint(
        chain,
        quickchat_contract::PROGRAM,
        &[&quickchat.to_string()],
    )
}

async fn post(host: Host, chat: String, report: SlotReport) -> SlotDone {
    let key = report.key.clone();
    let end = match posted(&host, &chat, report).await {
        Ok(end) => end,
        Err(refused) => SlotEnd::Refused(sentence(&refused)),
    };
    SlotDone { key, end }
}

async fn posted(host: &Host, chat: &str, report: SlotReport) -> Result<SlotEnd, Error> {
    let message_id = format!("report-{}", report.key);
    match posted_in(host, &message_id).await {
        Ok(Some(place)) => return Ok(reported(host, chat, place).await),
        Ok(None) => {}
        Err(_) => return Ok(SlotEnd::InDoubt),
    }
    let place = where_reports_go(host, chat).await?;
    let op = conversations_contract::Op::Post {
        at: Address::of(place.clone()),
        message_id: message_id.clone(),
        blocks: vec![
            Block::paragraph(report.title),
            Block::Code {
                lang: None,
                text: report.details,
            },
        ],
        in_timeline: false,
    };
    let undone = match send(host, &report.key, conversations_contract::PROGRAM, &op).await {
        Some(Ok(Submitted::Applied { .. })) => return Ok(reported(host, chat, place).await),
        Some(Ok(Submitted::Refused { refusal, .. }) | Err(refusal)) => {
            SlotEnd::Refused(sentence(&refusal))
        }
        Some(Ok(Submitted::InDoubt { .. })) | None => SlotEnd::InDoubt,
    };
    match posted_in(host, &message_id).await {
        Ok(Some(place)) => Ok(reported(host, chat, place).await),
        Ok(None) | Err(_) => Ok(undone),
    }
}

/// The conversation a message was posted in, once it is.
async fn posted_in(host: &Host, message_id: &str) -> Result<Option<Resource>, Error> {
    let message_id = message_id.to_owned();
    let asked = conversations_contract::ask::MessageById { message_id };
    let row = host.query(asked).await?;
    Ok(row.and_then(|row| Resource::of_key(&row.root_key)))
}

/// A room of the network's chat, which runs as `chat` there.
fn room_of(chat: &str, id: &str) -> Resource {
    Resource {
        program: chat.to_owned(),
        ..chat_contract::resource(id)
    }
}

/// A report that is there, and what the person knows its place by.
async fn reported(host: &Host, chat: &str, resource: Resource) -> SlotEnd {
    let is_room = resource == room_of(chat, &resource.id);
    let id = resource.id.clone();
    let asked = conversations_contract::ask::Label { resource };
    let label = host.query(asked).await.ok().flatten();
    let title = label.map_or(id, |label| label.title);
    SlotEnd::Done {
        link: String::new(),
        place: if is_room { format!("#{title}") } else { title },
    }
}

/// Where this network reads reports: the conversation its profile's `reports` links to, or without one
/// its room called qa.
async fn where_reports_go(host: &Host, chat: &str) -> Result<Resource, Error> {
    let names = vec![REPORTS.to_owned()];
    let entries = host.query(profile_contract::ask::Entries { names }).await?;
    match entries.into_iter().find_map(|(_, entry)| entry) {
        None => the_qa_room(host, chat).await,
        Some(entry) => match entry.value {
            Value::Text(link) => the_linked(host, link).await,
            Value::Blob { .. } => Err(misplaced()),
        },
    }
}

async fn the_linked(host: &Host, link: String) -> Result<Resource, Error> {
    let asked = conversations_contract::ask::Linked { link };
    match host.query(asked).await? {
        Some((resource, None)) => Ok(resource),
        Some((_, Some(_))) | None => Err(misplaced()),
    }
}

async fn the_qa_room(host: &Host, chat: &str) -> Result<Resource, Error> {
    let rooms = host.query_all(|page| chat_contract::ask::RoomsNamed {
        starts: QA.to_owned(),
        page,
    });
    let is_qa = |room: &RoomName| room.name.rsplit('/').next() == Some(QA);
    let mut rooms = rooms.await?.into_iter().filter(is_qa);
    match (rooms.next(), rooms.next()) {
        (Some(room), None) => Ok(room_of(chat, &room.id)),
        (None, _) => Err(nowhere(says!(
            "This network has no open #qa channel.",
            "이 네트워크에 열린 #qa 채널이 없습니다."
        ))),
        (Some(_), Some(_)) => Err(nowhere(says!(
            "This network has more than one open #qa channel.",
            "이 네트워크에 열린 #qa 채널이 둘 이상입니다."
        ))),
    }
}

fn misplaced() -> Error {
    nowhere(says!(
        "What this network says of where reports go names no conversation on it.",
        "이 네트워크가 신고를 받는 곳으로 정한 링크가 이 네트워크의 대화를 가리키지 않습니다."
    ))
}

fn nowhere(why: &str) -> Error {
    Error::new(refusal::MALFORMED_REQUEST, why)
}

#[cfg(test)]
mod tests;
