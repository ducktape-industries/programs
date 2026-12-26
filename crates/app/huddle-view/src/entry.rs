//! Capture-free discovery and explicit device-check intentions.
use std::collections::BTreeSet;

use crate::{Huddle, Screen, words};
use huddle_contract::{Place, Which};
use view::Paged;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Entry {
    pub(crate) rooms: Option<Paged<huddle_contract::PublicRoom, Huddle>>,
    active: Reread<Vec<huddle_contract::Listed>>,
    /// The calls whose Leave has not ended yet: `active` still counts you in them.
    pub(crate) leaving: BTreeSet<String>,
    pub(crate) intent: Option<Intent>,
}

impl Entry {
    pub(crate) fn active(&self) -> Vec<&huddle_contract::Listed> {
        let listed = self.active.ready().into_iter().flatten();
        listed
            .filter(|listed| !self.leaving.contains(&listed.id))
            .collect()
    }

    /// The Leave of `id` ended. Out of it, what `active` read before that is not shown again.
    pub(crate) fn left(&mut self, id: &str, is_out: bool) {
        let is_done = self.leaving.remove(id) & is_out;
        if let Some(listed) = self.active.ready_mut().filter(|_| is_done) {
            listed.retain(|listed| listed.id != id);
        }
    }
}

/// What a press of the check's way in does; with none, it starts a private huddle.
pub(crate) enum Intent {
    Private,
    NewPublic,
    Join { id: String, held: Held },
    Place(Place),
}

/// How a huddle to join is held, by which its check names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    Public,
    Room,
    Thread,
    /// One you are in, started by this account.
    Yours(u64),
}

impl Held {
    pub(crate) fn at(place: &Place) -> Self {
        match place.thread {
            Some(_) => Self::Thread,
            None => Self::Room,
        }
    }
}

impl Huddle {
    pub(crate) fn prepare_entry(&mut self, intent: Intent, cx: &mut Context<Self>) {
        let cannot_join = self.session.account.is_none() && !matches!(intent, Intent::Private);
        if cannot_join {
            return;
        }
        self.hang_up(cx);
        self.leave_door(cx);
        self.entry.intent = Some(intent);
        self.screen = Screen::Check;
        self.follow_entry(cx);
        self.list(cx);
        cx.notify();
    }

    pub(crate) fn complete_entry(&mut self, cx: &mut Context<Self>) {
        match self.entry.intent.take() {
            Some(Intent::NewPublic) => self.start_public(cx),
            Some(Intent::Join { id, .. }) => {
                self.enter_call(id, None, cx);
                self.join_row(cx);
            }
            Some(Intent::Place(place)) => self.start_at(place, Vec::new(), cx),
            Some(Intent::Private) | None => {}
        }
    }

    /// What a press of the check's way in does, as its title and its button both say it.
    pub(crate) fn way_in(&self) -> String {
        match &self.entry.intent {
            None | Some(Intent::Private) => words::START_PRIVATE.to_owned(),
            Some(Intent::NewPublic) => words::START_PUBLIC.to_owned(),
            Some(Intent::Place(place)) => words::start_in(place),
            Some(Intent::Join { held, .. }) => match held {
                Held::Public => words::JOIN_PUBLIC.to_owned(),
                Held::Room => words::JOIN_IN_ROOM.to_owned(),
                Held::Thread => words::JOIN_IN_THREAD.to_owned(),
                Held::Yours(caller) => words::return_to(&self.name(*caller)),
            },
        }
    }

    /// [`way_in`](Self::way_in) as the check draws it: nothing while the name in it is being read.
    pub(crate) fn way_in_drawn(&self) -> String {
        let caller = match &self.entry.intent {
            Some(Intent::Join {
                held: Held::Yours(caller),
                ..
            }) => Some(*caller),
            _ => None,
        };
        match caller.is_some_and(|caller| self.name_read(caller).is_none()) {
            true => String::new(),
            false => self.way_in(),
        }
    }

    /// The huddles to browse are drawn: who reads is known, and no link is on its way into a call.
    pub(crate) fn browses(&self) -> bool {
        let is_open = self.screen == Screen::Entry;
        is_open & self.session_heard & self.arriving.is_none()
    }

    pub(crate) fn follow_entry(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            self.entry.rooms = None;
            self.entry.active = Reread::default();
            return;
        }
        if self.screen != Screen::Entry {
            if let Some(rooms) = &mut self.entry.rooms {
                rooms.rest();
            }
            self.entry.active.rest();
            return;
        }
        match &mut self.entry.rooms {
            Some(rooms) => rooms.reread(cx),
            None => self.entry.rooms = Some(public_rooms(cx)),
        }
        self.read_active(cx);
    }

    fn read_active(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            self.entry.active = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.entry.active,
            move |_, reading| {
                let open = crate::call::calls_of(reading.host(), account, Which::Open);
                async move {
                    let mut open = open.await?;
                    open.retain(|listed| listed.call.joined.contains(&account));
                    Ok(open)
                }
            },
            Self::read_active,
        );
    }

    pub(crate) fn refresh_public(&mut self, cx: &mut Context<Self>) {
        self.follow_entry(cx);
        cx.notify();
    }

    pub(crate) fn more_public(&mut self, cx: &mut Context<Self>) {
        if let Some(rooms) = &mut self.entry.rooms {
            rooms.more(cx);
            cx.notify();
        }
    }
}

fn public_rooms(cx: &mut Context<Huddle>) -> Paged<huddle_contract::PublicRoom, Huddle> {
    Paged::new(
        |reading, after| {
            let page = reading.host().query(huddle_contract::ask::PublicRooms {
                page: store::PageRequest { after, limit: None },
            });
            async move { page.await.map(|page| (page.items, page.next)) }
        },
        |view: &mut Huddle| view.entry.rooms.as_mut(),
        cx,
    )
}
