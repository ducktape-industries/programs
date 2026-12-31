//! When something takes place, in the words calendars use: a clock in a zone, and the rule it takes place
//! again by. Whatever keeps events or reads another service's asks here which moment a clock is, which day
//! comes next by a rule and how many came before it, so that all of them read one rule alike. The rules of
//! the zones are in `tables/zones.txt`, as they hold now: a day of past decades may have had others.
mod clock;
mod dates;
mod rule;
mod series;
mod unread;
pub mod zones;

pub use clock::Clock;
pub use rule::{Often, On, Rule, Until, goes_on_from};
pub use series::{Series, Span};
pub use unread::Unread;
pub use zones::Zone;

pub use jiff::civil::{Date, DateTime, Weekday};

/// The date so many days after another, or before it, or the furthest there is.
pub fn days_from(day: Date, days: i64) -> Date {
    let furthest = match days < 0 {
        true => Date::MIN,
        false => Date::MAX,
    };
    let span = jiff::Span::new().try_days(days);
    let there = span.and_then(|span| day.checked_add(span));
    there.unwrap_or(furthest)
}

/// A date and each that comes after it.
pub fn on_each_day(first: Date) -> impl Iterator<Item = Date> {
    first.series(jiff::Span::new().days(1))
}

#[cfg(test)]
mod tests;
