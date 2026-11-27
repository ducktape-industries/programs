//! Chat's answer to `notify.lists`: the session account's rooms as chat's room list holds them (its
//! seats and the rooms holding what is meant for it), in its reader's order, then its direct rooms
//! newest first; each open ask is answered again whenever its rows move.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::Principal;
use view::methods::{AnswerList, ListAsks, ListRow, WatchListAsks, refusal};
use view::prelude::*;
use view::store;

use super::{ChatNotices, MeantRooms, log_refused, tag};
use crate::ChannelInfo;
use crate::rooms::{DmHeads, Entry, held, in_order, newest};

// The open asks, and what the session account's list is read from beside the names and rooms.
#[derive(Default)]
pub(super) struct Lists {
    asks: ListAsks,
    era: u64,
    seated: Option<BTreeSet<String>>,
    seated_for: Option<Rc<Vec<ChannelInfo>>>,
    seating: bool,
    order: Option<Vec<Entry>>,
    ordering: bool,
    order_again: bool,
    meant: BTreeSet<String>,
    heads: DmHeads,
    failed: BTreeMap<&'static str, String>,
}

impl Lists {
    // The open asks alone, for a reader or a network the rest was read for no longer.
    pub(super) fn kept(self) -> Self {
        Self {
            asks: self.asks,
            era: self.era + 1,
            ..Self::default()
        }
    }
}

