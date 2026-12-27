//! The list open over what is picked from it: the field a part is read from, how often a feed is
//! read, the room it tells or the agent asked about it. One is open at a time. Rooms and agents are
//! found by the text typed, the rest are narrowed by it.
use chat_contract::RoomName;
use feeds_contract::{PageRequest, Part};
use harness_contract::AskableAgent;
use view::prelude::*;

use crate::{Feeds, PAGE, Route};

/// How often a feed may be read, in minutes.
pub(crate) const EVERY: [u32; 6] = [5, 15, 30, 60, 360, 1_440];

/// Those a text finds, with the text.
pub(crate) type Found<T> = (String, Vec<T>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Part(Part),
    Reads,
    Tells,
    Agent,
}

impl What {
    pub(crate) fn id(self) -> &'static str {
        match self {
            What::Part(part) => match part {
                Part::Id => "feeds-part-id",
                Part::Title => "feeds-part-title",
                Part::Words => "feeds-part-words",
                Part::Who => "feeds-part-who",
                Part::At => "feeds-part-at",
                Part::Created => "feeds-part-created",
                Part::Changed => "feeds-part-changed",
                Part::State => "feeds-part-state",
                Part::Link => "feeds-part-link",
            },
            What::Reads => "feeds-reads",
            What::Tells => "feeds-tells",
            What::Agent => "feeds-ask-agent",
        }
    }
}

pub(crate) struct Picking {
    pub(crate) what: What,
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
    /// The text entered: the first it finds is picked once that is known.
    entered: Option<String>,
}

impl Picking {
    pub(crate) fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

/// Whom or what an open list offers, by the text typed.
fn answered<T>(found: &Reread<Found<T>>, typed: &str) -> bool {
    let found = found.ready();
    found.is_some_and(|(text, _)| text == typed)
}

impl Feeds {
    pub(crate) fn picks(&self, what: What) -> Option<&Picking> {
        self.picking.as_ref().filter(|open| open.what == what)
    }

    pub(crate) fn toggle_picker(&mut self, what: What, active: usize, cx: &mut Context<Self>) {
        if self.picks(what).is_some() {
            return self.close_picker(cx);
        }
        let scroll = UniformListScrollHandle::default();
        scroll.scroll_to_item(active, ScrollStrategy::Nearest);
        self.picking = Some(Picking {
            what,
            over: None,
            active,
            search: TextField::default(),
            scroll,
            entered: None,
        });
        cx.notify();
    }

    pub(crate) fn place_picker(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        if let Some(open) = unplaced {
            open.over = Some(over);
            window.focus(design::picker_search(open.what.id()));
            cx.notify();
        }
    }

