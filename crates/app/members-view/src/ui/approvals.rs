//! The Approvals page, as both designs draw it: the way to the app's page of how this device checks the reader, whose requests go
//! through without their yes, with the switch that ends that for all and the list that adds one more, whom ops are
//! entrusted to with the press that takes them back, and what was done as the reader without asking them.
use identity_contract::{AgreedWith, DoneFor, Holder};
use identity_role::Nature;
use view::accounts::{Principal, Read};
use view::design::{Kind, Ladder, Lead, PickerList, space};
use view::prelude::*;

use super::lines::{head, moment, refused, row, said};
use crate::approvals::{ADD, Held, Press};
use crate::{Members, words};

const ID: &str = "approvals";

pub(super) fn pane(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if !is_asked(view) {
        let whose = said(say!(approvals_are_a_persons).into(), ladder, theme);
        let whose = row(format!("{ID}/not-asked"), ladder, theme).child(whose);
        return whose.into_any_element();
    }
    if let Some(refusal) = view.acting.failed() {
        let retry = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.read_acting(cx));
        let refused = design::refused(ID, design::sentence(refusal), ladder, theme, retry);
        let refused = refused.when(!ladder.touch, |refused| refused.px_0());
        return refused.into_any_element();
    }
    let (Some(unasked), Some(holders)) = (view.acting.unasked(), view.acting.holders()) else {
        let id = format!("{ID}/loading");
        let rows = design::coming(id, say!(reading_your_approvals), ladder, theme);
        let rows = match ladder.touch {
            true => rows,
            false => rows.inset(),
        };
        let rows = rows.rows(Lead::Nothing, design::placeholder::ROWS);
        return rows.build().into_any_element();
    };
    let network = view.network();
    let is_unasked = !unasked.is_empty();
    let mut lines: Vec<AnyElement> = its_check(view, cx, ladder, theme).into_iter().collect();
    lines.extend(auto(view, unasked, cx, ladder, theme));
    let is_only_agreed = holders.is_empty() & is_unasked;
    if !is_only_agreed {
        let count = (!holders.is_empty()).then(|| holders.len().to_string());
        let title = say!(always_allowed).into();
        lines.push(head("approvals/always", title, count, ladder, theme));
    }
    let nobody_may = holders.is_empty() & !is_unasked;
    if nobody_may {
        let how = said(say!(tell_agent_what_it_may).into(), ladder, theme);
        let how = row(format!("{ID}/nobody"), ladder, theme).child(how);
        lines.push(how.into_any_element());
    }
    for held in holders {
        lines.extend(holder(view, held, network, cx, ladder, theme));
    }
    lines.extend(done(view, cx, ladder, theme));
    let pane = div().id(ID).flex().flex_col().w_full();
    pane.children(lines).into_any_element()
}

/// Leads to the app's own page, by the name the app gives it.
fn its_check(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let page = view.its_check.as_ref()?;
    let opens = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.show_its_check(cx));
    let title = design::row_title(page.name.clone(), ladder, theme);
    let about = said(say!(by_what_and_when).into(), ladder, theme);
    let line = row(format!("{ID}/check"), ladder, theme)
        .role(Role::Button)
        .aria_label(page.name.clone())
        .child(design::row_words(title).child(about))
        .child(design::chevron(ladder, theme));
    let line = design::focus_shown(design::pressed_row(line, ladder), theme, |style| style);
    Some(line.focusable().on_click(opens).into_any_element())
}

/// Whether the reader is somebody whose approval is asked for: a person, or an account yet to be read.
fn is_asked(view: &Members) -> bool {
    let reader = view.me.map(|me| view.names().read(me));
    match reader {
        Some(Read::Is(reader)) => matches!(reader.nature(), Some(Nature::Person)),
        Some(Read::Coming) => true,
        Some(Read::Nobody) => false,
        None => view.chain.is_empty(),
    }
}

fn auto(
    view: &Members,
    unasked: &[AgreedWith],
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let on = !unasked.is_empty();
    let toggle = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| match on {
        true => v.ask_about_everyone(cx),
        false => v.toggle_adding(cx),
    });
    let title = design::row_title(say!(auto_approvals), ladder, theme);
    let about = said(say!(whom_you_add_is_approved).into(), ladder, theme);
    let is_free = !view.acting.is_busy(Press::Unasked);
    let switch = design::switch(
        "approvals/auto",
        say!(auto_approvals),
        on,
        is_free,
        ladder,
        theme,
        toggle,
    );
    let switch = row("approvals/auto/row".into(), ladder, theme)
        .child(design::row_words(title).child(about))
        .child(switch)
        .into_any_element();
    let problem = view.acting.problem(Press::Unasked);
    let problem = problem.map(|why| refused("approvals/auto/refused", why, ladder, theme));
    let mut lines: Vec<AnyElement> = std::iter::once(switch).chain(problem).collect();
    for other in unasked {
        lines.push(covered(view, other, is_free, cx, ladder, theme));
    }
    lines.push(adds(view, cx, ladder, theme));
    lines
}

