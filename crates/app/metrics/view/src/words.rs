//! What the view says of a figure, beside the sentences of its `pack/`: its words in the reader's
//! language, and an amount in the unit it is counted in.
use metrics_contract::{
    DAY, Dashboard, EVERY, Figure, HOUR, Kind, Moved, Of, Standing, Takes, Unit, part_of,
};
use serde::{Deserialize, Serialize};
use view::design;
use view::sentence::spoken;

pub(crate) const NOTHING: &str = "–";

const SECONDS: f64 = 1_000_000.;
const MINUTES: f64 = 60. * SECONDS;
const HOURS: f64 = 60. * MINUTES;
const DAYS: f64 = 24. * HOURS;
const KILO: f64 = 1_024.;
const SIZES: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// How far back a line goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Reach {
    #[default]
    TwoDays,
    TwoWeeks,
    Quarter,
    Year,
}

impl Reach {
    pub(crate) const ALL: [Reach; 4] =
        [Reach::TwoDays, Reach::TwoWeeks, Reach::Quarter, Reach::Year];

    pub(crate) fn spans(self) -> (u64, u64) {
        match self {
            Reach::TwoDays => (2 * DAY, EVERY),
            Reach::TwoWeeks => (14 * DAY, HOUR),
            Reach::Quarter => (90 * DAY, 6 * HOUR),
            Reach::Year => (365 * DAY, DAY),
        }
    }

    pub(crate) fn said(self) -> &'static str {
        match self {
            Reach::TwoDays => say!(two_days),
            Reach::TwoWeeks => say!(two_weeks),
            Reach::Quarter => say!(ninety_days),
            Reach::Year => say!(one_year),
        }
    }

    pub(crate) fn each_point(self) -> &'static str {
        match self {
            Reach::TwoDays => say!(each_point_is_five_minutes),
            Reach::TwoWeeks => say!(each_point_is_an_hour),
            Reach::Quarter => say!(each_point_is_six_hours),
            Reach::Year => say!(each_point_is_a_day),
        }
    }
}

/// How far back the charts of a dashboard go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Past {
    #[default]
    FourHours,
    TwoDays,
    Week,
}

impl Past {
    pub(crate) const ALL: [Past; 3] = [Past::FourHours, Past::TwoDays, Past::Week];

    pub(crate) fn spans(self) -> (u64, u64) {
        match self {
            Past::FourHours => (4 * HOUR, EVERY),
            Past::TwoDays => (2 * DAY, HOUR / 2),
            Past::Week => (7 * DAY, HOUR),
        }
    }

    pub(crate) fn said(self) -> &'static str {
        match self {
            Past::FourHours => say!(four_hours),
            Past::TwoDays => say!(two_days),
            Past::Week => say!(one_week),
        }
    }

    pub(crate) fn each_point(self) -> &'static str {
        match self {
            Past::FourHours => say!(each_point_is_five_minutes),
            Past::TwoDays => say!(each_point_is_half_an_hour),
            Past::Week => say!(each_point_is_an_hour),
        }
    }
}

fn in_ours<T>(also: &[T], tag: fn(&T) -> &str) -> Option<&T> {
    let ours = spoken().language();
    also.iter().find(|one| tag(one) == ours)
}

pub(crate) fn title(figure: &Figure) -> &str {
    let ours = in_ours(&figure.also, |one| &one.tag);
    ours.map_or(&figure.title, |one| &one.title)
}

pub(crate) fn meaning(figure: &Figure) -> &str {
    let ours = in_ours(&figure.also, |one| &one.tag);
    ours.map_or(&figure.meaning, |one| &one.meaning)
}

pub(crate) fn dashboard(dashboard: &Dashboard) -> &str {
    let ours = in_ours(&dashboard.also, |one| &one.tag);
    ours.map_or(&dashboard.title, |one| &one.title)
}

fn sort(kind: &Kind) -> &str {
    let ours = in_ours(&kind.also, |one| &one.tag);
    ours.map_or(&kind.title, |one| &one.title)
}

pub(crate) fn of(figure: &Figure) -> &str {
    match &figure.of {
        Of::Network => say!(whole_network),
        Of::Programs => say!(programs),
        Of::Accounts => say!(accounts),
        Of::Computers => say!(computers),
        Of::Parts(kind) | Of::Things(kind) => sort(kind),
    }
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn short(key: &str) -> String {
    key.chars().take(8).collect()
}

pub(crate) fn part<'a>(program: &str, thing: &'a str) -> &'a str {
    thing.strip_prefix(&part_of(program, "")).unwrap_or(thing)
}

fn number(value: f64) -> String {
    let is_whole = value.fract().abs() < f64::EPSILON;
    match value {
        _ if is_whole | (value >= 100.) => design::grouped(value.round() as u64),
        _ if value >= 1. => format!("{value:.1}"),
        _ => format!("{value:.2}"),
    }
}

fn share(value: f64) -> String {
    format!("{}%", number(value / 10_000.))
}

