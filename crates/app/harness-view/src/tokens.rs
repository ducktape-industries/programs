//! What the network's agents used, from harness's sums of it: the hours the Stats page tells, by the
//! hour or by the day, and those it measures them against, and what the rows of any hours come to, in
//! tokens and at the prices harness keeps.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{Cost, ModelPrice, PageRequest, Usage, UsageStat};
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub(crate) const HOUR: u64 = 3_600_000;
pub(crate) const DAY: u64 = 24 * HOUR;
pub(crate) const DAYS_OF_A_WEEK: usize = 7;
const DAYS_BEFORE_A_DAY: u64 = 7;

/// How far back the page reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Range {
    #[default]
    Day,
    Week,
    Month,
}

impl Range {
    pub const ALL: [Range; 3] = [Range::Day, Range::Week, Range::Month];

    fn days(self) -> u64 {
        match self {
            Range::Day => 1,
            Range::Week => DAYS_OF_A_WEEK as u64,
            Range::Month => 30,
        }
    }

    pub fn hours(self) -> u64 {
        self.days() * 24
    }

    fn step_its_rows_are_read_by(self) -> u64 {
        match self {
            Range::Day | Range::Week => HOUR,
            Range::Month => DAY,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Range::Day => "day",
            Range::Week => "week",
            Range::Month => "month",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Range::Day => say!(n24_hours),
            Range::Week => say!(n7_days),
            Range::Month => say!(n30_days),
        }
    }

    pub fn label_on_a_phone(self) -> &'static str {
        match self {
            Range::Day => say!(n24_hours_short),
            Range::Week => say!(n7_days_short),
            Range::Month => say!(n30_days_short),
        }
    }

    pub fn span(self, now: u64) -> Span {
        let (from, to) = window(now, self);
        let first = day_of(to - HOUR) + 1 - self.days();
        let mut hours = Span { from, to }.hours();
        let from = match self {
            Range::Day => from,
            Range::Week | Range::Month => hours.find(|hour| day_of(*hour) >= first).unwrap_or(from),
        };
        Span { from, to }
    }

    pub fn before(self, span: Span) -> Span {
        match self {
            Range::Day => Span {
                from: span.from.saturating_sub(DAYS_BEFORE_A_DAY * DAY),
                to: span.from,
            },
            Range::Week | Range::Month => span.earlier(self.days() * DAY),
        }
    }
}

/// The hours in `[from, to)` that end with the one under way.
pub(crate) fn window(now: u64, range: Range) -> (u64, u64) {
    let to = now / HOUR * HOUR + HOUR;
    (to - range.hours() * HOUR, to)
}

/// The reader's own day that `time` falls on, counted from the first of 1970.
pub(crate) fn day_of(time: u64) -> u64 {
    design::local(time) / DAY
}

/// Where in the reader's day `hour` begins.
pub(crate) fn of_day(hour: u64) -> usize {
    (design::local(hour) % DAY / HOUR) as usize
}

/// Whole hours one after another, `[from, to)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub from: u64,
    pub to: u64,
}

impl Span {
    pub fn hour(hour: u64) -> Span {
        Span {
            from: hour,
            to: hour + HOUR,
        }
    }

    pub fn is_an_hour(self) -> bool {
        self.to - self.from == HOUR
    }

    pub fn holds(self, hour: u64) -> bool {
        (self.from..self.to).contains(&hour)
    }

    pub fn hours(self) -> impl DoubleEndedIterator<Item = u64> {
        (self.from / HOUR..self.to / HOUR).map(|hour| hour * HOUR)
    }

    fn earlier(self, by: u64) -> Span {
        Span {
            from: self.from.saturating_sub(by),
            to: self.to.saturating_sub(by),
        }
    }
}

/// The days of `span`, each the hours of it that the reader's day holds.
pub(crate) fn days(span: Span) -> Vec<Span> {
    let mut days: Vec<Span> = Vec::new();
    for hour in span.hours() {
        match days.last_mut() {
            Some(day) if day_of(day.from) == day_of(hour) => day.to = hour + HOUR,
            _ => days.push(Span::hour(hour)),
        }
    }
    days
}

