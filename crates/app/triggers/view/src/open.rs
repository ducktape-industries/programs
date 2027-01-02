//! The trigger that is open: how it stands, what its figures are called, each time it was met, the one
//! of those times that is open with what crossed it, and the trigger in its place. Opening another
//! drops it whole.
use std::collections::BTreeMap;

use metrics_contract::Figure;
use triggers_contract::{Card, Contract, Crossing, Firing, Op, PageRequest, Trigger, ask};
use view::Paged;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::{PAGE, Route, Time, Triggers};

#[derive(Default)]
pub(crate) struct Open {
    card: Reread<Option<Card>>,
    /// What metrics says of each figure it reads, by the figure's id.
    figures: BTreeMap<String, Reread<Option<Figure>>>,
    pub(crate) times: Option<Paged<Firing, Triggers>>,
    pub(crate) firing: Reread<Option<Firing>>,
    pub(crate) crossings: Option<Paged<Crossing, Triggers>>,
    crossing_time: Option<Time>,
    pub(crate) other: Reread<Option<Card>>,
    /// Where the reader stands among the times it was met, and among what crossed it at one.
    pub(crate) stand: design::Stand,
    pub(crate) crossed: design::Stand,
    /// Whether it was asked to end, which is asked once again.
    pub(crate) is_ending: bool,
}

impl Open {
    pub(crate) fn card(&self) -> &Reread<Option<Card>> {
        &self.card
    }

    pub(crate) fn trigger(&self) -> Option<&Trigger> {
        let card = self.card.ready()?.as_ref()?;
        Some(&card.trigger)
    }

    /// Whether every figure it reads was answered, with one or with none.
    pub(crate) fn knows_its_figures(&self) -> bool {
        let is_known = |id: &String| {
            let figure = self.figures.get(id);
            figure.is_some_and(|figure| figure.ready().is_some() || figure.failed().is_some())
        };
        self.trigger()
            .is_some_and(|trigger| trigger.terms.figures().all(is_known))
    }

    pub(crate) fn figure(&self, id: &str) -> Option<&Figure> {
        self.figures.get(id)?.ready()?.as_ref()
    }

    /// What is open of the time it was met goes as another page does.
    pub(crate) fn leaves_for(&mut self, route: Route) {
        self.is_ending = false;
        let shown = self.firing.ready().and_then(Option::as_ref);
        let shown = shown.map(|firing| (firing.trigger, firing.n));
        if route.time().is_none() || route.time() != shown {
            self.firing = Reread::default();
        }
    }
}

async fn send(host: Host, op: Op) -> Result<(), String> {
    match host.ask::<Submit<Contract>>(op).await {
        Ok(Submitted::Applied { .. }) => Ok(()),
        answer => Err(design::failure(&answer).unwrap_or_default()),
    }
}

impl Triggers {
    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let Some(trigger) = self.route.trigger() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.card,
            ask::Trigger { trigger },
            |card| card.and_then(|card| card.read()),
            Self::read_what_it_names,
        );
        if self.open.times.is_none() {
            self.open.times = Some(Self::every_time(trigger, cx));
        }
        if let Some(time) = self.route.time() {
            self.read_the_time(time, cx);
        }
        self.read_crossings(cx);
    }

    /// The figures it reads are metrics' to name.
    fn read_what_it_names(&mut self, cx: &mut Context<Self>) {
        let Some(trigger) = self.open.trigger().cloned() else {
            return;
        };
        for figure in trigger.terms.figures().cloned() {
            let named = figure.clone();
            cx.stand(
                self,
                move |view| view.open.figures.entry(named.clone()).or_default(),
                metrics_contract::ask::Figure { figure },
                |figure| figure.and_then(|figure| figure.read()),
                |_, _| {},
            );
        }
        self.read_crossings(cx);
        let replaced_by = trigger.ended.and_then(|ended| ended.replaced_by);
        if let Some(trigger) = replaced_by.or(trigger.in_place_of) {
            cx.stand(
                self,
                |view| &mut view.open.other,
                ask::Trigger { trigger },
                |card| card.and_then(|card| card.read()),
                |_, _| {},
            );
        }
    }

    fn every_time(trigger: u64, cx: &mut Context<Self>) -> Paged<Firing, Triggers> {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let trigger = Some(trigger);
                let times = reading.host().query(ask::Firings { trigger, page });
                async move {
                    let times = times.await?;
                    let read = times.items.iter().filter_map(|firing| firing.read());
                    Ok((read.collect(), times.next))
                }
            },
            |view: &mut Self| view.open.times.as_mut(),
            cx,
        )
    }

    fn read_the_time(&mut self, (trigger, firing): Time, cx: &mut Context<Self>) {
        cx.stand(
            self,
            |view| &mut view.open.firing,
            ask::Firing { trigger, firing },
            |firing| firing.and_then(|firing| firing.read()),
            |_, _| {},
        );
    }

    fn read_crossings(&mut self, cx: &mut Context<Self>) {
        let current = self
            .open
            .trigger()
            .and_then(|trigger| trigger.open.map(|n| (trigger.id, n)));
        let time = self.route.time().or(current);
        if time != self.open.crossing_time {
            self.open.crossed = design::Stand::default();
            self.open.crossing_time = time;
            self.open.crossings = time.map(|time| Self::every_crossing(time, cx));
        }
    }

    fn every_crossing(
        (trigger, firing): Time,
        cx: &mut Context<Self>,
    ) -> Paged<Crossing, Triggers> {
        Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, PAGE);
                let crossings = ask::Crossings {
                    trigger,
                    firing,
                    page,
                };
                let crossings = reading.host().query(crossings);
                async move {
                    let crossings = crossings.await?;
                    let read = crossings.items.iter().filter_map(|one| one.read());
                    Ok((read.collect(), crossings.next))
                }
            },
            |view: &mut Self| view.open.crossings.as_mut(),
            cx,
        )
    }

    pub(crate) fn asks_to_end(&mut self, is_ending: bool, cx: &mut Context<Self>) {
        self.open.is_ending = is_ending;
        cx.notify();
    }

    pub(crate) fn end(&mut self, cx: &mut Context<Self>) {
        if let Some(trigger) = self.route.trigger() {
            let work = send(cx.host(), Op::End { trigger });
            self.act(work, cx);
        }
    }
}
