//! Another member's pane: what the connected node hears of it (how far its vote is from the tip,
//! the path to it, the payload each way), the vote on it, and why its disk and history aren't here.
use view::design::{Button, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::{parts, seat, taking};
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
            say!(signed),
            say!(doesnt_propose),
            ladder,
            theme,
        ),
        (true, Some(signed)) => design::figure(
            "nodes-peer-signed",
            say!(signed),
            design::grouped(signed),
            ladder,
            theme,
        )
        .note(match cells.behind {
            Some(0) => say!(at_tip).to_owned(),
            Some(behind) => say!(blocks_under_tip, behind),
            None => String::new(),
        }),
        (true, None) => design::figure(
            "nodes-peer-signed",
            say!(signed),
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(tip.unheard().map_or(say!(no_vote_seen), words::unheard)),
    };
    let path = design::figure(
        "nodes-peer-path",
        say!(path),
        (peers.path(&node.key)).unwrap_or_else(|| words::NO_VALUE.to_owned()),
        ladder,
        theme,
    )
    .note(say!(as_this_node_reaches_it));
    let counts = peers.payload(&node.key);
    let side = |id: &'static str, label: &'static str, value: Option<u64>| {
        design::figure(
            id,
            label,
            value.map_or(words::NO_VALUE.to_owned(), bytes),
            ladder,
            theme,
        )
        .note(say!(payload_across_its_lanes_since))
        .into_any_element()
    };
    let cells = vec![
        signed.into_any_element(),
        path.into_any_element(),
        side("nodes-peer-out", say!(out), counts.map(|(out, _)| out)),
        side("nodes-peer-in", say!(in_), counts.map(|(_, into)| into)),
    ];
    design::section(theme)
        .id("nodes-peer")
        .child(head(view, node, ladder, theme, cx))
        .child(design::figures(cells, ladder))
        .child(design::quiet(say!(node_reports_its_disk_and), theme).id("nodes-peer-elsewhere"))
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
    let this = tip.is_this(&node.key);
    let status = match node.validator {
        true => design::status(
            "nodes-pane-status",
            cells.status.word(),
            parts::tone(&cells.status, tip.answering()),
            theme,
        ),
        false => design::status(
            "nodes-pane-status",
            say!(doesnt_propose),
            design::Tone::Quiet,
            theme,
        ),
    };
    let mut caption = Vec::new();
    caption.push(match (this, node.validator) {
        (true, _) => say!(this_node_in_text).to_owned(),
        (false, true) => say!(validator_in_text).to_owned(),
        (false, false) => say!(resident_in_text).to_owned(),
    });
    match (&cells.status, cells.signed) {
        (Status::Quiet { since: Some(since) }, _) => {
            caption.push(say!(last_signed_since, since = *since))
        }
        (_, Some(signed)) if this => caption.push(say!(signed_signed, signed)),
        _ => {}
    }
    match view.is_outside(node) {
        true => caption.push(say!(not_a_member).to_owned()),
        false => caption.extend(view.operator(node)),
    }
    let key = abi::hex(&node.key);
    let short = design::short_hex(&key);
    let key = design::value_to_copy("nodes-pane-key", say!(node_key), key, ladder, theme)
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
            design::fact(say!(address), address, ladder, theme)
        });
    div().flex().flex_col().child(line).children(address)
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn press(
    act: Act,
    label: &'static str,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Nodes>,
) -> Button<Click> {
    let asked = act.asked(node);
    let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.press_asked(vec![asked.clone()], cx);
        view.keys_to_the_question(act.id(), window);
    });
    let press: Click = Box::new(press);
    design::button(act.id(), label, ladder, theme, press).small()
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
    if let Some(motion) = view.voting.waits_for(node) {
        return Some(seat::waits(view, motion, ladder, theme, cx));
    }
    if let Some(stands) = view.voting.needs_no_vote(node) {
        return Some(seat::needs_no_vote(view, node, stands, ladder, theme, cx));
    }
    if view.voting.is_still_weighed(node) {
        return None;
    }
    let seating = view.voting.seating(node);
    let is_refused = seating.is_some_and(|seating| seating.refused.is_some());
    let is_the_only_one = node.validator && view.validators() == Some(1);
    let stays = is_the_only_one
        .then(|| design::quiet(say!(this_is_only_validator_so), theme).id("nodes-only-validator"));
    let acts = match is_the_only_one {
        true => &[][..],
        false => Act::on(node),
    };
    let presses = acts.iter().map(|act| {
        press(*act, act.label(), node, ladder, theme, cx)
            .enabled(view.voting.pressable() && !is_refused)
    });
    let refused = view.voting.motions.failed().map(|refusal| {
        let why = say!(
            votes_cant_be_read_refusal,
            refusal = design::sentence(refusal)
        );
        let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.read_motions(cx));
        design::refused("nodes-votes", why, ladder, theme, retry)
    });
    let presses = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .children(presses)
        .children(refused);
    let block = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .children(stays)
        .children(seating.and_then(|seating| seat::says(seating, theme)))
        .child(presses);
    Some(block)
}
