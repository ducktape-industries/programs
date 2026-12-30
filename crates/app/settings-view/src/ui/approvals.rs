//! The Approvals pane, as both designs draw it: what has each approval ask for the reader (`guarding`), whose requests go through without the reader's yes, with
//! the switch that ends that for all of them and the list that adds one more, whom ops are entrusted to
//! with the press that takes them back, and what was done as the reader without asking them.
use identity_contract::{AgreedWith, DoneFor, Holder};
use view::accounts::Principal;
use view::design::{Kind, Ladder, Lead, PickerList, space};
use view::prelude::*;

use super::trust::{head, refused, row, said};
use crate::Settings;
use crate::approvals::{ADD, Held, Press};
use crate::words;

const ID: &str = "settings/approvals";

pub(super) fn pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if let Some(refusal) = view.acting.failed() {
        let retry = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.read_acting(cx));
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
    let network = design::network_called(&view.session.chain_id);
    let is_unasked = !unasked.is_empty();
    let mut lines = super::guarding::section(view, cx, ladder, theme);
    lines.extend(auto(view, unasked, cx, ladder, theme));
    if !(holders.is_empty() && is_unasked) {
        let count = (!holders.is_empty()).then(|| holders.len().to_string());
        let title = say!(always_allowed).into();
        lines.push(head(
            "settings/approvals/always",
            title,
            count,
            ladder,
            theme,
        ));
    }
    if holders.is_empty() && !is_unasked {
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

fn auto(
    view: &Settings,
    unasked: &[AgreedWith],
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let on = !unasked.is_empty();
    let toggle = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| match on {
        true => v.ask_about_everyone(cx),
        false => v.toggle_adding(cx),
    });
    let title = design::row_title(say!(auto_approvals), ladder, theme);
    let about = said(say!(whom_you_add_is_approved).into(), ladder, theme);
    let is_free = !view.acting.is_busy(Press::Unasked);
    let switch = design::switch(
        "settings/approvals/auto",
        say!(auto_approvals),
        on,
        is_free,
        ladder,
        theme,
        toggle,
    );
    let switch = row("settings/approvals/auto/row".into(), ladder, theme)
        .child(design::row_words(title).child(about))
        .child(switch)
        .into_any_element();
    let problem = view.acting.problem(Press::Unasked);
    let problem = problem.map(|why| refused("settings/approvals/auto/refused", why, ladder, theme));
    let mut lines: Vec<AnyElement> = std::iter::once(switch).chain(problem).collect();
    for other in unasked {
        lines.push(covered(view, other, is_free, cx, ladder, theme));
    }
    lines.push(adds(view, cx, ladder, theme));
    lines
}

/// Somebody whose requests go through unasked, and the press that has the reader asked about them again.
fn covered(
    view: &Settings,
    other: &AgreedWith,
    is_free: bool,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let account = other.account;
    let name = view.accounts.names().spoken(&Principal::Account(account));
    let face = view.accounts.faces().of(account);
    let unused = (!other.stands).then(|| words::not_in_use(Holder::Account(account), &name));
    let unused = unused.map(|line| said(line, ladder, theme).text_color(theme.danger));
    let ask_again =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.ask_about(account, cx));
    let id = format!("settings/approvals/auto/{account}");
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
fn adds(view: &Settings, cx: &mut Context<Settings>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let toggled = cx.listener(|v: &mut Settings, _: &(), _, cx| v.toggle_adding(cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let open = view.acting.picking.as_ref();
    let add = say!(add_someone);
    let control = design::picker(ADD, add, add, ladder, theme, toggled).open(open.is_some());
    let placed = cx.listener(|v: &mut Settings, bounds: &Bounds<Pixels>, window, cx| {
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
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<PickerList> {
    let open = view.acting.picking.as_ref()?;
    let people = &view.acting.people;
    let moved = cx.processor(|v: &mut Settings, index: usize, _, cx| v.move_in_adding(index, cx));
    let entered = cx.listener(|v: &mut Settings, _: &(), _, cx| v.enter_adding(cx));
    let closed = cx.listener(|v: &mut Settings, _: &(), _, cx| v.toggle_adding(cx));
    let again =
        cx.listener(|v: &mut Settings, _: &ClickEvent, window, cx| v.look_again(window, cx));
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
        let pick = cx.listener(move |v: &mut Settings, _: &(), _, cx| v.add_unasked(account, cx));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let name = view.accounts.names().spoken(&Principal::Account(account));
        list = list.choice(design::picker_choice(
            format!("{ADD}/{account}"),
            name,
            pressed,
        ));
    }
    Some(list)
}

fn holder(
    view: &Settings,
    held: Held,
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let to = held.to;
    let (key, name, face) = match to {
        Holder::Account(number) => (
            number.to_string(),
            view.accounts.names().spoken(&Principal::Account(number)),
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
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.take_back(held.clone(), cx));
    let id = format!("settings/approvals/{key}");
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
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(done) = view.acting.done() else {
        return Vec::new();
    };
    let title = say!(done_without_asking_you).into();
    let mut section = vec![head("settings/approvals/done", title, None, ladder, theme)];
    let acts = done.rows().iter().enumerate();
    section.extend(acts.map(|(at, act)| line(view, at, act, cx, ladder, theme)));
    let show = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_done(cx));
    let names = (
        "settings/approvals/done/more",
        say!(what_was_done_without_asking),
    );
    let more = design::show_more(done.further(), names, ladder, theme, show);
    section.extend(more.map(IntoElement::into_any_element));
    section
}

fn line(
    view: &Settings,
    at: usize,
    act: &DoneFor,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let name = view.accounts.names().spoken(&Principal::Account(act.by));
    let face = view.accounts.faces().of(act.by);
    let time = act.time;
    let when = cx.timed(move |now| design::moment(time, now));
    let when = when.unwrap_or_else(|| design::moment(time, 0));
    let title = design::row_title(name, ladder, theme);
    let what = said(words::act(&act.op), ladder, theme);
    let when = div()
        .flex_none()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(when);
    row(format!("settings/approvals/done/{at}"), ladder, theme)
        .child(design::face(face, ladder.avatar, theme))
        .child(design::row_words(title).child(what))
        .child(when)
        .into_any_element()
}
