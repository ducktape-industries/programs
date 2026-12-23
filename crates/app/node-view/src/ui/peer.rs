//! Another member's pane: what the connected node hears of it (how far its vote is from the tip,
//! the path to it, the payload each way), the vote on it, and why its disk and history aren't here.
use view::design::{Kind, Ladder};
use view::methods::traffic::{PeerObservation, PeerPath};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts;
use crate::queries::Node;
use crate::row::Status;
use crate::words::{self, bytes};
use crate::{Nodes, voting};

pub(super) fn render(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let cells = view.cells(node);
    let signed = match (node.validator, cells.signed) {
        (false, _) => design::figure(
            "nodes-peer-signed",
            words::SIGNED,
            words::DOESNT_PROPOSE,
            ladder,
            theme,
        ),
        (true, Some(signed)) => design::figure(
            "nodes-peer-signed",
            words::SIGNED,
            design::grouped(signed),
            ladder,
            theme,
        )
        .note(match cells.behind {
            Some(0) => "at the tip".to_owned(),
            Some(behind) => format!(
                "{} under the tip",
                design::plural(behind, "block", "blocks")
            ),
            None => String::new(),
        }),
        (true, None) => design::figure(
            "nodes-peer-signed",
            words::SIGNED,
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(view.unheard().map_or("no vote seen", words::unheard)),
    };
    let path = design::figure(
        "nodes-peer-path",
        words::PATH,
        path(view, &node.key).unwrap_or_else(|| words::NO_VALUE.to_owned()),
        ladder,
        theme,
    )
    .note("as this node reaches it");
    let counts = payload(view, &node.key);
    let side = |id: &'static str, label: &'static str, value: Option<u64>| {
        design::figure(
            id,
            label,
            value.map_or(words::NO_VALUE.to_owned(), bytes),
            ladder,
            theme,
        )
        .note("payload, across its lanes, since this node started")
        .into_any_element()
    };
    let cells = vec![
        signed.into_any_element(),
        path.into_any_element(),
        side("nodes-peer-out", words::OUT, counts.map(|(out, _)| out)),
        side("nodes-peer-in", words::IN, counts.map(|(_, into)| into)),
    ];
    design::section(theme)
        .id("nodes-peer")
        .child(head(view, node, ladder, theme))
        .child(design::figures(cells, ladder))
        .child(design::quiet(words::ELSEWHERE, theme).id("nodes-peer-elsewhere"))
        .children(motions(view, node, ladder, theme, cx))
}

pub(super) fn head(view: &Nodes, node: &Node, ladder: &Ladder, theme: &Theme) -> Div {
    let cells = view.cells(node);
    let this = view.is_this(node);
    let status = match node.validator {
        true => design::status(
            "nodes-pane-status",
            cells.status.word(),
            parts::tone(&cells.status, view.answering()),
            theme,
        ),
        false => design::status(
            "nodes-pane-status",
            words::DOESNT_PROPOSE,
            design::Tone::Quiet,
            theme,
        ),
    };
    let mut caption = Vec::new();
    caption.push(match (this, node.validator) {
        (true, _) => words::THIS_NODE.to_owned(),
        (false, true) => words::VALIDATOR.to_lowercase(),
        (false, false) => words::RESIDENT.to_lowercase(),
    });
    caption.push(node.shown_address().to_owned());
    match (&cells.status, cells.signed) {
        (Status::Quiet { since: Some(since) }, _) => {
            caption.push(format!("last signed {}", design::grouped(*since)))
        }
        (_, Some(signed)) if this => caption.push(format!("signed {}", design::grouped(signed))),
        _ => {}
    }
    if let Some(operator) = &node.operator {
        caption.push(operator.clone());
    }
    design::status_line(
        design::row_title(design::short_hex(&abi::hex(&node.key)), ladder, theme)
            .font_family(design::fonts::FAMILY_MONO),
        Some(status.into_any_element()),
        None,
        Some(caption.join(" · ").into()),
        ladder,
        theme,
    )
}

pub(super) fn motions(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    if !view.voting.votes() {
        return None;
    }
    let presses = voting::motions_on(node)
        .into_iter()
        .map(|(name, label, motion)| {
            let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
                view.press(vec![motion.clone()], cx)
            });
            design::button(format!("nodes-{name}"), label, ladder, theme, press)
                .kind(Kind::Outline)
                .small()
                .enabled(view.voting.pressable())
        });
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(design::space::XS)
            .pt(design::space::XS)
            .children(presses),
    )
}

pub(crate) fn path(view: &Nodes, key: &[u8]) -> Option<String> {
    let page = view.traffic.page.ready()?;
    let row = page.peers.rows.iter().find(|row| row.status.key == key)?;
    Some(path_words(row))
}

pub(super) fn path_words(row: &PeerObservation) -> String {
    match (&row.paths, row.local) {
        (_, true) => words::THIS_NODE.to_owned(),
        (None, false) => "unknown".to_owned(),
        (Some(paths), false) if paths.is_empty() => "not connected".to_owned(),
        (Some(paths), false) => paths
            .iter()
            .map(|path| match path {
                PeerPath::Direct => "direct",
                PeerPath::Relayed => "relayed",
            })
            .collect::<Vec<_>>()
            .join(" and "),
    }
}

pub(super) fn payload(view: &Nodes, key: &[u8]) -> Option<(u64, u64)> {
    let page = view.traffic.page.ready()?;
    let every_lane_read = page.halo.next.is_none() && view.traffic.ask.halo_after.is_none();
    if !every_lane_read {
        return None;
    }
    let rows = page.halo.rows.iter().filter(|row| row.key.peer == key);
    Some(rows.fold((0, 0), |(out, into), row| {
        (
            out + row.counts.bytes_sent,
            into + row.counts.bytes_received,
        )
    }))
}
