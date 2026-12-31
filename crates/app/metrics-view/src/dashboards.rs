//! The dashboards: what the charts of the open one show, what was changed on it, and what is done to
//! them. Whoever is signed in changes any of them, by the ops any other client sends, and puts back
//! what somebody else changed.
use std::collections::BTreeMap;

use metrics_contract::{
    Chart, Charted, Contract, Dashboard, DashboardChange, Did, Line, Op, PageRequest, Series, ask,
};
use view::Paged;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::read::Times;
use crate::{Metrics, Route, words};

pub(crate) const MENU: &str = "metrics-menu";
pub(crate) const TITLE: &str = "metrics-dashboard-called";

const CHANGES: u64 = 5;
const OF_EACH: u8 = 4;

/// What one chart shows of its figure.
#[derive(Default)]
pub(crate) struct Shown {
    lines: Reread<Lines>,
    pub(crate) plotted: Option<Bounds<Pixels>>,
}

impl Shown {
    pub(crate) fn for_period(&self, past: words::Past) -> Option<Result<&Lines, &Error>> {
        let current = self.lines.ready().filter(|lines| lines.past == past);
        if let Some(lines) = current {
            return Some(Ok(lines));
        }
        self.lines.failed().or(self.lines.refused()).map(Err)
    }

    pub(crate) fn last_read(&self) -> Option<&Lines> {
        self.lines.ready()
    }

    pub(crate) fn waits_in_one_line(&self) -> bool {
        self.lines.is_tried() || self.lines.ready().is_some_and(Lines::is_empty)
    }
}

/// How each thing of a chart went, oldest first, null where nothing was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lines {
    past: words::Past,
    pub(crate) times: Times,
    pub(crate) each: Vec<Line>,
}

impl Lines {
    pub(crate) fn is_empty(&self) -> bool {
        let values = self.each.iter().flat_map(|line| &line.values);
        values.flatten().next().is_none()
    }
}

/// What is read of the dashboard that is open.
#[derive(Default)]
pub(crate) struct Laid {
    dashboard: u32,
    pub(crate) charts: BTreeMap<u32, Shown>,
    pub(crate) changes: Option<Paged<DashboardChange, Metrics>>,
}

/// What stands over the page until it is done or put away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    /// What can be done to a chart of the open dashboard.
    Chart(u32),
    /// What can be done to the open dashboard.
    Dashboard,
    /// Which dashboard this chart is put on.
    PutsOn(Chart),
    /// What a dashboard is called, and one that has no number yet is made with these charts.
    Names {
        dashboard: Option<u32>,
        charts: Vec<Chart>,
    },
    /// Whether this dashboard is to end.
    Ends(u32),
}

impl Over {
    fn is_a_menu(&self) -> bool {
        matches!(self, Over::Chart(_) | Over::Dashboard | Over::PutsOn(_))
    }
}

pub(crate) enum Presentation {
    Sheet,
    Waiting,
    Beside(Bounds<Pixels>),
}

/// What stands over the page, how it opens and what had the keyboard before.
pub(crate) struct Raised {
    pub(crate) over: Over,
    pub(crate) at: Presentation,
    pub(crate) active: usize,
    from: String,
}

fn is_alike(one: &Chart, other: &Chart) -> bool {
    match (one, other) {
        (Chart::Most { figure, .. }, Chart::Most { figure: other, .. }) => figure == other,
        _ => one == other,
    }
}

pub(crate) fn only_thing(chart: &Chart) -> Option<Series> {
    match chart {
        Chart::Things { figure, things } => match things.as_slice() {
            [thing] => Some(Series {
                figure: figure.clone(),
                thing: thing.clone(),
            }),
            _ => None,
        },
        Chart::Most { .. } => None,
    }
}

pub(crate) fn opens(chart: &Chart) -> Route {
    let only = only_thing(chart).map(|series| Route::of(&series));
    only.unwrap_or_else(|| Route::Figure(chart.figure().clone()))
}

pub(crate) fn stands_on(dashboard: &Dashboard, chart: &Chart) -> bool {
    let mut charts = dashboard.charts.iter();
    charts.any(|one| is_alike(&one.chart, chart))
}

fn after(dashboard: &Dashboard, number: u32) -> Option<u32> {
    let charts = dashboard.charts.iter();
    let mut from = charts.skip_while(|one| one.number != number);
    from.nth(1).map(|next| next.number)
}

