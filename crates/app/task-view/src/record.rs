//! The record kept of the opened task: every step of it, read a page at a time once a person opens it,
//! with what was written with its changes. Its lines are items of the details' list, laid again only as
//! what they are made of moves.
use std::cell::RefCell;
use std::rc::Rc;

use ::task_contract::Step;
use view::design::{rem, space};
use view::prelude::*;
use view::renamed::Names;
use view::{Div, FontWeight, Paged, Stateful};

use crate::Tasks;
use crate::facts::{self, Fold, fold_line};
use crate::measures::OpenedLook;
use crate::read::steps_page;
use crate::rows::{self, Entry, Tone};
use crate::told::{Told, read_all};
use crate::ui::READING;
use crate::words::{on_one_line, when_at};

const RECORD: &str = "record";
const SHOWN_AS_IT_OPENS: usize = 3;

/// One item of the details' list: everything over the record, a line of it, and what stands at its end.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Above,
    Line(String),
    End,
}

/// What the lines were laid from: whether the record is open, how many steps are read, the newest and
/// the oldest, and how often what was written with its changes was kept.
type LaidFrom = (bool, usize, Option<u32>, Option<u32>, u32);

pub(crate) struct Record {
    steps: Option<Paged<Step, Tasks>>,
    told: Rc<RefCell<Told>>,
    laid_from: Option<LaidFrom>,
    lines: Vec<Rc<Entry>>,
    keys: Vec<Key>,
    comes_into_sight: bool,
    pub(crate) drawn: ListState,
}

impl Default for Record {
    fn default() -> Self {
        Self {
            steps: None,
            told: Rc::default(),
            laid_from: None,
            lines: Vec::new(),
            keys: vec![Key::Above],
            comes_into_sight: false,
            drawn: ListState::new(1, ListAlignment::Top, px(0.)),
        }
    }
}

impl Record {
    pub(crate) fn links(&self) -> impl Iterator<Item = String> {
        self.lines.iter().filter_map(|line| line.link.clone())
    }

    fn lay(&mut self, is_open: bool) {
        let steps = self.steps.as_ref().map_or(&[][..], |steps| steps.rows());
        let told = self.told.borrow();
        let seq = |step: Option<&Step>| step.map(|step| step.seq);
        let from = (
            is_open,
            steps.len(),
            seq(steps.first()),
            seq(steps.last()),
            told.times_kept(),
        );
        if self.laid_from.replace(from) == Some(from) {
            return;
        }
        let lines = match is_open {
            true => rows::entries(steps, &told),
            false => Vec::new(),
        };
        let every = lines.iter().map(|line| Key::Line(line.key.clone()));
        let every = std::iter::once(Key::Above).chain(every);
        let keys: Vec<Key> = every.chain(is_open.then_some(Key::End)).collect();
        self.drawn.follow(&self.keys, &keys);
        self.lines = lines.into_iter().map(Rc::new).collect();
        self.keys = keys;
        if self.comes_into_sight {
            let last = SHOWN_AS_IT_OPENS.min(self.keys.len() - 1);
            self.drawn.scroll_to_reveal_item(last);
            self.comes_into_sight = self.lines.is_empty();
        }
    }
}

type Page = (Vec<Step>, Option<Vec<u8>>);

async fn read(
    host: Host,
    chain: String,
    task: u32,
    after: Option<Vec<u8>>,
    told: Rc<RefCell<Told>>,
) -> Result<Page, Error> {
    let mut names = Names::default();
    let (steps, next) = steps_page(&host, &mut names, task, after).await?;
    let wanted = told.borrow().wanted(&steps);
    let found = read_all(&host, &mut names, &chain, wanted);
    let (found, via) = futures::future::join(found, crate::via::read(&host, &steps)).await;
    told.borrow_mut().keep(found, via);
    Ok((steps, next))
}