/// What one agent used of one model at one price in the hour, or in the day, that `hour` is of.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub hour: u64,
    pub agent: u64,
    pub provider: Option<String>,
    pub model: String,
    pub calls: u64,
    pub usage: Usage,
}

/// How often an agent asked a model, and how often no answer came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Asks {
    pub made: u64,
    pub failed: u64,
}

impl Asks {
    pub fn add(&mut self, stat: &UsageStat) {
        self.made += stat.responses + stat.summaries + stat.model_failures;
        self.failed += stat.model_failures;
    }
}

/// What was used in the hours of a range.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Used {
    pub range: Range,
    pub span: Span,
    pub rows: Vec<Row>,
    pub asks: BTreeMap<u64, Asks>,
    pub complete: bool,
}

/// What was used in the hours a range is measured against.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Before {
    pub range: Range,
    pub span: Span,
    pub rows: Vec<Row>,
    pub first_used: Option<u64>,
}

/// What a range is measured by, once it is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Usual {
    Was(u64, Unit),
    /// Nothing measures it: the network's first use, in this hour, came after those days began.
    FirstUsed(u64),
}

/// What an amount is told in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Unit {
    #[default]
    Tokens,
    Dollars,
}

/// What some rows come to: all their tokens, what those cost whose model has a price, and how many
/// have none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sum {
    pub calls: u64,
    pub usage: Usage,
    pub cost: Cost,
    pub unpriced: u64,
}

pub(crate) fn all(usage: &Usage) -> u64 {
    usage.input + usage.output + usage.cache_read + usage.cache_write
}

impl Sum {
    pub fn tokens(&self) -> u64 {
        all(&self.usage)
    }

    pub fn much(&self, unit: Unit) -> u64 {
        match unit {
            Unit::Tokens => self.tokens(),
            Unit::Dollars => self.cost.all(),
        }
    }

    /// None of it has a price, though something was used.
    pub fn has_no_price(&self) -> bool {
        self.unpriced > 0 && self.unpriced == self.tokens()
    }

    pub fn add(&mut self, other: &Sum) {
        self.calls += other.calls;
        self.usage.input += other.usage.input;
        self.usage.output += other.usage.output;
        self.usage.cache_read += other.usage.cache_read;
        self.usage.cache_write += other.usage.cache_write;
        self.cost.add(&other.cost);
        self.unpriced += other.unpriced;
    }

    pub fn take(&mut self, calls: u64, usage: &Usage, price: Option<&ModelPrice>) {
        self.calls += calls;
        self.usage.input += usage.input;
        self.usage.output += usage.output;
        self.usage.cache_read += usage.cache_read;
        self.usage.cache_write += usage.cache_write;
        match price {
            Some(row) => self.cost.add(&row.price.of(usage)),
            None => self.unpriced += all(usage),
        }
    }
}

impl Row {
    fn price<'a>(&self, prices: &'a [ModelPrice]) -> Option<&'a ModelPrice> {
        let provider = self.provider.as_deref()?;
        ModelPrice::at(prices, provider, &self.model, self.hour)
    }
}

/// The rows within `told`, summed by what `key` parts them into.
pub(crate) fn sums<K: Ord>(
    rows: &[Row],
    told: Span,
    prices: &[ModelPrice],
    key: impl Fn(&Row) -> K,
) -> BTreeMap<K, Sum> {
    let mut sums: BTreeMap<K, Sum> = BTreeMap::new();
    for row in rows.iter().filter(|row| told.holds(row.hour)) {
        let sum = sums.entry(key(row)).or_default();
        sum.take(row.calls, &row.usage, row.price(prices));
    }
    sums
}

pub(crate) fn whole(rows: &[Row], told: Span, prices: &[ModelPrice]) -> Sum {
    sums(rows, told, prices, |_| ())
        .remove(&())
        .unwrap_or_default()
}

