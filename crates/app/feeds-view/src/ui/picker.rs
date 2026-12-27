//! A line that says what is picked and opens the list it is picked from, and those lists.
use feeds_contract::Part;
use view::design::{PickerChoice, PickerList};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::Look;
use crate::pick::{EVERY, What};
use crate::{Feeds, words};

const NAMES_ACROSS: Rems = design::rem(80.);

/// What a line says is picked: a value, or that there is none.
pub(super) enum Shown {
    Value(String),
    Nothing(&'static str),
}

/// A place where the list of `what` opens over the control it stands in, once that is measured.
fn anchor(view: &Feeds, what: What, cx: &mut Context<Feeds>) -> Option<AnyElement> {
    let waits = view.picks(what).is_some_and(|open| open.over.is_none());
    let placed = cx.listener(|view: &mut Feeds, bounds: &Bounds<Pixels>, window, cx| {
        view.place_picker(*bounds, window, cx);
    });
    waits.then(|| {
        let id = SharedString::from(format!("{}-anchor", what.id()));
        let anchor = sensor(id, div().size_full()).absolute().inset_0();
        anchor.on_bounds(placed).into_any_element()
    })
}

/// A part of a feed by name, and what is picked for it.
pub(super) fn line(
    view: &Feeds,
    what: What,
    named: &'static str,
    (shown, active): (Shown, usize),
    look: Look,
    cx: &mut Context<Feeds>,
) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let toggled = cx.listener(move |view: &mut Feeds, _: &ClickEvent, _, cx| {
        view.toggle_picker(what, active, cx);
    });
    let (said, ink) = match shown {
        Shown::Value(said) => (said, theme.foreground),
        Shown::Nothing(said) => (said.to_owned(), theme.muted),
    };
    let name = div()
        .flex_none()
        .w(NAMES_ACROSS)
        .text_color(theme.muted)
        .child(named);
    let value = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(ink)
        .child(said.clone());
    let opens = design::icon("chevron-down", ladder.icon_row).text_color(theme.muted);
    let line = div()
        .id(what.id())
        .role(Role::ComboBox)
        .aria_label(format!("{named}: {said}"))
        .aria_expanded(view.picks(what).is_some())
        .focusable()
        .relative()
        .w_full()
        .min_h(ladder.row)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .child(name)
        .child(value)
        .child(opens)
        .children(anchor(view, what, cx));
    let line = design::pressed(line, ladder).on_click(toggled);
    design::picker_with(line, list(view, what, named, look, cx))
}

