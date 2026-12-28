//! Another member's pane: what the connected node hears of it (how far its vote is from the tip,
//! the path to it, the payload each way), the vote on it, and why its disk and history aren't here.
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::{parts, taking};
use crate::Nodes;
use crate::queries::Node;
use crate::row::Status;
use crate::voting::Act;
use crate::words::{self, bytes};

pub(super) fn render(node: Node, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-peer", move |view, _, cx| {
        drawn(view, &node, &ladder, &theme, cx)
    })
}

fn drawn(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let (tip, peers) = (view.tip(), view.peers());
    let cells = tip.cells(node);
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
        .note(tip.unheard().map_or("no vote seen", words::unheard)),
    };
    let path = design::figure(
        "nodes-peer-path",
        words::PATH,
        (peers.path(&node.key)).unwrap_or_else(|| words::NO_VALUE.to_owned()),
        ladder,
        theme,
    )
    .note("as this node reaches it");
    let counts = peers.payload(&node.key);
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
        .child(head(view, node, ladder, theme, cx))
        .child(design::figures(cells, ladder))
        .child(design::quiet(words::ELSEWHERE, theme).id("nodes-peer-elsewhere"))
        .children(taking::block(view, node, ladder, theme, cx))
        .children(motions(view, node, ladder, theme, cx))
}

pub(super) fn head(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Nodes>,
) -> Div {
    let tip = view.tip();
    let cells = tip.cells(node);
    let this = tip.is_this(node);
    let status = match node.validator {
        true => design::status(
            "nodes-pane-status",
            cells.status.word(),
            parts::tone(&cells.status, tip.answering()),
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
    match (&cells.status, cells.signed) {
        (Status::Quiet { since: Some(since) }, _) => {
            caption.push(format!("last signed {}", design::grouped(*since)))
        }
        (_, Some(signed)) if this => caption.push(format!("signed {}", design::grouped(signed))),
        _ => {}
    }
    caption.extend(view.operator(node));
    let key = abi::hex(&node.key);
    let short = design::short_hex(&key);
    let key = design::value_to_copy("nodes-pane-key", words::NODE_KEY, key, ladder, theme)
        .shown(short)
        .mono()
        .copies(&view.answers, |view: &mut Nodes| &mut view.answers, cx);
    let title = div()
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .child(key);
    let line = design::status_line(
        parts::title("nodes-pane-title", title),
        Some(status.into_any_element()),
        None,
        Some(caption.join(" · ").into()),
        ladder,
        theme,
    );
    let address =
        node.address.as_deref().map(|address| {
            let address =
                design::value_to_copy("nodes-pane-address", "address", address, ladder, theme)
                    .copies(&view.answers, |view: &mut Nodes| &mut view.answers, cx);
            design::fact(words::ADDRESS, address, ladder, theme)
        });
    div().flex().flex_col().child(line).children(address)
}

pub(super) fn motions(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let is_offered = view.voting.votes() & !view.reads_whose_it_is(node);
    if !is_offered {
        return None;
    }
    let is_the_only_one = node.validator && view.validators() == Some(1);
    let acts = match is_the_only_one {
        true => &[][..],
        false => Act::on(node),
    };
    let stays = design::quiet(words::ONLY_VALIDATOR, theme).id("nodes-only-validator");
    let presses = acts.iter().map(|act| {
        let asked = act.asked(node);
        let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
            view.press_asked(vec![asked.clone()], cx);
            view.keys_to_the_question(act.id(), window);
        });
        design::button(act.id(), act.label(), ladder, theme, press)
            .kind(Kind::Outline)
            .small()
            .enabled(view.voting.pressable())
    });
    let refused = view.voting.motions.failed().map(|refusal| {
        let why = format!("The votes can’t be read: {}", design::sentence(refusal));
        let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.read_motions(cx));
        design::refused("nodes-votes", why, ladder, theme, retry)
    });
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::XS)
            .pt(design::space::XS)
            .children(is_the_only_one.then_some(stays))
            .children(presses)
            .children(refused),
    )
}
