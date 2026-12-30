//! What the list under a cell offers: the choices of its column, or the people whose names are like the
//! words typed.
use tables_contract::{Cell, Column, Kind};

use crate::Tables;
use crate::at::{At, Picking};

/// One line of the list: what is put into the cell, how it is called, and whose face it wears.
pub(crate) struct Offer {
    pub(crate) puts: String,
    pub(crate) named: String,
    pub(crate) account: Option<u64>,
    pub(crate) is_new: bool,
    pub(crate) is_it: bool,
}

pub(crate) fn offered(view: &Tables, at: &At, column: &Column, picking: &Picking) -> Vec<Offer> {
    let cell = view.open.cell(at.row, at.column);
    let typed = picking.typed();
    let folded = typed.to_lowercase();
    let mut lines: Vec<Offer> = match column.kind {
        Kind::Person => (view.people.faces().iter())
            .map(|face| Offer {
                puts: format!("<@{}>", face.number),
                named: view.named(face.number),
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
                    account: None,
                    is_new: false,
                    is_it: cell == Cell::Choice(choice.choice),
                })
                .collect()
        }
    };
    let is_there = tables_contract::sheet::choice_named(&column.choices, &typed)
        .is_some_and(|choice| !choice.removed);
    let is_new = (column.kind == Kind::Choice) & !typed.is_empty() & !is_there;
    if is_new {
        lines.push(Offer {
            named: say!(add_choice, choice = typed.clone()),
            puts: typed,
            account: None,
            is_new,
            is_it: false,
        });
    } else if folded.is_empty() & !tables_contract::pick::is_empty(&cell) {
        lines.push(Offer {
            puts: String::new(),
            named: say!(leave_it_empty).to_owned(),
            account: None,
            is_new: false,
            is_it: false,
        });
    }
    lines
}
