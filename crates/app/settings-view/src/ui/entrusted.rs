//! Who can act as the reader, as both designs draw it: the switch that has their agents' requests done
//! unasked and whom else it covers, whom ops are entrusted to with the press that takes them back, and
//! what was done as the reader.
use identity_contract::{AgreedWith, DoneFor, Holder};
use view::accounts::Principal;
use view::design::{Kind, Ladder};
use view::prelude::*;

use super::trust::{head, refused, row, said};
use crate::Settings;
use crate::entrusted::{Held, Press, Unasked};
use crate::words;

pub(super) fn sections(
    view: &Settings,
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(holders) = view.acting.holders() else {
        return Vec::new();
    };
    let count = (!holders.is_empty()).then(|| holders.len().to_string());
    let title = say!(who_can_act_as_you).into();
    let mut sections = vec![head("settings/acting", title, count, ladder, theme)];
    let unasked = view.acting.unasked();
    let is_unasked = unasked.as_ref().is_some_and(|unasked| unasked.on);
    if let Some(unasked) = unasked {
        sections.extend(switch(view, unasked, network, cx, ladder, theme));
    }
    if holders.is_empty() && !is_unasked {
        let how = said(say!(tell_agent_what_it_may).into(), ladder, theme);
        let how = row("settings/acting/nobody".into(), ladder, theme).child(how);
        sections.push(how.into_any_element());
    }
    for held in holders {
        sections.extend(holder(view, held, network, cx, ladder, theme));
    }
    sections.extend(done(view, cx, ladder, theme));
    sections
}

fn switch(
    view: &Settings,
    unasked: Unasked,
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Unasked {
        on,
        with_owners,
        others,
    } = unasked;
    let toggle = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.be_unasked(!on, cx));
    let title = design::row_title(say!(dont_ask_me), ladder, theme);
    let about = words::unasked(network, with_owners && !on);
    let about = said(about, ladder, theme);
    let is_free = !view.acting.is_busy(Press::Unasked);
    let switch = design::switch(
        "settings/acting/unasked",
        say!(dont_ask_me),
        on,
        is_free,
        ladder,
        theme,
        toggle,
    );
    let switch = row("settings/acting/unasked/row".into(), ladder, theme)
        .child(design::row_words(title).child(about))
        .child(switch)
        .into_any_element();
    let problem = view.acting.problem(Press::Unasked);
    let problem = problem.map(|why| refused("settings/acting/unasked/refused", why, ladder, theme));
    let mut lines: Vec<AnyElement> = std::iter::once(switch).chain(problem).collect();
    for other in others {
        lines.push(covered(view, &other, is_free, cx, ladder, theme));
    }
    lines
}

/// Somebody beside the reader's own agents whose requests are done unasked, and the press that has the
/// reader asked about them again.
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
    let about = match other.stands {
        true => said(say!(and_what_their_agents_ask).into(), ladder, theme),
        false => said(
            words::not_in_use(Holder::Account(account), &name),
            ladder,
            theme,
        )
        .text_color(theme.danger),
    };
    let ask_again =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.ask_about(account, cx));
    let id = format!("settings/acting/unasked/{account}");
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
        .child(design::row_words(title).child(about))
        .child(ask_again)
        .into_any_element()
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
    let id = format!("settings/acting/{key}");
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
    let title = say!(done_as_you).into();
    let mut section = vec![head("settings/done", title, None, ladder, theme)];
    let acts = done.rows().iter().enumerate();
    section.extend(acts.map(|(at, act)| line(view, at, act, cx, ladder, theme)));
    let show = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_done(cx));
    let names = ("settings/done/more", say!(what_was_done_as_you));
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
    row(format!("settings/done/{at}"), ladder, theme)
        .child(design::face(face, ladder.avatar, theme))
        .child(design::row_words(title).child(what))
        .child(when)
        .into_any_element()
}
