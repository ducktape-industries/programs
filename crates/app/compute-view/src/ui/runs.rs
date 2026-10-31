//! A provider's runs, newest first and filtered: a table a page of 25 rows at a time on a desktop,
//! rows on a phone, each page read at the cursor the one before answered. Pressing one opens it.
use view::design::{Column, Ladder};
use view::prelude::*;
use view::{Div, ElementId, Stateful};

use super::nodes::using;
use super::parts::{age, cores, gib, run_tone, run_word};
use crate::{Carded, Compute, Filter, Offer, Run, running};

pub(super) fn asked_from(carded: Option<&Carded>) -> Option<String> {
    let Some(Carded::Held(card)) = carded else {
        return None;
    };
    match (&card.notify.channel, &card.notify.thread) {
        (Some(channel), Some(thread)) => Some(format!("{channel} · thread {thread}")),
        (Some(channel), None) => Some(channel.clone()),
        _ => card.label.clone().or_else(|| card.kept.clone()),
    }
}

pub(super) fn measures(run: &Run) -> [String; 5] {
    if let (false, Some(used)) = (running(run), run.used) {
        let shown =
            |value: Option<u64>, said: &dyn Fn(u64) -> String| value.map(said).unwrap_or_default();
        return [
            shown(used.cpu_ms, &|ms| {
                format!("{} CPU-s", design::grouped(ms / 1000))
            }),
            shown(used.memory_peak, &|bytes| {
                format!("{} GiB peak", gib(bytes))
            }),
            shown(used.disk_written, &|bytes| {
                format!("{} GiB written", gib(bytes))
            }),
            shown(used.wall_ms, &crate::elapsed),
            shown(used.cache_compiled, &|units| format!("{units} built")),
        ];
    }
    match run.load {
        Some(load) => [
            format!("{} cores", cores(load.cpu_used_m)),
            format!("{} GiB", gib(load.memory_used)),
            format!("{} GiB", gib(load.disk_used)),
            String::new(),
            String::new(),
        ],
        None => Default::default(),
    }
}

pub(super) fn filters(
    offer: &Offer,
    picked: Filter,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let choices = [
        (
            ElementId::from("runs-running"),
            SharedString::from(format!("Running {}", design::grouped(offer.running))),
        ),
        (ElementId::from("runs-ended"), SharedString::from("Ended")),
        (ElementId::from("runs-all"), SharedString::from("All")),
    ];
    let index = match picked {
        Filter::Running => 0,
        Filter::Ended => 1,
        Filter::All => 2,
    };
    let entity = cx.entity().downgrade();
    design::segmented(
        "runs-filter",
        "Runs shown",
        ladder,
        theme,
        Some(index),
        choices,
        move |index, _, cx| {
            let filter = match index {
                0 => Filter::Running,
                1 => Filter::Ended,
                _ => Filter::All,
            };
            let _ = entity.update(cx, |view, cx| view.filter(filter, cx));
        },
    )
}

pub(super) fn pager(
    offer: &Offer,
    page: usize,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(format!("Page {}", page + 1));
    if page > 0 {
        let back = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| {
            view.previous_page(cx);
        });
        row = row.child(design::button("runs-back", "Previous", ladder, theme, back).small());
    }
    if let Some(next) = offer.next_runs.clone() {
        let key = (offer.provider, offer.name.clone());
        let next = cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| {
            view.next_page(key.clone(), next.clone(), cx);
        });
        row = row.child(design::button("runs-next", "Next", ladder, theme, next).small());
    }
    row
}

const REQUEST: Column = Column::Fixed(design::widths::NUMBER);
const STATE: Column = Column::Share(1.3);
const WORD: Column = Column::Share(1.);
const ASKED: Column = Column::Share(1.5);
const SHORT: Column = Column::Share(0.7);
const AGE: Column = Column::Share(1.);

