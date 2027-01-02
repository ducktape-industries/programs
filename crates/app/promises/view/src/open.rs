//! The promise that is open: how it stands, what was counted for it, when it broke, and the one it
//! stands in place of or that stands in its place. Opening another drops it whole.
use promises_contract::{Break, BreakOf, Card, Counted, Measure, Op, PageRequest, Promise, ask};
use view::labels::Labels;
use view::prelude::*;

use crate::{Promises, act};

/// The most of what was counted that is read and drawn.
pub(crate) const LAST: u64 = 100;
/// The most of those not kept that the page names.
pub(crate) const NAMED: usize = 10;
const BREAKS: u64 = 5;

#[derive(Default)]
pub(crate) struct Open {
    card: Reread<Option<Card>>,
    pub(crate) counted: Reread<Vec<Counted>>,
    pub(crate) breaks: Reread<Vec<Break>>,
    pub(crate) other: Reread<Option<Card>>,
    pub(crate) labels: Labels,
    /// Where the reader stands among those not kept, and among the times it broke.
    pub(crate) stand: design::Stand,
    pub(crate) broke: design::Stand,
    /// Whether it was asked to be kept no more, which is asked once again.
    pub(crate) is_ending: bool,
}

impl Open {
    pub(crate) fn card(&self) -> &Reread<Option<Card>> {
        &self.card
    }

    pub(crate) fn promise(&self) -> Option<&Promise> {
        let card = self.card.ready()?.as_ref()?;
        Some(&card.promise)
    }

    pub(crate) fn breaks_with_a_task(&self) -> impl Iterator<Item = BreakOf> {
        let promise = self.promise().map(|promise| promise.id);
        let breaks = self.breaks.ready().into_iter().flatten();
        let breaks = breaks.filter(|broke| broke.task.is_some());
        let of = move |broke: &Break| {
            Some(BreakOf {
                promise: promise?,
                n: broke.n,
            })
        };
        breaks.filter_map(of)
    }
}

pub(crate) fn break_whose_task_is_open(promise: &Promise) -> BreakOf {
    BreakOf {
        promise: promise.id,
        n: promise.breaks,
    }
}

/// What a counted one is linked by. What an account reported has no place but the promise.
pub(crate) fn link_of(chain: &str, measure: &Measure, counted: &Counted) -> Option<String> {
    let is_reported = matches!(measure, Measure::Reported { .. });
    let (program, tail) = ducklink::parts(&counted.address).filter(|_| !is_reported)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::mint(chain, &program, &tail)
}

impl Promises {
    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let Some(promise) = self.route.promise() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.card,
            ask::Promise { promise },
            |card| card.and_then(|card| card.read()),
            Self::read_the_other,
        );
        cx.stand(
            self,
            |view| &mut view.open.counted,
            ask::Counted {
                promise,
                page: PageRequest::resume(None, LAST),
            },
            |counted| counted.items.iter().filter_map(|one| one.read()).collect(),
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.open.breaks,
            ask::Breaks {
                promise,
                page: PageRequest::resume(None, BREAKS),
            },
            |breaks| breaks.items.iter().filter_map(|one| one.read()).collect(),
            |_, _| {},
        );
    }

    fn read_the_other(&mut self, cx: &mut Context<Self>) {
        let other = self.open.promise().and_then(|promise| {
            let replaced_by = promise.ended.and_then(|ended| ended.replaced_by);
            replaced_by.or(promise.over)
        });
        if let Some(promise) = other {
            cx.stand(
                self,
                |view| &mut view.open.other,
                ask::Promise { promise },
                |card| card.and_then(|card| card.read()),
                |_, _| {},
            );
        }
    }

    /// What each one counted is called is its own program's to say.
    pub(crate) fn name_what_was_counted(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.chain.clone() else {
            return;
        };
        let Some(measure) = self.open.promise().map(|open| open.terms.measure.clone()) else {
            return;
        };
        let counted = self.open.counted.ready().into_iter().flatten();
        let missed = counted.filter(|one| !one.kept).take(NAMED);
        let links = missed.filter_map(|one| link_of(&chain, &measure, one));
        let links: Vec<String> = links.collect();
        let at_once = links.len() as u64;
        let labels = &mut self.open.labels;
        labels.show(&chain, links, at_once, cx, |view: &mut Promises| {
            &mut view.open.labels
        });
    }

    fn sends(&mut self, of: fn(u64) -> Op, cx: &mut Context<Self>) {
        if let Some(promise) = self.route.promise() {
            let work = act::send(cx.host(), of(promise));
            self.act(work, cx);
        }
    }

    pub(crate) fn agree(&mut self, cx: &mut Context<Self>) {
        self.sends(|promise| Op::Agree { promise }, cx);
    }

    pub(crate) fn end(&mut self, cx: &mut Context<Self>) {
        self.sends(|promise| Op::End { promise }, cx);
    }

    pub(crate) fn asks_to_end(&mut self, is_ending: bool, cx: &mut Context<Self>) {
        self.open.is_ending = is_ending;
        cx.notify();
    }

    /// Takes the task of a break where nobody has it.
    pub(crate) fn take(&mut self, of: BreakOf, cx: &mut Context<Self>) {
        if let Some((task, account)) = self.task_of(of).zip(self.account) {
            let work = act::take(cx.host(), task.clone(), account);
            self.act(work, cx);
        }
    }
}