pub(crate) fn puts_back(dashboard: &Dashboard, change: &DashboardChange) -> Option<Op> {
    let on = dashboard.dashboard;
    let stands = |number: u32| dashboard.charts.iter().any(|one| one.number == number);
    let still = |before: Option<u32>| before.filter(|number| stands(*number));
    match &change.did {
        Did::Renamed { from } => (*from != dashboard.title).then(|| Op::RenameDashboard {
            dashboard: on,
            title: from.clone(),
        }),
        Did::Put { chart } => stands(chart.number).then_some(Op::TakeChart {
            dashboard: on,
            number: chart.number,
        }),
        Did::Moved { chart, before } => {
            let number = chart.number;
            let before = still(*before);
            let moves = stands(number) & (after(dashboard, number) != before);
            moves.then_some(Op::MoveChart {
                dashboard: on,
                number,
                before,
            })
        }
        Did::Took { chart, before } => {
            let is_back = dashboard.charts.iter().any(|one| one.chart == chart.chart);
            (!is_back).then(|| Op::PutChart {
                dashboard: on,
                chart: chart.chart.clone(),
                before: still(*before),
            })
        }
    }
}

pub(crate) fn moves_earlier(dashboard: &Dashboard, number: u32) -> Option<Op> {
    let at = dashboard
        .charts
        .iter()
        .position(|one| one.number == number)?;
    let before = dashboard.charts.get(at.checked_sub(1)?)?;
    Some(Op::MoveChart {
        dashboard: dashboard.dashboard,
        number,
        before: Some(before.number),
    })
}

pub(crate) fn moves_later(dashboard: &Dashboard, number: u32) -> Option<Op> {
    let next = after(dashboard, number)?;
    Some(Op::MoveChart {
        dashboard: dashboard.dashboard,
        number,
        before: after(dashboard, next),
    })
}

fn changes_of(dashboard: u32, cx: &mut Context<Metrics>) -> Paged<DashboardChange, Metrics> {
    Paged::new(
        move |reading, after| {
            let page = PageRequest::resume(after, CHANGES);
            let changes = reading
                .host()
                .query(ask::DashboardChanges { dashboard, page });
            async move {
                let changes = changes.await?;
                let read = changes.items.iter().filter_map(|change| change.read());
                Ok((read.collect(), changes.next))
            }
        },
        |view: &mut Metrics| view.open.laid.changes.as_mut(),
        cx,
    )
}

impl Metrics {
    pub(crate) fn dashboards(&self) -> &[Dashboard] {
        let dashboards = self.kept.dashboards.as_ref();
        dashboards.map(Paged::rows).unwrap_or_default()
    }

    pub(crate) fn has_no_dashboard(&self) -> bool {
        let dashboards = self.kept.dashboards.as_ref();
        let is_read = dashboards.is_some_and(|list| !list.is_loading() & list.failed().is_none());
        is_read & self.dashboards().is_empty()
    }

    pub(crate) fn shows_what_moved(&self) -> bool {
        match self.route {
            Route::Moved | Route::Figures => true,
            Route::List => self.has_no_dashboard(),
            _ => false,
        }
    }

    pub(crate) fn dashboard(&self) -> Option<&Dashboard> {
        let mut dashboards = self.dashboards().iter();
        match self.route {
            Route::List => dashboards.next(),
            Route::Dashboard(number) => dashboards.find(|one| one.dashboard == number),
            _ => None,
        }
    }

