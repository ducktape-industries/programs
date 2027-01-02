//! What a language does to a number: the plural form it takes, by the rules Unicode's CLDR writes, and the sign between
//! its thousands.
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl Category {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "zero" => Category::Zero,
            "one" => Category::One,
            "two" => Category::Two,
            "few" => Category::Few,
            "many" => Category::Many,
            "other" => Category::Other,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Relation {
    modulus: Option<NonZeroU64>,
    holds_for: Vec<(u64, u64)>,
    is_negated: bool,
    reads_the_number: bool,
}

/// What a language does to a number, as it is written down: in the table of every language (`known`), in the build of
/// whoever says its lines, and in a network's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Written<'a> {
    /// Each plural form but `other` with the condition CLDR writes for it: `one: i = 1 and v = 0; few: ..`.
    pub plurals: &'a str,
    /// The sign between groups of digits.
    pub between: &'a str,
    /// The digit nothing is written with, which the other nine follow.
    pub zero: char,
    /// How many digits stand in the last group, 0 for a language that groups none, and in each before it.
    pub last: u8,
    pub others: u8,
    /// The fewest digits that stand before the first sign.
    pub least: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    plurals: Forms,
    between: String,
    digits: [char; 10],
    last: usize,
    others: usize,
    least: usize,
}

impl Rules {
    pub fn read(written: Written) -> Result<Self, String> {
        let Written {
            plurals,
            between,
            zero,
            last,
            others,
            least,
        } = written;
        let digit = |after: u32| char::from_u32(zero as u32 + after);
        let digits: Option<Vec<char>> = (0..10).map(digit).collect();
        let digits = digits.and_then(|digits| digits.try_into().ok());
        Ok(Self {
            plurals: read(plurals)?,
            between: between.to_owned(),
            digits: digits.ok_or(format!("nine digits do not follow {zero:?}"))?,
            last: last.into(),
            others: usize::from(others).max(1),
            least: least.into(),
        })
    }

    pub(crate) fn of_a(&self, number: u64) -> Category {
        let holds = |all: &Vec<Relation>| all.iter().all(|relation| relation.holds(number));
        let found = self
            .plurals
            .iter()
            .find(|(_, either)| either.iter().any(holds));
        found.map_or(Category::Other, |(form, _)| *form)
    }

    pub fn written(&self, number: u64) -> String {
        let figures = number.to_string();
        let is_grouped = self.last > 0 && figures.len() >= self.last + self.least;
        let begins_a_group = |left: usize| {
            let before_the_last = left.checked_sub(self.last);
            is_grouped && before_the_last.is_some_and(|left| left.is_multiple_of(self.others))
        };
        let mut written = String::with_capacity(figures.len() * 2);
        for (index, figure) in figures.bytes().enumerate() {
            if index > 0 && begins_a_group(figures.len() - index) {
                written.push_str(&self.between);
            }
            written.push(self.digits[usize::from(figure - b'0')]);
        }
        written
    }
}

type Forms = Vec<(Category, Vec<Vec<Relation>>)>;

fn read(rules: &str) -> Result<Forms, String> {
    let rules = rules
        .split(';')
        .map(str::trim)
        .filter(|rule| !rule.is_empty());
    let read = |rule: &str| {
        let (category, holds) = rule
            .split_once(':')
            .ok_or(format!("{rule:?} names no form"))?;
        let form = Category::named(category.trim());
        let form = form.ok_or(format!("{category:?} is no plural form"))?;
        let either = holds
            .split(" or ")
            .map(|all| all.split(" and ").map(relation).collect());
        Ok((form, either.collect::<Result<_, String>>()?))
    };
    rules.map(read).collect()
}

impl Relation {
    fn holds(&self, number: u64) -> bool {
        let read = if self.reads_the_number { number } else { 0 };
        let read = self.modulus.map_or(read, |modulus| read % modulus);
        let is_in = self
            .holds_for
            .iter()
            .any(|(from, to)| (*from..=*to).contains(&read));
        is_in != self.is_negated
    }
}

fn relation(text: &str) -> Result<Relation, String> {
    let wrong = || format!("{text:?} is no plural rule");
    let (read, values, is_negated) = match text.split_once("!=") {
        Some((read, values)) => (read, values, true),
        None => text
            .split_once('=')
            .map(|(read, values)| (read, values, false))
            .ok_or_else(wrong)?,
    };
    let (operand, modulus) = match read.split_once('%') {
        Some((operand, modulus)) => (operand, Some(modulus.trim().parse().map_err(|_| wrong())?)),
        None => (read, None),
    };
    // Of a whole number, n and i are the number and every operand of its fraction is 0.
    let reads_the_number = match operand.trim() {
        "n" | "i" => true,
        "v" | "w" | "f" | "t" | "e" | "c" => false,
        _ => return Err(wrong()),
    };
    let number = |text: &str| text.trim().parse::<u64>().map_err(|_| wrong());
    let holds_for = values.split(',').map(|value| match value.split_once("..") {
        Some((from, to)) => Ok((number(from)?, number(to)?)),
        None => number(value).map(|value| (value, value)),
    });
    Ok(Relation {
        modulus,
        holds_for: holds_for.collect::<Result<_, String>>()?,
        is_negated,
        reads_the_number,
    })
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn a_rule_that_does_not_read_is_refused() {
        assert!(read("one: i = 1 and v = 0; few: n % 10 = 2..4, 9").is_ok());
        assert!(read("").is_ok_and(|forms| forms.is_empty()));
        for wrong in [
            "one",
            "some: i = 1",
            "one: x = 1",
            "one: i",
            "one: i = a",
            "one: i % 0 = 1",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
