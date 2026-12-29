//! How the opened task went: every NOW it had before the one it says now, in its details, the newest first
//! and a few at a time, each under when it was set. The newest line of all is the NOW at the head, which
//! says from here when it was set.
use store::said::{Line, LinkSaid};
use view::design::space;
use view::prelude::*;
use view::{Div, Paged};

use crate::Tasks;
use crate::facts::{self, heading};
use crate::measures::OpenedLook;
use crate::opened::OpenTask;
use crate::words::when_at;
use ::task_contract::PageRequest;

const AT_A_TIME: u64 = 5;

async fn page(
    host: Host,
    task: u32,
    after: Option<Vec<u8>>,
) -> Result<(Vec<Line>, Option<Vec<u8>>), Error> {
    let asked = LinkSaid {
        path: vec![task.to_string()],
        page: PageRequest {
            after,
            limit: Some(AT_A_TIME),
        },
    };
    let said = host.query(::task_contract::ask::LinkSaid(asked)).await?;
    let lines = said.items.into_iter().filter_map(|line| line.read());
    Ok((lines.collect(), said.next))
}

impl OpenTask {
    pub(crate) fn said_now(&self) -> Option<&Line> {
        let newest = self.went.as_ref()?.rows().first()?;
        let says_it_now = self.head().is_some_and(|task| task.now == newest.text);
        says_it_now.then_some(newest)
    }

    pub(crate) fn said_before(&self) -> &[Line] {
        let every = self.went.as_ref().map_or(&[][..], |went| went.rows());
        &every[usize::from(self.said_now().is_some())..]
    }
}

impl Tasks {
    pub(crate) fn read_how_it_went(&mut self, task: u32, cx: &mut Context<Self>) {
        self.open.went = Some(Paged::new(
            move |reading, after| page(reading.host(), task, after),
            |view: &mut Tasks| view.open.went.as_mut(),
            cx,
        ));
    }

    fn read_further_back(&mut self, cx: &mut Context<Self>) {
        if let Some(went) = &mut self.open.went {
            went.more(cx);
        }
    }
}

pub(crate) fn set_at(line: &Line, look: &OpenedLook, cx: &App) -> Div {
    div()
        .text_type(look.sizes.small)
        .text_color(look.theme.muted)
        .child(when_at(line.time, cx))
}

fn said(view: &Tasks, line: &Line, look: &OpenedLook, cx: &App) -> Div {
    let id = format!("task-went-{}", line.seq);
    let words = facts::as_written(view, &id, &line.text, look);
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(set_at(line, look, cx))
        .child(div().text_type(look.sizes.said).child(words))
}

pub(crate) fn section(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let went = view.open.went.as_ref()?;
    let heading = heading("task-went-head", say!(how_it_went), look);
    let read_on = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.read_further_back(cx));
    if let Some(refusal) = went.failed() {
        let said = design::sentence(refusal);
        let refused = design::refused("task-went", said, ladder, theme, read_on);
        return Some(div().flex().flex_col().child(heading).child(refused));
    }
    let before = view.open.said_before();
    if before.is_empty() {
        return None;
    }
    let lines: Vec<_> = before
        .iter()
        .map(|line| said(view, line, look, cx))
        .collect();
    let further = went.further();
    let more = facts::more(further, ("more-went", say!(earlier_lines)), look, read_on);
    let lines = div().flex().flex_col().gap(space::MD).children(lines);
    Some(
        div()
            .flex()
            .flex_col()
            .child(heading)
            .child(lines)
            .children(more),
    )
}
