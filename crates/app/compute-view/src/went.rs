//! How much of one computer the network used over the last hour, day or week, as whoever keeps the network's
//! figures (the trait `metrics`) kept what compute says of it. A step nothing was read in holds none: it is
//! not known that nothing was used then.
use compute_contract::PROGRAM;
use error::code;
use metrics_trait::{SHORTEST_STEP, Series, ask};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Compute;
use crate::used::{InUse, Limits};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const KINDS: usize = Kind::ALL.len();

/// How far back the charts go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    Hour,
    #[default]
    Day,
    Week,
}

impl Reach {
    pub const ALL: [Reach; 3] = [Reach::Hour, Reach::Day, Reach::Week];

    /// The whole of it, and how much of it each point is of.
    fn spans(self) -> (u64, u64) {
        match self {
            Reach::Hour => (HOUR, SHORTEST_STEP),
            Reach::Day => (DAY, SHORTEST_STEP),
            Reach::Week => (7 * DAY, HOUR),
        }
    }

    pub fn said(self) -> &'static str {
        match self {
            Reach::Hour => say!(hour),
            Reach::Day => say!(day),
            Reach::Week => say!(week),
        }
    }
}

/// What of a computer is measured, each counted in hundredths: of a CPU, or of a GB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cpus,
    Memory,
    Disk,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Cpus, Kind::Memory, Kind::Disk];

    fn figure(self) -> &'static str {
        match self {
            Kind::Cpus => "cpu-time",
            Kind::Memory => "memory-used",
            Kind::Disk => "disk-used",
        }
    }

    /// What was kept of one `step`: the CPU time taken in it, or the bytes held as it was read.
    fn read(self, kept: u64, step: u64) -> u64 {
        match self {
            Kind::Cpus => kept / (step * 10),
            Kind::Memory | Kind::Disk => design::gigabytes(kept),
        }
    }

    pub fn now(self, uses: &InUse) -> Option<u64> {
        match self {
            Kind::Cpus => uses.cpus,
            Kind::Memory => uses.memory.map(design::gigabytes),
            Kind::Disk => uses.disk.map(design::gigabytes),
        }
    }

    pub fn limit(self, limits: &Limits) -> Option<u64> {
        match self {
            Kind::Cpus => limits.cpus,
            Kind::Memory => limits.memory.map(design::gigabytes),
            Kind::Disk => limits.disk.map(design::gigabytes),
        }
    }
}

/// One line a kind, each with a value a `step` from `from` to `to`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Went {
    pub from: u64,
    pub to: u64,
    pub step: u64,
    lines: [Vec<Option<u64>>; KINDS],
}

impl Went {
    /// Up to the end of the step that goes on.
    fn asked(reach: Reach, now: u64) -> Went {
        let (whole, step) = reach.spans();
        let to = (now / step + 1) * step;
        Went {
            from: to.saturating_sub(whole),
            to,
            step,
            ..Went::default()
        }
    }

    fn answered(self, lines: Vec<Vec<Option<u64>>>) -> Went {
        let mut lines = lines.into_iter();
        let step = self.step;
        let read = |kind: Kind| {
            let kept = lines.next().unwrap_or_default().into_iter();
            kept.map(|kept| Some(kind.read(kept?, step))).collect()
        };
        Went {
            lines: Kind::ALL.map(read),
            ..self
        }
    }

    fn line(&self, kind: Kind) -> &[Option<u64>] {
        &self.lines[kind as usize]
    }

    pub fn is_known(&self, kind: Kind) -> bool {
        self.line(kind).iter().any(Option::is_some)
    }

    /// What was kept of each step and, in the last one, what is in use `now`, so that a line ends in the
    /// number said over it. A step is read only some time after it ended, so nothing is missing while the
    /// newest that ended is unread: the line goes no further than that one until then.
    fn until_now(&self, kind: Kind, now: Option<u64>) -> Vec<Option<u64>> {
        let mut line = self.line(kind).to_vec();
        if line.ends_with(&[None, None]) {
            line.pop();
        }
        if let Some(last) = line.last_mut() {
            *last = now.or(*last);
        }
        line
    }

    /// Each step's time and value, with what is in use `now` at the end.
    pub fn points(&self, kind: Kind, now: Option<u64>) -> Vec<(u64, u64)> {
        let values = (0..).zip(self.until_now(kind, now));
        let points = values.filter_map(|(at, value)| Some((self.from + at * self.step, value?)));
        points.collect()
    }

    pub fn gaps(&self, kind: Kind, now: Option<u64>) -> Vec<(u64, u64)> {
        design::gaps_in(&self.until_now(kind, now), self.from, self.step)
    }
}

/// The charts of one computer, how far back they go, and what a person pointed at on one of them.
#[derive(Default)]
pub struct Charts {
    of: Option<(String, Reach)>,
    went: Reread<Went>,
    plotted: [Option<Bounds<Pixels>>; KINDS],
    picked: Option<(Kind, u64)>,
}

impl Charts {
    fn begin(&mut self, of: Option<(String, Reach)>) {
        *self = Charts {
            of,
            plotted: self.plotted,
            ..Charts::default()
        };
    }

    pub fn plotted(&self, kind: Kind) -> Option<Bounds<Pixels>> {
        self.plotted[kind as usize]
    }

    pub fn plots(&mut self, kind: Kind, at: Bounds<Pixels>) {
        self.plotted[kind as usize] = Some(at);
    }

