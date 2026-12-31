//! Capture-free discovery and explicit device-check intentions.
use std::collections::BTreeSet;

use crate::call::Known;
use crate::spot::Spot;
use crate::{Huddle, Screen, words};
use huddle_contract::{PublicRoom, Which};
use view::Paged;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Entry {
    pub(crate) rooms: Option<Paged<PublicRoom, Huddle>>,
    active: Reread<Vec<huddle_contract::Listed>>,
    /// The calls whose Leave has not ended yet: `active` still counts you in them.
    pub(crate) leaving: BTreeSet<String>,
    pub(crate) intent: Option<Intent>,
    inside: Option<Inside>,
}

struct Inside {
    joined: Option<Vec<u64>>,
    _followed: view::Standing,
}

impl Entry {
    pub(crate) fn active(&self) -> Vec<&huddle_contract::Listed> {
        let listed = self.active.ready().into_iter().flatten();
        listed
            .filter(|listed| !self.leaving.contains(&listed.id))
            .collect()
    }

    /// Which public huddles you are in is not read yet.
    fn still_reads_yours(&self) -> bool {
        self.active.is_loading()
    }

    /// Whether there is a public huddle to join is not known yet. The one you are leaving goes on if
    /// others are in it, and that is read once the Leave ended.
    pub(crate) fn still_reads_public(&self) -> bool {
        let is_first = self.rooms.as_ref().is_none_or(Paged::is_loading);
        let is_left_to_read = !self.leaving.is_empty() & self.to_join().is_empty();
        is_first | self.still_reads_yours() | is_left_to_read
    }

    /// The public huddles to join. One you are in stands among your active ones and nowhere else.
    pub(crate) fn to_join(&self) -> Vec<&PublicRoom> {
        if self.still_reads_yours() {
            return Vec::new();
        }
        let yours: BTreeSet<&String> = (self.active().into_iter())
            .map(|listed| &listed.id)
            .chain(&self.leaving)
            .collect();
        let rooms = self.rooms.iter().flat_map(Paged::rows);
        rooms.filter(|room| !yours.contains(&room.id)).collect()
    }

    pub(crate) fn public_said(&self) -> String {
        let rooms = self.rooms.iter().flat_map(Paged::rows);
        let public: BTreeSet<&String> = rooms.map(|room| &room.id).collect();
        let is_in_one = (self.active().iter()).any(|listed| public.contains(&listed.id));
        words::public_rooms(self.to_join().len(), is_in_one)
    }

    pub(crate) fn turns_back(&mut self) {
        self.intent = None;
        self.inside = None;
    }

    /// The Leave of `id` ended. Out of it, what `active` read before that is not shown again, nor is a
    /// list of public huddles that had no other.
    pub(crate) fn left(&mut self, id: &str, is_out: bool) {
        let had_no_other = self.to_join().is_empty();
        let is_done = self.leaving.remove(id) & is_out;
        if is_done & had_no_other {
            self.rooms = None;
        }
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
    At(Spot),
}

/// How a huddle to join is held, by which its check names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    Public(PublicRoom),
    At(Spot),
    /// One this account started.
    By(u64),
}

impl Held {
    fn named(&self) -> Option<u64> {
        match self {
            Self::By(caller) => Some(*caller),
            Self::Public(room) => Some(room.creator),
            Self::At(_) => None,
        }
    }