/// The prices these rows are told at, the one read the longest ago first.
pub(crate) fn priced_by<'a>(rows: &[Row], prices: &'a [ModelPrice]) -> Vec<&'a ModelPrice> {
    let mut used: Vec<&ModelPrice> = Vec::new();
    for price in rows.iter().filter_map(|row| row.price(prices)) {
        if !used.contains(&price) {
            used.push(price);
        }
    }
    used.sort_by_key(|row| row.set_at);
    used
}

impl Before {
    pub fn sum(&self, prices: &[ModelPrice]) -> Sum {
        whole(&self.rows, self.span, prices)
    }

    fn is_whole(&self) -> bool {
        self.first_used.is_none_or(|hour| hour <= self.span.from)
    }

    pub fn usual(&self, prices: &[ModelPrice], unit: Unit) -> Option<Usual> {
        let first_used = self.first_used?;
        let sum = self.sum(prices).much(unit);
        let usual = match self.range {
            Range::Day => {
                let had = self.span.to.checked_sub(first_used.max(self.span.from))?;
                (sum as f64 / (had as f64 / DAY as f64).max(1.)) as u64
            }
            Range::Week | Range::Month if self.is_whole() => sum,
            Range::Week | Range::Month => return Some(Usual::FirstUsed(first_used)),
        };
        (usual > 0).then_some(Usual::Was(usual, unit))
    }
}

async fn rows(host: &Host, span: Span, step: u64) -> Result<Vec<Row>, Error> {
    let every = host
        .query_all(|page| harness_contract::ask::UsageStretches {
            from: span.from,
            to: span.to,
            step,
            page,
        })
        .await?;
    let rows = every.into_iter().map(|row| Row {
        hour: row.hour,
        agent: row.agent,
        provider: row.provider,
        model: row.model,
        calls: row.summed.calls,
        usage: row.summed.usage,
    });
    Ok(rows.filter(|row| all(&row.usage) > 0).collect())
}

async fn first_used(host: &Host, to: u64) -> Result<Option<u64>, Error> {
    let first = harness_contract::ask::UsageHours {
        from: 0,
        to,
        page: PageRequest::first(1),
    };
    let first = host.query(first).await?;
    Ok(first.items.first().map(|row| row.hour))
}

async fn asks(host: &Host, span: Span) -> Result<(BTreeMap<u64, Asks>, bool), Error> {
    let mut asks: BTreeMap<u64, Asks> = BTreeMap::new();
    let (mut complete, mut after) = (true, None);
    loop {
        let asked = harness_contract::ask::UsageByAgent {
            from: span.from,
            to: span.to,
            page: crate::read::page(after),
        };
        let read = host.query(asked).await?;
        complete &= read.complete;
        for row in read.rows.items {
            asks.entry(row.agent).or_default().add(&row.stat);
        }
        match read.rows.next {
            None => return Ok((asks, complete)),
            next => after = next,
        }
    }
}

/// The hours that are over are asked apart from the one under way, the only one whose answer moves.
pub(crate) async fn used(host: Host, range: Range, span: Span) -> Result<Used, Error> {
    let latest = Span::hour(span.to - HOUR);
    let over = Span {
        from: span.from,
        to: latest.from,
    };
    let ((mut used, now), (mut every, is_complete), (others, complete)) = futures::try_join!(
        async {
            futures::try_join!(
                rows(&host, over, range.step_its_rows_are_read_by()),
                rows(&host, latest, HOUR)
            )
        },
        asks(&host, over),
        asks(&host, latest),
    )?;
    used.extend(now);
    for (agent, more) in others {
        let asks = every.entry(agent).or_default();
        asks.made += more.made;
        asks.failed += more.failed;
    }
    Ok(Used {
        range,
        span,
        rows: used,
        asks: every,
        complete: is_complete && complete,
    })
}

