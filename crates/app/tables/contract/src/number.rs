//! Numbers as a table keeps them: whole digits and how many of those stand after the point, so that money
//! is exact and every computer works out the same.
use std::cmp::Ordering;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// The most digits kept after the point.
pub const MOST_PLACES: u8 = 15;

const TEN: i128 = 10;

/// `digits` with the point `places` from their right, and no nought at the end of what follows it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Number {
    pub digits: i64,
    pub places: u8,
}

fn divided(digits: i128, by: i128) -> i128 {
    let (whole, rest) = (digits / by, digits % by);
    let is_half_or_more = rest.unsigned_abs() * 2 >= by.unsigned_abs();
    match (is_half_or_more, (digits < 0) == (by < 0)) {
        (false, _) => whole,
        (true, true) => whole + 1,
        (true, false) => whole - 1,
    }
}

impl From<i64> for Number {
    fn from(digits: i64) -> Number {
        Number { digits, places: 0 }
    }
}

impl Ord for Number {
    fn cmp(&self, other: &Number) -> Ordering {
        let places = self.places.max(other.places);
        self.at(places).cmp(&other.at(places))
    }
}

impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Number) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Number {
    pub const NOUGHT: Number = Number {
        digits: 0,
        places: 0,
    };

    /// None where it is larger than a table keeps.
    pub fn of(mut digits: i128, mut places: u32) -> Option<Number> {
        let most = u32::from(MOST_PLACES);
        if places > most {
            let over = TEN.checked_pow(places - most);
            digits = over.map_or(0, |over| divided(digits, over));
            places = most;
        }
        while (places > 0) & (digits % TEN == 0) {
            digits /= TEN;
            places -= 1;
        }
        let mut over = 1;
        let mut dropped = 0;
        while i64::try_from(divided(digits, over)).is_err() {
            if dropped == places {
                return None;
            }
            over *= TEN;
            dropped += 1;
        }
        let digits = i64::try_from(divided(digits, over)).ok()?;
        match dropped {
            0 => Some(Number {
                digits,
                places: places as u8,
            }),
            _ => Number::of(i128::from(digits), places - dropped),
        }
    }

    fn at(self, places: u8) -> i128 {
        i128::from(self.digits) * TEN.pow(u32::from(places - self.places))
    }

    pub fn plus(self, other: Number) -> Option<Number> {
        let places = self.places.max(other.places);
        Number::of(self.at(places) + other.at(places), places.into())
    }

    pub fn less(self, other: Number) -> Option<Number> {
        self.plus(other.negative())
    }

    pub fn times(self, other: Number) -> Option<Number> {
        let digits = i128::from(self.digits) * i128::from(other.digits);
        Number::of(digits, u32::from(self.places) + u32::from(other.places))
    }

    /// None by nought too.
    pub fn over(self, other: Number) -> Option<Number> {
        if other.digits == 0 {
            return None;
        }
        let wanted = u32::from(MOST_PLACES) + u32::from(other.places) - u32::from(self.places);
        let raised = wanted.min(19);
        let digits = i128::from(self.digits) * TEN.pow(raised);
        let places = u32::from(self.places) + raised - u32::from(other.places);
        Number::of(divided(digits, other.digits.into()), places)
    }

    pub fn negative(self) -> Number {
        Number {
            digits: self.digits.saturating_neg(),
            places: self.places,
        }
    }

    pub fn size(self) -> Number {
        match self.digits < 0 {
            true => self.negative(),
            false => self,
        }
    }

    pub fn is_nought(self) -> bool {
        self.digits == 0
    }

    /// The whole number at or below it.
    pub fn floor(self) -> i64 {
        self.digits.div_euclid(10_i64.pow(self.places.into()))
    }

    /// Halves go away from nought. Fewer than no `places` round to tens and hundreds.
    pub fn rounded(self, places: i32) -> Option<Number> {
        self.cut(places, divided)
    }

    /// Towards nought.
    pub fn cut_short(self, places: i32) -> Option<Number> {
        self.cut(places, |digits, by| digits / by)
    }

    /// Away from nought.
    pub fn cut_long(self, places: i32) -> Option<Number> {
        self.cut(places, |digits, by| {
            let more = i128::from(digits % by != 0) * digits.signum();
            digits / by + more
        })
    }

    fn cut(self, places: i32, by: impl Fn(i128, i128) -> i128) -> Option<Number> {
        let dropped = i32::from(self.places) - places;
        let Ok(dropped) = u32::try_from(dropped) else {
            return Some(self);
        };
        let over = TEN.checked_pow(dropped)?;
        let kept = by(self.digits.into(), over);
        match u32::try_from(places) {
            Ok(places) => Number::of(kept, places),
            Err(_) => Number::of(kept.checked_mul(TEN.pow(places.unsigned_abs()))?, 0),
        }
    }

    pub fn raised(self, to: Number) -> Option<Number> {
        let is_whole = to.places == 0;
        if !is_whole {
            let is_a_root = to
                == Number {
                    digits: 5,
                    places: 1,
                };
            return is_a_root.then(|| self.root()).flatten();
        }
        let times = u32::try_from(to.digits.unsigned_abs()).ok()?;
        let mut left = times;
        let mut step = self;
        let mut out = Number::from(1);
        while left > 0 {
            if left % 2 == 1 {
                out = out.times(step)?;
            }
            left /= 2;
            if left > 0 {
                step = step.times(step)?;
            }
        }
        match to.digits < 0 {
            true => Number::from(1).over(out),
            false => Some(out),
        }
    }

    pub fn root(self) -> Option<Number> {
        if self.digits < 0 {
            return None;
        }
        let odd = self.places % 2;
        let raised = 18 - u32::from(odd);
        let square = i128::from(self.digits).checked_mul(TEN.pow(raised))?;
        let places = (u32::from(self.places) + raised) / 2;
        Number::of(square.isqrt(), places)
    }

    /// Reads `1,234.50`, `-3`, `(12)`, `+4e3` and digits set apart in threes by spaces.
    pub fn read(typed: &str) -> Option<Number> {
        let typed = typed.trim();
        let in_brackets = typed
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'));
        if let Some(inside) = in_brackets {
            let number = Number::read(inside)?;
            return (number.digits > 0).then(|| number.negative());
        }
        let (is_negative, rest) = match typed.strip_prefix(['-', '\u{2212}']) {
            Some(rest) => (true, rest),
            None => (false, typed.strip_prefix('+').unwrap_or(typed)),
        };
        let (rest, power) = match rest.split_once(['e', 'E']) {
            Some((rest, power)) => (rest, power.parse::<i32>().ok()?),
            None => (rest, 0),
        };
        let (whole, part) = rest.split_once('.').unwrap_or((rest, ""));
        let whole = together(whole)?;
        let holds_digits = !whole.is_empty() | !part.is_empty();
        let is_plain = part.bytes().all(|byte| byte.is_ascii_digit());
        if !(holds_digits & is_plain) {
            return None;
        }
        let part = &part[..part.len().min(30)];
        let digits = [whole.as_str(), part].concat();
        let digits = digits.trim_start_matches('0');
        let digits: i128 = match digits {
            "" => 0,
            digits => digits.get(..38).map_or(digits, |cut| cut).parse().ok()?,
        };
        let is_whole = whole.trim_start_matches('0').len() + part.len() <= 38;
        if !is_whole {
            return None;
        }
        let digits = if is_negative { -digits } else { digits };
        let places = part.len() as i32 - power;
        match u32::try_from(places) {
            Ok(places) => Number::of(digits, places),
            Err(_) => {
                let raised = TEN.checked_pow(places.unsigned_abs())?;
                Number::of(digits.checked_mul(raised)?, 0)
            }
        }
    }

    /// With `places` digits after the point, or as many as it has, and `between` every three before it.
    pub fn shown(self, places: Option<u8>, between: &str) -> String {
        let cut = places.and_then(|places| self.rounded(places.into()));
        let number = cut.unwrap_or(self);
        let digits = number.digits.unsigned_abs().to_string();
        let digits = format!("{digits:0>width$}", width = usize::from(number.places) + 1);
        let (whole, part) = digits.split_at(digits.len() - usize::from(number.places));
        let mut out = String::new();
        if number.digits < 0 {
            out.push('-');
        }
        for (at, digit) in whole.chars().enumerate() {
            let ends_three = (at > 0) & ((whole.len() - at) % 3 == 0);
            if ends_three {
                out.push_str(between);
            }
            out.push(digit);
        }
        let after = places.unwrap_or(number.places).max(number.places);
        if after > 0 {
            out.push('.');
            out.push_str(part);
            out.extend(std::iter::repeat_n('0', usize::from(after - number.places)));
        }
        out
    }
}

