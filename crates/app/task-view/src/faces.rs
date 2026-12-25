//! Who takes part in a task, in its row of the list: the faces stand gathered, the owner's first and
//! on top, and spread with their names in NOW's place under a pointer, or once a finger presses them.
use view::accounts::Principal;
use view::design::{CHANGE, Ladder, of_px};
use view::faces::{Faces, Wearer};
use view::motion::{Curve, Timing};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Row;
use crate::list::List;
use crate::ui::caption;

const SHOWN: usize = 4;
pub(crate) const READ: u32 = SHOWN as u32 + 1;
const SIDE: f32 = 22.;
const EDGE: f32 = 1.5;
const GATHERED: f32 = 14.;
const SPREAD: f32 = 30.;
const LIFT: f32 = 5.;

const SPREADS: Timing = Timing {
    duration_ms: 460,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.62),
        steps: None,
    },
};

pub(crate) fn who(faces: &Faces, account: Option<u64>) -> String {
    let named = |number| faces.names().member(&Principal::Account(number));
    account.map_or_else(|| "no one".to_owned(), named)
}

fn step(spread: bool) -> f32 {
    match spread {
        true => SPREAD,
        false => GATHERED,
    }
}

struct Place {
    order: usize,
    of: usize,
    spread: bool,
}

impl Place {
    fn after_the_one_before(&self) -> f32 {
        match self.order {
            0 => -EDGE,
            _ => step(self.spread) - SIDE - 2. * EDGE,
        }
    }

    fn lift(&self) -> f32 {
        let along = (self.order as f32 + 0.5) / self.of as f32;
        match self.spread {
            true => -LIFT * (std::f32::consts::PI * along).sin(),
            false => 0.,
        }
    }
}

fn face(person: &Person, place: Place, theme: &Theme) -> Stateful<Div> {
    let timing = match place.spread {
        true => SPREADS,
        false => CHANGE,
    };
    design::face(person.wears.clone(), px(SIDE + 2. * EDGE), theme)
        .id(("face", person.account))
        .relative()
        .top(px(place.lift()))
        .ml(px(place.after_the_one_before()))
        .border(px(EDGE))
        .border_color(theme.background)
        .motion(design::eases(timing))
}

fn who_takes_part(row: &Row) -> Vec<u64> {
    let others = (row.people.iter().copied()).filter(|account| Some(*account) != row.owner);
    row.owner.into_iter().chain(others).collect()
}

fn under_a_pointer(task: u32, faces: Div, said: String, cx: &mut Context<List>) -> Stateful<Div> {
    let hovered = cx.listener(move |list: &mut List, over: &bool, _, cx| {
        list.spread_people(task, *over, cx);
    });
    faces
        .id(format!("task-{task}-people"))
        .role(Role::Image)
        .aria_label(said)
        .on_hover(hovered)
}

fn under_a_finger(
    task: u32,
    said: String,
    across: f32,
    ladder: &Ladder,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let pressed = cx.listener(move |list: &mut List, _: &ClickEvent, _, cx| {
        let spread = list.spread == Some(task);
        list.spread_people(task, !spread, cx);
    });
    let (width, height) = (of_px(px(across)), of_px(px(SIDE)));
    design::hit(format!("task-{task}-people"), width, height, px(0.), ladder)
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(pressed)
        .consumes_click()
        .consumes_keys(["enter", "space"])
}

#[derive(Clone, PartialEq)]
struct Person {
    account: u64,
    name: String,
    wears: Wearer,
}

/// The people a row draws, and whether more take part than those.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct People {
    drawn: Vec<Person>,
    more: bool,
}

impl People {
    pub(crate) fn of(faces: &Faces, row: &Row) -> Self {
        let mut people = who_takes_part(row);
        let more = people.len() > SHOWN;
        people.truncate(SHOWN);
        let drawn = (people.into_iter())
            .map(|account| Person {
                account,
                name: faces.names().spoken(&Principal::Account(account)),
                wears: faces.of(account),
            })
            .collect();
        Self { drawn, more }
    }

    pub(crate) fn said(&self) -> String {
        let names: Vec<&str> = self
            .drawn
            .iter()
            .map(|person| person.name.as_str())
            .collect();
        let names = names.join(", ");
        match self.more {
            true => format!("{names} and others"),
            false => names,
        }
    }

    pub(crate) fn line(
        &self,
        row: &Row,
        spread: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<List>,
    ) -> Div {
        let (of, said) = (self.drawn.len(), self.said());
        let faces = self
            .drawn
            .iter()
            .enumerate()
            .rev()
            .map(|(order, person)| face(person, Place { order, of, spread }, theme));
        let across = SIDE + step(spread) * of.saturating_sub(1) as f32;
        let faces = div()
            .relative()
            .flex_none()
            .flex()
            .flex_row_reverse()
            .items_center()
            .h(of_px(px(SIDE)))
            .children(faces);
        let faces = match ladder.touch {
            true => {
                let press = under_a_finger(row.id, said.clone(), across, ladder, cx);
                faces.child(press).into_any_element()
            }
            false => under_a_pointer(row.id, faces, said.clone(), cx).into_any_element(),
        };
        let now = caption(row.now.clone(), ladder, theme).id("now");
        let now = design::one_line(design::beside(now), ladder)
            .opacity(if spread { 0. } else { 1. })
            .motion(design::eases(CHANGE));
        let names = caption(said, ladder, theme).id("names");
        let words = match (spread, ladder.narrow) {
            (true, true) => design::beside(names)
                .motion(design::appears())
                .into_any_element(),
            (true, false) => {
                let names = names
                    .absolute()
                    .inset_0()
                    .truncate()
                    .motion(design::appears());
                let both = div().relative().flex_1().min_w(px(0.));
                both.child(now).child(names).into_any_element()
            }
            (false, _) => now.into_any_element(),
        };
        design::beside(design::wraps(div().flex(), ladder))
            .items_center()
            .gap(design::space::SM)
            .children((of > 0).then_some(faces))
            .child(words)
    }
}
