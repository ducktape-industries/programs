//! The feed that is open: how it stands, what came of it, the thing of it that is read, the rooms
//! told of it, and what a person is filling in for it. Opening another drops it whole.
use chat_contract::RoomName;
use feeds_contract::{
    Address, Card, Feed, FeedId, Held, Op, PageRequest, Sample, Source, State, ask,
};
use view::Paged;
use view::prelude::*;

use crate::check::Draft;
use crate::{Feeds, PAGE, Route, act};

/// What a person fills in to change a feed.
#[derive(Default)]
pub(crate) struct Changing {
    pub(crate) name: TextField,
    pub(crate) address: TextField,
}

#[derive(Default)]
pub(crate) struct Open {
    card: Reread<Option<Card>>,
    pub(crate) sample: Reread<Option<Sample>>,
    pub(crate) things: Option<Paged<Held, Feeds>>,
    pub(crate) stand: design::Stand,
    pub(crate) thing: Reread<Option<Held>>,
    pub(crate) tells: Reread<Vec<RoomName>>,
    pub(crate) draft: Option<Draft>,
    pub(crate) changing: Option<Changing>,
    /// Whether it was asked to be followed no more, which is asked once again.
    pub(crate) is_leaving: bool,
}

impl Open {
    pub(crate) fn card(&self) -> &Reread<Option<Card>> {
        &self.card
    }

    pub(crate) fn feed(&self) -> Option<&Feed> {
        let card = self.card.ready()?.as_ref()?;
        Some(&card.feed)
    }

    pub(crate) fn address(&self) -> Option<&Address> {
        match &self.feed()?.source {
            Source::Read(address) => Some(address),
            Source::Brought => None,
        }
    }

    /// Whether it was never followed, so nothing is lost with it.
    pub(crate) fn is_new(&self) -> bool {
        self.address()
            .is_some_and(|address| address.confirmed.is_none())
    }

    pub(crate) fn turned_to(&mut self, route: Route) {
        self.changing = None;
        self.is_leaving = false;
        if let Route::Thing(..) = route {
            self.thing = Reread::default();
        }
    }

    pub(crate) fn forgets_what_was_typed(&mut self) {
        (self.draft, self.changing) = (None, None);
        self.is_leaving = false;
    }
}

