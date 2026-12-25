//! How Nodes reads on screen, in Compute's form: on a desktop the network and its members beside
//! the one picked; on a phone the list, and the one picked as its own page with Back. The list and each
//! block of a pane is a part, drawn again only when what it reads moves.
use valset_contract::Motion;
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

use crate::row::Status;
use crate::{Nodes, Pick, Screen, motions, words};

mod list;
mod network;
mod node;
mod parts;
mod peer;
mod processing;
mod pulse;
mod storages;

pub(crate) fn render(view: &Nodes, touch: bool, cx: &mut Context<Nodes>) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::ladder(touch);
    let pages = view.pages();
    let page = match (touch, pages.top().clone()) {
        (true, Screen::Picked(pick)) => {
            let close = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.back(cx));
            design::page(
                "nodes-picked",
                title(view, &pick),
                Nav::back(1, close),
                ladder,
                &theme,
            )
            .caption(subtitle(view, &pick))
            .child(scroller("nodes-pane").child(pane(view, &pick, ladder, &theme, cx)))
            .into_any_element()
        }
        (true, Screen::Storage(page)) => {
            let close = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.back(cx));
            let title = storages::title(view, &page);
            let pane = pane(view, &Pick::Network, ladder, &theme, cx);
            design::page(
                "nodes-storage-page",
                title,
                Nav::back(2, close),
                ladder,
                &theme,
            )
            .child(scroller("nodes-pane").child(pane))
            .into_any_element()
        }
        (true, Screen::Nodes) => root(view, ladder, &theme, cx)
            .child(list::render(ladder, &theme, cx))
            .into_any_element(),
        (false, _) => root(view, ladder, &theme, cx)
            .child(desktop(view, ladder, &theme, cx))
            .into_any_element(),
    };
    let back = (touch && (pages.depth() > 0 || !view.voting.confirming.is_empty()))
        .then(|| cx.listener(|view: &mut Nodes, _: &BackEvent, _, cx| view.back(cx)));
    div()
        .id("nodes")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .when_some(back, |root, back| root.on_back(back))
        .children(motions::confirm(view, cx, &theme, ladder))
        .children(
            outcome_here(view)
                .then(|| motions::outcome(view, cx, &theme, ladder))
                .flatten(),
        )
        .child(page)
}

fn outcome_here(view: &Nodes) -> bool {
    let refused = matches!(view.voting.outcome, Some(Err(_)));
    let pressed_here = view.voting.pressed_on == view.open();
    refused || pressed_here
}

fn root(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> design::Page {
    design::page("nodes-page", words::NODES, Nav::Child, ladder, theme)
        .caption(state(view))
        .when_some(door(view, ladder, theme, cx), |page, door| {
            page.trailing(door)
        })
}

fn state(view: &Nodes) -> String {
    let tip = view.tip();
    let Some(nodes) = view.nodes.ready() else {
        return tip.status.ready().map_or(String::new(), |status| {
            format!("block {}", design::grouped(status.height))
        });
    };
    let validators: Vec<_> = nodes.iter().filter(|node| node.validator).collect();
    let synced = validators
        .iter()
        .filter(|node| tip.cells(node).status == Status::InSync)
        .count() as u64;
    let residents = (nodes.len() - validators.len()) as u64;
    let mut parts = Vec::new();
    if tip.heard().is_some() {
        parts.push(format!(
            "{} of {} validators in sync",
            design::grouped(synced),
            design::grouped(validators.len() as u64)
        ));
    } else {
        parts.push(design::plural(
            validators.len() as u64,
            "validator",
            "validators",
        ));
    }
    parts.push(design::plural(residents, "resident", "residents"));
    if let Some(status) = tip.status.ready() {
        parts.push(format!("block {}", design::grouped(status.height)));
    }
    parts.join(" · ")
}

fn door(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Stateful<Div>> {
    if !view.voting.votes() {
        return None;
    }
    let button = |open: bool, cx: &mut Context<Nodes>| {
        let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
            view.press(Motion::Door { open }, cx)
        });
        let id = if open {
            "nodes-door-open"
        } else {
            "nodes-door-close"
        };
        design::button(id, words::door(open).label, ladder, theme, press)
            .kind(design::Kind::Outline)
            .small()
            .enabled(view.voting.pressable())
    };
    Some(
        div()
            .id("nodes-door")
            .flex()
            .gap(design::space::XS)
            .child(button(true, cx))
            .child(button(false, cx)),
    )
}

fn desktop(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let left = list::render(ladder, theme, cx);
    let right = scroller("nodes-pane")
        .flex_1()
        .min_w(px(0.))
        .child(pane(view, &view.pick, ladder, theme, cx));
    div().flex().flex_1().min_h(px(0.)).child(left).child(right)
}

fn scroller(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
}

fn pane(
    view: &Nodes,
    pick: &Pick,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let member = match pick {
        Pick::Network => return network::render(view, ladder, theme, cx).into_any_element(),
        Pick::Member(key) => view
            .nodes
            .ready()
            .and_then(|nodes| nodes.iter().find(|node| node.key == *key))
            .cloned(),
    };
    match member {
        Some(member) if view.tip().is_this(&member) => {
            node::render(member, ladder, theme, cx).into_any_element()
        }
        Some(member) => peer::render(member, ladder, theme, cx).into_any_element(),
        None => design::section(theme)
            .id("nodes-gone")
            .child(design::quiet(words::NOT_A_MEMBER, theme))
            .into_any_element(),
    }
}

fn title(view: &Nodes, pick: &Pick) -> String {
    match pick {
        Pick::Network => view
            .tip()
            .status
            .ready()
            .map_or(words::NETWORK.to_owned(), |status| status.chain_id.clone()),
        Pick::Member(key) => design::short_hex(&abi::hex(key)),
    }
}

fn subtitle(view: &Nodes, pick: &Pick) -> String {
    match pick {
        Pick::Network => words::NETWORK.to_owned(),
        Pick::Member(key) => {
            let node = view
                .nodes
                .ready()
                .and_then(|nodes| nodes.iter().find(|node| node.key == *key));
            match node {
                Some(node) if view.tip().is_this(node) => words::THIS_NODE.to_owned(),
                Some(node) if node.validator => words::VALIDATOR.to_owned(),
                Some(_) => words::RESIDENT.to_owned(),
                None => words::NOT_A_MEMBER.to_owned(),
            }
        }
    }
}
