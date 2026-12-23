//! The others on the page now, beside the block each is on: their faces left of its words, a dot on
//! a reader's and the name of whoever is editing, one group whoever and however many they are.
use pages_contract::BlockId;
use view::design::{self, Face};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::blocks::{name_of, tipped};
use crate::page_lines::Beside;
use crate::present::Person;
use crate::{Cx, Kit, Pages, words};

/// How the faces stand in the room left of the words: across it, one over another's edge, or down
/// it where the margin holds one alone.
#[derive(Clone, Copy)]
struct Room {
    side: f64,
    gap: f64,
    step: f64,
    across: bool,
}

const SLOTS: usize = 3;
const TAG_W: f64 = 48.;
const TAG_GAP: f64 = 6.;
const TAG_UNDER: f64 = 9.;
const PAST_THE_COMMENT: f64 = 32.;

fn room(view: &Pages, k: &Kit) -> Room {
    match (view.lane_shown, k.ladder.touch) {
        (true, _) => Room {
            side: 22.,
            gap: 10.,
            step: 14.,
            across: true,
        },
        (false, false) => Room {
            side: 18.,
            gap: 3.,
            step: 5.,
            across: false,
        },
        (false, true) => Room {
            side: 14.,
            gap: 1.,
            step: 5.,
            across: false,
        },
    }
}

fn rem(px: f64) -> Rems {
    design::rem(px)
}

fn key(at: Beside, part: &str) -> ElementId {
    let (block, line): (BlockId, usize) = at;
    ElementId::Name(format!("pages-row-{block}-{line}-{part}").into())
}

pub(super) fn beside(
    view: &Pages,
    at: Beside,
    people: &[Person],
    first_line: Rems,
    cx: Cx,
    k: &Kit,
) -> Vec<Stateful<Div>> {
    if people.is_empty() {
        return Vec::new();
    }
    let room = room(view, k);
    let shown = match people.len() > SLOTS {
        true => SLOTS - 1,
        false => people.len(),
    };
    let (shown, more) = people.split_at(shown);
    let mut faces: Vec<Stateful<Div>> = (shown.iter())
        .map(|person| face(view, *person, room, cx, k))
        .collect();
    if !more.is_empty() {
        faces.push(rest(view, at, more, room, k));
    }
    let faces = faces.into_iter().enumerate().map(|(slot, face)| {
        let over = rem(room.step - room.side);
        face.when(slot > 0, |face| match room.across {
            true => face.mr(over),
            false => face.mt(over),
        })
    });
    let tag = tag(view, at, people, room);
    let faces = div()
        .id(key(at, "here"))
        .absolute()
        .top(rem(
            (f64::from(first_line.0) * design::ROOT - room.side) / 2.
        ))
        .right_full()
        .mr(rem(room.gap))
        .flex()
        .map(|faces| match room.across {
            true => faces.flex_row_reverse(),
            false => faces.flex_col(),
        })
        .children(faces);
    match (tag, room.across) {
        (None, _) => vec![faces],
        (Some(tag), true) => vec![
            faces.child(
                tag.right(rem(TAG_GAP - room.gap))
                    .top(rem(room.side - TAG_UNDER)),
            ),
        ],
        (Some(tag), false) => vec![
            faces,
            tag.right(rem(PAST_THE_COMMENT))
                .top(Rems(-design::NAME_TAG_H.0 / 2.)),
        ],
    }
}

fn face(view: &Pages, person: Person, room: Room, cx: Cx, k: &Kit) -> Stateful<Div> {
    let account = person.account;
    let name = name_of(view, account);
    let said = match person.editing {
        true => words::editing(&name),
        false => words::reading(&name),
    };
    let dot = rem((room.side * 0.36).round());
    let dot = div()
        .absolute()
        .right(px(-1.))
        .bottom(px(-1.))
        .size(dot)
        .rounded_full()
        .border_1()
        .border_color(k.theme.background)
        .bg(k.theme.success);
    let name = format!("pages-here-{account}");
    let face = div()
        .id(ElementId::Name(name.clone().into()))
        .relative()
        .flex_none()
        .role(Role::Image)
        .aria_label(said.clone())
        .motion(design::carried(name))
        .child(design::face(
            view.faces.of(account, cx),
            Face::of(room.side as f32),
            &k.theme,
        ))
        .when(!person.editing, |face| face.child(dot));
    tipped(face, said.into(), k.theme)
}

fn rest(view: &Pages, at: Beside, more: &[Person], room: Room, k: &Kit) -> Stateful<Div> {
    let names: Vec<String> = (more.iter())
        .map(|person| name_of(view, person.account))
        .collect();
    let said = words::also_here(&names);
    let count = div()
        .id(key(at, "here-more"))
        .flex_none()
        .size(rem(room.side))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(k.theme.surface_raised)
        .text_color(k.theme.muted)
        .text_size(rem((room.side * 0.45).round()))
        .role(Role::Image)
        .aria_label(said.clone())
        .child(format!("+{}", more.len()));
    tipped(count, said.into(), k.theme)
}

fn tag(view: &Pages, at: Beside, people: &[Person], room: Room) -> Option<Stateful<Div>> {
    let mut editors = people.iter().filter(|person| person.editing);
    let first = editors.next()?;
    let others = editors.count();
    let name = name_of(view, first.account);
    let goes_by = view.faces.name(first.account).cloned();
    let goes_by = goes_by.unwrap_or_else(|| name.clone().into());
    let shown = match others {
        0 => name,
        others => format!("{name} +{others}"),
    };
    let tag = design::name_tag(key(at, "here-editing"), &goes_by, shown)
        .absolute()
        .when(room.across, |tag| tag.max_w(rem(TAG_W)))
        .motion(design::appears());
    Some(tag)
}
