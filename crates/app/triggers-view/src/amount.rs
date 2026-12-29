//! A value of a figure as its reader writes it: in the largest unit there is one of, with at most one
//! decimal.
use metrics_contract::Unit;
use triggers_contract::MILLION;
use view::design;

const MILLISECOND: u64 = 1_000;
const SECOND: u64 = 1_000 * MILLISECOND;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

const KILO: u64 = 1_000;
const MEGA: u64 = 1_000 * KILO;
const GIGA: u64 = 1_000 * MEGA;
const TERA: u64 = 1_000 * GIGA;

fn tenths(value: u64, one: u64) -> String {
    let tenths = (u128::from(value) * 10 + u128::from(one) / 2) / u128::from(one);
    match tenths % 10 {
        0 => (tenths / 10).to_string(),
        tenth => format!("{}.{tenth}", tenths / 10),
    }
}

/// Millionths as a share of a whole.
pub(crate) fn share(millionths: u64) -> String {
    format!("{}%", tenths(millionths, MILLION / 100))
}

fn lasting(micros: u64) -> String {
    match micros {
        0..MILLISECOND => format!("{micros} µs"),
        MILLISECOND..SECOND => say!(milliseconds, amount = tenths(micros, MILLISECOND)),
        SECOND..MINUTE => say!(seconds, amount = tenths(micros, SECOND)),
        MINUTE..HOUR => say!(minutes, amount = tenths(micros, MINUTE)),
        HOUR..DAY => say!(hours, amount = tenths(micros, HOUR)),
        DAY.. => say!(days, amount = tenths(micros, DAY)),
    }
}

fn bytes(bytes: u64) -> String {
    let (one, unit) = match bytes {
        0..KILO => (1, "B"),
        KILO..MEGA => (KILO, "kB"),
        MEGA..GIGA => (MEGA, "MB"),
        GIGA..TERA => (GIGA, "GB"),
        TERA.. => (TERA, "TB"),
    };
    format!("{} {unit}", tenths(bytes, one))
}

pub(crate) fn amount(unit: Unit, value: u64) -> String {
    match unit {
        Unit::Count => design::grouped(value),
        Unit::Millionths => share(value),
        Unit::Microseconds => lasting(value),
        Unit::Bytes => bytes(value),
    }
}

#[test]
fn an_amount_reads_in_its_unit() {
    assert_eq!(amount(Unit::Count, 41_203), "41,203");
    assert_eq!(amount(Unit::Millionths, 126_000), "12.6%");
    assert_eq!(amount(Unit::Microseconds, 640), "640 µs");
    assert_eq!(amount(Unit::Microseconds, 1_250_000), "1.3 s");
    assert_eq!(amount(Unit::Microseconds, 30 * MINUTE), "30 min");
    assert_eq!(amount(Unit::Microseconds, 36 * HOUR), "1.5 d");
    assert_eq!(amount(Unit::Bytes, 18_400_000_000), "18.4 GB");
    assert_eq!(amount(Unit::Bytes, 0), "0 B");
}