    fn spot(&self) -> Option<&Spot> {
        match self {
            Self::At(spot) => Some(spot),
            Self::Public(_) | Self::By(_) => None,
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
        self.entry.inside = match &intent {
            Intent::Join { id, .. } => Some(Inside {
                joined: None,
                _followed: cx.watch(
                    huddle_contract::ask::Call { id: id.clone() },
                    Self::who_is_inside,
                ),
            }),
            Intent::Private | Intent::NewPublic | Intent::At(_) => None,
        };
        self.entry.intent = Some(intent);
        self.turns_to_a_check(cx);
        self.list(cx);
        cx.notify();
    }

    fn who_is_inside(
        &mut self,
        read: Result<Option<huddle_contract::Call>, Error>,
        cx: &mut Context<Self>,
    ) {
        match (read, &mut self.entry.inside) {
            (Ok(call), Some(inside)) => inside.joined = call.map(|call| call.joined),
            (Ok(_), None) => {}
            (Err(refusal), _) => cx.log_refused("who is in the huddle", &refusal),
        }
    }

    pub(crate) fn complete_entry(&mut self, cx: &mut Context<Self>) {
        let inside = self.entry.inside.take();
        match self.entry.intent.take() {
            Some(Intent::NewPublic) => self.start_public(cx),
            Some(Intent::Join { id, held }) => {
                let known = Known {
                    spot: held.spot().cloned(),
                    held: Some(held),
                    joined: inside.and_then(|inside| inside.joined),
                };
                self.enter_call(id, known, cx);
                self.join_row(cx);
            }
            Some(Intent::At(spot)) => self.start_at(spot, Vec::new(), cx),
            Some(Intent::Private) | None => {}
        }
    }

    pub(crate) fn turns_to_a_check(&mut self, cx: &mut Context<Self>) {
        self.call_note = None;
        self.screen = Screen::Check;
        self.follow_entry(cx);
    }

    pub(crate) fn way_in(&self) -> String {
        match &self.entry.intent {
            None | Some(Intent::Private) => say!(start_private_huddle).to_owned(),
            Some(Intent::NewPublic) => say!(start_public_huddle).to_owned(),
            Some(Intent::At(spot)) => words::start_at(spot),
            Some(Intent::Join { held, .. }) => match held {
                Held::Public(room) => words::join_room(&self.room_title(room)),
                Held::At(spot) => words::join_at(spot),
                Held::By(caller) => self.return_to(*caller),
            },
        }
    }

    pub(crate) fn return_to(&self, caller: u64) -> String {
        match Some(caller) == self.session.account {
            true => say!(return_to_your_huddle).to_owned(),
            false => words::return_to(&self.name(caller)),
        }
    }

    pub(crate) fn room_title(&self, room: &PublicRoom) -> String {
        words::room_title(room.title.as_deref(), &self.name(room.creator))
    }

    /// [`way_in`](Self::way_in) as the check draws it: nothing while the name in it is being read.
    pub(crate) fn way_in_drawn(&self) -> String {
        let named = match &self.entry.intent {
            Some(Intent::Join { held, .. }) => held.named(),
            Some(Intent::Private | Intent::NewPublic | Intent::At(_)) | None => None,
        };
        match named.is_some_and(|account| self.name_read(account).is_none()) {
            true => String::new(),
            false => self.way_in(),
        }
    }

    /// What the huddle is held on, its title, or whose it is; none for one you started on nothing.
    pub(crate) fn goes_by(&self) -> Option<String> {
        let call = self.call.as_ref()?;
        if let Some(thing) = call.spot.as_ref().and_then(Spot::title) {
            return Some(thing.to_owned());
        }
        let held = call.held.as_ref()?;
        let someone = held
            .named()
            .filter(|who| Some(*who) != self.session.account)?;
        let name = self.name_read(someone)?;
        Some(match held {
            Held::Public(room) => words::room_title(room.title.as_deref(), &name),
            Held::By(_) | Held::At(_) => words::room_title(None, &name),
        })
    }

    pub(crate) fn room_called(&self) -> String {
        self.goes_by().unwrap_or_else(|| say!(huddle).to_owned())
    }

    pub(crate) fn way_in_on_the_button(&self) -> String {
        match &self.entry.intent {
            Some(Intent::Join {
                held: Held::Public(_),
                ..
            }) => say!(join).to_owned(),
            Some(Intent::Join {
                held: Held::At(Spot::Thing { .. }),
                ..
            }) => say!(join).to_owned(),
            Some(Intent::At(Spot::Thing { .. })) => say!(start_huddle).to_owned(),
            _ => self.way_in_drawn(),
        }
    }

    /// Who comes to know of a huddle about to start on something, said over the button that starts it.
    pub(crate) fn who_will_know(&self) -> Option<&'static str> {
        match &self.entry.intent {
            Some(Intent::At(Spot::Thing { .. })) => Some(say!(no_one_is_rung)),
            _ => None,
        }
    }

    /// What the huddle is held on and the link that opens it: somebody rung has it open nowhere yet.
    pub(crate) fn held_on(&self) -> Option<(String, String)> {
        let spot = self.call.as_ref()?.spot.as_ref()?;
        let link = spot.link(&self.session.chain_id)?;
        Some((spot.title()?.to_owned(), link))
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
        let still_counts_you_in_what_you_left = !self.entry.leaving.is_empty();
        let is_drawn = self.screen == Screen::Entry;
        if still_counts_you_in_what_you_left | !is_drawn {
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

    pub(crate) fn more_public(&mut self, cx: &mut Context<Self>) {
        if let Some(rooms) = &mut self.entry.rooms {
            rooms.more(cx);
            cx.notify();
        }
    }
}

fn public_rooms(cx: &mut Context<Huddle>) -> Paged<PublicRoom, Huddle> {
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
