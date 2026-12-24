//! How far along a task is, in a line under its title: a bar over the names of its stages, and the
//! press that keeps it on the device's lock screen, where the device keeps such cards.
use ::task_contract::{Query, Reply};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, ProgressAsk, Stateful};

use crate::ui::caption;
use crate::{Head, StageRow, Tasks, Word};

const RAISE: &str = "Show on the lock screen";
const LOWER: &str = "Take off the lock screen";

/// What the last press on a task's card was refused for.
pub(crate) struct Refused {
    pub(crate) task: u32,
    pub(crate) said: String,
}

impl Tasks {
    fn press_card(&mut self, task: u32, cx: &mut Context<Self>) {
        self.card_refused = None;
        let ask = ProgressAsk::of(Query::LinkProgress, Reply::LinkProgress);
        let path = vec![task.to_string()];
        self.cards.press(path, ask, cx, move |view, refused, cx| {
            view.card_refused = refused.map(|said| Refused { task, said });
            cx.notify();
        });
        cx.notify();
    }
}

pub(crate) fn has_a_line(view: &Tasks, task: &Head) -> bool {
    !task.stages.is_empty() || card_word(view, task).is_some()
}

pub(crate) fn line(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let way = (!task.stages.is_empty()).then(|| way(task, ladder, theme));
    let card = card(view, task, ladder, theme, cx);
    let refused = view.card_refused.as_ref();
    let refused = refused.filter(|refused| refused.task == task.id);
    let refused = refused.map(|refused| {
        caption(refused.said.clone(), ladder, theme)
            .id("task-card-refused")
            .role(Role::Alert)
            .aria_live(view::accesskit::Live::Assertive)
    });
    div()
        .id("task-way")
        .flex()
        .flex_col()
        .flex_none()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .children(way)
        .children(card)
        .children(refused)
}

fn card_word(view: &Tasks, task: &Head) -> Option<&'static str> {
    let up = view.cards.up(&[task.id.to_string()])?;
    match (up, finished(task)) {
        (true, _) => Some(LOWER),
        (false, false) => Some(RAISE),
        (false, true) => None,
    }
}

fn card(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let id = task.id;
    let word = card_word(view, task)?;
    let press = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.press_card(id, cx));
    let button = design::button("task-card", word, ladder, theme, press).small();
    Some(div().flex().child(button))
}

fn way(task: &Head, ladder: &Ladder, theme: &Theme) -> Div {
    let at = task.stage as usize;
    let under_way = task.stages.get(at);
    let ink = under_way.and_then(|stage| stage.color).map(rgb);
    let colour = match task.status {
        Word::Done => theme.success,
        Word::Cancelled => theme.faint,
        _ => ink.map_or(theme.accent, Hsla::from),
    };
    let count = task.stages.len();
    let label = match under_way {
        Some(stage) => format!("Stage {} of {count}: {}", at + 1, stage.name),
        None => format!("All {count} stages done"),
    };
    let names = task.stages.iter().enumerate();
    let names = names.map(|(n, stage)| name(stage, n == at, n <= at, ladder, theme));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::bar("task-stages", label, task.share, colour, theme))
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap_x(design::space::SM)
                .children(names),
        )
}

fn name(stage: &StageRow, now: bool, reached: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let said = match &stage.icon {
        Some(icon) => format!("{icon} {}", stage.name),
        None => stage.name.clone(),
    };
    let ink = match reached {
        true => theme.foreground,
        false => theme.muted,
    };
    caption(said, ladder, theme)
        .text_color(ink)
        .when(now, |name| name.font_weight(FontWeight::MEDIUM))
}

fn finished(task: &Head) -> bool {
    matches!(task.status, Word::Done | Word::Cancelled)
}