    pub(crate) fn read_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.dashboard().filter(|_| self.now > 0) else {
            return;
        };
        let (dashboard, charts) = (open.dashboard, open.charts.clone());
        if self.open.laid.dashboard != dashboard {
            self.open.laid = Laid {
                dashboard,
                changes: Some(changes_of(dashboard, cx)),
                ..Laid::default()
            };
        }
        for one in charts {
            self.read_chart(one, cx);
        }
    }

    fn read_chart(&mut self, Charted { number, chart }: Charted, cx: &mut Context<Self>) {
        let past = self.past;
        let times = Times::back(past.spans(), self.now);
        let asked = ask::ChartLines {
            chart,
            from: times.from,
            to: times.to,
            step: times.step,
        };
        cx.stand(
            self,
            move |view| &mut view.open.laid.charts.entry(number).or_default().lines,
            asked,
            move |each| Lines { past, times, each },
            |_, _| {},
        );
    }

    pub(crate) fn retry_chart(&mut self, one: Charted, cx: &mut Context<Self>) {
        if let Some(shown) = self.open.laid.charts.get_mut(&one.number) {
            shown.lines.try_anew();
            self.read_chart(one, cx);
        }
    }

    pub(crate) fn looks_back(&mut self, past: words::Past, cx: &mut Context<Self>) {
        if past == self.past {
            return;
        }
        self.past = past;
        self.open.picked = None;
        self.read_dashboard(cx);
        cx.notify();
    }

    pub(crate) fn may_change(&self) -> bool {
        self.account.is_some()
    }

    pub(crate) fn may_end(&self, dashboard: &Dashboard) -> bool {
        let is_the_maker = self.account.is_some() & (dashboard.maker == self.account);
        is_the_maker | (self.kept.owns.ready() == Some(&true))
    }

    pub(crate) fn chart_of_the_open(&self) -> Option<Chart> {
        if let Some(series) = self.series() {
            let thing = Some(series.thing).filter(|thing| !thing.is_empty());
            return Some(Chart::Things {
                figure: series.figure,
                things: thing.into_iter().collect(),
            });
        }
        match &self.route {
            Route::Figure(figure) => Some(Chart::Most {
                figure: figure.clone(),
                how_many: OF_EACH,
            }),
            _ => None,
        }
    }

    pub(crate) fn raises(
        &mut self,
        over: Over,
        from: &str,
        press: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_by_keys = matches!(press, ClickEvent::Keyboard(_));
        let drops = over.is_a_menu() & !is_by_keys & !window.touch();
        let at = match drops {
            true => Presentation::Waiting,
            false => Presentation::Sheet,
        };
        self.raised = Some(Raised {
            over: over.clone(),
            at,
            active: 0,
            from: from.to_owned(),
        });
        if !over.is_a_menu() {
            self.asks(over, window, cx);
        }
        self.refused = None;
        cx.notify();
    }

    pub(crate) fn asks(&mut self, over: Over, window: &mut Window, cx: &mut Context<Self>) {
        if let Over::Names { dashboard, .. } = &over {
            let mut dashboards = self.dashboards().iter();
            let named = dashboards.find(|one| Some(one.dashboard) == *dashboard);
            let called = named.map(|one| words::dashboard(one).to_owned());
            self.typed = TextField::new(called.unwrap_or_default());
            window.focus(TITLE);
        }
        if let Some(raised) = &mut self.raised {
            (raised.over, raised.at) = (over, Presentation::Sheet);
        }
        cx.notify();
    }

    pub(crate) fn place_menu(
        &mut self,
        button: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(raised) = &mut self.raised else {
            return;
        };
        if matches!(raised.at, Presentation::Waiting) {
            raised.at = Presentation::Beside(button);
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn moves_in_menu(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(raised) = &mut self.raised {
            raised.active = to;
        }
        cx.notify();
    }

    pub(crate) fn lowers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(raised) = self.raised.take() {
            window.focus(raised.from);
        }
        self.refused = None;
        cx.notify();
    }

    pub(crate) fn sends(
        &mut self,
        op: Op,
        then: impl FnOnce(&mut Metrics, Vec<u8>, &mut Context<Metrics>) + 'static,
        cx: &mut Context<Self>,
    ) {
        (self.is_sending, self.refused) = (true, None);
        let sent = cx.host().ask::<Submit<Contract>>(op);
        cx.spawn(async move |this, cx| {
            let answer = sent.await;
            let _ = this.update(cx, |view, cx| {
                view.is_sending = false;
                match answer {
                    Ok(Submitted::Applied { output, .. }) => then(view, output, cx),
                    answer => view.refused = design::failure(&answer),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn names_it(&mut self, cx: &mut Context<Self>) {
        let over = self.raised.as_ref().map(|raised| raised.over.clone());
        let Some(Over::Names { dashboard, charts }) = over else {
            return;
        };
        let title = self.typed.text().trim().to_owned();
        if title.is_empty() | self.is_sending {
            return;
        }
        let Some(dashboard) = dashboard else {
            let make = Op::MakeDashboard { title, charts };
            return self.sends(make, |view, made, cx| view.opens_made(&made, cx), cx);
        };
        let rename = Op::RenameDashboard { dashboard, title };
        self.sends(rename, |view, _, _| view.raised = None, cx);
    }

    fn opens_made(&mut self, made: &[u8], cx: &mut Context<Self>) {
        self.raised = None;
        if let Ok(dashboard) = abi::decode::<u32>(made) {
            self.made = Some(dashboard);
            self.go(Route::Dashboard(dashboard), cx);
        }
    }

    pub(crate) fn puts(
        &mut self,
        dashboard: u32,
        chart: Chart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut dashboards = self.dashboards().iter();
        let on = dashboards.find(|one| one.dashboard == dashboard);
        if on.is_some_and(|on| stands_on(on, &chart)) {
            return self.go(Route::Dashboard(dashboard), cx);
        }
        self.lowers(window, cx);
        let put = Op::PutChart {
            dashboard,
            chart,
            before: None,
        };
        let opens = move |view: &mut Metrics, _: Vec<u8>, cx: &mut Context<Metrics>| {
            view.go(Route::Dashboard(dashboard), cx);
        };
        self.sends(put, opens, cx);
    }

    pub(crate) fn ends(&mut self, dashboard: u32, cx: &mut Context<Self>) {
        let end = Op::EndDashboard { dashboard };
        let leaves = |view: &mut Metrics, _: Vec<u8>, cx: &mut Context<Metrics>| {
            view.raised = None;
            view.go(Route::List, cx);
        };
        self.sends(end, leaves, cx);
    }
}