    pub(crate) fn move_in_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
        }
        cx.notify();
    }

    pub(crate) fn close_picker(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    /// Asks for whom the text typed finds, and picks the first where it was entered before they came.
    pub(crate) fn look_for(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.picking else {
            return;
        };
        let (what, typed) = (open.what, open.typed());
        let page = PageRequest::resume(None, PAGE);
        match (what, self.account) {
            (What::Tells, _) => {
                let starts = typed.clone();
                let asked = chat_contract::ask::RoomsNamed { starts, page };
                let of = typed.clone();
                let found =
                    move |rooms: chat_contract::PageRows<RoomName>| (of.clone(), rooms.items);
                cx.stand(self, |view| &mut view.rooms, asked, found, |_, _| {});
            }
            (What::Agent, Some(account)) => self.look_for_agents(account, &typed, page, cx),
            (What::Agent, None) | (What::Part(_) | What::Reads, _) => return,
        }
        let is_answered = self.is_answered();
        let entered = self.picking.as_mut().and_then(|open| {
            let is_another = open.entered.as_ref() != Some(&typed);
            open.entered.take_if(|_| is_answered | is_another)
        });
        if entered == Some(typed) {
            self.enter(cx);
        }
    }

    fn look_for_agents(
        &mut self,
        account: u64,
        typed: &str,
        page: PageRequest,
        cx: &mut Context<Self>,
    ) {
        let of = typed.to_owned();
        let found =
            move |agents: feeds_contract::PageResponse<AskableAgent>| (of.clone(), agents.items);
        match typed.is_empty() {
            true => {
                let asked = harness_contract::ask::Askable { account, page };
                cx.stand(self, |view| &mut view.agents, asked, found, |_, _| {});
            }
            false => {
                let starts = typed.to_owned();
                let asked = harness_contract::ask::AskableNamed {
                    account,
                    starts,
                    page,
                };
                cx.stand(self, |view| &mut view.agents, asked, found, |_, _| {});
            }
        }
    }

    pub(crate) fn look_for_again(&mut self, cx: &mut Context<Self>) {
        (self.rooms, self.agents) = (Reread::default(), Reread::default());
        cx.notify();
    }

    /// Whether the rooms or agents offered are those the text typed finds.
    pub(crate) fn is_answered(&self) -> bool {
        self.picking.as_ref().is_some_and(|open| match open.what {
            What::Tells => answered(&self.rooms, &open.typed()),
            What::Agent => answered(&self.agents, &open.typed()),
            What::Part(_) | What::Reads => true,
        })
    }

    pub(crate) fn unfound(&self) -> Option<&Error> {
        match self.picking.as_ref()?.what {
            What::Tells => self.rooms.failed(),
            What::Agent => self.agents.failed(),
            What::Part(_) | What::Reads => None,
        }
    }

    /// The rooms offered, with none at all among them where a feed may tell none.
    pub(crate) fn rooms_offered(&self) -> Vec<Option<RoomName>> {
        let typed = self.picks(What::Tells).map(Picking::typed);
        let found = self.rooms.ready().map(|(_, rooms)| rooms.clone());
        let told = self.open.tells.ready();
        let is_told =
            |room: &RoomName| told.is_some_and(|rooms| rooms.iter().any(|one| one.id == room.id));
        let is_of_settings = matches!(self.route, Route::Settings(_));
        let may_be_none = !is_of_settings && typed.is_some_and(|typed| typed.is_empty());
        let rooms = found.unwrap_or_default().into_iter();
        let rooms = rooms.filter(|room| !is_of_settings || !is_told(room));
        may_be_none
            .then_some(None)
            .into_iter()
            .chain(rooms.map(Some))
            .collect()
    }

    pub(crate) fn agents_offered(&self) -> &[AskableAgent] {
        let found = self.agents.ready();
        found.map_or(&[], |(_, agents)| agents.as_slice())
    }

    pub(crate) fn enter(&mut self, cx: &mut Context<Self>) {
        let is_answered = self.is_answered();
        let Some(open) = &mut self.picking else {
            return;
        };
        if !is_answered {
            open.entered = Some(open.typed());
            return cx.notify();
        }
        let (what, active) = (open.what, open.active);
        match what {
            What::Tells => {
                let offered = self.rooms_offered();
                let at = active.min(offered.len().saturating_sub(1));
                if let Some(room) = offered.into_iter().nth(at) {
                    self.pick_room(room, cx);
                }
            }
            What::Agent => {
                let offered = self.agents_offered();
                let at = active.min(offered.len().saturating_sub(1));
                if let Some(agent) = offered.get(at).map(|agent| agent.agent) {
                    self.ask_agent(agent, cx);
                }
            }
            What::Part(_) | What::Reads => {}
        }
    }

    pub(crate) fn pick_part(&mut self, part: Part, path: String, cx: &mut Context<Self>) {
        self.close_picker(cx);
        if let Some(draft) = &mut self.open.draft {
            draft.parts.put(part, path);
        }
    }

    /// How often the open feed is read, as it is filled in or as it stands.
    pub(crate) fn read_every_now(&self) -> Option<u32> {
        match (self.route, &self.open.draft) {
            (Route::Feed(_), Some(draft)) => Some(draft.every),
            _ => self.open.address().map(|held| held.every),
        }
    }

    pub(crate) fn pick_every(&mut self, every: u32, cx: &mut Context<Self>) {
        self.close_picker(cx);
        match (self.route, &mut self.open.draft) {
            (Route::Settings(_), _) => self.read_every(every, cx),
            (_, Some(draft)) => draft.every = every,
            (_, None) => {}
        }
    }

    pub(crate) fn pick_room(&mut self, room: Option<RoomName>, cx: &mut Context<Self>) {
        self.close_picker(cx);
        match (self.route, &mut self.open.draft) {
            (Route::Settings(_), _) => {
                if let Some(room) = room {
                    self.tell(room.id, true, cx);
                }
            }
            (_, Some(draft)) => draft.tells = room,
            (_, None) => {}
        }
    }
}
