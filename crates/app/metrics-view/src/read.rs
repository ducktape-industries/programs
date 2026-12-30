//! What the view reads: every figure there is and every program anything is known of, held for as long
//! as it stands, and what the open page shows.
use std::collections::{BTreeMap, BTreeSet};

use identity_contract::Reference;
use metrics_contract::{
    Compared, Dashboard, EVERY, Figure, FigureId, Line, Moved, Of, PageRequest, SLOWEST, Series,
    Standing, UNREAD, ask, figure_and_percentile, is_a_computer, on_a_computer, program_in,
};
use view::Paged;
use view::prelude::*;

use crate::dashboards::Laid;
use crate::words::{self, Reach};
use crate::{Metrics, Route};

pub(crate) const PAGE: u64 = 50;

const OF_EACH_PROGRAM: &str = "block-time";

/// What stands whatever page is open.
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) figures: Option<Paged<Figure, Metrics>>,
    pub(crate) programs: Option<Paged<Standing, Metrics>>,
    pub(crate) moved: Option<Paged<Moved, Metrics>>,
    pub(crate) compared: Reread<Option<Compared>>,
    pub(crate) dashboards: Option<Paged<Dashboard, Metrics>>,
    pub(crate) owns: Reread<bool>,
    owners: Reread<Option<u64>>,
    unlisted: BTreeMap<FigureId, Reread<Option<Figure>>>,
    computers: Reread<Vec<(String, Option<u64>)>>,
}

/// What the open page shows.
#[derive(Default)]
pub(crate) struct Opened {
    pub(crate) things: Option<Paged<Standing, Metrics>>,
    pub(crate) line: Reread<Went>,
    pub(crate) picked: Option<u64>,
    pub(crate) plotted: Option<Bounds<Pixels>>,
    pub(crate) stand: design::Stand,
    pub(crate) laid: Laid,
}

/// The time a line is asked of, and how much of it each of its values is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Times {
    pub(crate) from: u64,
    pub(crate) to: u64,
    pub(crate) step: u64,
}

/// How a series went, oldest first, null where nothing was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Went {
    pub(crate) reach: Reach,
    pub(crate) times: Times,
    pub(crate) values: Vec<Option<u64>>,
}

impl Times {
    pub(crate) fn back((whole, step): (u64, u64), now: u64) -> Times {
        let to = now.div_ceil(step) * step;
        Times {
            from: to.saturating_sub(whole),
            to,
            step,
        }
    }

    pub(crate) fn at(self, slot: usize) -> u64 {
        self.from + slot as u64 * self.step
    }

    pub(crate) fn slot(self, time: u64) -> usize {
        (time.saturating_sub(self.from) / self.step) as usize
    }

    pub(crate) fn points(self, values: &[Option<u64>]) -> Vec<(u64, f64)> {
        let points = values.iter().enumerate();
        let points = points.filter_map(|(slot, value)| Some((self.at(slot), (*value)? as f64)));
        points.collect()
    }

    pub(crate) fn gaps(self, values: &[Option<u64>]) -> Vec<(u64, u64)> {
        design::gaps_in(values, self.from, self.step)
    }
}

fn standings(
    of: impl Fn(PageRequest) -> ask::Standings + 'static,
    at: fn(&mut Metrics) -> Option<&mut Paged<Standing, Metrics>>,
    cx: &mut Context<Metrics>,
) -> Paged<Standing, Metrics> {
    Paged::new(
        move |reading, after| {
            let page = reading.host().query(of(PageRequest::resume(after, PAGE)));
            async move {
                let page = page.await?;
                let read = page.items.iter().filter_map(|standing| standing.read());
                Ok((read.collect(), page.next))
            }
        },
        at,
        cx,
    )
}

