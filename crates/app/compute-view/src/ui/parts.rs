//! The pieces every layout shares: how a state, a use and a time read, and a provider's row.
use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Carded, Node, Offer, Run, running};

pub(super) const HIGH: f32 = 0.85;
pub(super) const FULL: f32 = 0.95;

pub(super) fn said(state: &str) -> String {
    let mut letters = state.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

pub(super) fn offer_tone(state: &str) -> Tone {
    match state {
        "ready" => Tone::Good,
        "missed" | "lapsed" => Tone::Warning,
        _ => Tone::Quiet,
    }
}

pub(super) fn run_tone(state: &str) -> Tone {
    match state {
        "claimed" | "passed" => Tone::Good,
        "stopping" | "lost" => Tone::Warning,
        "failed" | "errored" | "declined" | "missed" => Tone::Danger,
        _ => Tone::Quiet,
    }
}

pub(super) fn run_word(run: &Run) -> String {
    match run.state.as_str() {
        "claimed" | "assigned" => "Running".to_owned(),
        state => said(state),
    }
}

pub(super) fn blocks(count: u64) -> String {
    design::plural(count, "block", "blocks")
}

pub(super) fn cores(millis: u64) -> String {
    format!("{:.1}", millis as f64 / 1000.)
}

pub(super) fn gib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1u64 << 30) as f64)
}

pub(super) fn share(used: u64, total: u64) -> f32 {
    match total {
        0 => 0.,
        total => used as f32 / total as f32,
    }
}

pub(super) fn percent(used: u64, total: u64) -> String {
    format!("{:.0}%", share(used, total) * 100.)
}

pub(super) fn level(share: f32) -> Option<&'static str> {
    match share {
        share if share >= FULL => Some("Full"),
        share if share >= HIGH => Some("High"),
        _ => None,
    }
}

pub(super) fn age(run: &Run, carded: Option<&Carded>) -> Option<String> {
    let created = match carded {
        Some(Carded::Held(card)) => card.created.as_deref().and_then(crate::created_ms),
        _ => None,
    };
    crate::age_ms(run, created).map(crate::elapsed)
}

pub(super) fn lasted(run: &Run, height: u64) -> String {
    let took = crate::took(run, height);
    match running(run) {
        true => format!("running for {}", blocks(took)),
        false => format!("took {}", blocks(took)),
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Use {
    pub cpu_used_m: u64,
    pub cpu_m: u64,
    pub memory_used: u64,
    pub memory: u64,
    pub disk_used: u64,
    pub disk: u64,
}

pub(super) fn use_of<'a>(nodes: impl IntoIterator<Item = &'a Node>) -> Use {
    nodes.into_iter().fold(Use::default(), |sum, node| Use {
        cpu_used_m: sum.cpu_used_m + node.cpu_used_m,
        cpu_m: sum.cpu_m + node.cpu_m,
        memory_used: sum.memory_used + node.memory_used,
        memory: sum.memory + node.memory,
        disk_used: sum.disk_used + node.disk_used,
        disk: sum.disk + node.disk,
    })
}

pub(super) fn measures(used: &Use) -> [(&'static str, &'static str, u64, u64, String, String); 3] {
    [
        (
            "cpu",
            "CPU",
            used.cpu_used_m,
            used.cpu_m,
            cores(used.cpu_used_m),
            format!("of {} cores", cores(used.cpu_m)),
        ),
        (
            "memory",
            "Memory",
            used.memory_used,
            used.memory,
            gib(used.memory_used),
            format!("of {} GiB", gib(used.memory)),
        ),
        (
            "storage",
            "Storage",
            used.disk_used,
            used.disk,
            gib(used.disk_used),
            format!("of {} GiB", gib(used.disk)),
        ),
    ]
}

pub(super) fn load_meters(key: &str, used: &Use, ladder: &Ladder, theme: &Theme) -> Div {
    let mut column = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::XS);
    for (id, label, part, whole, _, _) in measures(used) {
        let reading = match level(share(part, whole)) {
            Some(word) => format!("{} · {word}", percent(part, whole)),
            None => percent(part, whole),
        };
        column = column.child(design::meter(
            format!("{key}-{id}"),
            label,
            reading,
            share(part, whole),
            ladder,
            theme,
        ));
    }
    column
}

pub(super) fn provider_row(
    offer: &Offer,
    picked: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let key = format!("offer-{}-{}", offer.provider, offer.name);
    let caption = format!(
        "account {} · {} · {} · {} running",
        offer.provider,
        offer.reach,
        design::plural(offer.nodes.len() as u64, "node", "nodes"),
        design::grouped(offer.running)
    );
    let row = design::row(key.clone(), ladder, theme)
        .flex_none()
        .items_start()
        .min_h(ladder.row_tall);
    let row = match picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .child(design::row_title(offer.name.clone(), ladder, theme))
        .child(design::status(
            format!("{key}-state"),
            said(&offer.state),
            offer_tone(&offer.state),
            theme,
        ));
    let mut words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(caption, ladder, theme));
    words = match offer.nodes.is_empty() {
        true => words.child(design::row_caption(
            "No load readings: its beat sends none yet.",
            ladder,
            theme,
        )),
        false => words.child(load_meters(&key, &use_of(&offer.nodes), ladder, theme)),
    };
    row.child(design::lead(
        design::icon("server", ladder.icon_row).text_color(theme.muted),
    ))
    .child(words)
}
