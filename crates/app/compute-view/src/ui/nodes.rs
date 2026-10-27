//! Each node's CPU, memory and storage as a bar split into the runs on it: hover a run for who and
//! how much, press it to open the run.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::parts::{cores, gib, lasted, run_word};
use crate::{Compute, Node, Offer, Run};

pub(super) type Asked = (Option<String>, String);

fn grown(element: Stateful<Div>, weight: f32) -> Stateful<Div> {
    let mut element = element.min_w(px(0.)).h_full();
    element.style().flex_grow = Some(weight);
    element.style().flex_shrink = Some(1.);
    element.style().flex_basis = Some(px(0.).into());
    element
}

struct Tip {
    title: SharedString,
    word: SharedString,
    rows: Vec<(SharedString, SharedString)>,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let rows = self.rows.iter().map(|(label, value)| {
            div()
                .flex()
                .gap(design::space::MD)
                .child(
                    div()
                        .w(design::rem(84.))
                        .flex_none()
                        .text_color(theme.muted)
                        .child(label.clone()),
                )
                .child(div().child(value.clone()))
        });
        div()
            .id("compute-run-tip")
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .p(design::space::SM)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.surface_raised)
            .text_color(theme.foreground)
            .text_size(design::text::CAPTION)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap(design::space::LG)
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.title.clone()),
                    )
                    .child(self.word.clone()),
            )
            .children(rows)
            .child(
                div()
                    .pt(design::space::XS)
                    .text_color(theme.muted)
                    .child("Click to open the run"),
            )
    }
}

pub(super) fn using(run: &Run) -> String {
    match run.load {
        Some(load) => format!(
            "{} cores · {} GiB · {} GiB",
            cores(load.cpu_used_m),
            gib(load.memory_used),
            gib(load.disk_used)
        ),
        None => "no reading yet".to_owned(),
    }
}

fn segment(
    run: &Run,
    id: String,
    weight: f32,
    (asked, who): Asked,
    height: u64,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let key = (run.request, run.attempt);
    let theme_tip = *theme;
    let mut rows = vec![(SharedString::from("Requester"), SharedString::from(who))];
    rows.extend(asked.map(|asked| (SharedString::from("Asked from"), SharedString::from(asked))));
    rows.push(("Using".into(), using(run).into()));
    rows.push((
        "Running".into(),
        format!(
            "{} · since block {}",
            lasted(run, height),
            design::grouped(run.since)
        )
        .into(),
    ));
    let title = SharedString::from(format!("Request {}", run.request));
    let word = SharedString::from(run_word(run));
    let pressed =
        cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| view.pick_run(Some(key), cx));
    design::dense(grown(div().id(SharedString::from(id)), weight))
        .role(Role::Button)
        .aria_label(format!("Open request {}", run.request))
        .focusable()
        .overflow_hidden()
        .bg(theme.border_strong)
        .text_type(design::ladder(false).caption)
        .text_color(theme.foreground)
        .px(design::space::XXS)
        .child(
            div()
                .size_full()
                .flex()
                .flex_wrap()
                .overflow_hidden()
                .child(div().w(px(0.)).h_full())
                .child(div().flex_none().child(format!("#{}", run.request))),
        )
        .on_click(pressed)
        .tooltip(move |_, cx| {
            let (title, word, rows) = (title.clone(), word.clone(), rows.clone());
            cx.new(|_| Tip {
                title,
                word,
                rows,
                theme: theme_tip,
            })
            .into()
        })
}

fn bar(
    key: &str,
    (measure, label, used, total, reading): (&str, &str, u64, u64, String),
    runs: &[(&Run, u64, Asked)],
    height: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let id = format!("{key}-{measure}");
    let mut drawn = div()
        .id(SharedString::from(id.clone()))
        .flex_1()
        .min_w(px(0.))
        .h(design::rem(14.))
        .flex()
        .gap(px(2.))
        .bg(theme.surface_raised);
    let claimed: u64 = runs.iter().map(|(_, part, _)| *part).sum();
    for (run, part, asked) in runs {
        let seg = format!("{id}-run-{}-{}", run.request, run.attempt);
        drawn = drawn.child(segment(
            run,
            seg,
            *part as f32,
            asked.clone(),
            height,
            theme,
            cx,
        ));
    }
    let rest = used.saturating_sub(claimed);
    if rest > 0 {
        drawn = drawn.child(
            grown(
                div().id(SharedString::from(format!("{id}-node"))),
                rest as f32,
            )
            .bg(theme.border),
        );
    }
    let free = total.saturating_sub(used.max(claimed));
    if free > 0 {
        drawn = drawn.child(grown(
            div().id(SharedString::from(format!("{id}-free"))),
            free as f32,
        ));
    }
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(ladder.caption)
        .child(
            div()
                .w(design::rem(64.))
                .flex_none()
                .text_color(theme.muted)
                .child(label.to_owned()),
        )
        .child(drawn)
        .child(
            div()
                .w(design::rem(120.))
                .flex_none()
                .flex()
                .justify_end()
                .child(reading),
        )
}

pub(super) fn node(
    offer: &Offer,
    node: &Node,
    height: u64,
    asked: &dyn Fn(&Run) -> Asked,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let key = format!("offer-{}-{}-node-{}", offer.provider, offer.name, node.name);
    let on: Vec<&Run> = offer
        .held
        .iter()
        .filter(|run| run.node.as_deref() == Some(node.name.as_str()) && run.load.is_some())
        .collect();
    let parts = |pick: fn(&Run) -> u64| -> Vec<(&Run, u64, Asked)> {
        on.iter().map(|run| (*run, pick(run), asked(run))).collect()
    };
    let cpu = parts(|run| run.load.map_or(0, |load| load.cpu_used_m));
    let memory = parts(|run| run.load.map_or(0, |load| load.memory_used));
    let disk = parts(|run| run.load.map_or(0, |load| load.disk_used));
    let cpu_reading = format!("{} of {} cores", cores(node.cpu_used_m), cores(node.cpu_m));
    let memory_reading = format!("{} of {} GiB", gib(node.memory_used), gib(node.memory));
    let disk_reading = format!("{} of {} GiB", gib(node.disk_used), gib(node.disk));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .py(design::space::SM)
        .child(
            div()
                .flex()
                .gap(design::space::SM)
                .child(design::row_title(node.name.clone(), ladder, theme))
                .child(design::row_caption(
                    design::plural(on.len() as u64, "run", "runs"),
                    ladder,
                    theme,
                )),
        )
        .child(bar(
            &key,
            ("cpu", "CPU", node.cpu_used_m, node.cpu_m, cpu_reading),
            &cpu,
            height,
            ladder,
            theme,
            cx,
        ))
        .child(bar(
            &key,
            (
                "memory",
                "Memory",
                node.memory_used,
                node.memory,
                memory_reading,
            ),
            &memory,
            height,
            ladder,
            theme,
            cx,
        ))
        .child(bar(
            &key,
            (
                "storage",
                "Storage",
                node.disk_used,
                node.disk,
                disk_reading,
            ),
            &disk,
            height,
            ladder,
            theme,
            cx,
        ))
}

pub(super) fn legend(ladder: &Ladder, theme: &Theme) -> Div {
    let swatch = |colour: Hsla| div().size(design::rem(10.)).flex_none().bg(colour);
    let item = |colour: Hsla, words: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child(swatch(colour))
            .child(words)
    };
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::LG)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(item(theme.border_strong, "a run"))
        .child(item(theme.border, "the node itself and what no run claims"))
        .child(item(theme.surface_raised, "free"))
}
