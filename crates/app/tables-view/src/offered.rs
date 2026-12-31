//! What the list under a cell offers: the choices of its column, the values of a kind somebody made, or
//! the people whose names are like the words typed.
use tables_contract::sheet::{self, Rulebook};
use tables_contract::{Cell, Column, Kind, Made};

use crate::Tables;
use crate::arranged::said;
use crate::at::{At, Picking};

/// One line of the list: what is put into the cell, how it is called, and whose face it wears.
pub(crate) struct Offer {
    pub(crate) puts: String,
    pub(crate) named: String,
    /// What the cell shows for it, where that is another thing.
    pub(crate) shown: Option<String>,
    pub(crate) account: Option<u64>,
    pub(crate) is_new: bool,
    pub(crate) is_it: bool,
}

/// The values a kind somebody made has in its list, and what was typed where the kind takes it.
fn of_made(
    rulebook: &Rulebook,
    (made, column): (&Made, &Column),
    cell: &Cell,
    typed: &str,
) -> Vec<Offer> {
    let line = |puts: &str, says: Option<&String>| {
        let is = rulebook.read(column, puts, None);
        let shown = said(rulebook, column, &is);
        let named = says.cloned().unwrap_or_else(|| puts.to_owned());
        Offer {
            puts: puts.to_owned(),
            shown: (shown != named).then_some(shown),
            named,
            account: None,
            is_new: false,
            is_it: *cell == is,
        }
    };
    let folded = typed.to_lowercase();
    let offers = made.offers.iter();
    let offers = offers.map(|offer| line(&offer.value, offer.says.as_ref()));
    let mut lines: Vec<Offer> = offers
        .filter(|offer| offer.named.to_lowercase().contains(&folded))
        .collect();
    let is = rulebook.read(column, typed, None);
    let is_there = |line: &Offer| rulebook.read(column, &line.puts, None) == is;
    let is_another = !lines.iter().any(is_there) & !rulebook.is_unread(column, &is);
    if is_another & !folded.is_empty() {
        lines.push(line(typed, None));
    }
    lines
}

/// Every value of the list of the column's made kind, for where no one cell is asked about.
pub(crate) fn of_list(rulebook: &Rulebook, column: &Column) -> Vec<Offer> {
    let of = |made: Made| of_made(rulebook, (&made, column), &Cell::Empty, "");
    column.made().map(of).unwrap_or_default()
}

pub(crate) fn offered(view: &Tables, at: &At, column: &Column, picking: &Picking) -> Vec<Offer> {
    let cell = view.open.cell(at.row, at.column);
    let typed = picking.typed();
    let folded = typed.to_lowercase();
    let made = column.made();
    let mut lines: Vec<Offer> = match (&made, &column.kind) {
        (Some(made), _) => of_made(&view.open.rulebook, (made, column), &cell, &typed),
        (None, Kind::Person) => (view.people.faces().iter())
            .map(|face| Offer {
                puts: format!("<@{}>", face.number),
                named: view.named(face.number),
                shown: None,
                account: Some(face.number),
                is_new: false,
                is_it: cell == Cell::Person(face.number),
            })
            .collect(),
        _ => {
            let offered = column.choices.iter().filter(|choice| !choice.removed);
            let found = offered.filter(|choice| choice.name.to_lowercase().contains(&folded));
            let mut found: Vec<_> = found.collect();
            found.sort_by_key(|choice| {
                let name = choice.name.to_lowercase();
                (name != folded, !name.starts_with(&folded))
            });
            found
                .into_iter()
                .map(|choice| Offer {
                    puts: choice.name.clone(),
                    named: choice.name.clone(),
                    shown: None,
                    account: None,
                    is_new: false,
                    is_it: cell == Cell::Choice(choice.choice),
                })
                .collect()
        }
    };
    let is_there =
        sheet::choice_named(&column.choices, &typed).is_some_and(|choice| !choice.removed);
    let is_new = (column.kind == Kind::Choice) & !typed.is_empty() & !is_there;
    if is_new {
        lines.push(Offer {
            named: say!(add_choice, choice = typed.clone()),
            shown: None,
            puts: typed,
            account: None,
            is_new,
            is_it: false,
        });
    } else if folded.is_empty() & !tables_contract::pick::is_empty(&cell) {
        lines.push(Offer {
            puts: String::new(),
            named: say!(leave_it_empty).to_owned(),
            shown: None,
            account: None,
            is_new: false,
            is_it: false,
        });
    }
    lines
}
