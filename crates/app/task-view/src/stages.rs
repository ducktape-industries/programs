//! How far along a task is, as one bar cut in its stages with each named under its part, and the press
//! that keeps the task on the device's lock screen, where the device keeps such cards.
use ::task_contract::{Query, Reply};
use view::design::{rem, space};
use view::prelude::*;
use view::{Div, FontWeight, ProgressAsk, Stateful};

use crate::measures::OpenedLook;
use crate::{Head, StageRow, Tasks, Word};

const RAISE: Words = Words::new("Show on the lock screen", "잠금 화면에 표시");
const LOWER: Words = Words::new("Take off the lock screen", "잠금 화면에서 제거");
const TALL: f64 = 5.;

/// What the last press on a task's card was refused for.
pub(crate) struct Refused {
    pub(crate) task: u32,
    pub(crate) said: String,
}

impl Tasks {
    pub(crate) fn press_card(&mut self, task: u32, cx: &mut Context<Self>) {
        self.card_refused = None;
        let ask = ProgressAsk::of(Query::LinkProgress, Reply::LinkProgress);
        let path = vec![task.to_string()];
        self.cards.press(path, ask, cx, move |view, refused, cx| {
            view.card_refused = refused.map(|said| Refused { task, said });
            cx.notify();
        });
        cx.notify();
    }

    pub(crate) fn card_word(&self, task: &Head) -> Option<Words> {
        let is_over = matches!(task.status, Word::Done | Word::Cancelled);
        match (self.cards.up(&[task.id.to_string()])?, is_over) {
            (true, _) => Some(LOWER),
            (false, false) => Some(RAISE),
            (false, true) => None,
        }
    }
}

pub(crate) fn way(task: &Head, look: &OpenedLook) -> Stateful<Div> {
    let theme = &look.theme;
    let (at, count) = (task.stage as usize, task.stages.len());
    let label = match task.stages.get(at) {
        Some(stage) => says!(
            format!("Stage {} of {count}: {}", at + 1, stage.name),
            format!("{count}단계 중 {}단계: {}", at + 1, stage.name)
        ),
        None => says!(
            format!("All {count} stages done"),
            format!("{count}단계 모두 완료")
        ),
    };
    let parts = task.stages.iter().enumerate().map(|(place, stage)| {
        let own = stage.color.map(|color| Hsla::from(rgb(color)));
        let ink = match (place.cmp(&at), task.status) {
            (_, Word::Cancelled) | (std::cmp::Ordering::Greater, _) => theme.border_strong,
            (std::cmp::Ordering::Less, _) | (_, Word::Done) => theme.success,
            (std::cmp::Ordering::Equal, _) => own.unwrap_or(theme.agent),
        };
        part((place, stage), place == at, ink, look)
    });
    div()
        .id("task-stages")
        .role(Role::Image)
        .aria_label(label)
        .flex()
        .gap(space::XXS)
        .pt(rem(16.))
        .children(parts)
}

fn part((place, stage): (usize, &StageRow), is_now: bool, ink: Hsla, look: &OpenedLook) -> Div {
    let OpenedLook { sizes, theme, .. } = look;
    let said = match &stage.icon {
        Some(icon) => format!("{icon} {}", stage.name),
        None => stage.name.clone(),
    };
    let said = div()
        .text_type(sizes.small)
        .text_color(theme.muted)
        .line_clamp(2)
        .when(is_now, |said| {
            said.text_color(ink).font_weight(FontWeight::MEDIUM)
        })
        .child(said);
    let bar = div()
        .id(format!("part-{place}"))
        .w_full()
        .h(rem(TALL))
        .bg(ink)
        .motion(design::changes());
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(bar)
        .child(said)
}
