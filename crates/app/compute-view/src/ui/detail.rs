//! One run, opened: what it uses now, who asked and from where, what it runs, and its time.
use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::parts::{age, blocks, cores, gib, lasted, percent, run_tone, run_word, share};
use super::runs::asked_from;
use crate::{Card, Carded, Node, Offer, Run, running};

fn line(label: &str, value: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .gap(design::space::MD)
        .py(design::space::XXS)
        .text_type(ladder.secondary)
        .child(
            div()
                .w(design::rem(120.))
                .flex_none()
                .text_color(theme.muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w(px(0.)).child(value))
}

fn wrapped(text: impl Into<SharedString>) -> Div {
    design::mono(text).whitespace_normal()
}

fn section(title: &str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .pb(design::space::XS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(title.to_owned()),
        )
}

fn using_now(
    run: &Run,
    node: Option<&Node>,
    beat: Option<u64>,
    height: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let load = run.load?;
    let node = node.cloned().unwrap_or_default();
    let measures = [
        (
            "cpu",
            "CPU",
            load.cpu_used_m,
            node.cpu_m,
            format!("{} cores", cores(load.cpu_used_m)),
            format!("of the node's {}", cores(node.cpu_m)),
        ),
        (
            "memory",
            "Memory",
            load.memory_used,
            node.memory,
            format!("{} GiB", gib(load.memory_used)),
            format!("of {} GiB", gib(node.memory)),
        ),
        (
            "storage",
            "Storage",
            load.disk_used,
            node.disk,
            format!("{} GiB", gib(load.disk_used)),
            format!("of {} GiB", gib(node.disk)),
        ),
    ];
    let mut row = div().flex().gap(design::space::LG);
    for (id, label, part, whole, reading, note) in measures {
        let meter = design::meter(
            format!("run-using-{id}"),
            label,
            reading,
            share(part, whole),
            ladder,
            theme,
        )
        .note(format!("{note} · {}", percent(part, whole)));
        row = row.child(div().flex_1().min_w(px(0.)).child(meter));
    }
    let from = beat.map_or(String::new(), |beat| {
        format!(
            "From the beat at block {}, {} ago.",
            design::grouped(beat),
            blocks(height.saturating_sub(beat))
        )
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(row)
            .child(design::row_caption(from, ladder, theme)),
    )
}

fn placed(run: &Run) -> String {
    let mut said = match run.rule.as_str() {
        "took" => "Took · the provider started it and told resources".to_owned(),
        rule => format!("by rule {rule}"),
    };
    if !run.class.is_empty() {
        said.push_str(&format!(" · class {}", run.class));
    }
    if !run.group.is_empty() {
        said.push_str(&format!(" · group {}", run.group));
    }
    said
}

fn runs(card: &Card, ladder: &Ladder, theme: &Theme) -> Div {
    let mut shown = div().flex().flex_col();
    if let Some(pod) = &card.pod {
        shown = shown.child(line("Pod", design::mono(pod.clone()), ladder, theme));
    }
    for container in card
        .containers
        .iter()
        .filter(|container| container.name.as_deref() != Some("out"))
    {
        if let Some(image) = &container.image {
            shown = shown.child(line("Image", wrapped(image.clone()), ladder, theme));
        }
        let command: Vec<String> = container
            .command
            .iter()
            .chain(&container.args)
            .cloned()
            .collect();
        if !command.is_empty() {
            let block = div()
                .p(design::space::SM)
                .bg(theme.surface_raised)
                .border_1()
                .border_color(theme.border)
                .child(wrapped(command.join(" ")));
            shown = shown.child(line("Command", block, ladder, theme));
        }
        if let Some(workdir) = &container.workdir {
            shown = shown.child(line(
                "Workdir",
                design::mono(workdir.clone()),
                ladder,
                theme,
            ));
        }
        if !container.env.is_empty() {
            shown = shown.child(line(
                "Environment",
                format!("{} · names only", container.env.join(", ")),
                ladder,
                theme,
            ));
        }
    }
    for input in &card.inputs {
        let path = input
            .get("path")
            .and_then(|path| path.as_str())
            .unwrap_or_default();
        let from = match (input.get("forge"), input.get("files"), input.get("blob")) {
            (Some(forge), _, _) => format!(
                "forge {} @ {}",
                forge
                    .get("repo")
                    .and_then(|repo| repo.as_str())
                    .unwrap_or_default(),
                forge
                    .get("commit")
                    .and_then(|commit| commit.as_str())
                    .map_or("", |commit| &commit[..commit.len().min(8)])
            ),
            (_, Some(files), _) => format!(
                "files {}",
                files
                    .get("path")
                    .and_then(|path| path.as_str())
                    .unwrap_or_default()
            ),
            (_, _, Some(blob)) => format!("blob {}", blob.as_str().unwrap_or_default()),
            _ => "scratch".to_owned(),
        };
        shown = shown.child(line(
            "Input",
            wrapped(format!("{from} → {path}")),
            ladder,
            theme,
        ));
    }
    shown
}

pub(super) fn panel(
    offer: &Offer,
    run: &Run,
    carded: Option<&Carded>,
    who: String,
    height: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let node = run
        .node
        .as_ref()
        .and_then(|name| offer.nodes.iter().find(|node| &node.name == name));
    let caption = format!(
        "attempt {} · {}{} · placed at block {}",
        run.attempt,
        offer.name,
        run.node
            .as_ref()
            .map_or(String::new(), |node| format!(" · {node}")),
        design::grouped(run.since)
    );
    let mut shown = div().flex().flex_col();
    if !running(run) {
        let tone = run_tone(&run.state);
        let (bg, fg) = match tone {
            Tone::Danger => (theme.danger_soft, theme.danger),
            Tone::Good => (theme.success_soft, theme.success),
            _ => (theme.warning_soft, theme.warning),
        };
        let ended = run.ended.map_or(String::new(), |ended| {
            format!(
                "Ended at block {} · {}",
                design::grouped(ended),
                lasted(run, height)
            )
        });
        shown = shown.child(
            div()
                .id("run-outcome")
                .m(design::space::BLOCK)
                .p(design::space::SM)
                .bg(bg)
                .border_1()
                .border_color(fg)
                .child(
                    div()
                        .text_color(fg)
                        .font_weight(FontWeight::MEDIUM)
                        .child(run_word(run)),
                )
                .child(design::row_caption(ended, ladder, theme)),
        );
    }
    if let Some(using) = using_now(run, node, offer.beat, height, ladder, theme) {
        shown = shown.child(section("Using now", ladder, theme).child(using));
    }
    if let (false, Some(used)) = (running(run), run.used) {
        let [cpu, memory, disk, wall, _] = super::runs::measures(run);
        let units = match used.cache_compiled {
            Some(compiled) => format!("{} built", design::plural(compiled, "unit", "units")),
            None => "no cargo build seen".to_owned(),
        };
        let said = [
            ("Wall", wall),
            ("CPU", cpu),
            ("Peak memory", memory),
            ("Disk", disk),
            ("Cache", units),
        ];
        let mut used = section("Used", ladder, theme);
        for (label, value) in said.into_iter().filter(|(_, value)| !value.is_empty()) {
            used = used.child(line(label, value, ladder, theme));
        }
        shown = shown.child(used);
    }
    let card = match carded {
        Some(Carded::Held(card)) => Some(&**card),
        _ => None,
    };
    let asked = asked_from(carded).unwrap_or_else(|| "no notice".to_owned());
    let who = section("Who asked", ladder, theme)
        .child(line("Requester", who, ladder, theme))
        .child(line("Asked from", design::mono(asked), ladder, theme))
        .child(line("Came through", came_through(offer), ladder, theme))
        .child(line("Placed", placed(run), ladder, theme))
        .child(line(
            "Asked for",
            design::plural(run.units, "slot", "slots"),
            ladder,
            theme,
        ));
    shown = shown.child(who);
    shown = match (card, carded) {
        (Some(card), _) => {
            shown.child(section("What it runs", ladder, theme).child(runs(card, ladder, theme)))
        }
        (None, Some(Carded::Unread(why))) => {
            shown.child(section("What it runs", ladder, theme).child(design::quiet(
                format!("Its card was not read: {why}"),
                theme,
            )))
        }
        (None, Some(Carded::Missing)) => shown.child(
            section("What it runs", ladder, theme)
                .child(design::quiet("Its provider has not described it.", theme)),
        ),
        _ => shown
            .child(section("What it runs", ladder, theme).child(design::quiet("Reading…", theme))),
    };
    let mut time = section("Time", ladder, theme).child(line(
        "Placed",
        format!("block {}", design::grouped(run.since)),
        ladder,
        theme,
    ));
    if let Some(created) = card.and_then(|card| card.created.clone()) {
        time = time.child(line("Pod made", created, ladder, theme));
    }
    if let Some(age) = age(run, carded) {
        time = time.child(line("Age", age, ladder, theme));
    }
    time = time.child(line(
        if running(run) {
            "Running for"
        } else {
            "Ran for"
        },
        blocks(crate::took(run, height)),
        ladder,
        theme,
    ));
    shown.child(time).child(
        design::row_caption(caption, ladder, theme)
            .px(design::space::BLOCK)
            .py(design::space::SM),
    )
}

pub(super) fn header(run: &Run, theme: &Theme) -> Stateful<Div> {
    design::status("run-state", run_word(run), run_tone(&run.state), theme)
}

fn came_through(offer: &Offer) -> String {
    match offer.direct {
        true => "direct".to_owned(),
        false => format!("{}, on egress", offer.reach),
    }
}
