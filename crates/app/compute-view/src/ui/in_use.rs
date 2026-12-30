//! How much of a computer the network uses: now, and as a line a kind over the last hour, day or week,
//! against what its owner lets it use where they set a limit.
use view::design::{Chart, Ladder, Series, Span, Tone};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::heading;
use crate::used::InUse;
use crate::went::{Kind, Known, Reach, Went};
use crate::{Compute, Offer};

const CHART: Rems = design::rem(220.);

/// A computer, what is in use of it, and how that is drawn.
#[derive(Clone, Copy)]
struct Shown<'a> {
    view: &'a Compute,
    offer: &'a Offer,
    uses: &'a InUse,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

pub(super) fn section(
    view: &Compute,
    offer: &Offer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let section = design::section(theme).gap(design::space::MD);
    let title = heading("in-use", say!(in_use), ladder);
    let Some(uses) = &offer.uses else {
        let unmeasured = design::quiet(say!(nothing_was_measured_on_it), theme);
        return section.child(title).child(unmeasured);
    };
    let shown = Shown {
        view,
        offer,
        uses,
        ladder,
        theme,
    };
    let known = view.went(&offer.node);
    let is_measured = |kind: &Kind| {
        let went = match &known {
            Known::Read(went) => went.is_known(*kind),
            _ => false,
        };
        went | kind.now(uses).is_some()
    };
    let (measured, unmeasured): (Vec<Kind>, Vec<Kind>) =
        Kind::ALL.into_iter().partition(is_measured);
    let reaches = match known {
        Known::Unkept => None,
        _ if measured.is_empty() => None,
        _ => Some(reaches(view, ladder, theme, cx)),
    };
    let head = match ladder.touch {
        true => div().flex().flex_col().gap(design::space::SM),
        false => (div().flex().flex_wrap().items_center().justify_between()).gap(design::space::MD),
    };
    let drawn: Vec<Div> = (measured.iter())
        .filter_map(|kind| shown.drawn(*kind, &known, cx))
        .map(|drawn| design::room(div(), CHART).child(drawn))
        .collect();
    let drawn = div()
        .flex()
        .flex_wrap()
        .gap_x(design::space::XL)
        .gap_y(design::space::LG)
        .children(drawn);
    let refused = match known {
        Known::Refused(refusal) => {
            let again =
                cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.read_went_again(cx));
            let why = design::sentence(refusal);
            Some(design::refused("used", why, ladder, theme, again))
        }
        _ => None,
    };
    let breaks = matches!(known, Known::Read(went) if measured.iter().any(|kind| !went.gaps(*kind, kind.now(uses)).is_empty()));
    let unmeasured = (!unmeasured.is_empty()).then(|| {
        let kinds: Vec<_> = unmeasured.into_iter().map(Kind::title).collect();
        say!(not_measured_on_it, kinds = kinds.join(", "))
    });
    let breaks = breaks.then(|| say!(nothing_was_measured_where_it_breaks).to_owned());
    let notes = [shown.files_read(), breaks, unmeasured];
    section
        .child(head.child(title).children(reaches))
        .child(shown.of_what())
        .child(drawn)
        .children(refused)
        .children((notes.into_iter().flatten()).map(|note| design::quiet(note, theme)))
}

fn reaches(
    view: &Compute,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let choices = Reach::ALL.iter().enumerate().map(|(at, reach)| {
        let id = ElementId::from(format!("used-reach-{at}"));
        (id, SharedString::from(reach.said()))
    });
    let pick = cx.processor(|view: &mut Compute, picked: usize, _, cx| {
        let reach = Reach::ALL.get(picked).copied();
        view.reaches(reach.unwrap_or_default(), cx);
    });
    let picked = Reach::ALL.iter().position(|reach| *reach == view.reach);
    let how_far = say!(how_far_back);
    design::segmented(
        "used-reaches",
        how_far,
        ladder,
        theme,
        picked,
        choices,
        pick,
    )
}

/// The top of a chart that reaches as high as `most`, in hundredths, whose half is a short number too.
fn top(most: u64) -> u64 {
    let mut unit = 100;
    loop {
        let tops = [1, 2, 4, 6, 8, 10].map(|times| times * unit);
        if let Some(top) = tops.into_iter().find(|top| *top >= most) {
            return top;
        }
        unit *= 10;
    }
}

impl Reach {
    fn at(self, time: u64) -> String {
        match self {
            Reach::Hour | Reach::Day => design::clock(time),
            Reach::Week => format!("{}, {}", design::day_and_month(time), design::hour(time)),
        }
    }
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Cpus => "used-cpus",
            Kind::Memory => "used-memory",
            Kind::Disk => "used-disk",
        }
    }
}