impl Feeds {
    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.route.feed() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.card,
            ask::Feed { feed },
            |card| card.and_then(|card| card.read()),
            Self::drafts,
        );
        cx.stand(
            self,
            |view| &mut view.open.sample,
            ask::Sample { feed },
            |sample| sample.and_then(|sample| sample.read()),
            Self::drafts,
        );
        if self.open.things.is_none() {
            self.open.things = Some(Self::things_of(feed, cx));
        }
        if let Route::Thing(feed, n) = self.route {
            cx.stand(
                self,
                |view| &mut view.open.thing,
                ask::Thing { feed, n },
                |thing| thing.and_then(|thing| thing.read()),
                |_, _| {},
            );
        }
        self.read_tells(cx);
    }

    fn things_of(feed: FeedId, cx: &mut Context<Self>) -> Paged<Held, Feeds> {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let things = reading.host().query(ask::Things { feed, page });
                async move {
                    let things = things.await?;
                    let read = things.items.iter().filter_map(|thing| thing.read());
                    Ok((read.collect(), things.next))
                }
            },
            |view: &mut Self| view.open.things.as_mut(),
            cx,
        )
    }

    pub(crate) fn read_tells(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.route.feed().filter(|_| self.chat.runs()) else {
            return;
        };
        let asked = chat_contract::ask::HeardIn {
            address: act::address(feed),
            page: PageRequest::resume(None, PAGE),
        };
        cx.stand(
            self,
            |view| &mut view.open.tells,
            asked,
            |rooms| rooms.items,
            |_, _| {},
        );
    }

    /// What is filled in begins from how the feed stands: its sample to say yes to, while it is
    /// asked, and its name and address where its settings are open.
    pub(crate) fn drafts(&mut self, cx: &mut Context<Self>) {
        let asked = match self.open.feed() {
            Some(feed) if feed.state == State::Asked => self.open.sample.ready(),
            Some(_) | None => None,
        };
        let sample = asked.and_then(Option::as_ref);
        let drafted = self.open.draft.as_ref().map(|draft| &draft.sample);
        if sample != drafted {
            let feed = self.open.feed().zip(sample);
            self.open.draft = feed.and_then(|(feed, sample)| Draft::of(feed, sample));
        }
        let is_changing = matches!(self.route, Route::Settings(_)) && self.open.changing.is_none();
        if is_changing && let Some(feed) = self.open.feed() {
            let mut changing = Changing::default();
            changing.name.reset(&feed.name);
            let address = self.open.address().map(|held| held.address.as_str());
            changing.address.reset(address.unwrap_or_default());
            self.open.changing = Some(changing);
        }
        cx.notify();
    }

    fn sends(&mut self, op: Op, cx: &mut Context<Self>) {
        let work = act::send(cx.host(), op);
        self.act(work, |_, (), _| {}, cx);
    }

    pub(crate) fn read_now(&mut self, cx: &mut Context<Self>) {
        if let Some(feed) = self.route.feed() {
            self.sends(Op::Look { feed }, cx);
        }
    }

    /// Reads the feed anew as it is, to say again what each part is.
    pub(crate) fn check_the_parts(&mut self, cx: &mut Context<Self>) {
        if let Some(feed) = self.route.feed() {
            let op = Op::Again {
                feed,
                address: None,
                recipe: None,
            };
            self.sends(op, cx);
        }
    }

    pub(crate) fn rename(&mut self, cx: &mut Context<Self>) {
        let typed = self.open.changing.as_ref().map(|typed| typed.name.text());
        let Some((feed, name)) = self.route.feed().zip(typed) else {
            return;
        };
        let op = Op::Change {
            feed,
            name: Some(name.trim().to_owned()),
            every: None,
        };
        self.sends(op, cx);
    }

    pub(crate) fn read_every(&mut self, every: u32, cx: &mut Context<Self>) {
        if let Some(feed) = self.route.feed() {
            let op = Op::Change {
                feed,
                name: None,
                every: Some(every),
            };
            self.sends(op, cx);
        }
    }

    /// Reads the feed by the address typed, whose sample its page then asks about.
    pub(crate) fn change_address(&mut self, cx: &mut Context<Self>) {
        let typed = self.open.changing.as_ref();
        let typed = typed.map(|typed| typed.address.text().trim().to_owned());
        let Some((feed, address)) = self.route.feed().zip(typed) else {
            return;
        };
        let op = Op::Again {
            feed,
            address: Some(address),
            recipe: None,
        };
        let work = act::send(cx.host(), op);
        self.act(
            work,
            move |view, (), cx| {
                if view.route == Route::Settings(feed) {
                    view.step_under(cx);
                }
            },
            cx,
        );
    }

    pub(crate) fn tell(&mut self, room: String, on: bool, cx: &mut Context<Self>) {
        if let Some(feed) = self.route.feed() {
            let work = act::tell(cx.host(), feed, room, on);
            self.act(work, |_, (), _| {}, cx);
        }
    }

    pub(crate) fn asks_to_leave(&mut self, is_leaving: bool, cx: &mut Context<Self>) {
        self.open.is_leaving = is_leaving;
        cx.notify();
    }

    pub(crate) fn unfollow(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.route.feed() else {
            return;
        };
        let work = act::send(cx.host(), Op::Unfollow { feed });
        self.act(
            work,
            move |view, (), cx| {
                if view.route.feed() == Some(feed) {
                    view.visits.replaces();
                    view.go(Route::List, cx);
                }
            },
            cx,
        );
    }
}
