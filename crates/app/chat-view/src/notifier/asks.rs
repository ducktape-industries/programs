//! The asks the notifier tells of, read as the Inbox reads them: chat's `Asks` as rooms' heads move. Each open
//! ask put to the reader is one notice, taken down once chat closes it, and the badge counts
//! those not waiting on their asker.
use std::collections::BTreeSet;

use crate::message::message_body;
use chat::view::Names;
use chat::{AskPlace, Block, MsgRow, PageRequest, Principal, asking};
use view::prelude::*;
use view::store;

use super::{Choice, Reader, log_refused, place_on_screen};
use crate::links;
use crate::names::direct_of_mine;

const PAGE: u64 = 200;

fn key(signer: &str) -> String {
    format!("asked/{signer}")
}

#[derive(Default)]
pub(super) struct Asked {
    kept: Option<Option<BTreeSet<(String, u64)>>>,
    open: Option<Vec<AskPlace>>,
    reading: bool,
    again: bool,
    pub(super) waiting: Option<i64>,
}

pub(super) fn tag(room: &str, seq: u64) -> String {
    crate::answered::tag(room, seq)
}

pub(super) fn asks_me(row: &MsgRow, me: u64) -> bool {
    asking::read(&row.blocks).is_some_and(|ask| ask.to.contains(&me))
}

fn notice(row: &MsgRow, me: u64, room: &str, chain: &str, names: &Names) -> Notification {
    let asker = names.author(&row.author);
    let title = match direct_of_mine(me, &row.channel_id) {
        true => format!("{asker} asks you"),
        false => format!("{asker} asks you in #{room}"),
    };
    let ask = asking::split(&row.blocks);
    let root = row.thread.unwrap_or(row.seq);
    let asker_mention = crate::names::mention_token(&row.author);
    let answers = (ask.as_ref())
        .map(|(ask, _)| crate::answered::offered(root, &asker_mention, ask))
        .unwrap_or_default();
    let body = ask.map_or_else(
        || row.text.clone(),
        |(ask, said_after)| question_and_what_follows(&ask.question, said_after, names),
    );
    Notification {
        title,
        body,
        tag: tag(&row.channel_id, row.seq),
        link: links::channel_link(chain, &row.channel_id, Some(row.seq)).unwrap_or_default(),
        attention: true,
        answers,
        ..Notification::default()
    }
}

fn question_and_what_follows(question: &str, said_after: &[Block], names: &Names) -> String {
    let said_after = message_body(said_after, names);
    let said_after = said_after.trim();
    match said_after.is_empty() {
        true => question.to_owned(),
        false => format!("{question}\n\n{said_after}"),
    }
}

impl Reader {
    pub(super) fn asks_in(&self, rooms: &BTreeSet<String>) -> bool {
        (self.asked.open.iter().flatten()).any(|place| rooms.contains(&place.channel_id))
    }

    pub(super) fn load_asked(&mut self, cx: &mut Context<Self>) {
        let kept = store::get::<BTreeSet<(String, u64)>>(&self.host, &key(&self.session.signer));
        self.load(
            kept,
            |notices, kept, cx| {
                let kept = kept.unwrap_or_else(|refusal| {
                    log_refused(cx, "the asks told of", &refusal);
                    None
                });
                notices.asked.kept = Some(kept);
                notices.settle_asks(cx);
            },
            cx,
        );
    }

    pub(super) fn load_asks(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        if self.asked.reading {
            self.asked.again = true;
            return;
        }
        self.asked.reading = true;
        let host = self.host.clone();
        let read = async move {
            let mut places = Vec::new();
            let mut after = None;
            loop {
                let page = host
                    .query(chat::ask::Asks {
                        account: me,
                        rows: 1,
                        page: PageRequest {
                            after,
                            limit: Some(PAGE),
                        },
                    })
                    .await?;
                places.extend(page.items);
                match page.next {
                    Some(next) => after = Some(next),
                    None => return Ok(places),
                }
            }
        };
        self.load(
            read,
            |notices, read, cx| {
                notices.asked.reading = false;
                match read {
                    Ok(places) => {
                        notices.asked.open = Some(places);
                        notices.settle_asks(cx);
                    }
                    Err(refusal) => log_refused(cx, "the asks waiting on the reader", &refusal),
                }
                if std::mem::take(&mut notices.asked.again) {
                    notices.load_asks(cx);
                }
            },
            cx,
        );
    }

    pub(super) fn settle_asks(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let (Some(kept), Some(open), Some(names), Some(rooms), Some(choices)) = (
            &mut self.asked.kept,
            &self.asked.open,
            &self.names,
            &self.rooms,
            &self.choices,
        ) else {
            return;
        };
        let first = kept.is_none();
        let told = kept.get_or_insert_with(BTreeSet::new);
        let chain = &self.session.chain_id;
        let mut now = BTreeSet::new();
        let mut waiting = 0;
        for place in open {
            let name = (rooms.iter())
                .find(|info| info.channel.id == place.channel_id)
                .map_or("", |info| info.channel.name.as_str());
            let last = place.rows.last();
            for row in &place.asks {
                let asked_back = last.is_some_and(|reply| {
                    reply.seq > row.seq && reply.author == Principal::Account(me)
                });
                waiting += i64::from(!asked_back);
                let at = (place.channel_id.clone(), row.seq);
                let choice = choices.get(&place.channel_id).copied().unwrap_or_default();
                let off = matches!(choice, Choice::Off);
                let quiet = off || place_on_screen(&self.screen, row);
                let tell = !first && !quiet && !told.contains(&at);
                if tell {
                    let post = notice(row, me, name, chain, names);
                    let title = super::tag(me, &place.channel_id, name, names);
                    super::tell(&self.host, self.about, post, &place.channel_id, title);
                }
                now.insert(at);
            }
        }
        for (room, seq) in told.difference(&now) {
            self.host.notify::<NotifySeen>(tag(room, *seq));
        }
        let moved = first || *told != now;
        *told = now;
        if moved {
            store::set(&self.host, &key(&self.session.signer), Some(&*told));
        }
        self.asked.waiting = Some(waiting);
        self.settle_badge(cx);
    }
}