impl ChatNotices {
    pub(super) fn follow_list_asks(cx: &mut Context<Self>) {
        cx.follow::<WatchListAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.lists.asks.heard(asked);
                notices.lists_moved(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the list asks", &refused),
        })
        .detach();
    }

    pub(super) fn lists_landed(&mut self, what: &'static str, cx: &mut Context<Self>) {
        self.lists.failed.remove(what);
        self.lists_moved(cx);
    }

    pub(super) fn lists_refused(
        &mut self,
        what: &'static str,
        refused: &Error,
        cx: &mut Context<Self>,
    ) {
        (self.lists.failed).insert(what, format!("{what}: {refused}"));
        self.answer_lists(cx);
    }

    pub(super) fn order_moved(&mut self, cx: &mut Context<Self>) {
        match self.lists.asks.is_empty() {
            true => self.lists.order = None,
            false => self.read_order(cx),
        }
    }

    pub(super) fn meant_moved(&mut self, meant: &MeantRooms, cx: &mut Context<Self>) {
        let seat = (&self.session.signer, self.session.account);
        if self.fanned || (&meant.seat.0, meant.seat.1) != seat {
            return;
        }
        self.lists.meant = meant.rooms.clone();
        self.answer_lists(cx);
    }

    pub(super) fn lists_moved(&mut self, cx: &mut Context<Self>) {
        if self.lists.asks.is_empty() {
            return;
        }
        if self.lists.order.is_none() {
            self.read_order(cx);
        }
        self.read_seated(cx);
        self.read_dm_heads(cx);
        self.answer_lists(cx);
    }

    // A read of this era's list: what lands after the seat or network moved is dropped.
    fn load_list<T: 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let era = self.lists.era;
        let land = move |notices: &mut Self, answer, cx: &mut Context<Self>| {
            if notices.lists.era == era {
                land(notices, answer, cx);
            }
        };
        self.load(work, land, cx);
    }

    fn answer_lists(&mut self, cx: &mut Context<Self>) {
        let answers = match self.listed() {
            Some(Ok(rows)) => self.lists.asks.answers(Ok(rows.as_slice())),
            Some(Err(why)) => self.lists.asks.answers(Err(why.as_str())),
            None => return,
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
    }

    // The list as it stands, or why it cannot be read; none while a part is still to come.
    fn listed(&self) -> Option<Result<Vec<ListRow>, String>> {
        let Some(me) = self.session.account else {
            return Some(Ok(Vec::new()));
        };
        let lists = &self.lists;
        let (Some(names), Some(rooms), Some(seated), Some(order)) =
            (&self.names, &self.rooms, &lists.seated, &lists.order)
        else {
            return lists.failed.values().next().cloned().map(Err);
        };
        let listed = |info: &ChannelInfo| {
            let id = &info.channel.id;
            seated.contains(id) || lists.meant.contains(id)
        };
        let mut list = held(rooms.iter(), listed, Some(me), names);
        lists.heads.newest_first(&mut list.dms);
        let row = |info: &ChannelInfo| ListRow {
            item: info.channel.id.clone(),
            title: tag(me, &info.channel.id, &info.channel.name, names),
        };
        let channels = in_order(&list.channels, order).into_iter().map(row);
        Some(Ok(channels
            .chain(list.dms.iter().map(|dm| row(dm.info)))
            .collect()))
    }

    fn read_order(&mut self, cx: &mut Context<Self>) {
        let signer = self.session.signer.clone();
        if signer.is_empty() {
            self.lists.order = Some(Vec::new());
            return;
        }
        if self.lists.ordering {
            self.lists.order_again = true;
            return;
        }
        self.lists.ordering = true;
        let host = cx.host();
        let read = async move { store::get::<Vec<Entry>>(&host, &super::order_key(&signer)).await };
        self.load_list(
            read,
            |notices, order, cx| {
                notices.lists.ordering = false;
                match order {
                    Ok(order) => {
                        notices.lists.order = Some(order.unwrap_or_default());
                        notices.lists_landed("the room order", cx);
                    }
                    Err(refused) => notices.lists_refused("the room order", &refused, cx),
                }
                if std::mem::take(&mut notices.lists.order_again) {
                    notices.read_order(cx);
                }
            },
            cx,
        );
    }

    // The seats of the account among the rooms as they last landed, read again once they move.
    fn read_seated(&mut self, cx: &mut Context<Self>) {
        let Some(rooms) = self.rooms.clone() else {
            return;
        };
        let current = (self.lists.seated_for.as_ref()).is_some_and(|at| Rc::ptr_eq(at, &rooms));
        if self.lists.seating || current {
            return;
        }
        let Some(principal) = Principal::writer(self.session.account) else {
            return;
        };
        self.lists.seating = true;
        self.lists.seated_for = Some(rooms.clone());
        let channel_ids: Vec<String> = (rooms.iter())
            .filter(|info| !chat::is_direct(&info.channel.id))
            .map(|info| info.channel.id.clone())
            .collect();
        let host = cx.host();
        let read = async move {
            match channel_ids.is_empty() {
                true => Ok(Vec::new()),
                false => {
                    (host.query(chat::ask::Seated {
                        principal,
                        channel_ids,
                    }))
                    .await
                }
            }
        };
        self.load_list(
            read,
            |notices, seated, cx| {
                notices.lists.seating = false;
                match seated {
                    Ok(seated) => {
                        notices.lists.seated = Some(seated.into_iter().collect());
                        notices.lists_landed("the seats", cx);
                    }
                    Err(refused) => {
                        notices.lists.seated_for = None;
                        notices.lists_refused("the seats", &refused, cx);
                    }
                }
            },
            cx,
        );
    }

    fn read_dm_heads(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(rooms)) = (self.session.account, self.rooms.clone()) else {
            return;
        };
        let viewer: Vec<Principal> = Principal::writer(Some(me)).into_iter().collect();
        for (id, seq) in self.lists.heads.moved(me, rooms.iter()) {
            let read = newest(cx.host(), id.clone(), seq, viewer.clone());
            let landing = id.clone();
            let task = cx.land(read, move |notices, time, cx| {
                let time = time.unwrap_or_else(|refused| {
                    log_refused(cx, "a direct room's newest message", &refused);
                    None
                });
                if notices.lists.heads.landed(&landing, seq, time) {
                    notices.answer_lists(cx);
                }
            });
            self.lists.heads.reading(&id, seq, task);
        }
    }
}
