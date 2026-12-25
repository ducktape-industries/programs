//! Seconds since 1970 as S3 stamps a request, and out of the `date` a server answers with.
const DAY: u64 = 86_400;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The days since 1970 of a date, by years that begin in March so a leap day ends one.
fn days(year: u64, month: u64, day: u64) -> u64 {
    let year = if month > 2 { year } else { year - 1 };
    let month = (month + 9) % 12;
    let past = year * 365 + year / 4 - year / 100 + year / 400;
    past + (month * 153 + 2) / 5 + day - 1 - 719_468
}

fn date(days: u64) -> (u64, u64, u64) {
    let days = days + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let turned = u64::from(month <= 2);
    (era * 400 + year + turned, month, day)
}

/// `20130524T000000Z`.
pub(crate) fn stamp(at: u64) -> String {
    let (year, month, day) = date(at / DAY);
    let (hour, minute, second) = (at % DAY / 3600, at % 3600 / 60, at % 60);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

/// The time of `Fri, 24 May 2013 00:00:00 GMT`.
fn read(date: &str) -> Option<u64> {
    let mut parts = date.split_ascii_whitespace().skip(1);
    let day: u64 = parts.next()?.parse().ok()?;
    let named = parts.next()?;
    let month = MONTHS.iter().position(|month| *month == named)? as u64 + 1;
    let year: u64 = parts.next()?.parse().ok()?;
    let clock: Vec<u64> = (parts.next()?.split(':'))
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let [hour, minute, second] = clock[..] else {
        return None;
    };
    let since = (year >= 1970).then(|| days(year, month, day))?;
    Some(since * DAY + hour * 3600 + minute * 60 + second)
}

/// The server's clock as it answered.
pub(crate) fn told(headers: &[(String, String)]) -> Option<u64> {
    let mut headers = headers.iter();
    let (_, date) = headers.find(|(name, _)| name.eq_ignore_ascii_case("date"))?;
    read(date)
}