impl Tasks {
    fn toggle_record(&mut self, cx: &mut Context<Self>) {
        self.toggle_card(RECORD, cx);
        self.open.record.comes_into_sight = self.open.unfolded.contains(RECORD);
        let (Some(task), Some(chain)) = (self.opened, self.chain.clone()) else {
            return;
        };
        let told = self.open.record.told.clone();
        let is_read = self.open.record.steps.is_some();
        if !is_read {
            let ask = move |reading: &Reading, after| {
                read(reading.host(), chain.clone(), task, after, told.clone())
            };
            self.open.record.steps = Some(Paged::new(
                ask,
                |view: &mut Tasks| view.open.record.steps.as_mut(),
                cx,
            ));
        }
    }

    fn more_record(&mut self, cx: &mut Context<Self>) {
        if let Some(steps) = &mut self.open.record.steps {
            steps.more(cx);
        }
    }

    pub(crate) fn lay_the_record(&mut self) {
        let is_open = self.open.unfolded.contains(RECORD);
        self.open.record.lay(is_open);
    }
}

pub(crate) fn fold(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let toggle = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_record(cx));
    let line = Fold {
        id: "task-record",
        icon: "list",
        said: say!(everything_that_happened).to_owned(),
        is_open: view.open.unfolded.contains(RECORD),
    };
    fold_line(line, look, toggle)
}

/// One line as it is drawn: the step, who did it and what it links, each by name.
#[derive(Clone, PartialEq)]
struct Drawn {
    entry: Rc<Entry>,
    did: String,
    said: Option<String>,
    links: Option<String>,
}

pub(crate) fn line(
    view: &Tasks,
    at: usize,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Option<AnyElement> {
    let Some(entry) = view.open.record.lines.get(at) else {
        return end(view, look, cx).map(Div::into_any_element);
    };
    let shown = Drawn {
        did: entry.said_by(|account| view.who(Some(account))),
        said: (entry.said.as_deref()).map(|said| match entry.is_markdown {
            true => on_one_line(view.faces(), said),
            false => said.to_owned(),
        }),
        links: (entry.link.as_deref()).map(|link| view.open.labels.shown(link)),
        entry: entry.clone(),
    };
    let look = *look;
    let line = cx.memo(
        entry.key.clone(),
        (shown.clone(), look.sizes),
        move |_, _, cx| step(&shown, &look, cx),
    );
    Some(line.into_any_element())
}

fn end(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let steps = view.open.record.steps.as_ref();
    let read_on = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_record(cx));
    if let Some(refusal) = steps.and_then(|steps| steps.failed()) {
        let said = design::sentence(refusal);
        let refused = design::refused("task-record", said, ladder, theme, read_on);
        return Some(div().child(refused));
    }
    let Some(steps) = steps.filter(|steps| !steps.is_loading()) else {
        let steps = design::coming("task-record-reading", READING, ladder, theme);
        let steps = steps.names(design::Lead::Nothing, design::placeholder::ROWS);
        return Some(div().child(steps.build()));
    };
    let more = facts::more(steps.further(), ("more-record", say!(steps)), look, read_on)?;
    Some(div().pb(space::MD).child(more))
}

fn step(shown: &Drawn, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let Drawn {
        entry,
        did,
        said,
        links,
    } = shown;
    let ink = match entry.tone {
        Tone::Plain => theme.foreground,
        Tone::Good => theme.success,
        Tone::Bad => theme.danger,
    };
    let did = div()
        .text_type(sizes.said)
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
        .child(did.clone());
    let time = div()
        .text_type(sizes.small)
        .text_color(theme.muted)
        .child(when_at(entry.time, cx));
    let said = said.clone().map(|said| {
        div()
            .text_type(sizes.said)
            .text_color(theme.muted)
            .line_clamp(4)
            .child(said)
    });
    let links = links.clone().map(|links| {
        div()
            .truncate()
            .text_type(sizes.small)
            .text_color(theme.muted)
            .child(links)
    });
    let line = div()
        .id(entry.key.clone())
        .flex()
        .flex_col()
        .gap(rem(1.))
        .pt(space::SM)
        .pb(sizes.apart)
        .child(time)
        .child(did)
        .children(said)
        .children(links);
    let Some(link) = entry.link.clone() else {
        return line;
    };
    let address = link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    design::pressed_row(line, ladder)
        .resource(address)
        .role(Role::Link)
        .focusable()
        .on_click(open)
}
