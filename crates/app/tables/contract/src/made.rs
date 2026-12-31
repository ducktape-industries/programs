//! Kinds of column that somebody made here: each is one of `Kind` with a name, an icon and rules of its own,
//! which are formulas over the one value a cell holds.
use crate::formula::{Formula, holds};
use crate::model::{Cell, Column, Kind, Made, Offered};
use crate::sheet;

/// What a rule calls the value of the cell.
const VALUE: &str = "value";

/// The rules of a made kind, read once for many cells: what its cells are kept as, what it lets in of
/// that, and what it makes of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    kind: Kind,
    offers: Vec<Offered>,
    takes: Option<Formula>,
    shows: Option<Formula>,
    opens: Option<Formula>,
}

fn rule(written: &Option<String>) -> Result<Option<Formula>, String> {
    let written = written.as_deref().unwrap_or_default();
    if written.trim().is_empty() {
        return Ok(None);
    }
    let value = |named: &str| named.eq_ignore_ascii_case(VALUE).then_some(0);
    let read = Formula::read(written, &value).map_err(|why| {
        format!("the rule {written} does not read, and {{value}} is all it can name: {why}")
    })?;
    match read.goes_by_the_day() {
        true => Err(format!(
            "the rule {written} goes by the day it is, and what a cell takes and shows is the same on each"
        )),
        false => Ok(Some(read)),
    }
}

fn comes_to(rule: &Formula, cell: &Cell) -> Option<Cell> {
    rule.worked(&|_| Ok(cell.clone()), 0).ok()
}

impl Rules {
    /// What is wrong with one is said in words.
    pub fn read(made: &Made) -> Result<Rules, String> {
        Ok(Rules {
            kind: made.kind.clone(),
            offers: made.offers.clone(),
            takes: rule(&made.takes)?,
            shows: rule(&made.shows)?,
            opens: rule(&made.opens)?,
        })
    }

    /// The rules of a column whose kind somebody made.
    pub(crate) fn of(column: &Column) -> Option<Rules> {
        Rules::read(&column.made()?).ok()
    }

    /// Whether a cell holds what the kind takes: a value of what it is kept as that its rule lets in, or
    /// nothing.
    pub(crate) fn takes(&self, cell: &Cell) -> bool {
        let passes = |rule: &Formula| comes_to(rule, cell).is_some_and(|said| holds(&said));
        match (crate::pick::is_empty(cell), sheet::is_of(&self.kind, cell)) {
            (true, _) => true,
            (false, false) => false,
            (false, true) => self.takes.as_ref().is_none_or(passes),
        }
    }

    /// The value its list calls by these words.
    pub(crate) fn offered(&self, typed: &str) -> Option<&str> {
        let wanted = typed.trim().to_lowercase();
        let is_it = |says: &String| says.trim().to_lowercase() == wanted;
        let offered = (self.offers.iter()).find(|offer| offer.says.as_ref().is_some_and(is_it));
        offered.map(|offer| offer.value.as_str())
    }

    fn says(&self, rule: &Option<Formula>, cell: &Cell) -> Option<String> {
        let has_a_value = !crate::pick::is_empty(cell) & self.takes(cell);
        let rule = rule.as_ref().filter(|_| has_a_value)?;
        let said = sheet::text(&Column::default(), &comes_to(rule, cell)?);
        (!said.is_empty()).then_some(said)
    }

    /// What a cell shows in place of its value.
    pub(crate) fn shown(&self, cell: &Cell) -> Option<String> {
        self.says(&self.shows, cell)
    }

    /// The link that a press beside the value opens.
    pub(crate) fn opened(&self, cell: &Cell) -> Option<String> {
        self.says(&self.opens, cell)
    }
}

impl Column {
    /// The kind somebody made that its cells are of, beside the `kind` they are kept as.
    pub fn made(&self) -> Option<Made> {
        self.made.0.as_ref()?.read()
    }
}

#[cfg(test)]
mod tests {
    use abi::open::{Later, Open};

    use super::*;
    use crate::model::{Filter, Kind, Offered, Pick, Test};
    use crate::pick::Names;
    use crate::sheet::{Rulebook, Sheet, text};

    fn of(made: Made) -> Column {
        Column {
            column: 1,
            name: "Any".into(),
            kind: made.kind.clone(),
            made: Later(Some(Open::of(&made))),
            ..Column::default()
        }
    }

    /// One to five, drawn as so many dots.
    fn roast() -> Column {
        let offer = |value: &str, says: &str| Offered {
            value: value.into(),
            says: Some(says.into()),
        };
        let plain = Offered {
            value: "3".into(),
            says: None,
        };
        of(Made {
            kind: Kind::Number { places: None },
            takes: Some("AND({value} >= 1, {value} <= 5, {value} = INT({value}))".into()),
            shows: Some("REPT(\"\u{25cf}\", {value}) & REPT(\"\u{25cb}\", 5 - {value})".into()),
            offers: vec![offer("1", "Light"), plain, offer("5", "Dark")],
            ..Made::default()
        })
    }

