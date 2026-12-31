//! Who can connect at all, this network's own whole id for others to compare, and the networks that are
//! kept out. A pick changes only the draft: each change may be a vote, so it is asked for once, whole.
use crosspond_contract::{NetworkId, Position};
use view::design::{Kind, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::list::door_words;
use super::request::ticked;
use super::{Look, Pane, about_it, clicked, heading, problems, quiet, section, verb, verbs};
use super::{votes, whole_id};
use crate::press::{Change, Of};
use crate::reads::MESSAGES;
use crate::{Links, turns, words};

const POSITIONS: usize = 3;

fn place_of(position: &Position) -> usize {
    match position {
        Position::Shut => 0,
        Position::Ask => 1,
        Position::Open { .. } => 2,
    }
}

fn is_the_same(one: &Position, other: &Position) -> bool {
    let sorted = |roles: &[String]| {
        let mut roles = roles.to_vec();
        roles.sort();
        roles
    };
    match (one, other) {
        (Position::Open { roles: one, .. }, Position::Open { roles: other, .. }) => {
            sorted(one) == sorted(other)
        }
        _ => one == other,
    }
}

impl Links {
    fn drafts_the_door(&mut self, position: Position, cx: &mut Context<Self>) {
        let stands = self.known.ready().map(|known| &known.position);
        let is_changed = stands.is_some_and(|stands| !is_the_same(stands, &position));
        self.drafts.door = is_changed.then_some(position);
        cx.notify();
    }

    /// The door as it is picked, or as it stands.
    fn picked_door(&self) -> Option<&Position> {
        let stands = self.known.ready().map(|known| &known.position);
        self.drafts.door.as_ref().or(stands)
    }

    fn picks_the_door(&mut self, at: usize, cx: &mut Context<Self>) {
        let is_picked = self.picked_door().is_some_and(|door| place_of(door) == at);
        let Some(known) = self.known.ready().filter(|_| !is_picked) else {
            return;
        };
        let has_messages = known.apps().any(|app| app.role == MESSAGES);
        let position = match (at, &known.position) {
            (0, _) => Position::Shut,
            (1, _) => Position::Ask,
            (_, open @ Position::Open { .. }) => open.clone(),
            _ => Position::Open {
                roles: has_messages
                    .then(|| MESSAGES.to_owned())
                    .into_iter()
                    .collect(),
                greeting: None,
            },
        };
        self.drafts_the_door(position, cx);
    }

    fn turns_at_the_door(&mut self, role: &str, cx: &mut Context<Self>) {
        let Some(Position::Open { roles, greeting }) = self.picked_door().cloned() else {
            return;
        };
        let mut roles = roles;
        turns(&mut roles, role);
        self.drafts_the_door(Position::Open { roles, greeting }, cx);
    }
}

pub(super) fn pane(look: Look, cx: &mut Context<Links>) -> Pane {
    let mut blocks = vec![picks(look, cx).into_any_element()];
    blocks.extend(votes(look, None));
    blocks.push(own_id(look, cx).into_any_element());
    blocks.extend(kept_out(look, cx).map(IntoElement::into_any_element));
    Pane {
        title: say!(who_can_connect).to_owned(),
        has_a_mark: false,
        stands: None,
        blocks,
    }
}

fn picks(look: Look, cx: &mut Context<Links>) -> Div {
    let (view, known) = (look.view, look.known);
    let (ladder, theme) = (look.ladder(), look.theme());
    let drafted = view.drafts.door.as_ref();
    let picked = drafted.unwrap_or(&known.position);
    let may = view.decides();
    let title = say!(who_can_connect);
    let moves = cx.processor(|view: &mut Links, at: usize, _, cx| view.picks_the_door(at, cx));
    let presses = cx.listener(|view: &mut Links, press: &design::Press, _, cx| {
        view.picks_the_door(press.index, cx);
    });
    let radios = design::composite("crosspond-positions", Role::RadioGroup, title)
        .active(place_of(picked), POSITIONS)
        .wrap();
    let radios = match may {
        true => radios.on_move(moves).on_press(presses),
        false => radios,
    };
    let items = radios.items();
    let open = Position::Open {
        roles: Vec::new(),
        greeting: None,
    };
    let opens = say!(connects_at_once_with_what_you_tick, network = look.home());
    let positions = [
        (&Position::Shut, say!(only_ones_you_connect_with).to_owned()),
        (&Position::Ask, say!(you_get_a_request).to_owned()),
        (&open, opens),
    ];
    let rows = positions.into_iter().enumerate();
    let rows = rows.map(|(at, (position, says))| {
        let is_on = place_of(picked) == at;
        let label = door_words(position);
        let words = design::beside(div()).flex().flex_col().gap(space::HAIR);
        let words = words
            .child(design::row_title(label, ladder, theme))
            .child(about_it(says, look));
        let row = div()
            .id(format!("crosspond-position-{at}"))
            .flex()
            .items_center()
            .gap(space::LG)
            .min_h(ladder.row_tall)
            .py(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .child(design::radio(is_on, theme))
            .child(words)
            .aria_label(label)
            .aria_toggled(is_on.into())
            .when(!may, |row| row.aria_disabled(true));
        items.item(at, design::pressed_row(row, ladder), Role::RadioButton)
    });
    let rows: Vec<_> = rows.collect();
    let radios = radios.build().flex().flex_col().children(rows);
    let roles = match picked {
        Position::Open { roles, .. } => Some(roles),
        Position::Shut | Position::Ask => None,
    };
    let ticks = roles.map(|roles| apps(look, roles, may, cx));
    let comes = match drafted {
        Some(_) => look.comes_of_it(),
        None => look.comes_of_each(),
    };
    section(look)
        .child(quiet(say!(connected_ones_stay), look))
        .child(radios)
        .children(ticks)
        .children(saves(look, drafted, cx))
        .children(comes.map(|words| quiet(words, look)))
        .children(problems(look))
}

/// What anyone who comes in may use.
fn apps(look: Look, roles: &[String], may: bool, cx: &mut Context<Links>) -> Div {
    let ticks = look.known.apps().map(|app| {
        let role = app.role.clone();
        let words = (words::title(app), words::says(app));
        let is_on = roles.contains(&role);
        let id = format!("crosspond-door-{role}");
        let press = move |view: &mut Links, cx: &mut Context<Links>| {
            view.turns_at_the_door(&role, cx);
        };
        ticked(look, id, words, is_on, may, press, cx)
    });
    let ticks: Vec<Stateful<Div>> = ticks.collect();
    div()
        .flex()
        .flex_col()
        .pt(space::MD)
        .child(heading(
            "crosspond-door-apps",
            say!(what_it_may_use_here),
            look,
        ))
        .children(ticks)
}

fn saves(look: Look, drafted: Option<&Position>, cx: &mut Context<Links>) -> Option<Div> {
    let position = drafted?.clone();
    let has_none = matches!(&position, Position::Open { roles, .. } if roles.is_empty());
    let change = Change::Door(position);
    let may = look.view.may(&change) & !has_none & !look.on.setting.is_busy();
    let save = verb(look, say!(save), change, cx)
        .kind(Kind::Primary)
        .enabled(may);
    let drops = clicked(cx, |view, cx| {
        view.drafts.door = None;
        cx.notify();
    });
    let cancel = design::button(
        "crosspond-door-cancel",
        say!(cancel),
        look.ladder(),
        look.theme(),
        drops,
    );
    let buttons = [
        save.into_any_element(),
        cancel.kind(Kind::Quiet).into_any_element(),
    ];
    let needs_one = has_none.then(|| quiet(say!(tick_what_anyone_gets), look));
    let saves = div().flex().flex_col().gap(space::SM).pt(space::SM);
    Some(saves.child(verbs(buttons)).children(needs_one))
}

fn own_id(look: Look, cx: &mut Context<Links>) -> Div {
    let title = say!(names_whole_id, name = look.home());
    section(look)
        .child(heading("crosspond-own-id-title", title, look))
        .child(whole_id(look, "crosspond-own-id", look.known.home, cx))
        .child(quiet(say!(they_compare_it), look))
}

fn kept_out(look: Look, cx: &mut Context<Links>) -> Option<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let kept_out = look.view.kept_out.as_ref()?;
    let head = design::section_head("crosspond-kept-out", say!(kept_out), ladder, theme);
    let block = div().flex().flex_col().flex_none().child(head);
    if let Some(refusal) = kept_out.failed() {
        let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
            view.reads_kept_out(cx);
        });
        let why = design::sentence(refusal);
        let refused = design::refused("crosspond-kept-out-refused", why, ladder, theme, again);
        return Some(block.child(refused));
    }
    if kept_out.rows().is_empty() {
        return None;
    }
    let rows = kept_out.rows().iter();
    let rows: Vec<_> = rows.map(|kept| kept_row(look, kept, cx)).collect();
    let more = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
        if let Some(kept_out) = &mut view.kept_out {
            kept_out.more(cx);
            cx.notify();
        }
    });
    let of = ("crosspond-kept-out", say!(more_networks));
    let more = design::show_more(kept_out.further(), of, ladder, theme, more);
    Some(block.children(rows).children(more))
}

fn kept_row(
    look: Look,
    (network, name): &(NetworkId, String),
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let of = Of {
        network: *network,
        name: name.clone(),
    };
    let lets = verb(look, say!(let_it_ask_again), Change::LetAskAgain(of), cx);
    let lets = lets.named(say!(let_name_ask_again, name)).small();
    let words = design::row_words(design::row_title(name.clone(), ladder, theme));
    let id = design::row_caption(words::short(network), ladder, theme);
    design::row(
        format!("crosspond-kept-{}", abi::hex(network)),
        ladder,
        theme,
    )
    .min_h(ladder.row_tall)
    .child(words.child(id))
    .child(lets)
}
