//! A sentence handed to an agent: what should stay true, or how a promise should be instead, whom to
//! ask, and that it was asked.
use promises_contract::Promise;
use view::design::{self, Kind, PickerList};
use view::prelude::*;

use super::parts::{column, pressed, refused, up, verbs};
use super::{Look, empty};
use crate::agent::AskedOf;
use crate::pick::PICKER;
use crate::{Promises, words};

const SENTENCE: &str = "promises-sentence";

pub(super) fn page(
    view: &Promises,
    over: Option<&Promise>,
    look: Look,
    cx: &mut Context<Promises>,
) -> AnyElement {
    if view.account.is_none() {
        let (title, hint) = (
            say!(create_an_account_to_propose),
            say!(proposal_says_who_made_it),
        );
        return empty("promises-signed-out", title, hint, look);
    }
    let title = match over {
        Some(_) => say!(propose_change),
        None => say!(new_promise),
    };
    let title = (!look.alone).then(|| design::heading("promises-ask-title", title, 1, look.theme));
    let page = column(look)
        .children(over.and_then(|over| up(&over.terms.words, look, cx)))
        .children(title);
    if let Some(asked) = view.asked_here() {
        return page.child(asked_of(view, asked, look)).into_any_element();
    }
    if !view.may_ask_an_agent() {
        let (title, hint) = (say!(ask_agent_in_room), say!(tell_it_what_should_stay_true));
        return empty("promises-nobody-asked", title, hint, look);
    }
    let in_place_of = over.filter(|_| look.alone).map(|over| {
        let said = say!(in_place_of, words = over.terms.words);
        design::quiet(said, look.theme)
    });
    page.children(in_place_of)
        .child(sentence(view, over.is_some(), look, cx))
        .children(refused(view, look))
        .child(whom(view, look, cx))
        .into_any_element()
}

fn sentence(
    view: &Promises,
    is_change: bool,
    look: Look,
    cx: &mut Context<Promises>,
) -> impl IntoElement + use<> {
    let (named, like) = match is_change {
        true => (say!(how_should_it_be), say!(should_be_like)),
        false => (say!(what_should_stay_true), say!(stays_true_like)),
    };
    let submit = cx.listener(|view: &mut Promises, _: &(), _, cx| {
        if let Some(agent) = view.whom().map(|agent| agent.agent) {
            view.ask_agent(agent, cx);
        }
    });
    let field = Input::new(SENTENCE, &view.typed, named)
        .placeholder(like)
        .required(true)
        .on_submit(submit);
    design::field(field, look.ladder, look.theme).label(named)
}

/// The agent it goes to, and the way to another one.
fn whom(view: &Promises, look: Look, cx: &mut Context<Promises>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    if let Some(refusal) = view.offered.failed() {
        let why = design::sentence(refusal);
        let retry = pressed(cx, |view, cx| view.look_for_agents_again(cx));
        return design::refused("promises-agents", why, ladder, theme, retry).into_any_element();
    }
    let Some(offered) = view.offered.ready() else {
        return design::under_way("promises-agents", say!(reading), theme).into_any_element();
    };
    let Some(agent) = view.whom() else {
        return design::quiet(say!(no_agent_here_answers_you), theme).into_any_element();
    };
    let is_said = !view.typed.text().trim().is_empty();
    let number = agent.agent;
    let ask = pressed(cx, move |view, cx| view.ask_agent(number, cx));
    let ask = design::button("promises-ask", words::ask(&agent.name), ladder, theme, ask)
        .kind(Kind::Primary)
        .enabled(is_said)
        .busy(view.asking.sending());
    let another = (offered.len() > 1).then(|| another(view, is_said, look, cx));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(words::finds_the_measure(&agent.name), theme))
        .child(verbs(look).child(ask).children(another))
        .into_any_element()
}

fn another(
    view: &Promises,
    is_said: bool,
    look: Look,
    cx: &mut Context<Promises>,
) -> impl IntoElement + use<> {
    let (ladder, theme) = (look.ladder, look.theme);
    let toggled = pressed(cx, |view, cx| view.toggle_picker(cx));
    let button = design::button(PICKER, say!(ask_someone_else), ladder, theme, toggled)
        .kind(Kind::Outline)
        .enabled(is_said)
        .drops(view.picking.is_some());
    let waits = view
        .picking
        .as_ref()
        .is_some_and(|open| open.over.is_none());
    let placed = cx.listener(|view: &mut Promises, bounds: &Bounds<Pixels>, window, cx| {
        view.place_picker(*bounds, window, cx);
    });
    let anchor = waits.then(|| {
        let anchor = sensor(
            SharedString::from(format!("{PICKER}-anchor")),
            div().size_full(),
        );
        anchor.absolute().inset_0().on_bounds(placed)
    });
    let control = div().relative().child(button).children(anchor);
    design::picker_with(control, agents(view, look, cx))
}

fn agents(view: &Promises, look: Look, cx: &mut Context<Promises>) -> Option<PickerList> {
    let open = view.picking.as_ref()?;
    let over = open.over?;
    let moved = cx.processor(|view: &mut Promises, index: usize, _, cx| {
        view.move_in_picker(index, cx);
    });
    let closed = cx.listener(|view: &mut Promises, _: &(), _, cx| view.close_picker(cx));
    let entered = cx.listener(|view: &mut Promises, _: &(), _, cx| view.enter(cx));
    let again = pressed(cx, |view, cx| view.look_for_agents_again(cx));
    let list = design::picker_list(
        PICKER,
        say!(ask_someone_else),
        over,
        &open.search,
        &open.scroll,
        look.ladder,
        look.theme,
    )
    .placeholder(say!(search_agents))
    .active(open.active)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app))
    .sought(view.is_answered(), move |window, app| {
        entered(&(), window, app);
    })
    .refused(view.unfound(), again);
    let choices = view.agents_offered().iter().enumerate();
    let choices = choices.map(|(index, agent)| {
        let number = agent.agent;
        let pick = cx.listener(move |view: &mut Promises, _: &(), _, cx| {
            view.ask_agent(number, cx);
        });
        let id = SharedString::from(format!("{PICKER}-{index}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        design::picker_choice(id, agent.name.clone(), pressed)
    });
    let choices: Vec<_> = choices.collect();
    Some(choices.into_iter().fold(list, PickerList::choice))
}

fn who_was_asked(view: &Promises, asked: &AskedOf) -> String {
    let read = view.accounts.faces().name(asked.agent);
    let offered = Some(asked.name_as_it_was_asked.as_str()).filter(|name| !name.is_empty());
    words::account(asked.agent, read.or(offered))
}

/// What was asked of whom, and the way to what it answers.
fn asked_of(view: &Promises, asked: &AskedOf, look: Look) -> impl IntoElement + use<> {
    let (ladder, theme) = (look.ladder, look.theme);
    let face = view.accounts.faces().of(asked.agent);
    let who = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::face(face, ladder.avatar_inline, theme))
        .child(design::quiet(
            say!(who_is_working_on_it, who = who_was_asked(view, asked)),
            theme,
        ));
    let talk = asked.talk.as_ref();
    let link = talk.and_then(|talk| view.link_to_talk(talk));
    let opens = link.map(|link| {
        let named = say!(open_conversation);
        design::open_button("promises-asked", named, link, ladder, theme)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(asked.sentence.clone())
        .child(who)
        .child(design::quiet(say!(joins_the_list), theme))
        .children(opens.map(|opens| verbs(look).child(opens)))
}
