//! Who sits in the open room, read as far as its details are scrolled, how many do, and which of
//! the people the Add sheet found sit there already.
use std::collections::BTreeMap;

use chat_contract::{MemberRow, PageRequest, Principal, ask};
use view::Paged;
use view::prelude::*;

use crate::{Chat, DetailsSheet};

/// What stands under the details' head and over their foot, line by line: a member, or the one
/// line that says why no more are listed.
type Under = Option<Principal>;

pub(crate) enum Line {
    Head,
    Member(Principal),
    More,
    Nobody,
    Foot,
}

pub(crate) struct Seats {
    members: Paged<MemberRow, Chat>,
    under: Vec<Under>,
    pub(crate) lines: ListState,
}

impl Seats {
    fn read(id: String, cx: &mut Context<Chat>) -> Seats {
        let ask = move |reading: &Reading, after| {
            let page = reading.host().query(ask::Members {
                channel_id: id.clone(),
                page: PageRequest { after, limit: None },
            });
            async move {
                let page = page.await?;
                Ok((page.items, page.next))
            }
        };
        let members = Paged::new(ask, |chat| Some(&mut seats_of(chat)?.members), cx);
        let under = vec![None];
        let lines = ListState::new(1 + under.len() + 1, ListAlignment::Top, px(0.));
        lines.set_scroll_handler(|_, _, _| {});
        Seats {
            members: members.on_moved(|chat: &mut Chat, _| {
                if let Some(seats) = seats_of(chat) {
                    seats.members_moved();
                }
            }),
            under,
            lines,
        }
    }

    fn members_moved(&mut self) {
        let members = self.members.rows().iter();
        let mut now: Vec<Under> = members.map(|row| Some(row.principal.clone())).collect();
        if now.is_empty() | self.members.goes_on() {
            now.push(None);
        }
        let before = std::mem::replace(&mut self.under, now);
        let now = &self.under;
        let same = |(before, now): &(&Under, &Under)| before == now;
        let kept = before.iter().zip(now).take_while(same).count();
        let moved = before.len().min(now.len()) - kept;
        let ends = before.iter().rev().zip(now.iter().rev()).take(moved);
        let ends = ends.take_while(same).count();
        let replaced = 1 + kept..1 + before.len() - ends;
        self.lines.splice(replaced, now.len() - ends - kept);
    }

    pub(crate) fn line(&self, index: usize) -> Line {
        let Some(at) = index.checked_sub(1) else {
            return Line::Head;
        };
        match self.under.get(at) {
            Some(Some(principal)) => Line::Member(principal.clone()),
            Some(None) if self.members.goes_on() => {
                self.members.show(at..at + 1);
                Line::More
            }
            Some(None) => Line::Nobody,
            None => Line::Foot,
        }
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.members.is_loading()
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        self.members.failed()
    }
}

fn seats_of(chat: &mut Chat) -> Option<&mut Seats> {
    chat.details.as_mut()?.seats.as_mut()
}

impl Chat {
    pub(crate) fn settle_seats(&mut self, cx: &mut Context<Self>) {
        let room = self.room.as_ref().map(|room| room.id.clone());
        let Some(id) = room.filter(|id| crate::place::is_room(id)) else {
            return;
        };
        if self.channels.rests() {
            return;
        }
        let shows_how_many = cx.touch() & !chat_contract::is_direct(&id);
        if shows_how_many {
            self.count_seats(id.clone(), cx);
        }
        if let Some(details) = self.details.as_mut().filter(|it| it.seats.is_none()) {
            details.seats = Some(Seats::read(id.clone(), cx));
        }
        self.ask_who_sits_here(id, cx);
        self.settle_sealable(cx);
    }

    fn count_seats(&mut self, id: String, cx: &mut Context<Self>) {
        let asked = ask::MemberCounts {
            channel_ids: vec![id],
        };
        cx.stand(
            self,
            |chat| &mut crate::room::room_of(chat).seated,
            asked,
            |counts| counts.into_iter().sum(),
            |chat, cx| {
                let seated = chat.room.as_ref().map(|room| &room.seated);
                if let Some(refusal) = seated.and_then(|seated| seated.failed()) {
                    cx.log_refused("how many joined the room", refusal);
                }
            },
        );
    }

    fn ask_who_sits_here(&mut self, id: String, cx: &mut Context<Self>) {
        let adding = (self.details.as_ref()).filter(|it| it.sheet == Some(DetailsSheet::Add));
        let Some(details) = adding else { return };
        let found = self
            .people
            .finds(&details.member_draft.text(), self.names());
        let accounts: Vec<u64> = found.into_iter().map(|face| face.number).collect();
        if accounts.is_empty() {
            return;
        }
        let asked = ask::InRoom {
            kind: chat_contract::ROOM.to_owned(),
            id,
            accounts: accounts.clone(),
        };
        cx.stand(
            self,
            |chat| &mut chat.details.get_or_insert_default().sit_here,
            asked,
            move |seated| {
                let sits = |account: &u64| (*account, seated.contains(account));
                accounts.iter().map(sits).collect::<BTreeMap<_, _>>()
            },
            |chat, cx| {
                let sit_here = chat.details.as_ref().map(|details| &details.sit_here);
                if let Some(refusal) = sit_here.and_then(|sit_here| sit_here.failed()) {
                    cx.log_refused("who of the people found sits in the room", refusal);
                }
            },
        );
    }
}

impl crate::Details {
    pub(crate) fn may_seat(&self, account: u64) -> bool {
        match self.sit_here.ready() {
            Some(sit_here) => sit_here.get(&account) == Some(&false),
            None => self.sit_here.failed().is_some(),
        }
    }
}
