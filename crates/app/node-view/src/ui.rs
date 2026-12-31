//! How Nodes reads on screen, in Compute's form: the network and its members beside the one picked;
//! on a phone, and where the two do not fit, the list, and the one picked as its own page with Back.
//! The list and each block of a pane is a part, drawn again only when what it reads moves.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

use crate::computers::short;
use crate::queries::Node;
use crate::row::Status;
use crate::{Nodes, Pick, Screen, motions};

mod computers;
mod limits;
mod list;
mod logs;
mod meet;
mod network;
mod node;
mod others;
mod parts;
mod peer;
mod picking;
mod processing;
mod pulse;
mod review;
mod running;
mod seat;
mod taking;
mod together;

pub(crate) use list::WIDTH as LIST;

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
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, &theme, cx);
    let page = match (one_page, pages.top().clone()) {
        (true, Screen::Picked(pick) | Screen::Asked(pick)) => {
            let row = list::row_key(view, &pick);
            let id = match pages.top() {
                Screen::Asked(_) => "nodes-asked",
                _ => "nodes-picked",
            };
            let nav = over_the_list(view, pages.depth(), row, cx);
            design::page(id, title(view, &pick), nav, ladder, &theme)
                .when_some(subtitle(view, &pick), design::Page::caption)
                .children(said)
                .child(scroller(&pick).child(pane(view, &pick, ladder, &theme, cx)))
                .into_any_element()
        }
        (true, Screen::Here) => {
            let row = list::row_key(view, &Pick::Network);
            let nav = over_the_list(view, 1, row, cx);
            let page = design::page("nodes-here", say!(this_node), nav, ladder, &theme);
            let page = match view.tip().status.failed().is_some() {
                true => page,
                false => page.still_read(),
            };
            page.child(list::status_to_come(view, ladder, &theme, cx))
                .into_any_element()
        }
        (true, Screen::Nodes) => root(view, ladder, &theme)
            .over_content(nowhere)
            .children(said)
            .child(list::render(ladder, &theme, cx))
            .into_any_element(),
        (false, _) => root(view, ladder, &theme)
            .over_content(nowhere)
            .children(said)
            .child(desktop(view, ladder, &theme, cx))
            .into_any_element(),
    };
    let back = (one_page && view.pops())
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
        .child(view.setting.results.told(cx))
        .children(motions::confirm(view, cx, &theme, ladder))
        .child(page)
}

/// Back of a page over the list, and beside it the way to that list where Back leads past it. The keys go
/// to `row`, the page's own, once the list stands.
fn over_the_list(view: &Nodes, depth: usize, row: String, cx: &mut Context<Nodes>) -> Nav {
    let gives_it_the_keys = move |view: &Nodes, window: &mut Window| {
        let is_the_list = !(view.opened | window.touch());
        if is_the_list {
            window.focus(row.clone());
        }
    };
    let gives_them = gives_it_the_keys.clone();
    let back = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.step_back(cx);
        gives_them(view, window);
    });
    if !view.visits.landed_on(depth) {
        return Nav::back(depth, back);
    }
    let list = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.step_under(cx);
        gives_it_the_keys(view, window);
    });
    Nav::landed(depth, back, say!(nodes), list)
}

fn outcome_here(view: &Nodes) -> bool {
    let refused = matches!(view.voting.outcome, Some(Err(_)));
    let pressed_here = view.voting.pressed_on == view.open();
    refused || pressed_here
}

fn root(view: &Nodes, ladder: &Ladder, theme: &Theme) -> design::Page {
    design::page("nodes-page", say!(nodes), Nav::Child, ladder, theme).caption(state(view))
}