fn cell(column: Column, child: impl IntoElement) -> Div {
    design::cell(column, child)
}

pub(super) fn head(narrow: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let mut row = design::table_head(ladder, theme)
        .px(design::space::BLOCK)
        .child(cell(REQUEST, "Request"))
        .child(cell(STATE, "State"))
        .child(cell(WORD, "Requester"))
        .child(cell(ASKED, "Asked from"));
    if !narrow {
        row = row
            .child(cell(WORD, "Node"))
            .child(cell(WORD, "CPU"))
            .child(cell(WORD, "Memory"))
            .child(cell(WORD, "Storage"))
            .child(cell(SHORT, "Wall"))
            .child(cell(SHORT, "Cache"));
    }
    row.child(cell(AGE, "Age"))
}

pub(super) fn row(
    view: &mut Compute,
    run: &Run,
    narrow: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let run = &view.with_used(run.clone(), cx);
    let key = (run.request, run.attempt);
    let carded = view.card(key, cx);
    let asked = asked_from(carded.as_ref());
    let age = age(run, carded.as_ref()).unwrap_or_else(|| "—".to_owned());
    let picked = view.run == Some(key);
    let id = format!("run-{}-{}", run.request, run.attempt);
    let pressed =
        cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| view.pick_run(Some(key), cx));
    let mut line = design::table_row(SharedString::from(id.clone()), ladder, theme)
        .px(design::space::BLOCK)
        .child(cell(REQUEST, format!("#{}", run.request)))
        .child(cell(
            STATE,
            design::status(
                format!("{id}-state"),
                run_word(run),
                run_tone(&run.state),
                theme,
            ),
        ))
        .child(cell(WORD, view.who(crate::asker(run, carded.as_ref()), cx)))
        .child(cell(
            ASKED,
            design::mono(asked.unwrap_or_else(|| "no notice".to_owned())),
        ));
    if !narrow {
        let [cpu, memory, disk, wall, cache] = measures(run);
        line = line
            .child(cell(WORD, run.node.clone().unwrap_or_default()))
            .child(cell(WORD, cpu))
            .child(cell(WORD, memory))
            .child(cell(WORD, disk))
            .child(cell(SHORT, wall))
            .child(cell(SHORT, cache));
    }
    let line = line.child(cell(AGE, age));
    let line = match picked {
        true => line.bg(theme.accent_soft),
        false => line,
    };
    design::pressed(line, ladder)
        .role(Role::Button)
        .aria_label(format!("Open request {}", run.request))
        .focusable()
        .on_click(pressed)
}

pub(super) fn phone_row(
    run: &Run,
    asked: Option<String>,
    who: String,
    age: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let key = (run.request, run.attempt);
    let id = format!("run-{}-{}", run.request, run.attempt);
    let pressed =
        cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| view.pick_run(Some(key), cx));
    let mut caption: Vec<String> = asked.into_iter().collect();
    caption.extend(age.map(|age| match running(run) {
        true => format!("running for {age}"),
        false => format!("placed {age} ago"),
    }));
    if running(run) && run.load.is_some() {
        caption.push(using(run));
    }
    if !running(run) {
        let [cpu, memory, _, wall, cache] = measures(run);
        let said = [cpu, memory, wall, cache].into_iter();
        caption.extend(said.filter(|said| !said.is_empty()));
    }
    let row = design::row(SharedString::from(id.clone()), ladder, theme)
        .flex_none()
        .min_h(ladder.row_tall)
        .child(
            design::row_words(design::row_title(
                format!("#{} · {who}", run.request),
                ladder,
                theme,
            ))
            .min_w(px(0.))
            .child(design::row_caption(caption.join(" · "), ladder, theme)),
        )
        .child(design::status(
            format!("{id}-state"),
            run_word(run),
            run_tone(&run.state),
            theme,
        ));
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(format!("Open request {}", run.request))
        .focusable()
        .on_click(pressed)
}
