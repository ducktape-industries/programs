//! What is open: the feeds at the path the page names, what is still to come and what came of the one
//! that is the page's, and the entry it shows; or a thing outside and the places here that link it. Opening
//! another path drops it whole.
use abi::open::Open as Told;
use feeds_contract::{Entry, Feed, Headline, LinkedAt, PageRequest, PageResponse, Thing, ask};
use view::Paged;
use view::labels::Glances;
use view::prelude::*;

use crate::{Feeds, PAGE, Route};

/// How much of what is still to come stands above what came, until more is asked for.
const NEXT: u64 = 5;
/// How many places that link a thing stand above what is said of it, until more are asked for.
const PLACES: u64 = 5;
const LINKS_TO_A_QUESTION: u64 = 20;

type Headlines = Paged<Headline, Feeds>;

#[derive(Default)]
pub(crate) struct Open {
    /// The feed of that name alone, or those below it where it is a path above several.
    pub(crate) feeds: Option<Paged<Feed, Feeds>>,
    pub(crate) ahead: Option<Headlines>,
    pub(crate) came: Option<Headlines>,
    pub(crate) entry: Reread<Option<Entry>>,
    pub(crate) thing: Reread<Option<Thing>>,
    pub(crate) linked: Option<Paged<LinkedAt, Feeds>>,
    /// What each place that links it says of itself now.
    glances: Glances,
    /// Where the reader stands in the list of the page: what came, or the feeds below a path.
    pub(crate) stand: design::Stand,
    pub(crate) stand_ahead: design::Stand,
    /// Whether it was asked to stop following, which is asked once again.
    pub(crate) is_stopping: bool,
}

impl Open {
    pub(crate) fn leaves_for(&mut self, route: &Route) {
        self.is_stopping = false;
        if !matches!(route, Route::Entry(..)) {
            self.entry = Reread::default();
        }
    }
}

/// What a name opens.
pub(crate) enum Named<'a> {
    Coming,
    Refused(&'a Error),
    One(&'a Feed),
    PathAbove(&'a Paged<Feed, Feeds>),
    Nothing,
}

impl Feeds {
    pub(crate) fn named_here(&self) -> Named<'_> {
        let Some(feeds) = &self.open.feeds else {
            return Named::Coming;
        };
        if let Some(refusal) = feeds.failed() {
            return Named::Refused(refusal);
        }
        if feeds.is_loading() {
            return Named::Coming;
        }
        match feeds.rows() {
            [] => Named::Nothing,
            [feed] if Some(feed.name.as_str()) == self.route.name() => Named::One(feed),
            _ => Named::PathAbove(feeds),
        }
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        if self.route.is_a_thing() {
            return self.read_thing(cx);
        }
        let Some(name) = self.route.name().map(str::to_owned) else {
            return;
        };
        if self.open.feeds.is_none() {
            let under = Some(name.clone());
            let feeds = Self::feeds_under(under, |view| view.open.feeds.as_mut(), cx);
            self.open.feeds = Some(feeds);
        }
        match self.route {
            Route::Entry(_, n) => cx.stand(
                self,
                |view| &mut view.open.entry,
                ask::Entry { name, n },
                |entry| entry.and_then(|entry| entry.read()),
                |_, _| {},
            ),
            _ if self.open.came.is_none() => {
                self.open.ahead = Some(Self::what_comes(name.clone(), cx));
                self.open.came = Some(Self::what_came(name, cx));
            }
            _ => {}
        }
    }

    /// A thing is asked for by its link, which stands for an address too long for one as well.
    fn read_thing(&mut self, cx: &mut Context<Self>) {
        let Some(address) = self.link_to(&self.route) else {
            return;
        };
        if self.open.linked.is_none() {
            self.open.linked = Some(Self::where_linked(address.clone(), cx));
        }
        cx.stand(
            self,
            |view| &mut view.open.thing,
            ask::Thing { address },
            |thing| thing.and_then(|thing| thing.read()),
            |_, _| {},
        );
    }

    fn where_linked(address: String, cx: &mut Context<Self>) -> Paged<LinkedAt, Feeds> {
        let linked = Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PLACES);
                let address = address.clone();
                let linked = reading.host().query(ask::Linked { address, page });
                async move {
                    let linked = linked.await?;
                    let read = linked.items.iter().filter_map(|place| place.read());
                    Ok((read.collect(), linked.next))
                }
            },
            |view: &mut Self| view.open.linked.as_mut(),
            cx,
        );
        linked.on_moved(Self::read_glances)
    }

    fn read_glances(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let linked = self.open.linked.iter().flat_map(Paged::rows);
        let places: Vec<String> = linked
            .filter_map(|linked| self.link_here(&linked.place))
            .collect();
        (self.open.glances).show(&chain, places, LINKS_TO_A_QUESTION, cx, |view| {
            &mut view.open.glances
        });
    }

    /// What a place that links the thing says of itself now, such as when an event takes place.
    pub(crate) fn glance_at(&self, linked: &LinkedAt) -> Option<&str> {
        let place = self.link_here(&linked.place)?;
        let glance = self.open.glances.answer(&place)?;
        Some(glance.words.as_str())
    }

    /// What is open once more, where it did not read.
    pub(crate) fn reread_open(&mut self, cx: &mut Context<Self>) {
        if let Some(feeds) = &mut self.open.feeds {
            feeds.reread(cx);
        }
        if let Some(linked) = &mut self.open.linked {
            linked.reread(cx);
        }
        self.read_open(cx);
    }

    fn what_comes(name: String, cx: &mut Context<Self>) -> Headlines {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, NEXT);
                let name = name.clone();
                let ahead = reading.host().query(ask::Ahead { name, page });
                async move { Ok(read(ahead.await?)) }
            },
            |view: &mut Self| view.open.ahead.as_mut(),
            cx,
        )
    }

    fn what_came(name: String, cx: &mut Context<Self>) -> Headlines {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let name = name.clone();
                let came = reading.host().query(ask::Latest { name, page });
                async move { Ok(read(came.await?)) }
            },
            |view: &mut Self| view.open.came.as_mut(),
            cx,
        )
    }
}

fn read(heads: PageResponse<Told<Headline>>) -> (Vec<Headline>, Option<Vec<u8>>) {
    let read = heads.items.iter().filter_map(|head| head.read());
    (read.collect(), heads.next)
}