    /// The number of an order, whose page a press opens.
    fn order() -> Column {
        of(Made {
            takes: Some("AND(LEFT({value}, 3) = \"NZ-\", LEN({value}) = 7)".into()),
            opens: Some("\"https://example.org/orders/\" & RIGHT({value}, 4)".into()),
            ..Made::default()
        })
    }

    #[test]
    fn a_made_kind_takes_what_its_rule_lets_in_and_keeps_the_rest_as_words() {
        for (column, typed, says, is_odd) in [
            (roast(), "4", "4", false),
            (roast(), " dark ", "5", false),
            (roast(), "9", "9", true),
            (roast(), "burnt", "burnt", true),
            (roast(), "", "", false),
            (order(), "NZ-1042", "NZ-1042", false),
            (order(), "ask Bo", "ask Bo", true),
        ] {
            let rulebook = Rulebook::of([&column]);
            let cell = rulebook.read(&column, typed, None);
            assert_eq!(text(&column, &cell), says, "{typed}");
            assert_eq!(rulebook.is_unread(&column, &cell), is_odd, "{typed}");
        }
    }

    #[test]
    fn a_cell_kept_before_its_column_was_of_the_kind_is_judged_by_it_too() {
        let columns = [roast()];
        let sheet = Sheet::of(&columns, 0);
        for (kept, is_odd) in [(3, false), (12, true)] {
            let cells = [Cell::Number(kept.into())];
            let line = sheet.line(&cells);
            let cell = line.cell(1).unwrap();
            assert_eq!(
                sheet.rulebook.is_unread(&columns[0], &cell),
                is_odd,
                "{kept}"
            );
            assert_eq!(line.text(1), kept.to_string());
        }
    }

    #[test]
    fn what_it_shows_and_opens_is_made_of_the_value_and_of_nothing_there_is_nothing() {
        let columns = [roast()];
        let sheet = Sheet::of(&columns, 0);
        let shown = |cell: Cell| sheet.line(&[cell]).shown(1);
        assert_eq!(
            shown(Cell::Number(2.into())),
            "\u{25cf}\u{25cf}\u{25cb}\u{25cb}\u{25cb}"
        );
        assert_eq!(shown(Cell::Number(12.into())), "12");
        assert_eq!(shown(Cell::Empty), "");
        let opens = |typed: &str| {
            let column = order();
            let rulebook = Rulebook::of([&column]);
            rulebook.opened(&column, &rulebook.read(&column, typed, None))
        };
        assert_eq!(
            opens("NZ-1042").as_deref(),
            Some("https://example.org/orders/1042")
        );
        assert_eq!(opens("ask Bo"), None);
    }

    #[test]
    fn words_a_kind_of_numbers_does_not_take_are_shown_and_opened_as_no_number() {
        let number = Kind::Number { places: None };
        let up_to_five = of(Made {
            kind: number.clone(),
            takes: Some("{value} <= 5".into()),
            shows: Some("REPT(\"\u{25cf}\", {value})".into()),
            ..Made::default()
        });
        let any_order = of(Made {
            kind: number,
            shows: Some("\"No. \" & {value}".into()),
            opens: Some("\"https://example.org/orders/\" & {value}".into()),
            ..Made::default()
        });
        for (column, typed) in [(up_to_five, "12"), (any_order, "ask Bo")] {
            let columns = [column];
            let sheet = Sheet::of(&columns, 0);
            let rulebook = &sheet.rulebook;
            let cells = [rulebook.read(&columns[0], typed, None)];
            assert!(rulebook.is_unread(&columns[0], &cells[0]), "{typed}");
            assert_eq!(sheet.line(&cells).shown(1), typed);
            assert_eq!(rulebook.opened(&columns[0], &cells[0]), None, "{typed}");
        }
    }

    #[test]
    fn rows_are_asked_for_by_a_value_that_no_cell_can_hold_and_by_what_an_offer_is_called() {
        let columns = [roast()];
        let sheet = Sheet::of(&columns, 0);
        let names = Names {
            columns: &columns,
            gone: &[],
        };
        let finds = |test: Test, value: &str| {
            let pick = Pick {
                filters: Some(vec![Filter {
                    column: "Any".into(),
                    test,
                    values: Some(vec![value.into()]),
                }]),
                ..Pick::default()
            };
            let picked = sheet.picked(names, &[&pick]).unwrap();
            let cells = [1, 5].map(|roast| [Cell::Number(roast.into())]);
            cells.map(|cells| sheet.takes(&picked, &sheet.line(&cells)))
        };
        assert_eq!(finds(Test::Above, "0"), [true, true]);
        assert_eq!(finds(Test::Below, "6"), [true, true]);
        assert_eq!(finds(Test::Is, "Dark"), [false, true]);
    }

    #[test]
    fn a_rule_that_names_another_column_or_goes_by_the_day_is_refused() {
        let refused = |rule: &str| {
            let made = Made {
                takes: Some(rule.into()),
                ..Made::default()
            };
            Rules::read(&made).unwrap_err()
        };
        assert!(refused("{Spent} > 1").contains("{value} is all it can name"));
        assert!(refused("{value} > TODAY()").contains("goes by the day"));
    }
}