/// The hours of `over` in stretches through which no price changes, each beginning on an hour.
pub(crate) fn at_one_price(over: Span, prices: &[ModelPrice]) -> Vec<Span> {
    let is_within = |from: &u64| over.from < *from && *from < over.to;
    let changes = prices.iter().map(|row| row.from).filter(is_within);
    let hours = changes.map(|from| from.div_ceil(HOUR) * HOUR);
    let mut begins: BTreeSet<u64> = hours.filter(is_within).collect();
    if over.from < over.to {
        begins.insert(over.from);
    }
    let ends = begins.iter().copied().skip(1).chain([over.to]);
    let stretches = begins.iter().copied().zip(ends);
    stretches.map(|(from, to)| Span { from, to }).collect()
}

pub(crate) async fn before(host: Host, range: Range, span: Span) -> Result<Before, Error> {
    let now = span.to;
    let span = range.before(span);
    let (rows, first_used) = futures::try_join!(rows(&host, span, DAY), first_used(&host, now))?;
    Ok(Before {
        range,
        span,
        rows,
        first_used,
    })
}

pub(crate) async fn prices(host: Host) -> Result<Vec<ModelPrice>, Error> {
    host.query_all(|page| harness_contract::ask::Prices { page })
        .await
}

pub(crate) type ModelNames = BTreeMap<(String, String), String>;

pub(crate) async fn model_names(host: Host, providers: Vec<String>) -> Result<ModelNames, Error> {
    let each = providers.into_iter().map(|provider| {
        host.query_all(move |page| harness_contract::ask::ProviderModels {
            provider: provider.clone(),
            page,
        })
    });
    let listed = futures::future::try_join_all(each).await?;
    let models = listed.into_iter().flatten();
    Ok(models
        .map(|model| ((model.provider, model.id), model.name))
        .collect())
}

#[cfg(test)]
mod tests {
    use harness_contract::Price;
    use program::Principal;

    use super::*;

    const NOW: u64 = 1_760_000_003_000;

    fn row(hours_ago: u64, model: &str, input: u64) -> Row {
        Row {
            hour: NOW / HOUR * HOUR - hours_ago * HOUR,
            agent: 7,
            provider: Some("anthropic".into()),
            model: model.into(),
            calls: 1,
            usage: Usage {
                input,
                ..Usage::default()
            },
        }
    }

    fn price(model: &str, from: u64, input: u64) -> ModelPrice {
        ModelPrice {
            provider: "anthropic".into(),
            model: model.into(),
            from,
            price: Price {
                input,
                ..Price::default()
            },
            source: "https://example.com/pricing".into(),
            by: Principal::Account(1),
            set_at: from,
        }
    }

    #[test]
    fn a_week_is_today_and_the_six_days_before_it_from_the_readers_midnight() {
        let week = Range::Week.span(NOW);
        let days = days(week);
        assert_eq!(days.len(), DAYS_OF_A_WEEK);
        assert_eq!(week.to, NOW / HOUR * HOUR + HOUR);
        assert!(days.iter().all(|day| of_day(day.from) == 0));
        assert_eq!(day_of(days[6].from), day_of(NOW));
        let whole = days[..6].iter().all(|day| day.to - day.from == DAY);
        assert!(whole, "{days:?}");
        let before = Range::Week.before(week);
        assert_eq!(
            (week.from - before.from, week.to - before.to),
            (7 * DAY, 7 * DAY)
        );
    }

    #[test]
    fn a_month_is_today_and_the_29_days_before_it_beside_the_same_hours_30_days_earlier() {
        let month = Range::Month.span(NOW);
        let days = days(month);
        assert_eq!(days.len(), 30);
        assert_eq!(day_of(days[29].from), day_of(NOW));
        let whole = days[..29].iter().all(|day| day.to - day.from == DAY);
        assert!(whole, "{days:?}");
        let before = Range::Month.before(month);
        assert_eq!(
            (month.from - before.from, month.to - before.to),
            (30 * DAY, 30 * DAY)
        );
    }

