//! Nodes desktop health, network members and voting.
use abi::hex;
use view::FontWeight;
use view::prelude::*;

use crate::words::{self, EpochPlace};
use crate::{Nodes, motions, table};
use valset::Motion;
use view::design::{Ladder, Tone};

mod health;
pub(crate) mod phone;
mod processing;
mod storage;
mod traffic;

pub(crate) fn render(view: &Nodes, cx: &mut Context<Nodes>) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    div()
        .id("nodes")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .child(head(view, cx, &theme, ladder))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap_3()
                .px(px(table::INSET))
                .pb(px(table::INSET))
                .child(numbers(view, cx, &theme, ladder))
                .children(motions::confirm(view, cx, &theme, ladder))
                .children(motions::outcome(view, cx, &theme, ladder))
                .child(
                    div()
                        .id("nodes-scroll")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_scroll()
                        .child(health::render(view, cx, &theme, ladder))
                        .child(body(view, cx, &theme, ladder))
                        .children(motions::sections(view, cx, &theme, ladder)),
                ),
        )
}

fn head(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let status = view.status.ready();
    let title = status.map_or(words::NODES.into(), |status| status.chain_id.clone());
    let door = view.voting.votes().then(|| {
        let press = |open: bool| {
            cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
                view.press(Motion::Door { open }, cx)
            })
        };
        div()
            .id("nodes-door")
            .flex()
            .gap_1()
            .child(
                design::button(
                    "nodes-door-open",
                    words::door(true).label,
                    ladder,
                    theme,
                    press(true),
                )
                .kind(design::Kind::Outline)
                .enabled(view.voting.pressable()),
            )
            .child(
                design::button(
                    "nodes-door-close",
                    words::door(false).label,
                    ladder,
                    theme,
                    press(false),
                )
                .kind(design::Kind::Outline)
                .enabled(view.voting.pressable()),
            )
    });
    design::page_header("nodes", title, ladder, theme)
        .when_some(status, |header, status| {
            header.state(pulse(view.answering(), status, theme))
        })
        .when_some(door, |header, door| header.action(door))
}

fn pulse(answering: bool, status: &NodeStatus, theme: &Theme) -> impl IntoElement {
    let tone = match answering {
        true => Tone::Good,
        false => Tone::Danger,
    };
    div()
        .id("nodes-pulse")
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(design::status(
            "nodes-pulse-word",
            words::pulse(answering),
            tone,
            theme,
        ))
        .child(format!("· {}", words::THIS_NODE))
        .child(design::mono(design::short_hex(&hex(&status.identity))))
}

fn numbers(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let status = match &view.status {
        Loadable::Ready(status) | Loadable::Reloading(status, _) => status,
        Loadable::Failed(refusal) => {
            let retry =
                cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.retry_status(cx));
            return design::refused(
                "nodes-status",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return design::quiet(words::READING_STATUS, theme)
                .id("nodes-status-loading")
                .into_any_element();
        }
    };
    let last = view.last_block.map(|time| {
        design::figure(
            "nodes-status-last-block",
            "Last block",
            design::clock(time),
            ladder,
            theme,
        )
    });
    let block_time = format!("{:.1} s", status.block_time_ms as f64 / 1000.);
    let epoch = EpochPlace::of(status).map(|epoch| {
        design::figure(
            "nodes-status-epoch",
            format!("Epoch {}", design::grouped(epoch.epoch)),
            format!("{} / {}", epoch.into, epoch.length),
            ladder,
            theme,
        )
        .note(epoch.next())
    });
    div()
        .id("nodes-status")
        .flex()
        .flex_wrap()
        .gap_x(design::space::XL)
        .gap_y(design::space::SM)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(design::figure(
            "nodes-status-height",
            words::HEIGHT,
            design::grouped(status.height),
            ladder,
            theme,
        ))
        .children(last)
        .child(design::figure(
            "nodes-status-block-time",
            words::BLOCK_TIME,
            block_time,
            ladder,
            theme,
        ))
        .children(epoch)
        .into_any_element()
}

fn body(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    match &*view.nodes {
        Loadable::Idle | Loadable::Loading(_) => design::quiet(words::READING_MEMBERS, theme)
            .id("nodes-loading")
            .into_any_element(),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.read(cx));
            design::refused("nodes", design::sentence(refusal), ladder, theme, retry)
                .into_any_element()
        }
        Loadable::Ready(nodes) | Loadable::Reloading(nodes, _) if nodes.is_empty() => {
            design::empty_state(
                "nodes-empty",
                "server",
                words::NO_MEMBERS,
                words::NO_MEMBERS_WHY,
                ladder,
                theme,
            )
            .into_any_element()
        }
        Loadable::Ready(_) | Loadable::Reloading(_, _) if view.status.ready().is_none() => {
            div().into_any_element()
        }
        Loadable::Ready(nodes) | Loadable::Reloading(nodes, _) => {
            table::table(view, nodes, cx, theme, ladder).into_any_element()
        }
    }
}

pub(crate) fn section(id: &'static str, label: String, theme: &Theme) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .h(design::size::CONTROL)
        .flex()
        .items_end()
        .pb_1()
        .px_2()
        .border_b_1()
        .border_color(theme.border)
        .text_size(design::text::SECONDARY)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted)
        .child(label)
}
