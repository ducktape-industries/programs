//! The block clock as a model reads and writes it: a moment in UTC, alone or as the last key of a
//! message's first line, and one it names in any zone.
use ::program::{Error, ExecCtx, invalid};
use chrono::{DateTime, SecondsFormat};

pub(crate) fn utc(time: u64) -> String {
    i64::try_from(time)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .map_or_else(
            || format!("{time} ms"),
            |moment| moment.to_rfc3339_opts(SecondsFormat::Secs, true),
        )
}

pub(crate) fn dated(said: &str, time: u64) -> String {
    let (keys, words) = said.split_at(said.find('\n').unwrap_or(said.len()));
    format!("{keys} time={}{words}", utc(time))
}

pub(crate) fn ahead(ctx: &ExecCtx, named: &str) -> Result<u64, Error> {
    let now = ctx.env().time;
    let moment = DateTime::parse_from_rfc3339(named).map_err(|_| {
        invalid(format!(
            "{named:?} is no time: write its date, its time of day and how far its zone is from UTC, as in 2027-01-04T09:00:00+09:00. It is {} now",
            utc(now)
        ))
    })?;
    match u64::try_from(moment.timestamp_millis()) {
        Ok(time) if time > now => Ok(time),
        Ok(_) | Err(_) => Err(invalid(format!(
            "{named} is over: it is {} now, so name a later time",
            utc(now)
        ))),
    }
}
