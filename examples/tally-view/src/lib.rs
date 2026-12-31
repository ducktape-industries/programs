//! tally-view: the things people here keep count of, the page of each, and the form that adds or
//! changes one. What stands where is in `ui`, what a person does in `act`. It links tally-contract,
//! never tally itself.
#[macro_use(say)]
extern crate view as _;

mod act;
#[cfg(test)]
mod tests;
mod ui;

use serde::{Deserialize, Serialize};
use tally_contract::{PageRequest, Thing, ask};
use view::accounts::Accounts;
use view::prelude::*;
use view::{Paged, Stands, Visits};

use act::Form;

const PAGE: u64 = 50;

/// The page that is open. Its path is what a link to it ends in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Thing(u64),
}

impl Route {
    fn path(self) -> String {
        self.thing().map(|id| id.to_string()).unwrap_or_default()
    }

    pub(crate) fn depth(self) -> usize {
        match self {
            Route::List => 0,
            Route::Thing(_) => 1,
        }
    }

    pub(crate) fn thing(self) -> Option<u64> {
        match self {
            Route::List => None,
            Route::Thing(id) => Some(id),
        }
    }
}

fn route_of(path: &str) -> Option<Route> {
    match path.trim_matches('/') {
        "" => Some(Route::List),
        id => id.parse().ok().map(Route::Thing),
    }
}

/// What a thing's row is called in the list.
pub(crate) fn row_of(id: u64) -> String {
    format!("thing-{id}")
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    route: Route,
    /// What is typed, over whichever page is open.
    form: Option<Form>,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    things: Option<Paged<Thing, Tally>>,
    /// Where the reader stands in the list.
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    open: Reread<Option<Thing>>,
    /// The thing that was asked to be removed, which is asked once again.
    #[serde(skip)]
    removing: Option<u64>,
    #[serde(skip)]
    out: Option<Task<()>>,
    /// Why the last thing asked for did not go through.
    #[serde(skip)]
    refused: Option<String>,
}

impl View for Tally {
    const NAME: &'static str = crate::sentences::app_name.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/clipboard-list.svg";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Program, Capability::Op];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        Visits::follow_links(cx, |view| &mut view.visits, route_of, Self::go);
        self.visits = Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        self.things = Some(Self::every_thing(cx));
        self.read_open(cx);
    }
}

export_view!(Tally);

impl Tally {
    fn every_thing(cx: &mut Context<Self>) -> Paged<Thing, Tally> {
        Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let things = reading.host().query(ask::Things { page });
                async move {
                    let things = things.await?;
                    Ok((things.items, things.next))
                }
            },
            |view: &mut Self| view.things.as_mut(),
            cx,
        )
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.route.thing() {
            let thing = ask::Thing { id };
            cx.stand(self, |view| &mut view.open, thing, |thing| thing, |_, _| {});
        }
    }

    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if let Some(id) = route.thing() {
            self.stand = self.stand.goes_to(row_of(id), self.stand.at());
        }
        if route != self.route {
            self.open = Reread::default();
            self.refused = None;
            self.route = route;
        }
        self.form = None;
        self.removing = None;
        self.read_open(cx);
        self.visits.settle(self.where_it_stands(), cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn where_it_stands(&self) -> Stands {
        Stands::page(self.route.depth(), self.route.path())
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.form.is_some() {
            return self.close_form(cx);
        }
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(Route::List, cx);
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(Route::List, cx);
    }
}

impl Render for Tally {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