impl Kept {
    pub(crate) fn read(cx: &mut Context<Metrics>) -> Kept {
        let figures = Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let figures = reading.host().query(ask::Figures { page });
                async move {
                    let figures = figures.await?;
                    let read = figures.items.iter().filter_map(|figure| figure.read());
                    Ok((read.collect(), figures.next))
                }
            },
            |view: &mut Metrics| view.kept.figures.as_mut(),
            cx,
        );
        let programs = standings(
            |page| ask::Standings {
                figure: OF_EACH_PROGRAM.to_owned(),
                things: Vec::new(),
                page,
            },
            |view| view.kept.programs.as_mut(),
            cx,
        );
        let moved = Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let moved = reading.host().query(ask::Moved { day: None, page });
                async move {
                    let moved = moved.await?;
                    let read = moved.items.iter().filter_map(|moved| moved.read());
                    Ok((read.collect(), moved.next))
                }
            },
            |view: &mut Metrics| view.kept.moved.as_mut(),
            cx,
        );
        let dashboards = Paged::new(
            |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let dashboards = reading.host().query(ask::Dashboards { page });
                async move {
                    let dashboards = dashboards.await?;
                    let read = dashboards.items.iter().filter_map(|one| one.read());
                    Ok((read.collect(), dashboards.next))
                }
            },
            |view: &mut Metrics| view.kept.dashboards.as_mut(),
            cx,
        );
        Kept {
            dashboards: Some(dashboards),
            figures: Some(figures),
            programs: Some(programs),
            moved: Some(moved),
            ..Kept::default()
        }
    }

    pub(crate) fn figure(&self, figure: &str) -> Option<&Figure> {
        let listed = self.figures.as_ref().map(Paged::rows).unwrap_or_default();
        let unlisted = self
            .unlisted
            .values()
            .filter_map(|read| read.ready())
            .flatten();
        let mut figures = listed.iter().chain(unlisted);
        figures.find(|one| one.figure == figure)
    }
}

fn read_on<T: PartialEq + Clone + 'static>(
    list: &mut Option<Paged<T, Metrics>>,
    cx: &mut Context<Metrics>,
) {
    let Some(list) = list else {
        return;
    };
    let is_read_so_far = !list.is_loading() & !list.is_reading_more();
    if is_read_so_far & list.goes_on() & list.refused().is_none() {
        list.more(cx);
    }
}

impl Metrics {
    pub(crate) fn time_is(&mut self, time: u64, cx: &mut Context<Self>) {
        let now = time / EVERY * EVERY;
        if now != self.now {
            self.now = now;
            self.read_line(cx);
            self.read_dashboard(cx);
        }
    }

    pub(crate) fn read_on(&mut self, cx: &mut Context<Self>) {
        read_on(&mut self.kept.figures, cx);
        read_on(&mut self.kept.programs, cx);
        read_on(&mut self.kept.dashboards, cx);
        self.read_line(cx);
        self.read_dashboard(cx);
        self.read_unlisted(cx);
        self.read_what_was_compared(cx);
        self.read_whether_they_own(cx);
        self.name_computers(cx);
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        if self.open.things.is_none() {
            self.open.things = self.things_of_the_open(cx);
        }
        self.read_unlisted(cx);
        self.read_line(cx);
        self.read_dashboard(cx);
        self.read_what_was_compared(cx);
    }

    fn unlisted(&self) -> BTreeSet<FigureId> {
        let open = match &self.route {
            Route::Figure(figure) | Route::Thing(figure, _) => Some(figure),
            _ => None,
        };
        let charts = self.dashboard().map(|dashboard| &dashboard.charts);
        let charts = charts.into_iter().flatten().map(|one| one.chart.figure());
        let shown = open.into_iter().chain(charts);
        shown
            .filter(|figure| is_unlisted(figure))
            .cloned()
            .collect()
    }

