//! What the view reads: every figure there is and every program anything is known of, held for as long
//! as it stands, and what the open page shows.
use std::collections::BTreeSet;

use identity_contract::Reference;
use metrics_contract::{
    EVERY, Figure, FigureId, Line, Moved, Of, PageRequest, SLOWEST, Series, Standing, UNREAD, ask,
    figure_and_percentile, is_a_computer, on_a_computer,
};
use view::Paged;
use view::prelude::*;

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
    unlisted: Reread<Option<Figure>>,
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
}

/// The time a line is asked of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) series: Series,
    pub(crate) from: u64,
    pub(crate) to: u64,
    pub(crate) step: u64,
}

/// How a series went, oldest first, null where nothing was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Went {
    pub(crate) of: Drawn,
    pub(crate) values: Vec<Option<u64>>,
}

impl Drawn {
    pub(crate) fn of(series: Series, reach: Reach, now: u64) -> Drawn {
        let (whole, step) = reach.spans();
        let to = now.div_ceil(step) * step;
        Drawn {
            series,
            from: to.saturating_sub(whole),
            to,
            step,
        }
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
        Kept {
            figures: Some(figures),
            programs: Some(programs),
            moved: Some(moved),
            ..Kept::default()
        }
    }

    pub(crate) fn figure(&self, figure: &str) -> Option<&Figure> {
        let listed = self.figures.as_ref().map(Paged::rows).unwrap_or_default();
        let unlisted = self.unlisted.ready().into_iter().flatten();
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
        }
    }

    pub(crate) fn read_on(&mut self, cx: &mut Context<Self>) {
        read_on(&mut self.kept.figures, cx);
        read_on(&mut self.kept.programs, cx);
        self.read_line(cx);
        self.name_computers(cx);
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        if self.open.things.is_none() {
            self.open.things = self.things_of_the_open(cx);
        }
        self.read_unlisted(cx);
        self.read_line(cx);
    }

    fn unlisted(&self) -> Option<&FigureId> {
        let (Route::Figure(figure) | Route::Thing(figure, _)) = &self.route else {
            return None;
        };
        let (_, percentile) = figure_and_percentile(figure);
        let is_left_out = percentile.is_some_and(|percentile| percentile != SLOWEST);
        is_left_out.then_some(figure)
    }

    pub(crate) fn awaits_unlisted(&self) -> bool {
        let read = &self.kept.unlisted;
        let is_out = read.refused().is_none() & !matches!(read.ready(), Some(None));
        self.unlisted().is_some() & is_out
    }

    fn read_unlisted(&mut self, cx: &mut Context<Self>) {
        let Some(figure) = self.unlisted().cloned() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.kept.unlisted,
            ask::Figure { figure },
            |figure| figure.and_then(|figure| figure.read()),
            |view, cx| view.read_line(cx),
        );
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
            Route::List | Route::Moved => None,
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
            Route::List | Route::Moved | Route::Program(_) => return None,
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
        let of = Drawn::of(series, self.reach, self.now);
        let Drawn { from, to, step, .. } = of;
        let series = vec![of.series.clone()];
        cx.stand(
            self,
            |view| &mut view.open.line,
            ask::Lines {
                series,
                from,
                to,
                step,
            },
            move |lines| {
                let values = lines.into_iter().flat_map(|line: Line| line.values);
                Went {
                    of: of.clone(),
                    values: values.collect(),
                }
            },
            |_, _| {},
        );
    }

    pub(crate) fn reaches(&mut self, reach: Reach, cx: &mut Context<Self>) {
        self.reach = reach;
        self.open.picked = None;
        self.open.line = Reread::default();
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
        let named: BTreeSet<&str> = things
            .chain(moved)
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

fn computer_in(thing: &str) -> Option<&str> {
    let itself = is_a_computer(thing).then_some(thing);
    itself.or_else(|| Some(on_a_computer(thing)?.1))
}
