//! The computers that run a part of the core, each with the version it is on (README).
use view::design::Tone;
use view::prelude::*;
use view::{Div, Stateful};

use super::super::On;
use super::super::list::{counted, word};
use crate::Place;
use crate::core::Core;
use crate::core::standing::{Computer, Stands, Turn};

fn state(core: &Core, computer: &Computer) -> (String, Tone) {
    let is_moving = core.standing.stands == Stands::Moving;
    let runs = computer.runs.clone();
    match computer.turn {
        Turn::Restarting => (say!(restarting).to_owned(), Tone::Warning),
        Turn::Updated if is_moving => (say!(updated).to_owned(), Tone::Good),
        Turn::Behind if is_moving => (say!(next).to_owned(), Tone::Quiet),
        Turn::Updated | Turn::Behind => (
            runs.unwrap_or_else(|| say!(its_own_build).to_owned()),
            Tone::Quiet,
        ),
        Turn::Untold => (
            runs.unwrap_or_else(|| say!(not_said).to_owned()),
            Tone::Quiet,
        ),
    }
}

fn row(on: On, core: &Core, place: &Place, (at, computer): (usize, &Computer)) -> Stateful<Div> {
    let does = match (place, computer.validates) {
        (Place::Halo, _) => say!(halo),
        (_, true) => say!(validator),
        (_, false) => say!(keeps_copy),
    };
    let (state, tone) = state(core, computer);
    let words = design::row_words(design::row_title(
        computer.who.in_full(),
        on.ladder,
        on.theme,
    ));
    design::row(("apps-computer-row", at), on.ladder, on.theme)
        .min_h(on.ladder.row_tall)
        .flex_shrink_0()
        .child(words.child(design::row_caption(does, on.ladder, on.theme)))
        .child(word(on, ("apps-computer", at), state, tone))
}

/// A head that counts them, and a row for each.
pub fn listed(on: On, core: &Core, place: &Place) -> Vec<AnyElement> {
    let computers = super::computers(core, place);
    let name = match place {
        Place::Halo => (
            "apps-group-halo-computers",
            say!(computers_that_run_only_halo),
        ),
        _ => ("apps-group-computers", say!(computers)),
    };
    let head = counted(on, name, computers.len()).aria_level(3);
    if computers.is_empty() {
        let is_halo = *place == Place::Halo;
        let words = match is_halo {
            true => say!(every_computer_here_keeps_network),
            false => say!(none_are_listed),
        };
        let none = design::quiet(words, on.theme).px(design::space::BLOCK);
        return vec![head.into_any_element(), none.into_any_element()];
    }
    let rows = computers.iter().enumerate();
    let rows = rows.map(|computer| row(on, core, place, computer).into_any_element());
    [head.into_any_element()].into_iter().chain(rows).collect()
}
