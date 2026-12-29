//! Who can act as the reader, as both designs draw it: the switch that votes yes unasked, whom ops
//! are entrusted to with the press that takes them back, and what was done as the reader.
use identity_contract::{DoneFor, Holder};
use view::accounts::Principal;
use view::design::{Kind, Ladder};
use view::prelude::*;

use super::trust::{head, refused, row, said};
use crate::Settings;
use crate::entrusted::Held;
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
    sections.extend(votes(view, network, cx, ladder, theme));
    if holders.is_empty() {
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

fn votes(
    view: &Settings,
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(on) = view.acting.votes_unasked() else {
        return Vec::new();
    };
    let toggle =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.vote_unasked(!on, cx));
    let title = design::row_title(say!(vote_yes_without_asking_me), ladder, theme);
    let about = said(words::votes_unasked(network), ladder, theme);
    let switch = design::switch(
        "settings/acting/votes",
        say!(vote_yes_without_asking_me),
        on,
        !view.acting.is_busy(Holder::Owners),
        ladder,
        theme,
        toggle,
    );
    let switch = row("settings/acting/votes/row".into(), ladder, theme)
        .child(design::row_words(title).child(about))
        .child(switch)
        .into_any_element();
    let problem = view.acting.problem(Holder::Owners);
    let problem = problem.map(|why| refused("settings/acting/votes/refused", why, ladder, theme));
    std::iter::once(switch).chain(problem).collect()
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
    let busy = view.acting.is_busy(to);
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
    // what the switch was refused stands under the switch
    let problem = view.acting.problem(to).filter(|_| to != Holder::Owners);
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
