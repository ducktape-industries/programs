//! The metrics view: a program that runs, with all there is of it, or a figure, with each thing it is
//! of; then how one thing went. Where nothing is open it shows what moved most yesterday. It knows no
//! program by its name, so one that came today stands here as any other does.
#[macro_use(say)]
extern crate view as _;

mod read;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use metrics_contract::{FigureId, MOVED, OF_A_PROGRAM, PROGRAM, Series};
use serde::{Deserialize, Serialize};
use view::accounts::Accounts;
use view::methods::ChainHeads;
use view::prelude::*;

use read::{Kept, Opened};
use words::Reach;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Moved,
    /// All there is of one program.
    Program(String),
    Figure(FigureId),
    /// One thing of a figure.
    Thing(FigureId, String),
}

impl Route {
    pub(crate) fn of(series: &Series) -> Route {
        let figure = series.figure.clone();
        match series.thing.as_str() {
            "" => Route::Figure(figure),
            thing => Route::Thing(figure, thing.to_owned()),
        }
    }

    fn path(&self) -> String {
        match self {
            Route::List => String::new(),
            Route::Moved => MOVED.to_owned(),
            Route::Program(program) => format!("{OF_A_PROGRAM}/{program}"),
            Route::Figure(figure) => figure.clone(),
            Route::Thing(figure, thing) => format!("{figure}/{thing}"),
        }
    }

    fn tail(&self) -> Vec<&str> {
        match self {
            Route::List => Vec::new(),
            Route::Moved => vec![MOVED],
            Route::Program(program) => {
                let program = program.split('/');
                std::iter::once(OF_A_PROGRAM).chain(program).collect()
            }
            Route::Figure(figure) => vec![figure],
            Route::Thing(figure, thing) => vec![figure, thing],
        }
    }

    pub(crate) fn depth(&self) -> usize {
        match self {
            Route::List => 0,
            Route::Moved | Route::Program(_) | Route::Figure(_) => 1,
            Route::Thing(..) => 2,
        }
    }
}

pub(crate) fn route_of(route: &str) -> Option<Route> {
    let route = route.trim_start_matches('/');
    let (first, rest) = route.split_once('/').unwrap_or((route, ""));
    Some(match (first, rest) {
        ("", _) => Route::List,
        (MOVED, _) => Route::Moved,
        (OF_A_PROGRAM, "") => return None,
        (OF_A_PROGRAM, program) => Route::Program(program.to_owned()),
        (figure, "") => Route::Figure(figure.to_owned()),
        (figure, thing) => Route::Thing(figure.to_owned(), thing.to_owned()),
    })
}

/// What the list beside a page is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum By {
    #[default]
    Programs,
    Figures,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Metrics {
    route: Route,
    over: Option<Route>,
    by: By,
    sought: TextField,
    reach: Reach,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    runs_as: String,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    now: u64,
    #[serde(skip)]
    kept: Kept,
    #[serde(skip)]
    open: Opened,
    #[serde(skip)]
    stand: design::Stand,
}

impl View for Metrics {
    const NAME: &'static str = crate::sentences::metrics.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const ICON: &'static str = "icons/chart-line.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        view::Visits::follow_links(cx, |view| &mut view.visits, route_of, Self::go);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.runs_as = session.runs_as(PROGRAM).to_owned();
                view.chain = Some(session.chain_id);
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => {
                cx.time_is(head.time);
                view.time_is(head.time, cx);
            }
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.observe_self(|view, _, cx| view.read_on(cx)).detach();
        self.kept = Kept::read(cx);
        self.read_open(cx);
    }
}

export_view!(Metrics);

impl Metrics {
    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        let opens_over = (self.route.depth() == 1) & (route.depth() == 2);
        let is_another = route != self.route;
        if is_another {
            let left = std::mem::replace(&mut self.route, route);
            self.over = opens_over.then_some(left);
            self.open = Opened::default();
        }
        self.read_open(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (self.route.depth(), self.route.path().into_bytes())
    }

    pub(crate) fn under(&self) -> Route {
        match &self.route {
            Route::Thing(figure, _) => {
                let figure = Route::Figure(figure.clone());
                self.over.clone().unwrap_or(figure)
            }
            _ => Route::List,
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(self.under(), cx);
            }
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(self.under(), cx);
    }

    pub(crate) fn lists(&mut self, by: By, cx: &mut Context<Self>) {
        self.by = by;
        self.stand = design::Stand::default();
        cx.notify();
    }

    pub(crate) fn link_to(&self, route: &Route) -> Option<String> {
        ducklink::mint(self.chain.as_ref()?, &self.runs_as, &route.tail())
    }
}

impl Render for Metrics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