fn time(value: f64) -> String {
    match value {
        _ if value == 0. => say!(number_seconds, number = number(value)),
        _ if value >= DAYS => say!(number_days, number = number(value / DAYS)),
        _ if value >= HOURS => say!(number_hours, number = number(value / HOURS)),
        _ if value >= MINUTES => say!(number_minutes, number = number(value / MINUTES)),
        _ if value >= SECONDS => say!(number_seconds, number = number(value / SECONDS)),
        _ if value >= 1_000. => say!(number_ms, number = number(value / 1_000.)),
        _ => format!("{} µs", number(value)),
    }
}

fn size(value: f64) -> String {
    let mut value = value;
    let mut sizes = SIZES.into_iter();
    let mut size = sizes.next().unwrap_or_default();
    for larger in sizes {
        if value < KILO {
            break;
        }
        value /= KILO;
        size = larger;
    }
    format!("{} {size}", number(value))
}

pub(crate) fn scale(unit: Unit) -> fn(f64) -> String {
    match unit {
        Unit::Count => number,
        Unit::Millionths => share,
        Unit::Microseconds => time,
        Unit::Bytes => size,
    }
}

pub(crate) fn amount(unit: Unit, value: Option<u64>) -> String {
    value.map_or_else(|| NOTHING.to_owned(), |value| scale(unit)(value as f64))
}

pub(crate) fn top(unit: Unit, highest: f64) -> f64 {
    let units: &[f64] = match unit {
        Unit::Count | Unit::Millionths => &[1.],
        Unit::Microseconds => &[DAYS, HOURS, MINUTES, 1.],
        Unit::Bytes => &[
            KILO * KILO * KILO * KILO,
            KILO * KILO * KILO,
            KILO * KILO,
            KILO,
            1.,
        ],
    };
    let highest = highest.max(1.);
    let unit = units.iter().copied().find(|unit| highest >= *unit);
    let unit = unit.unwrap_or(1.);
    let within = highest / unit;
    let magnitude = 10_f64.powf(within.log10().floor());
    let steps = [1., 2., 5., 10.].map(|step| step * magnitude);
    let round = steps.into_iter().find(|step| *step >= within);
    round.unwrap_or(10. * magnitude) * unit
}

pub(crate) fn stands(figure: &Figure, standing: &Standing) -> String {
    let said = |value: Option<u64>| value.map(|value| amount(figure.unit, Some(value)));
    if figure.takes != Takes::Growing {
        return amount(figure.unit, standing.newest);
    }
    let day = said(standing.day).map(|amount| say!(amount_a_day, amount));
    let hour = || said(standing.hour).map(|amount| say!(amount_in_the_last_hour, amount));
    let newest = || said(standing.newest).map(|amount| say!(amount_in_five_minutes, amount));
    let longest = day.or_else(hour).or_else(newest);
    longest.unwrap_or_else(|| NOTHING.to_owned())
}

pub(crate) fn beside(figure: &Figure, standing: &Standing) -> String {
    let said = |value: u64| amount(figure.unit, Some(value));
    let lately = match figure.takes {
        Takes::Growing => {
            let hour = standing.hour.filter(|_| standing.day.is_some()).map(said);
            hour.map(|amount| say!(amount_in_the_last_hour, amount))
        }
        Takes::Standing | Takes::Mean | Takes::Spread | Takes::Since => {
            let day = standing.day.map(said);
            day.map(|amount| say!(amount_over_the_last_day, amount))
        }
    };
    let before = standing.day_a_week_before.map(said);
    let before = before.map(|amount| say!(amount_a_week_before, amount));
    let said: Vec<String> = lately.into_iter().chain(before).collect();
    said.join(", ")
}

pub(crate) fn moved(figure: &Figure, moved: &Moved) -> String {
    let said = |value: u64| amount(figure.unit, Some(value));
    let before = moved.day_before.map(said);
    let before = before.map(|amount| say!(amount_the_day_before, amount));
    let week = moved.week_before.map(said);
    let week = week.map(|amount| say!(amount_a_week_before, amount));
    let said: Vec<String> = before.into_iter().chain(week).collect();
    said.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_said_in_the_unit_it_is_read_in() {
        for (unit, value, said) in [
            (Unit::Count, 12_340, "12,340"),
            (Unit::Millionths, 130_000, "13%"),
            (Unit::Millionths, 400, "0.04%"),
            (Unit::Microseconds, 0, "0 s"),
            (Unit::Microseconds, 850, "850 µs"),
            (Unit::Microseconds, 3_400, "3.4 ms"),
            (Unit::Microseconds, 90_000_000, "1.5 min"),
            (Unit::Bytes, 1_536, "1.5 KB"),
            (Unit::Bytes, 5 << 40, "5 TB"),
        ] {
            assert_eq!(amount(unit, Some(value)), said);
        }
        assert_eq!(amount(Unit::Count, None), NOTHING, "unread is no zero");
    }

    #[test]
    fn a_plot_ends_at_a_round_amount_of_the_unit_it_is_read_in() {
        assert_eq!(top(Unit::Count, 0.), 1.);
        assert_eq!(top(Unit::Count, 340.), 500.);
        assert_eq!(top(Unit::Microseconds, 1.5 * HOURS), 2. * HOURS);
        assert_eq!(top(Unit::Bytes, 3. * KILO * KILO), 5. * KILO * KILO);
    }
}