    fn before(range: Range, used: u64, first_used: Option<u64>) -> Before {
        let ago = |hours: u64| NOW / HOUR * HOUR - hours * HOUR;
        Before {
            range,
            span: range.before(range.span(NOW)),
            rows: vec![row(used, "a", 1_400)],
            first_used: first_used.map(ago),
        }
    }

    #[test]
    fn a_usual_day_is_the_average_of_those_the_network_had() {
        let usual = |began| before(Range::Day, 25, Some(began)).usual(&[], Unit::Tokens);
        let was = |much| Some(Usual::Was(much, Unit::Tokens));
        assert_eq!(usual(23 + 7 * 24), was(200), "seven days of it");
        assert_eq!(usual(90 * 24), was(200), "a quiet start is not a beginning");
        assert_eq!(usual(23 + 2 * 24), was(700), "two");
        assert_eq!(usual(24 + 2), was(1_400), "a few hours of one");
        assert_eq!(usual(3), None, "none of it");
        let unpriced = before(Range::Day, 25, Some(90 * 24));
        assert_eq!(unpriced.usual(&[], Unit::Dollars), None, "at no price");
    }

    #[test]
    fn a_week_and_a_month_are_measured_only_where_the_network_had_all_the_days_before() {
        for (range, days) in [(Range::Week, 7), (Range::Month, 30)] {
            let usual = |began| before(range, (days + 1) * 24, began).usual(&[], Unit::Tokens);
            let whole = Some(Usual::Was(1_400, Unit::Tokens));
            assert_eq!(usual(Some(3 * days * 24)), whole, "{range:?}");
            let late = NOW / HOUR * HOUR - (days + 1) * DAY;
            let late = Some(Usual::FirstUsed(late));
            assert_eq!(usual(Some((days + 1) * 24)), late, "{range:?}");
            assert_eq!(usual(None), None, "{range:?}");
        }
    }

    #[test]
    fn hours_are_parted_where_a_price_changes_and_nowhere_else() {
        let over = Span {
            from: 10 * HOUR,
            to: 20 * HOUR,
        };
        let parted = |from: &[u64]| {
            let prices: Vec<ModelPrice> = from.iter().map(|from| price("a", *from, 1)).collect();
            let stretches = at_one_price(over, &prices).into_iter();
            let hours = stretches.map(|span| (span.from / HOUR, span.to / HOUR));
            hours.collect::<Vec<_>>()
        };
        assert_eq!(parted(&[0, 10 * HOUR, 20 * HOUR]), [(10, 20)]);
        assert_eq!(
            parted(&[0, 12 * HOUR, 14 * HOUR + 1, u64::MAX]),
            [(10, 12), (12, 15), (15, 20)],
            "an hour costs what held as it began"
        );
        let nothing = Span {
            from: HOUR,
            to: HOUR,
        };
        assert!(at_one_price(nothing, &[]).is_empty());
    }

    #[test]
    fn a_model_with_no_price_is_left_out_of_the_cost_and_said_to_be() {
        let rows = [
            row(0, "a", 1_000_000),
            row(1, "b", 5_000_000),
            row(2, "a", 2_000_000),
        ];
        let prices = [
            price("a", 0, 4_000_000),
            price("a", NOW / HOUR * HOUR, 5_000_000),
        ];
        let sum = whole(&rows, Range::Day.span(NOW), &prices);
        assert_eq!(sum.tokens(), 8_000_000);
        assert_eq!(sum.cost.all(), 13_000_000, "each hour at the price it had");
        assert_eq!(sum.unpriced, 5_000_000);
        let by = sums(&rows, Range::Day.span(NOW), &prices, |row| {
            row.model.clone()
        });
        assert!(by["b"].has_no_price() && !by["a"].has_no_price());
        let used = priced_by(&rows, &prices);
        assert_eq!(
            used.iter().map(|row| row.from).collect::<Vec<_>>(),
            [0, NOW / HOUR * HOUR]
        );
    }
}
