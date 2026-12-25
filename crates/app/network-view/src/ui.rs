//! How Network settings reads on screen: the list beside the picked setting's pane; on a phone, and
//! where the two do not fit, the list on its page and each setting on one of its own.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::NetworkSettings;
use crate::network::Network;

mod coming;
mod computers;
mod following;
mod list;
mod request;
mod software;
mod source;
mod value;
mod vote;
mod web;

const TITLE: &str = "Network settings";
const PAGE: &str = "network-setting-page";
pub const BACK: &str = "network-setting-page-back";
const TO_NODES: &str = "This computer in Nodes";

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a NetworkSettings,
    network: &'a Network,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

fn danger(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.danger)
        .child(words.into())
}

fn warning(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.warning)
        .child(words.into())
}

fn quiet(words: impl Into<SharedString>, on: On) -> Div {
    design::quiet(words, on.theme)
}

fn command(
    on: On,
    id: impl Into<SharedString>,
    line: impl Into<String>,
    cx: &Context<NetworkSettings>,
) -> Div {
    design::value_to_copy(id, "this command", line, on.ladder, on.theme)
        .mono()
        .copies(&on.view.answers, |view| &mut view.answers, cx)
}

#[derive(Clone, Copy)]
enum Elsewhere {
    Apps,
    Approvals,
    Nodes,
}

fn opens(on: On, place: Elsewhere) -> Option<Div> {
    use design::Kind::{Outline, Primary};
    let (id, label, kind, program) = match place {
        Elsewhere::Apps => (
            "network-to-apps",
            "Open Apps",
            Outline,
            updates_contract::PROGRAM,
        ),
        Elsewhere::Approvals => (
            "network-to-approvals",
            "Open Approvals",
            Primary,
            approvals_contract::PROGRAM,
        ),
        Elsewhere::Nodes => (
            "network-to-the-nodes",
            "Open Nodes",
            Outline,
            halo_contract::PROGRAM,
        ),
    };
    let link = ducklink::mint(&on.view.chain, program, &[])?;
    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
    let open = design::button(id, label, on.ladder, on.theme, open).kind(kind);
    Some(div().flex().child(open))
}

fn heading(words: impl Into<SharedString>, on: On) -> Stateful<Div> {
    let words = words.into();
    div()
        .id(ElementId::Name(format!("network-head-{words}").into()))
        .role(Role::Heading)
        .aria_level(3)
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words)
}

fn fact(label: impl Into<SharedString>, value: impl IntoElement, on: On) -> Div {
    design::fact(label, value, on.ladder, on.theme)
}

fn around(on: On, block: u64) -> String {
    format!("around {}", on.network.clock.at(block))
}

fn reading() -> &'static str {
    "Reading"
}

fn waits_for<'a, T>(
    read: &'a Reread<T>,
    on: On,
    read_again: fn(&mut NetworkSettings, &mut Context<NetworkSettings>),
    cx: &mut Context<NetworkSettings>,
) -> Result<&'a T, Div> {
    match (read.ready(), read.failed()) {
        (Some(read), _) => Ok(read),
        (None, Some(refusal)) => {
            let retry = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
                read_again(view, cx);
            });
            let why = format!("This could not be read: {}", design::sentence(refusal));
            let refused = design::refused("network-setting", why, on.ladder, on.theme, retry);
            Err(div().child(refused.px_0()))
        }
        (None, None) => {
            let waiting = design::waiting("network-setting-reading", reading(), on.theme);
            Err(div().child(waiting))
        }
    }
}

fn caption(on: On) -> String {
    let network = on.network;
    let validators = network.validators.len() as u64;
    let vote = match (network.votes_here(), network.is_the_readers()) {
        (false, _) => None,
        (true, true) if validators == 1 => Some("you hold its vote"),
        (true, _) => Some("you hold a validator vote"),
    };
    let said = [
        Some(design::plural(validators, "validator", "validators")),
        Some(design::plural(network.computers, "computer", "computers")),
        vote.map(str::to_owned),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn back(
    cx: &mut Context<NetworkSettings>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, window, cx| {
        view.back(cx);
        if !window.touch() {
            window.focus(list::ID);
        }
    })
}

fn shown(on: On, one_page: bool, cx: &mut Context<NetworkSettings>) -> AnyElement {
    let On {
        view,
        ladder,
        theme,
        ..
    } = on;
    let place = view.place();
    let on_its_page = one_page && view.opened;
    if on_its_page {
        let nav = Nav::back(1, back(cx));
        return design::page(PAGE, view.title(&place), nav, ladder, theme)
            .caption(TITLE)
            .child(list::pane(on, &place, cx))
            .into_any_element();
    }
    let to_nodes = view.offers_nodes.then(|| {
        let press = cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.go_to_nodes(cx);
        });
        design::button("network-to-nodes", TO_NODES, ladder, theme, press)
            .kind(design::Kind::Outline)
            .small()
    });
    let page = design::page("network-page", TITLE, Nav::Child, ladder, theme)
        .caption(caption(on))
        .when_some(to_nodes, |page, to_nodes| page.trailing(to_nodes));
    if one_page {
        let side = list::side(on, None, cx).flex_1();
        return page.child(side).into_any_element();
    }
    let side = list::side(on, Some(&place), cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let body = div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .child(side)
        .child(list::pane(on, &place, cx));
    page.child(body).into_any_element()
}

fn not_read(
    view: &NetworkSettings,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<NetworkSettings>,
) -> AnyElement {
    let page = design::page("network-page", TITLE, Nav::Child, ladder, theme);
    let Some(refusal) = view.network.failed() else {
        let waiting = design::waiting("network-reading", reading(), theme);
        let waiting = div().p(design::space::BLOCK).child(waiting);
        return page.child(waiting).into_any_element();
    };
    let retry =
        cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, _, cx| view.read_again(cx));
    let words = design::sentence(refusal);
    page.child(design::refused("network", words, ladder, theme, retry))
        .into_any_element()
}

impl Render for NetworkSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
        let one_page = design::one_page(design::widths::SIDE, cx);
        let network = self.network.ready().cloned();
        let page = match &network {
            Some(network) => {
                let on = On {
                    view: self,
                    network,
                    ladder,
                    theme: &theme,
                };
                shown(on, one_page, cx)
            }
            None => not_read(self, ladder, &theme, cx),
        };
        let deeper = one_page && network.is_some() && self.opened;
        div()
            .id("network-settings")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                let back =
                    |view: &mut Self, _: &BackEvent, _: &mut Window, cx: &mut Context<Self>| {
                        view.back(cx);
                    };
                root.on_back(cx.listener(back))
            })
            .child(page)
            .child(self.results.told(cx))
    }
}