impl std::fmt::Display for Number {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.shown(None, ""))
    }
}

fn together(whole: &str) -> Option<String> {
    let is_plain = whole.bytes().all(|byte| byte.is_ascii_digit());
    if is_plain {
        return Some(whole.to_owned());
    }
    let mark = whole.chars().find(|c| !c.is_ascii_digit())?;
    let sets_apart = [',', ' ', '\'', '\u{a0}', '\u{202f}', '\u{2009}'].contains(&mark);
    if !sets_apart {
        return None;
    }
    let groups: Vec<&str> = whole.split(mark).collect();
    let (first, last) = (groups.first()?, groups.last()?);
    let between = &groups[1..groups.len() - 1];
    let is_grouped = [
        (1..=3).contains(&first.len()),
        last.len() == 3,
        between.iter().all(|group| (2..=3).contains(&group.len())),
        groups
            .iter()
            .all(|group| group.bytes().all(|byte| byte.is_ascii_digit())),
    ];
    is_grouped
        .iter()
        .all(|holds| *holds)
        .then(|| groups.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(typed: &str) -> Number {
        Number::read(typed).unwrap_or_else(|| panic!("{typed} does not read"))
    }

    #[test]
    fn what_people_type_reads_and_what_is_no_number_does_not() {
        for (typed, says) in [
            ("1,234.50", "1234.5"),
            ("-3", "-3"),
            ("\u{2212}3", "-3"),
            ("(12.10)", "-12.1"),
            ("+4e3", "4000"),
            ("1.5E-3", "0.0015"),
            (".5", "0.5"),
            ("7.", "7"),
            ("1 234 567", "1234567"),
            ("12,34,567", "1234567"),
            ("0.30000000000000004", "0.3"),
            ("000", "0"),
        ] {
            assert_eq!(n(typed).to_string(), says, "{typed}");
        }
        for typed in [
            "", "-", ".", "1,23", "12a", "1.2.3", "1,2345", "n/a", "e5", "()",
        ] {
            assert_eq!(Number::read(typed), None, "{typed}");
        }
    }

    #[test]
    fn money_adds_up_to_the_cent_and_a_third_is_cut_at_the_last_place() {
        assert_eq!(n("0.1").plus(n("0.2")), Some(n("0.3")));
        assert_eq!(
            n("1").over(n("3")).unwrap().to_string(),
            "0.333333333333333"
        );
        assert_eq!(
            n("2").over(n("3")).unwrap().to_string(),
            "0.666666666666667"
        );
        assert_eq!(n("18240").over(n("152")), Some(n("120")));
        assert_eq!(n("1").over(n("0")), None);
        assert_eq!(n("-7").times(n("0.5")), Some(n("-3.5")));
    }

    #[test]
    fn what_is_larger_than_a_table_keeps_is_none_and_never_wraps() {
        let most = Number::from(i64::MAX);
        assert_eq!(most.plus(most), None);
        assert_eq!(most.times(most), None);
        assert_eq!(n("9223372036854775807"), most);
        assert_eq!(Number::read("92233720368547758070"), None);
        let small = n("0.000000000000001");
        assert_eq!(most.plus(small), Some(most));
    }

    #[test]
    fn rounding_goes_away_from_nought_at_a_half() {
        assert_eq!(n("2.5").rounded(0), Some(n("3")));
        assert_eq!(n("-2.5").rounded(0), Some(n("-3")));
        assert_eq!(n("1234").rounded(-2), Some(n("1200")));
        assert_eq!(n("2.449").cut_short(1), Some(n("2.4")));
        assert_eq!(n("2.401").cut_long(1), Some(n("2.5")));
        assert_eq!((n("-2.5").floor(), n("2.5").floor()), (-3, 2));
    }

    #[test]
    fn powers_and_roots_come_out_exact_where_they_are() {
        assert_eq!(n("1.1").raised(n("2")), Some(n("1.21")));
        assert_eq!(n("2").raised(n("-2")), Some(n("0.25")));
        assert_eq!(n("144").root(), Some(n("12")));
        assert_eq!(n("2.25").raised(n("0.5")), Some(n("1.5")));
        assert_eq!(n("-1").root(), None);
        assert_eq!(n("2").root().unwrap().to_string(), "1.414213562");
    }

    #[test]
    fn shown_with_its_places_and_its_thousands_apart() {
        assert_eq!(n("1234567.5").shown(Some(2), ","), "1,234,567.50");
        assert_eq!(n("-999").shown(None, ","), "-999");
        assert_eq!(n("0.005").shown(Some(2), ","), "0.01");
        assert_eq!(n("12").shown(Some(0), ","), "12");
    }

    #[test]
    fn the_same_amount_is_equal_and_in_order_however_it_was_typed() {
        assert_eq!(n("1.50"), n("1.5"));
        assert!((n("1.5") < n("1.51")) & (n("-2") < n("-1.99")));
    }
}