/// Somebody whose requests go through unasked, and the press that has the reader asked about them again.
fn covered(
    view: &Members,
    other: &AgreedWith,
    is_free: bool,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let account = other.account;
    let name = view.names().spoken(&Principal::Account(account));
    let face = view.accounts.faces().of(account);
    let unused = (!other.stands).then(|| words::not_in_use(Holder::Account(account), &name));
    let unused = unused.map(|line| said(line, ladder, theme).text_color(theme.danger));
    let ask_again =
        cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| v.ask_about(account, cx));
    let id = format!("approvals/auto/{account}");
    let ask_again = design::button(
        format!("{id}/ask"),
        say!(ask_me_again),
        ladder,
        theme,
        ask_again,
    )
    .named(words::asked_about(&name))
    .kind(Kind::Outline)
    .enabled(is_free);
    let title = design::row_title(name, ladder, theme);
    row(id, ladder, theme)
        .child(design::face(face, ladder.avatar, theme))
        .child(design::row_words(title).children(unused))
        .child(ask_again)
        .into_any_element()
}

/// The control that opens the list of whom the reader may add, and that list over it once its place is
/// measured.
fn adds(view: &Members, cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let toggled = cx.listener(|v: &mut Members, _: &(), _, cx| v.toggle_adding(cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let open = view.acting.picking.as_ref();
    let add = say!(add_someone);
    let control = design::picker(ADD, add, add, ladder, theme, toggled).open(open.is_some());
    let placed = cx.listener(|v: &mut Members, bounds: &Bounds<Pixels>, window, cx| {
        v.place_adding(*bounds, window, cx);
    });
    let anchor = open.is_some_and(|open| open.over.is_none()).then(|| {
        sensor(format!("{ADD}-anchor"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    });
    let picks = design::picker_with(control, may_be_added(view, cx, ladder, theme));
    div()
        .py(space::SM)
        .when(ladder.touch, |line| line.px(space::BLOCK))
        .child(picks.children(anchor))
        .into_any_element()
}

fn may_be_added(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<PickerList> {
    let open = view.acting.picking.as_ref()?;
    let people = &view.acting.people;
    let moved = cx.processor(|v: &mut Members, index: usize, _, cx| v.move_in_adding(index, cx));
    let entered = cx.listener(|v: &mut Members, _: &(), _, cx| v.enter_adding(cx));
    let closed = cx.listener(|v: &mut Members, _: &(), _, cx| v.toggle_adding(cx));
    let again = cx.listener(|v: &mut Members, _: &ClickEvent, window, cx| v.look_again(window, cx));
    let mut list = design::picker_list(
        ADD,
        say!(add_someone),
        open.over?,
        &open.search,
        &open.scroll,
        ladder,
        theme,
    )
    .placeholder(say!(search_by_name))
    .active(open.active)
    .sought(people.is_of(&open.typed()), move |window, app| {
        entered(&(), window, app);
    })
    .refused(people.refused(), again)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    for account in view.may_be_added() {
        let pick = cx.listener(move |v: &mut Members, _: &(), _, cx| v.add_unasked(account, cx));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let name = view.names().spoken(&Principal::Account(account));
        list = list.choice(design::picker_choice(
            format!("{ADD}/{account}"),
            name,
            pressed,
        ));
    }
    Some(list)
}

fn holder(
    view: &Members,
    held: Held,
    network: &str,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let to = held.to;
    let (key, name, face) = match to {
        Holder::Account(number) => (
            number.to_string(),
            view.names().spoken(&Principal::Account(number)),
            Some(view.accounts.faces().of(number)),
        ),
        Holder::Owners => ("owners".to_owned(), words::owners(network), None),
    };
    let unused = (!held.stands).then(|| words::not_in_use(to, &name));
    let unused = unused.map(|line| said(line, ladder, theme).text_color(theme.danger));
    let ops = said(words::ops(&held.ops), ladder, theme);
    let title = design::row_title(name.clone(), ladder, theme);
    let press = Press::TakesBack(to);
    let busy = view.acting.is_busy(press);
    let take_back =
        cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| v.take_back(held.clone(), cx));
    let id = format!("approvals/{key}");
    let take_back = design::button(
        format!("{id}/take-back"),
        say!(take_back),
        ladder,
        theme,
        take_back,
    )
    .named(words::acts_on(say!(take_back), &name))
    .kind(Kind::Outline)
    .enabled(!busy);
    let line = row(id.clone(), ladder, theme)
        .children(face.map(|face| design::face(face, ladder.avatar, theme)))
        .child(design::row_words(title).child(ops).children(unused))
        .child(take_back)
        .into_any_element();
    let problem = view.acting.problem(press);
    let problem = problem.map(|why| refused(format!("{id}/refused"), why, ladder, theme));
    std::iter::once(line).chain(problem).collect()
}

fn done(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(done) = view.acting.done() else {
        return Vec::new();
    };
    let title = say!(done_without_asking_you).into();
    let mut section = vec![head("approvals/done", title, None, ladder, theme)];
    let acts = done.rows().iter().enumerate();
    section.extend(acts.map(|(at, act)| line(view, at, act, cx, ladder, theme)));
    let show = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.more_done(cx));
    let names = ("approvals/done/more", say!(what_was_done_without_asking));
    let more = design::show_more(done.further(), names, ladder, theme, show);
    section.extend(more.map(IntoElement::into_any_element));
    section
}

fn line(
    view: &Members,
    at: usize,
    act: &DoneFor,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let name = view.names().spoken(&Principal::Account(act.by));
    let face = view.accounts.faces().of(act.by);
    let when = moment(act.time, cx);
    let title = design::row_title(name, ladder, theme);
    let what = said(words::act(&act.op), ladder, theme);
    let when = div()
        .flex_none()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(when);
    row(format!("approvals/done/{at}"), ladder, theme)
        .child(design::face(face, ladder.avatar, theme))
        .child(design::row_words(title).child(what))
        .child(when)
        .into_any_element()
}