    pub(crate) fn awaits(&self, figure: &str) -> bool {
        let list = self.kept.figures.as_ref();
        let goes_on = list.is_none_or(|list| {
            let is_refused = list.refused().is_some() | list.failed().is_some();
            !is_refused & (list.goes_on() | list.is_loading())
        });
        let read = self.kept.unlisted.get(figure);
        let is_out =
            read.is_none_or(|read| read.refused().is_none() & !matches!(read.ready(), Some(None)));
        goes_on | (is_unlisted(figure) & is_out)
    }

    fn read_unlisted(&mut self, cx: &mut Context<Self>) {
        for figure in self.unlisted() {
            let of = figure.clone();
            cx.stand(
                self,
                move |view| view.kept.unlisted.entry(of.clone()).or_default(),
                ask::Figure { figure },
                |figure| figure.and_then(|figure| figure.read()),
                |view, cx| view.read_line(cx),
            );
        }
    }

    pub(crate) fn read_what_was_compared(&mut self, cx: &mut Context<Self>) {
        let moved = self.kept.moved.as_ref();
        let moved = moved.filter(|moved| !moved.is_loading() & moved.failed().is_none());
        let is_empty = moved.is_some_and(|moved| moved.rows().is_empty());
        if is_empty & self.shows_what_moved() {
            cx.stand(
                self,
                |view| &mut view.kept.compared,
                ask::Compared,
                |compared| compared.and_then(|compared| compared.read()),
                |_, _| {},
            );
        }
    }

