//! How Nodes reads on screen, in Compute's form: the network and its members beside the one picked;
//! on a phone, and where the two do not fit, the list, and the one picked as its own page with Back.
//! The list and each block of a pane is a part, drawn again only when what it reads moves.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

use crate::row::Status;
use crate::{Nodes, Pick, Screen, motions, words};

mod computers;
mod lending;
mod list;
mod network;
mod node;
mod parts;
mod peer;
mod processing;
mod pulse;
mod storages;
mod taking;

pub(crate) fn render(
    view: &Nodes,
    ladder: &Ladder,
    cx: &mut Context<Nodes>,
) -> impl IntoElement + use<> {
    let theme = *cx.global::<Theme>();
    let one_page = design::one_page(list::WIDTH, cx);
    let pages = view.pages();
    let outcome = outcome_here(view).then(|| motions::outcome(view, cx, &theme, ladder));
    let said = [motions::sending(view, &theme), outcome.flatten()];
    let said = said.into_iter().flatten();
    let page = match (one_page, pages.top().clone()) {
        (true, Screen::Picked(pick) | Screen::Asked(pick)) => {
            let row = list::row_key(view, &pick);
            let id = match pages.top() {
                Screen::Asked(_) => "nodes-asked",
                _ => "nodes-picked",
            };
            let close = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
                view.back(cx);
                let is_the_list = !(view.opened | window.touch());
                if is_the_list {
                    window.focus(row.clone());
                }
            });
            design::page(
                id,
                title(view, &pick),
                Nav::back(pages.depth(), close),
                ladder,
                &theme,
            )
            .caption(subtitle(view, &pick))
            .children(said)
            .child(scroller("nodes-pane").child(pane(view, &pick, ladder, &theme, cx)))
            .into_any_element()
        }
        (true, Screen::Storage(page)) => {
            let close = cx.listener(|view: &mut Nodes, _: &ClickEvent, window, cx| {
                let left = view.storages.page.clone();
                view.back(cx);
                storages::keys_follow(view, &left, window);
            });
            let title = storages::title(view, &page);
            let pane = pane(view, &Pick::Network, ladder, &theme, cx);
            design::page(
                "nodes-storage-page",
                title,
                Nav::back(2, close),
                ladder,
                &theme,
            )
            .children(said)
            .child(scroller("nodes-pane").child(pane))
            .into_any_element()
        }
        (true, Screen::Here) => {
            let close = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.back(cx));
            let page = design::page(
                "nodes-here",
                words::HERE,
                Nav::back(1, close),
                ladder,
                &theme,
            );
            let page = match view.tip().status.failed().is_some() {
                true => page,
                false => page.still_read(),
            };
            page.child(list::status_to_come(view, ladder, &theme, cx))
                .into_any_element()
        }
        (true, Screen::Nodes) => root(view, ladder, &theme)
            .children(said)
            .child(list::render(ladder, &theme, cx))
            .into_any_element(),
        (false, _) => root(view, ladder, &theme)
            .children(said)
            .child(desktop(view, ladder, &theme, cx))
            .into_any_element(),
    };
    let back = (one_page && (pages.depth() > 0 || !view.voting.confirming.is_empty()))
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
        .relative()
        .child(view.storages.results.told(cx))
        .children(motions::confirm(view, cx, &theme, ladder))
        .child(page)
}

fn outcome_here(view: &Nodes) -> bool {
    let refused = matches!(view.voting.outcome, Some(Err(_)));
    let pressed_here = view.voting.pressed_on == view.open();
    refused || pressed_here
}

fn root(view: &Nodes, ladder: &Ladder, theme: &Theme) -> design::Page {
    design::page("nodes-page", words::NODES, Nav::Child, ladder, theme).caption(state(view))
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
    let one_page = design::one_page(list::WIDTH, cx);
    let key = match pick {
        Pick::Network => return network::render(view, ladder, theme, cx).into_any_element(),
        Pick::Adding => {
            return computers::adding(view, one_page, ladder, theme, cx).into_any_element();
        }
        Pick::Computer(key) => {
            return computers::computer(view, key, one_page, ladder, theme, cx).into_any_element();
        }
        Pick::Member(key) => key,
    };
    if view.reads_the_members() {
        let id = "nodes-pane-loading";
        let pane = design::coming(id, words::READING_MEMBERS, ladder, theme);
        let pane = pane.head(design::Lead::Icon).facts(4);
        return pane
            .rows(design::Lead::Nothing, design::placeholder::ROWS)
            .build()
            .into_any_element();
    }
    let members = view.nodes.ready();
    let member = members
        .and_then(|nodes| nodes.iter().find(|node| node.key == *key))
        .cloned();
    match member {
        Some(member) if view.tip().is_this(&member) => {
            node::render(view, member, ladder, theme, cx).into_any_element()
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
        Pick::Adding => computers::adding_title(view).to_owned(),
        Pick::Computer(key) => match view.owned() {
            Some(read) => read.name(key),
            None => design::short_hex(&abi::hex(key)),
        },
        Pick::Member(key) => design::short_hex(&abi::hex(key)),
    }
}

fn subtitle(view: &Nodes, pick: &Pick) -> String {
    match pick {
        Pick::Network => words::NETWORK.to_owned(),
        Pick::Adding => String::new(),
        Pick::Computer(key) => match view.owned().and_then(|read| read.computers.asks(key)) {
            Some(_) => words::ASKS_TO_BE_YOURS.to_owned(),
            None => words::YOUR_COMPUTER.to_owned(),
        },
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