    pub fn picked(&self, kind: Kind) -> Option<u64> {
        let (of, at) = self.picked?;
        (of == kind).then_some(at)
    }

    /// A chart let go of says none, and so does each one that a finger came down outside of, so a pick
    /// ends with its own chart alone.
    pub fn pick(&mut self, kind: Kind, at: Option<u64>) {
        let is_its_own = self.picked(kind).is_some();
        match at {
            Some(at) => self.picked = Some((kind, at)),
            None if is_its_own => self.picked = None,
            None => {}
        }
    }
}

/// What is known of how the use of a computer went.
pub enum Known<'a> {
    Coming,
    Read(&'a Went),
    /// No program here keeps figures, or the one that does has not come to these yet.
    Unkept,
    Refused(&'a Error),
}

impl Compute {
    /// The computer whose charts are drawn. A phone shows none before one is opened.
    fn charted(&self, cx: &App) -> Option<&str> {
        let first = || {
            let first = self.board.ready()?.offers.first();
            first.filter(|_| !cx.touch()).map(|offer| &*offer.node)
        };
        self.node.as_deref().or_else(first)
    }

    /// The name of `node`'s computer in every figure, none before it said what is in use of it.
    fn goes_by(&self, node: &str) -> Option<String> {
        let mut offers = self.board.ready()?.offers.iter();
        let offer = offers.find(|offer| offer.node == node)?;
        Some(offer.uses.as_ref()?.computer.clone())
    }

    pub fn went(&self, node: &str) -> Known<'_> {
        let of = self.charts.of.as_ref();
        if of.is_none_or(|(of, reach)| (of != node) | (*reach != self.reach)) {
            return Known::Coming;
        }
        match (self.charts.went.ready(), self.charts.went.failed()) {
            (Some(went), _) => Known::Read(went),
            (None, None) => Known::Coming,
            (None, Some(refusal)) => match refusal.code.as_str() {
                code::UNSUPPORTED | code::NOT_FOUND => Known::Unkept,
                _ => Known::Refused(refusal),
            },
        }
    }

    pub fn read_went(&mut self, cx: &mut Context<Self>) {
        let charted = self.charted(cx).filter(|_| self.now > 0);
        let of = charted.map(|node| (node.to_owned(), self.reach));
        if self.charts.of != of {
            self.charts.begin(of.clone());
        }
        let of = of.and_then(|(node, reach)| Some((self.goes_by(&node)?, reach)));
        let Some((computer, reach)) = of else {
            return;
        };
        let asked = Went::asked(reach, self.now);
        let series = Kind::ALL.map(|kind| Series {
            program: PROGRAM.into(),
            figure: kind.figure().into(),
            thing: computer.clone(),
        });
        cx.stand(
            self,
            |view| &mut view.charts.went,
            ask::Lines {
                series: series.into(),
                from: asked.from,
                to: asked.to,
                step: asked.step,
            },
            move |lines| asked.clone().answered(lines),
            |_, _| {},
        );
    }

    pub fn read_went_again(&mut self, cx: &mut Context<Self>) {
        self.charts.went = Reread::default();
        self.read_went(cx);
        cx.notify();
    }

    pub fn reaches(&mut self, reach: Reach, cx: &mut Context<Self>) {
        self.reach = reach;
        self.read_went(cx);
        cx.notify();
    }

    /// The charts go on by the shortest step a line is told in.
    pub fn time_is(&mut self, time: u64, cx: &mut Context<Self>) {
        let now = time / SHORTEST_STEP * SHORTEST_STEP;
        if now != self.now {
            self.now = now;
            self.read_went(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn went(line: &[Option<u64>]) -> Went {
        Went {
            from: 0,
            to: line.len() as u64 * SHORTEST_STEP,
            step: SHORTEST_STEP,
            lines: [line.to_vec(), Vec::new(), Vec::new()],
        }
    }

    /// The points of a line, and where it breaks, each time as the number of its step.
    fn drawn(line: &[Option<u64>], now: Option<u64>) -> [Vec<(u64, u64)>; 2] {
        let went = went(line);
        let points = went.points(Kind::Cpus, now).into_iter();
        let points = points.map(|(time, value)| (time / SHORTEST_STEP, value));
        let gaps = went.gaps(Kind::Cpus, now).into_iter();
        let gaps = gaps.map(|(from, to)| (from / SHORTEST_STEP, to / SHORTEST_STEP));
        [points.collect(), gaps.collect()]
    }

    #[test]
    fn a_line_ends_in_what_is_used_now_with_no_break_before_it() {
        let read = drawn(&[Some(4), Some(4), None], Some(0));
        assert_eq!(read, [vec![(0, 4), (1, 4), (2, 0)], vec![]]);
        let unread = [Some(4), None, None];
        assert_eq!(drawn(&unread, Some(0)), [vec![(0, 4), (1, 0)], vec![]]);
        assert_eq!(drawn(&unread, None), [vec![(0, 4)], vec![]]);
        assert_eq!(drawn(&[], Some(0)), [vec![], vec![]]);
    }

    #[test]
    fn a_step_further_back_that_nothing_was_read_in_stays_a_break() {
        let once = drawn(&[Some(4), None, Some(4), None, None], Some(0));
        assert_eq!(once, [vec![(0, 4), (2, 4), (3, 0)], vec![(1, 2)]]);
        let long = drawn(&[Some(4), None, None, None, None], Some(0));
        assert_eq!(long, [vec![(0, 4), (3, 0)], vec![(1, 3)]]);
    }
}
