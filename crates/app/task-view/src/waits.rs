//! What a waiting task waits on, said alike on its row, in its facts and in the lines under those,
//! one for each: an account's answer somewhere, another thing, or nothing, which reads as stopped.
//! The tasks waiting on the reader's own answer lead the list, each opening the place to answer in.
use view::design::{Ladder, Presses, Rows, Tone};
use view::labels::Labels;
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::list::{Line, List, Listing};
use crate::read::{status_word, yours_page};
use crate::ui::{counted, fold_head, listing_state, moment, more_button, tone};
use crate::words::{task_linked, task_title};
use crate::{Head, Row, Tasks, Wait, Word};

const YOURS: &str = "Waiting on you";
pub(crate) const SECTION: &str = "yours";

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

pub(crate) fn state(row: &Row, on: Option<String>, ladder: &Ladder, theme: &Theme) -> Div {
    let (word, tone) = stands(row.status, row.wait.as_ref());
    let on = on.map(|on| design::one_line(div().min_w(px(0.)), ladder).child(on));
    let id = format!("status-{}", row.id);
    design::wraps(div().flex().gap(design::space::XS), ladder)
        .items_center()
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
        fold_head(SECTION, YOURS, folded, count, &ladder, &theme, fold)
    });
    let section = div().flex().flex_col().flex_none().child(head);
    if folded {
        return Some(section);
    }
    let mut section = section.children(listing_state(pages, SECTION, &theme));
    let listed = listing.lines.iter().map(|line| line.shown.row.id);
    let came = listing.came.turns(listed, cx);
    let held: Vec<Presses> = (listing.lines.iter()).map(|line| opens(line, cx)).collect();
    let has_rows = !held.is_empty();
    let rows = view.walks(SECTION, YOURS, held, cx);
    let (rows, made) = design::partly(rows, pages.goes_on());
    let mut rows = rows.flex().flex_col();
    for (at, line) in listing.lines.iter().enumerate() {
        let task = line.shown.row.id;
        let drawn = (line.clone(), came.get(&task).copied());
        let kept = (drawn.clone(), made.kept(at));
        let made = made.clone();
        rows = rows.child(cx.memo(format!("yours-{task}"), kept, move |_, _, _| {
            let (line, turn) = &drawn;
            yours_row(line, (at, &made), &ladder, &theme)
                .motion(design::appears_in_turn(*turn, design::reorders()))
        }));
    }
    section = section.children(has_rows.then_some(rows));
    if pages.goes_on() {
        let more = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.more_yours(cx));
        section = section.child(more_button("more-yours", &ladder, &theme, more));
    }
    Some(section)
}

fn opens(line: &Line, cx: &Context<List>) -> Presses {
    let row = &line.shown.row;
    let link = row.wait.as_ref().map(|wait| wait.link.clone());
    let open = cx.listener(move |_: &mut List, _: &ClickEvent, _, cx| {
        if let Some(link) = &link {
            cx.host().open_link_beside(link);
        }
    });
    Presses::of(row.id.to_string()).press(open)
}

fn yours_row(
    line: &Line,
    (at, made): (usize, &Rows),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let row = &line.shown.row;
    let answer = format!(
        "Answer in {}",
        line.shown.place.as_deref().unwrap_or_default()
    );
    let since = row.wait.as_ref();
    let since = since.map(|wait| format!("Waiting since {}", moment(wait.since)));
    let heard = design::heard([
        task_title(row.id, &row.title),
        answer.clone(),
        since.unwrap_or_default(),
    ]);
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let first = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .min_w(px(0.))
        .child(design::beside(title))
        .child(line.age.clone());
    let place = design::caption_lines(div().flex_1().min_w(px(0.)), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.foreground)
        .child(answer);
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
        .when(made.is_lit(at), |element| element.bg(theme.hover))
        .child(first)
        .child(second);
    made.option(at, design::pressed(element, ladder), false)
        .aria_label(heard)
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
    let link = wait.map(|wait| wait.link.clone());
    let place = (link.as_deref()).map(|link| place(link, view.chain.as_deref(), &view.open.labels));
    let after = told.iter().chain(&place).map(String::as_str);
    let after = after.collect::<Vec<_>>().join(" ");
    let unwoken = wait.is_some_and(|wait| wait.unwoken);
    let holds = match unwoken {
        true => format!("{word}. {after}"),
        false => format!("{word} {after}"),
    };
    let since = task.waits_since().get(at).copied();
    let since = since.map(|since| format!("Since {}", moment(since)));
    let heard = design::heard([holds, since.unwrap_or_default()]);
    let told = told.map(|told| div().min_w(px(0.)).text_color(theme.muted).child(told));
    let shown = place.map(|place| design::one_line(div().min_w(px(0.)), ladder).child(place));
    let words = design::beside(div())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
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
        .map(|line| design::wraps(line, ladder))
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.secondary)
        .child(words)
        .children(view.open.waited.get(at).cloned());
    let Some(link) = link else {
        return line.into_any_element();
    };
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    let pressed = design::pressed_row(line.cursor_pointer(), ladder)
        .role(Role::Button)
        .aria_label(heard)
        .aria_description("Opens it")
        .focusable()
        .on_click(open);
    pressed.into_any_element()
}
