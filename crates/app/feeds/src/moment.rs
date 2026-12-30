//! When something was, in the ways feeds and services write it: `2026-12-29T19:07:00Z`,
//! `Tue, 29 Dec 2026 19:07:00 GMT`, and the seconds or milliseconds since 1970.
use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;

/// Seconds or milliseconds, by how many digits there are.
fn counted(said: &str) -> Option<u64> {
    let count: u64 = said.parse().ok()?;
    match said.len() {
        10 => Some(count * 1_000),
        13 => Some(count),
        _ => None,
    }
}

/// In ms. None for what is written otherwise, and for a time without its zone.
pub(crate) fn read(said: &str) -> Option<u64> {
    let said = said.trim();
    if let Some(ms) = counted(said) {
        return Some(ms);
    }
    let at = said.parse::<Timestamp>().or_else(|_| {
        let parser = DateTimeParser::new().relaxed_weekday(true);
        parser.parse_timestamp(said)
    });
    u64::try_from(at.ok()?.as_millisecond()).ok()
}

#[test]
fn each_way_of_writing_a_time_are_read() {
    let same = [
        "2026-12-29T19:07:00Z",
        " 2026-12-30T04:07:00+09:00 ",
        "Tue, 29 Dec 2026 19:07:00 GMT",
        "Mon, 29 Dec 2026 19:07:00 +0000",
        "29 Dec 2026 14:07:00 -0500",
        "1798571220",
        "1798571220000",
    ];
    for said in same {
        assert_eq!(read(said), Some(1_798_571_220_000), "{said}");
    }
    for said in [
        "",
        "yesterday",
        "2026-12-29",
        "20261229",
        "1969-12-29T19:07:00Z",
    ] {
        assert_eq!(read(said), None, "{said}");
    }
}