    fn read_whether_they_own(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.kept.owners,
            ownership_contract::ask::Owners,
            |owners| owners,
            |_, _| {},
        );
        if let Some(Some(group)) = self.kept.owners.ready().copied() {
            let owns = ownership_contract::ask::InGroup { group, account };
            cx.stand(
                self,
                |view| &mut view.kept.owns,
                owns,
                |owns| owns,
                |_, _| {},
            );
        }
    }

    fn things_of_the_open(&self, cx: &mut Context<Self>) -> Option<Paged<Standing, Metrics>> {
        let at: fn(&mut Metrics) -> Option<&mut Paged<Standing, Metrics>> =
            |view| view.open.things.as_mut();
        let of_a_figure = |figure: FigureId, things: Vec<String>, cx: &mut Context<Self>| {
            let of = move |page| ask::Standings {
                figure: figure.clone(),
                things: things.clone(),
                page,
            };
            Some(standings(of, at, cx))
        };
        match self.route.clone() {
            Route::List | Route::Dashboard(_) | Route::Figures | Route::Moved => None,
            Route::Figure(figure) => of_a_figure(figure, Vec::new(), cx),
            Route::Thing(figure, thing) => of_a_figure(figure, vec![thing], cx),
            Route::Program(program) => Some(Paged::new(
                move |reading, after| {
                    let page = PageRequest::resume(after, PAGE);
                    let program = program.clone();
                    let known = reading.host().query(ask::Program { program, page });
                    async move {
                        let known = known.await?;
                        let read = known.items.iter().filter_map(|standing| standing.read());
                        Ok((read.collect(), known.next))
                    }
                },
                at,
                cx,
            )),
        }
    }

    pub(crate) fn series(&self) -> Option<Series> {
        let (figure, thing) = match &self.route {
            Route::Thing(figure, thing) => (figure, thing.clone()),
            Route::Figure(figure) => {
                let is_of_the_network = self.kept.figure(figure)?.of == Of::Network;
                (figure, is_of_the_network.then(String::new)?)
            }
            _ => return None,
        };
        Some(Series {
            figure: figure.clone(),
            thing,
        })
    }

    pub(crate) fn read_line(&mut self, cx: &mut Context<Self>) {
        let Some(series) = self.series().filter(|_| self.now > 0) else {
            return;
        };
        let reach = self.reach;
        let times = Times::back(reach.spans(), self.now);
        cx.stand(
            self,
            |view| &mut view.open.line,
            ask::Lines {
                series: vec![series],
                from: times.from,
                to: times.to,
                step: times.step,
            },
            move |lines| {
                let values = lines.into_iter().flat_map(|line: Line| line.values);
                Went {
                    reach,
                    times,
                    values: values.collect(),
                }
            },
            |_, _| {},
        );
    }

    pub(crate) fn reaches(&mut self, reach: Reach, cx: &mut Context<Self>) {
        if reach == self.reach {
            return;
        }
        self.reach = reach;
        self.open.picked = None;
        self.read_line(cx);
        cx.notify();
    }

    fn named_computers(&self) -> Vec<String> {
        let things = self.open.things.as_ref().map(Paged::rows);
        let things = things.unwrap_or_default().iter();
        let things = things.map(|standing| &standing.series.thing);
        let moved = self.kept.moved.as_ref().map(Paged::rows);
        let moved = moved.unwrap_or_default().iter();
        let moved = moved.map(|moved| &moved.series.thing);
        let charts = self.open.laid.charts.values();
        let charts = charts.filter_map(|shown| shown.for_period(self.past)?.ok());
        let charts = charts.flat_map(|lines| &lines.each);
        let charts = charts.map(|line| &line.series.thing);
        let named: BTreeSet<&str> = things
            .chain(moved)
            .chain(charts)
            .filter_map(|thing| computer_in(thing))
            .collect();
        named.into_iter().map(str::to_owned).collect()
    }

    fn name_computers(&mut self, cx: &mut Context<Self>) {
        let computers = self.named_computers();
        if computers.is_empty() {
            return;
        }
        let keys = computers.iter().filter_map(|computer| abi::unhex(computer));
        let references = keys.map(Reference::Key).collect();
        cx.stand(
            self,
            |view| &mut view.kept.computers,
            identity_contract::ask::Resolve { references },
            move |accounts| computers.iter().cloned().zip(accounts).collect(),
            |_, _| {},
        );
    }

    fn computer(&self, key: &str) -> Option<String> {
        let mut computers = self.kept.computers.ready()?.iter();
        let (_, account) = computers.find(|(computer, _)| computer == key)?;
        let name = self.accounts.faces().name((*account)?)?;
        Some(name.to_owned())
    }

    /// A thing with the computer it is told of by that computer's name.
    pub(crate) fn on_its_computer(&self, thing: &str) -> String {
        let named = |key: &str| self.computer(key).unwrap_or_else(|| words::short(key));
        match on_a_computer(thing) {
            Some((what, computer)) => format!("{what}, {}", named(computer)),
            None if is_a_computer(thing) => named(thing),
            None => thing.to_owned(),
        }
    }

    pub(crate) fn line_called(&self, series: &Series) -> String {
        let thing = &series.thing;
        match self.kept.figure(&series.figure).map(|figure| &figure.of) {
            Some(Of::Programs) => design::program_called(thing),
            Some(Of::Parts(_)) => {
                let program = program_in(thing);
                let part = self.on_its_computer(words::part(program, thing));
                format!("{} {part}", design::program_called(program))
            }
            _ => self.called(series),
        }
    }

    pub(crate) fn called(&self, series: &Series) -> String {
        let thing = &series.thing;
        if computer_in(thing).is_some() {
            return self.on_its_computer(thing);
        }
        let figure = self.kept.figure(&series.figure);
        match figure.map(|figure| &figure.of) {
            Some(Of::Accounts) => {
                let account = thing.parse().unwrap_or_default();
                words::account(account, self.accounts.faces().name(account))
            }
            _ if series.figure == UNREAD => {
                let source = self.kept.figure(thing).map(words::title);
                source.unwrap_or(thing).to_owned()
            }
            _ => thing.clone(),
        }
    }
}

fn is_unlisted(figure: &str) -> bool {
    let (_, percentile) = figure_and_percentile(figure);
    percentile.is_some_and(|percentile| percentile != SLOWEST)
}

fn computer_in(thing: &str) -> Option<&str> {
    let itself = is_a_computer(thing).then_some(thing);
    itself.or_else(|| Some(on_a_computer(thing)?.1))
}