impl Shown<'_> {
    fn of_what(self) -> Div {
        let network = design::network_called(&self.view.chain);
        let at = &self.uses.at;
        let most = self.offer.most.listed(&Kind::ALL);
        let said = match (self.offer.limits.is_any(), most.is_empty()) {
            (true, _) => say!(of_what_its_owner_lets_it_use, network, at),
            (false, true) => say!(its_owner_set_no_limit, network, at),
            (false, false) => say!(no_limit_but_what_it_is_set_up_for, network, most, at),
        };
        let line = design::quiet(said, self.theme);
        self.view.accounts.once_named(line, [network])
    }

    /// Whoever looks at their computer sees that memory taken as well.
    fn files_read(self) -> Option<String> {
        let held = self.uses.files_read.map(design::gigabytes)?;
        let is_said = design::measured(held) != design::measured(0);
        is_said.then(|| say!(more_holds_files_it_read, gb = Kind::Memory.measured(held)))
    }

    fn drawn(self, kind: Kind, known: &Known, cx: &mut Context<Compute>) -> Option<AnyElement> {
        let chart = match known {
            Known::Coming => self.to_come(kind),
            Known::Read(went) if went.is_known(kind) => self.line(kind, went, cx),
            Known::Read(_) | Known::Unkept | Known::Refused(_) => return self.at_present(kind),
        };
        let limit = kind.limit(&self.offer.limits);
        let bounds = cx.listener(move |view: &mut Compute, at: &Bounds<Pixels>, _, cx| {
            view.charts.plots(kind, *at);
            cx.notify();
        });
        let chart = chart
            .plotted(self.view.charts.plotted(kind), cx.rem_size())
            .on_bounds(bounds);
        let chart = match limit {
            Some(limit) => {
                let said = say!(todays_limit, limit = kind.chosen(limit));
                chart.limit(limit as f64, said)
            }
            None => chart,
        };
        Some(chart.into_any_element())
    }

    fn now(self, kind: Kind) -> String {
        let limit = kind.limit(&self.offer.limits);
        let now = kind.now(self.uses);
        now.map(|now| kind.now_of(now, limit)).unwrap_or_default()
    }

    fn at_present(self, kind: Kind) -> Option<AnyElement> {
        let (ladder, theme) = (self.ladder, self.theme);
        let (id, title, said) = (kind.id(), kind.title(), self.now(kind));
        let now = kind.now(self.uses)?;
        Some(match kind.limit(&self.offer.limits) {
            Some(limit) => {
                let share = now as f32 / limit.max(1) as f32;
                let meter = design::meter(id, title, said, share, ladder, theme);
                meter.tone(Tone::Good).into_any_element()
            }
            None => design::figure(id, title, said, ladder, theme).into_any_element(),
        })
    }

    fn to_come(self, kind: Kind) -> Chart {
        let (id, title, reading) = (kind.id(), kind.title(), say!(reading));
        let chart = design::chart_to_come(id, title, reading, self.ladder, self.theme);
        chart.reading(self.now(kind), "")
    }

    fn line(self, kind: Kind, went: &Went, cx: &mut Context<Compute>) -> Chart {
        let now = kind.now(self.uses);
        let points = went.points(kind, now);
        let most = points.iter().copied().max_by_key(|(_, value)| *value);
        let limit = kind.limit(&self.offer.limits).unwrap_or_default();
        let top = top(most.map_or(limit, |(_, value)| value.max(limit)));
        let line = Series {
            points: (points.into_iter())
                .map(|(time, value)| (time, value as f64))
                .collect(),
            top: top as f64,
            step: false,
        };
        let reach = self.view.reach;
        let picked = self.view.charts.picked(kind);
        let pointed = picked.and_then(|time| design::nearest(&line, time));
        let aside = match (pointed, most) {
            (Some((time, value)), _) => say!(
                amount_at_when,
                amount = kind.measured(value as u64),
                when = reach.at(time)
            ),
            (None, Some((time, value))) => say!(
                most_at_when,
                amount = kind.measured(value),
                when = reach.at(time)
            ),
            (None, None) => String::new(),
        };
        let span = Span {
            from: went.from,
            to: went.to,
            picked,
        };
        let grid = [0, top / 2, top];
        let grid = grid.map(|value| (value as f64, SharedString::from(design::chosen(value))));
        let pick = cx.listener(move |view: &mut Compute, at: &Option<u64>, _, cx| {
            view.charts.pick(kind, *at);
            cx.notify();
        });
        let (id, title) = (kind.id(), kind.title());
        let chart = design::chart(id, title, line, span, self.ladder, self.theme)
            .reading(self.now(kind), aside)
            .grid(grid)
            .gaps(went.gaps(kind, now))
            .joins(went.step)
            .on_pick(pick);
        match reach {
            Reach::Hour | Reach::Day => chart,
            Reach::Week => chart.ticks(design::day_and_month),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_is_as_high_as_what_it_shows_and_its_half_is_a_short_number() {
        let tops = [0, 90, 100, 1_180, 1_900, 2_400, 6_400, 14_000].map(top);
        assert_eq!(tops, [100, 100, 100, 2_000, 2_000, 4_000, 8_000, 20_000]);
    }
}
