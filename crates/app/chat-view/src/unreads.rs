//! The Unreads page's model: every timeline and thread the device's read positions leave unread,
//! read from chat's `Unreads` and asked again whenever the positions or heads it was asked by move.
use chat::{ReadPosition, UnreadPlace};
use view::prelude::*;

use crate::{Chat, Page};

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Asked {
    rooms: Vec<(String, ReadPosition, u64)>,
    rows: u32,
    reach: Option<u64>,
}

impl Asked {
    fn positions(&self) -> Vec<(String, ReadPosition)> {
        (self.rooms.iter())
            .map(|(room, position, _)| (room.clone(), position.clone()))
            .collect()
    }
}

#[derive(Default)]
pub(crate) struct Unreads {
    pub(crate) shown: bool,
    pub(crate) for_me: bool,
    pub(crate) places: Loadable<Vec<UnreadPlace>>,
    pub(crate) next: Option<Vec<u8>>,
    reach: Option<u64>,
    asked: Option<Asked>,
    more: Option<Task<()>>,
}

pub(crate) fn rows_shown(touch: bool) -> u32 {
    match touch {
        true => 2,
        false => 3,
    }
}

pub(crate) fn last_seq(place: &UnreadPlace) -> u64 {
    place.rows.last().map_or(place.first, |row| row.seq)
}

impl Chat {
    pub(crate) fn open_unreads(&mut self) {
        self.search_clear();
        self.create = None;
        if self.room.is_some() {
            self.close_room();
        }
        self.unreads.shown = true;
    }

    pub(crate) fn close_unreads(&mut self) {
        self.unreads = Default::default();
    }

    pub(crate) fn open_unread_place(&mut self, room: String, first: u64, cx: &mut Context<Self>) {
        self.create = None;
        self.search_clear();
        self.open_at(room, first, cx);
    }

    pub(crate) fn mark_unread_places(
        &mut self,
        places: Vec<(String, Option<u64>, u64)>,
        cx: &mut Context<Self>,
    ) {
        for (room, thread, to) in &places {
            if let Some(position) = self.reads.places.positions.get_mut(room) {
                position.advance(*thread, *to);
                let timeline = position.timeline;
                if thread.is_none() {
                    self.reads.cursors.insert(room.clone(), timeline);
                }
            }
            self.read_place_notices(room, *thread, cx);
        }
        if let Some(shown) = self.unreads.places.ready_mut() {
            shown.retain(|place| {
                let marked = |(room, thread, _): &(String, Option<u64>, u64)| {
                    *room == place.channel_id && *thread == place.thread
                };
                !places.iter().any(marked)
            });
        }
        self.save_reads(cx);
        self.count_reads(cx);
        cx.notify();
    }

    pub(crate) fn mark_all_unreads(&mut self, cx: &mut Context<Self>) {
        let for_me = self.unreads.for_me;
        let places = (self.unreads.places.ready().into_iter().flatten())
            .filter(|place| !for_me || place.meant > 0)
            .map(|place| (place.channel_id.clone(), place.thread, last_seq(place)))
            .collect();
        self.mark_unread_places(places, cx);
    }

    pub(crate) fn retry_unreads(&mut self) {
        self.unreads.asked = None;
    }

    pub(crate) fn settle_unreads(&mut self, touch: bool, cx: &mut Context<Self>) {
        let on_screen = match touch {
            true => *self.pages().top() == Page::Unreads,
            false => self.room.is_none() && self.search.query.is_empty(),
        };
        let showing = self.unreads.shown && on_screen;
        if !showing {
            return;
        }
        let (Some(account), Some(rooms)) = (self.my_account(), self.unread_positions()) else {
            return;
        };
        let asked = Asked {
            rooms,
            rows: rows_shown(touch),
            reach: self.unreads.reach,
        };
        if self.unreads.asked.as_ref() == Some(&asked) {
            return;
        }
        self.unreads.asked = Some(asked.clone());
        self.unreads.more = None;
        if asked.rooms.is_empty() {
            self.unreads.places = Loadable::Ready(Vec::new());
            self.unreads.next = None;
            return;
        }
        let ask = chat::ask::Unreads {
            account,
            rooms: asked.positions(),
            rows: asked.rows,
            page: chat::PageRequest {
                after: None,
                limit: asked.reach,
            },
        };
        let task = cx.land(cx.host().query(ask), |chat, answer, cx| {
            match answer {
                Ok(page) => {
                    chat.unreads.places = Loadable::Ready(page.items);
                    chat.unreads.next = page.next;
                }
                Err(refusal) => chat.unreads.places = Loadable::Failed(refusal),
            }
            cx.notify();
        });
        self.unreads.places = match self.unreads.places.take() {
            Loadable::Ready(places) | Loadable::Reloading(places, _) => {
                Loadable::Reloading(places, task)
            }
            _ => Loadable::Loading(task),
        };
    }

    pub(crate) fn more_unreads(&mut self, cx: &mut Context<Self>) {
        let account = self.my_account();
        let (Some(account), Some(after), Some(asked)) = (
            account,
            self.unreads.next.clone(),
            self.unreads.asked.clone(),
        ) else {
            return;
        };
        let ask = chat::ask::Unreads {
            account,
            rooms: asked.positions(),
            rows: asked.rows,
            page: chat::PageRequest {
                after: Some(after),
                limit: None,
            },
        };
        let task = cx.land(cx.host().query(ask), |chat, answer, cx| {
            chat.unreads.more = None;
            let page = match answer {
                Ok(page) => page,
                Err(refusal) => return cx.log_refused("more unread places", &refusal),
            };
            let Some(places) = chat.unreads.places.ready_mut() else {
                return;
            };
            places.extend(page.items);
            let reach = Some(places.len() as u64);
            chat.unreads.next = page.next;
            chat.unreads.reach = reach;
            if let Some(asked) = &mut chat.unreads.asked {
                asked.reach = reach;
            }
            cx.notify();
        });
        self.unreads.more = Some(task);
    }
}
