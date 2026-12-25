//! What a waiting task waits on, said alike on its row, beside its title and in the lines under it,
//! one for each: an account's answer somewhere, another thing, or nothing, which reads as stopped.
//! The tasks waiting on the reader's own answer lead the list, each opening the place to answer in.
use view::design::{Ladder, Tone};
use view::labels::Labels;
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::list::{Line, List, Listing};
use crate::read::{status_word, yours_page};
use crate::ui::{counted, fold_head, listing_state, more_button, tone};
use crate::words::{task_linked, task_title};
use crate::{Head, Row, Tasks, Wait, Word};

const YOURS: &str = "Waiting on you";

pub(crate) fn place(link: &str, chain: Option<&str>, labels: &Labels) -> String {
    match chain.and_then(|chain| task_linked(link, chain)) {
        Some(task) => format!("T-{task}"),
        None => labels.shown(link),
    }
}

impl List {
    pub(crate) fn list_yours(&mut self, cx: &mut Context<Self>) {
        self.yours = self.around.account.map(|account| {
            Listing::new(Paged::new(
                move |reading, after| yours_page(reading.host(), account, after),
                |list: &mut List| list.yours.as_mut().map(|listing| &mut listing.pages),
                cx,
            ))
        });
    }

    fn fold_yours(&mut self, cx: &mut Context<Self>) {
        self.yours_folded = !self.yours_folded;
        cx.notify();
    }

    fn more_yours(&mut self, cx: &mut Context<Self>) {
        if let Some(yours) = &mut self.yours {
            yours.pages.more(cx);
        }
    }

    pub(crate) fn waited_links(&self) -> Vec<String> {
        let yours = self.yours.iter().flat_map(|listing| listing.pages.rows());
        let waits = (self.rows().chain(yours)).filter_map(|row| row.wait.as_ref());
        waits.map(|wait| wait.link.clone()).collect()
    }
}

impl Head {
    pub(crate) fn waits_since(&self) -> Vec<u64> {
        if self.status != Word::Waiting {
            return Vec::new();
        }
        match self.waits.is_empty() {
            true => vec![self.updated],
            false => self.waits.iter().map(|wait| wait.since).collect(),
        }
    }
}

pub(crate) fn stands(status: Word, wait: Option<&Wait>) -> (&'static str, Tone) {
    match (status, wait) {
        (Word::Waiting, None) => ("Stopped", Tone::Quiet),
        (Word::Waiting, Some(wait)) if wait.unwoken => ("Not woken", Tone::Danger),
        _ => (status_word(status), tone(status)),
    }
}

pub(crate) fn on(view: &List, row: &Row) -> Option<String> {
    row.wait.as_ref().map(|wait| match wait.awaited {
        Some(account) if !wait.unwoken => {
            format!("· {}’s answer", view.who(Some(account)))
        }
        _ => format!("· {}", view.place(&wait.link)),
    })
}

pub(crate) fn state(row: &Row, on: Option<String>, theme: &Theme) -> Div {
    let (word, tone) = stands(row.status, row.wait.as_ref());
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
    view: &List,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<List>,
) -> Option<Div> {
    let listing = view.yours.as_ref()?;
    let pages = &listing.pages;
    let refused = pages.failed().is_some();
    let nothing_waits = pages.rows().is_empty() && !refused;
    if nothing_waits {
        return None;
    }
    let (ladder, theme) = (*ladder, *theme);
    let count = (!refused).then(|| counted(pages));
    let folded = view.yours_folded;
    let head = cx.memo("section-yours", (folded, count.clone()), move |_, _, cx| {
        let fold = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.fold_yours(cx));
        fold_head("yours", YOURS, folded, count, &ladder, &theme, fold)
    });
    let section = div().flex().flex_col().flex_none().child(head);
    if folded {
        return Some(section);
    }
    let mut section = section.children(listing_state(pages, "yours", &theme));
    let listed = listing.lines.iter().map(|line| line.shown.row.id);
    let came = listing.came.turns(listed, cx);
    for line in &listing.lines {
        let task = line.shown.row.id;
        let drawn = (line.clone(), came.get(&task).copied());
        let row = cx.memo(format!("yours-{task}"), drawn.clone(), move |_, _, cx| {
            let (line, turn) = &drawn;
            yours_row(line, &ladder, &theme, cx)
                .motion(design::appears_in_turn(*turn, design::reorders()))
        });
        section = section.child(row);
    }
    if pages.goes_on() {
        let more = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.more_yours(cx));
        section = section.child(more_button("more-yours", &ladder, &theme, more));
    }
    Some(section)
}

fn yours_row(line: &Line, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Stateful<Div> {
    let row = &line.shown.row;
    let answer = format!(
        "Answer in {}",
        line.shown.place.as_deref().unwrap_or_default()
    );
    let link = row.wait.as_ref().map(|wait| wait.link.clone());
    let open = cx.listener(move |_: &mut List, _: &ClickEvent, _, cx| {
        if let Some(link) = &link {
            cx.host().open_link_beside(link);
        }
    });
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(title.flex_1())
        .child(line.age.clone());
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

pub(crate) fn lines(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let lines: Vec<AnyElement> = (0..view.open.waited.len())
        .map(|at| line(view, task, at, ladder, theme, cx))
        .collect();
    div()
        .id("task-waits")
        .flex()
        .flex_col()
        .flex_none()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .children(lines)
}

fn line(
    view: &Tasks,
    task: &Head,
    at: usize,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let wait = task.waits.get(at);
    let (word, tone) = stands(task.status, wait);
    let (word, told) = match wait {
        None => {
            let nothing = "Nothing says what this task waits on.";
            (word, Some(nothing.to_owned()))
        }
        Some(wait) if wait.unwoken => {
            let owner = view.who(task.owner);
            let untold = format!("{owner} could not be told that this ended:");
            (word, Some(untold))
        }
        Some(wait) => {
            let awaited = wait.awaited.map(|account| view.who(Some(account)));
            let answer = awaited.map(|name| format!("{name}’s answer in"));
            ("Waiting on", answer)
        }
    };
    let told = told.map(|told| div().min_w(px(0.)).text_color(theme.muted).child(told));
    let link = wait.map(|wait| wait.link.clone());
    let place = (link.as_deref()).map(|link| place(link, view.chain.as_deref(), &view.open.labels));
    let shown = (place.clone()).map(|place| div().min_w(px(0.)).truncate().child(place));
    let words = div()
        .flex()
        .flex_1()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(design::status(
            format!("task-wait-state-{at}"),
            word,
            tone,
            theme,
        ))
        .children(told)
        .children(shown);
    let line = div()
        .id(format!("task-wait-{at}"))
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.secondary)
        .child(words)
        .children(view.open.waited.get(at).cloned());
    let (Some(link), Some(place)) = (link, place) else {
        return line.into_any_element();
    };
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    let pressed = design::pressed_row(line.cursor_pointer(), ladder)
        .role(Role::Button)
        .aria_label(format!("Open {place}"))
        .focusable()
        .on_click(open);
    pressed.into_any_element()
}