fn state(view: &Nodes) -> String {
    let tip = view.tip();
    let Some(nodes) = view.nodes.ready() else {
        return tip.status.ready().map_or(String::new(), |status| {
            say!(block_height, height = status.height)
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
        parts.push(say!(
            synced_of_validators_validators_in,
            synced,
            validators = validators.len()
        ));
    } else {
        parts.push(say!(count_of_validators, validators = validators.len()));
    }
    parts.push(say!(count_of_residents, residents));
    if let Some(status) = tip.status.ready() {
        parts.push(say!(block_height, height = status.height));
    }
    parts.join(" · ")
}

fn desktop(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let left = list::render(ladder, theme, cx);
    let right = scroller(&view.pick)
        .flex_1()
        .min_w(px(0.))
        .child(pane(view, &view.pick, ladder, theme, cx));
    div().flex().flex_1().min_h(px(0.)).child(left).child(right)
}

fn scroller(pick: &Pick) -> Stateful<Div> {
    let id = match pick {
        Pick::LogAsk(_, ask) => ElementId::Name(format!("nodes-log-request-{ask}").into()),
        _ => ElementId::Name("nodes-pane".into()),
    };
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
        Pick::Meet => return meet::render(view, one_page, ladder, theme, cx).into_any_element(),
        Pick::Running(program) => {
            let page = running::render(view, program, one_page, ladder, theme, cx);
            return page.into_any_element();
        }
        Pick::LogAsk(..) => return review::render(view, ladder, theme, cx),
        Pick::Computer(key) => match view.is_the_readers(key) {
            Some(true) => {
                let own = view.owned().and_then(|read| read.own(key));
                let own = own.as_deref().unwrap_or(key);
                let page = computers::computer(view, own, one_page, ladder, theme, cx);
                return page.into_any_element();
            }
            Some(false) => key,
            None => {
                let page = others::computer(view, key, one_page, ladder, theme, cx);
                return page.into_any_element();
            }
        },
        Pick::Member(key) => key,
    };
    if view.reads_the_members() {
        let id = "nodes-pane-loading";
        let pane = design::coming(id, say!(reading_members), ladder, theme);
        let pane = pane.head(design::Lead::Icon).facts(4);
        return pane
            .rows(design::Lead::Nothing, design::placeholder::ROWS)
            .build()
            .into_any_element();
    }
    let is_another_persons = view.is_the_readers(key) != Some(true);
    let node = view.node_of(key).unwrap_or_else(|| key.clone());
    let member = view.member(&node).cloned();
    if view.tip().is_this(&node) {
        let this = member.unwrap_or_else(|| Node::outside(node));
        let runs_for = is_another_persons.then_some(key.as_slice());
        return node::render(view, this, runs_for, ladder, theme, cx).into_any_element();
    }
    if let Some(refusal) = view.nodes.failed() {
        let unread = list::members_unread("nodes-pane-unread", refusal, ladder, theme, cx);
        return unread.into_any_element();
    }
    match member {
        Some(member) => {
            let member = peer::render(member, ladder, theme, cx);
            let runs = is_another_persons.then(|| others::runs(view, key, ladder, theme, cx));
            let page = div().flex().flex_col();
            page.child(member).children(runs).into_any_element()
        }
        None => others::computer(view, key, one_page, ladder, theme, cx).into_any_element(),
    }
}

fn title(view: &Nodes, pick: &Pick) -> String {
    match pick {
        Pick::Network => view
            .tip()
            .status
            .ready()
            .map_or(say!(network).to_owned(), |status| status.chain_id.clone()),
        Pick::Adding => computers::adding_title(view).to_owned(),
        Pick::Meet => meet::title().to_owned(),
        Pick::Running(program) => running::title(view, program),
        Pick::Member(key) => short(key),
        Pick::LogAsk(..) => say!(log_request).to_owned(),
        Pick::Computer(key) => {
            let own = view
                .owned()
                .and_then(|read| Some(read.name(&read.own(key)?)));
            let node = own.or_else(|| Some(short(&view.node_of(key)?)));
            let named = node.or_else(|| view.called(&view.keys_of(key)?));
            named.unwrap_or_else(|| short(key))
        }
    }
}

fn subtitle(view: &Nodes, pick: &Pick) -> Option<String> {
    match pick {
        Pick::Network => Some(say!(network).to_owned()),
        Pick::Adding | Pick::Meet | Pick::Running(_) => None,
        Pick::Computer(key) => {
            let read = view.owned();
            let own = read.and_then(|read| Some((read, read.own(key)?)));
            let Some((read, own)) = own else {
                return role_of(view, key);
            };
            let whose = match read.computers.asks(&own) {
                Some(_) => say!(asks_to_be_yours),
                None => say!(your_computer),
            };
            Some(format!("{whose} · {}", design::fingerprint(&own)))
        }
        Pick::Member(key) => role_of(view, key),
        Pick::LogAsk(key, _) => view.owned().map(|read| read.name(key)),
    }
}

fn role_of(view: &Nodes, key: &[u8]) -> Option<String> {
    let node = view.node_of(key);
    let is_this = node.is_some_and(|node| view.tip().is_this(&node));
    let role = match view.member(key) {
        _ if is_this => say!(this_node_in_text).to_owned(),
        Some(node) if node.validator => say!(validator).to_owned(),
        Some(_) => say!(resident).to_owned(),
        None => {
            let Some(keys) = view.keys_of(key) else {
                let refused = view.seen(key).and_then(Loadable::failed);
                return refused.is_none().then(String::new);
            };
            return (!keys.is_empty()).then(|| view.whose(&keys));
        }
    };
    Some(role)
}