/// A press that opens the list of the agents who may be asked.
pub(super) fn button(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> Div {
    let what = What::Agent;
    let toggled = cx.listener(move |view: &mut Feeds, _: &ClickEvent, _, cx| {
        view.toggle_picker(what, 0, cx);
    });
    let button = design::button(
        what.id(),
        words::ASK_AGENT,
        look.ladder,
        look.theme,
        toggled,
    )
    .kind(design::Kind::Primary)
    .drops(view.picks(what).is_some());
    let control = div()
        .relative()
        .child(button)
        .children(anchor(view, what, cx));
    let list = list(view, what, words::ASK_AGENT, look, cx);
    design::picker_with(control, list)
}

fn choice(
    what: What,
    index: usize,
    said: String,
    cx: &mut Context<Feeds>,
    pick: impl Fn(&mut Feeds, &mut Context<Feeds>) + 'static,
) -> PickerChoice {
    let pick = cx.listener(move |view: &mut Feeds, _: &(), _, cx| pick(view, cx));
    let id = SharedString::from(format!("{}-{index}", what.id()));
    let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
    design::picker_choice(id, said, pressed)
}

fn choices(view: &Feeds, what: What, look: Look, cx: &mut Context<Feeds>) -> Vec<PickerChoice> {
    match what {
        What::Part(part) => fields(view, part, look, cx),
        What::Reads => {
            let now = view.read_every_now();
            let every = EVERY.into_iter().enumerate().map(|(index, every)| {
                let said = words::every(every);
                let pick = move |view: &mut Feeds, cx: &mut Context<Feeds>| {
                    view.pick_every(every, cx);
                };
                choice(what, index, said, cx, pick).picked(now == Some(every))
            });
            every.collect()
        }
        What::Tells => {
            let picked = view
                .open
                .draft
                .as_ref()
                .and_then(|draft| draft.tells.as_ref());
            let picked = picked.map(|room| room.id.clone());
            let offered = view.rooms_offered().into_iter().enumerate();
            let rooms = offered.map(|(index, room)| {
                let said = room.as_ref().map(|room| format!("#{}", room.name));
                let said = said.unwrap_or_else(|| words::NO_ROOM.to_owned());
                let is_picked = room.as_ref().map(|room| &room.id) == picked.as_ref();
                let pick = move |view: &mut Feeds, cx: &mut Context<Feeds>| {
                    view.pick_room(room.clone(), cx);
                };
                choice(what, index, said, cx, pick).picked(is_picked)
            });
            rooms.collect()
        }
        What::Agent => {
            let agents = view.agents_offered().iter().enumerate();
            let agents = agents.map(|(index, agent)| {
                let (number, name) = (agent.agent, agent.name.clone());
                let pick = move |view: &mut Feeds, cx: &mut Context<Feeds>| {
                    view.ask_agent(number, cx);
                };
                choice(what, index, name, cx, pick)
            });
            agents.collect()
        }
    }
}

fn fields(view: &Feeds, part: Part, look: Look, cx: &mut Context<Feeds>) -> Vec<PickerChoice> {
    let Some(draft) = &view.open.draft else {
        return Vec::new();
    };
    let now = draft.parts.at(part);
    let from = draft.read_from(part, look.year).into_iter().enumerate();
    let from = from.map(|(index, from)| {
        let is_picked = from.path == now;
        let caption = from.path.clone();
        let pick = move |view: &mut Feeds, cx: &mut Context<Feeds>| {
            view.pick_part(part, from.path.clone(), cx);
        };
        let choice = choice(What::Part(part), index, from.said, cx, pick).picked(is_picked);
        match caption.is_empty() {
            true => choice,
            false => choice.caption(caption),
        }
    });
    from.collect()
}

fn list(
    view: &Feeds,
    what: What,
    named: &'static str,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Option<PickerList> {
    let open = view.picks(what)?;
    let over = open.over?;
    let moved = cx.processor(|view: &mut Feeds, index: usize, _, cx| {
        view.move_in_picker(index, cx);
    });
    let closed = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.close_picker(cx));
    let placeholder = match what {
        What::Tells => words::SEARCH_ROOMS,
        What::Agent => words::SEARCH_AGENTS,
        What::Part(_) | What::Reads => words::SEARCH,
    };
    let list = design::picker_list(
        what.id(),
        named,
        over,
        &open.search,
        &open.scroll,
        look.ladder,
        look.theme,
    )
    .placeholder(placeholder)
    .active(open.active)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    let list = match what {
        What::Tells | What::Agent => {
            let entered = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.enter(cx));
            let again = cx.listener(|view: &mut Feeds, _: &ClickEvent, _, cx| {
                view.look_for_again(cx);
            });
            list.sought(view.is_answered(), move |window, app| {
                entered(&(), window, app);
            })
            .refused(view.unfound(), again)
        }
        What::Part(_) | What::Reads => list,
    };
    let choices = choices(view, what, look, cx).into_iter();
    Some(choices.fold(list, PickerList::choice))
}

/// A line of the same shape that says what it is and opens nothing.
pub(super) fn fact(named: &'static str, said: String, look: Look) -> Stateful<Div> {
    let theme = look.theme;
    let name = div()
        .flex_none()
        .w(NAMES_ACROSS)
        .text_color(theme.muted)
        .child(named);
    let id = SharedString::from(format!("feeds-fact-{}", named.to_lowercase()));
    div()
        .id(id)
        .w_full()
        .min_h(look.ladder.row)
        .py(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(name)
        .child(div().flex_1().min_w_0().child(said))
}
