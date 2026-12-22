//! What a waiting task waits on, said alike on its row, beside its title and in a line under it: an
//! account's answer somewhere, another thing, or nothing, which reads as stopped. The tasks waiting
//! on the reader's own answer lead the list, each opening the place to answer in.
use std::cmp::Reverse;

use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::read::{status_word, yours_page};
use crate::ui::{caption, fold_head, listing_state, more_button, tone};
use crate::words::{task_linked, task_title};
use crate::{Head, Listed, Row, Tasks, Wait, Word};

const YOURS: &str = "Waiting on you";

impl Row {
    pub(crate) fn awaits(&self, account: Option<u64>) -> bool {
        let held = self.wait.as_ref().filter(|wait| !wait.unwoken);
        held.is_some_and(|wait| wait.awaited.is_some() && wait.awaited == account)
    }
}

impl Tasks {
    pub(crate) fn list_yours(&mut self, account: Option<u64>, cx: &mut Context<Self>) {
        let host = cx.host();
        self.account = account;
        self.yours = account.map(|account| {
            Listed::newest_first(
                move |after| yours_page(host.clone(), account, after),
                |row: &Row| Reverse(row.id),
                |view: &mut Tasks| view.yours.as_mut().map(Listed::pages_mut),
                cx,
            )
        });
    }

    fn fold_yours(&mut self, cx: &mut Context<Self>) {
        self.yours_folded = !self.yours_folded;
        cx.notify();
    }

    fn more_yours(&mut self, cx: &mut Context<Self>) {
        if let Some(yours) = &mut self.yours {
            yours.more(cx);
        }
    }

    fn place(&self, link: &str) -> String {
        match task_linked(link) {
            Some(task) => format!("T-{task}"),
            None => self.labels.shown(link),
        }
    }

    pub(crate) fn waited_links(&self) -> Vec<String> {
        let sections = self.sections.iter().map(|(_, pages)| pages);
        let rows = (sections.chain(&self.yours)).flat_map(|pages| pages.held().rows);
        let opened = self.opened_task().and_then(|task| task.wait.clone());
        (rows.filter_map(|row| row.wait).chain(opened))
            .map(|wait| wait.link)
            .filter(|link| task_linked(link).is_none())
            .collect()
    }

    pub(crate) fn yours_since(&self) -> Vec<u64> {
        (self.yours.iter())
            .flat_map(|pages| pages.held().rows)
            .filter_map(|row| row.wait.map(|wait| wait.since))
            .collect()
    }

    pub(crate) fn opened_waits_since(&self) -> Option<u64> {
        let task = self.opened_task()?;
        let since = (task.wait.as_ref()).map_or(task.updated, |wait| wait.since);
        (task.status == Word::Waiting).then_some(since)
    }
}

pub(crate) fn stands(status: Word, wait: Option<&Wait>) -> (&'static str, Tone) {
    match (status, wait) {
        (Word::Waiting, None) => ("Stopped", Tone::Quiet),
        (Word::Waiting, Some(wait)) if wait.unwoken => ("Not woken", Tone::Danger),
        _ => (status_word(status), tone(status)),
    }
}

pub(crate) fn state(view: &mut Tasks, row: &Row, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let (word, tone) = stands(row.status, row.wait.as_ref());
    let on = row.wait.as_ref().map(|wait| match wait.awaited {
        Some(account) if !wait.unwoken => {
            format!("· {}’s answer", view.who(Some(account), cx))
        }
        _ => format!("· {}", view.place(&wait.link)),
    });
    let on = on.map(|on| div().min_w(px(0.)).truncate().child(on));
    let id = format!("status-{}", row.id);
    div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .min_w(px(0.))
        .text_color(theme.foreground)
        .child(design::status(id, word, tone, theme))
        .children(on)
}

pub(crate) fn yours(
    view: &mut Tasks,
    now: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let held = view.yours.as_ref()?.held();
    let refused = held.failed.is_some();
    let nothing_waits = held.rows.is_empty() && !refused;
    if nothing_waits {
        return None;
    }
    let count = (!refused).then(|| held.count());
    let folded = view.yours_folded;
    let fold = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.fold_yours(cx));
    let head = fold_head("yours", YOURS, folded, count, ladder, theme, fold);
    let section = div().flex().flex_col().flex_none().child(head);
    if folded {
        return Some(section);
    }
    let mut section = section.children(listing_state(&held, "yours", theme));
    for row in &held.rows {
        if let Some(wait) = &row.wait {
            section = section.child(yours_row(view, row, wait, now, ladder, theme, cx));
        }
    }
    if held.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_yours(cx));
        section = section.child(more_button("more-yours", ladder, theme, more));
    }
    Some(section)
}

fn yours_row(
    view: &Tasks,
    row: &Row,
    wait: &Wait,
    now: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let answer = format!("Answer in {}", view.place(&wait.link));
    let link = wait.link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_pane(&link));
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let ago = caption(design::ago(now, wait.since), ladder, theme);
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(title.flex_1())
        .child(ago.flex_none());
    let place = div()
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .text_type(ladder.secondary)
        .text_color(theme.foreground)
        .child(answer.clone());
    let second = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(place)
        .child(design::chevron(ladder, theme));
    let element = design::row(format!("yours-{}", row.id), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .py(design::space::MD)
        .flex_col()
        .items_stretch()
        .gap(design::space::SM)
        .child(first)
        .child(second);
    design::pressed(element, ladder)
        .role(Role::Button)
        .aria_label(format!("{answer} for task {}", row.id))
        .focusable()
        .on_click(open)
}

pub(crate) fn line(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<AnyElement> {
    let since = view.opened_waits_since()?;
    let now = view.now.unwrap_or(since);
    let (word, tone) = stands(task.status, task.wait.as_ref());
    let (word, told) = match &task.wait {
        None => {
            let nothing = "Nothing says what this task waits on.";
            (word, Some(nothing.to_owned()))
        }
        Some(wait) if wait.unwoken => {
            let owner = view.who(task.owner, cx);
            let untold = format!("{owner} could not be told that this ended:");
            (word, Some(untold))
        }
        Some(wait) => {
            let awaited = wait.awaited.map(|account| view.who(Some(account), cx));
            let answer = awaited.map(|name| format!("{name}’s answer in"));
            ("Waiting on", answer)
        }
    };
    let told = told.map(|told| div().min_w(px(0.)).text_color(theme.muted).child(told));
    let link = task.wait.as_ref().map(|wait| wait.link.clone());
    let place = link.as_deref().map(|link| view.place(link));
    let shown = (place.clone()).map(|place| div().min_w(px(0.)).truncate().child(place));
    let words = div()
        .flex()
        .flex_1()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(design::status("task-wait-state", word, tone, theme))
        .children(told)
        .children(shown);
    let ago = caption(design::ago(now, since), ladder, theme);
    let line = div()
        .id("task-wait")
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_type(ladder.secondary)
        .child(words)
        .child(ago.flex_none());
    let (Some(link), Some(place)) = (link, place) else {
        return Some(line.into_any_element());
    };
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_pane(&link));
    let pressed = design::pressed(line.cursor_pointer(), ladder)
        .role(Role::Button)
        .aria_label(format!("Open {place}"))
        .focusable()
        .on_click(open);
    Some(pressed.into_any_element())
}
