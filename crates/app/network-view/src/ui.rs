//! How the two screens read: a list beside the picked row's pane; on a phone, and where the two do
//! not fit, the list on its page and each row on one of its own.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use self::list::State;
use crate::network::Network;
use crate::{Operations, Place, Screen};

mod following;
mod link;
mod list;
mod operations;
mod settings;
mod value;
mod vote;
mod web;

const PAGE: &str = "network-page";
pub const START: &str = "network-start";
const PANE_PAGE: &str = "network-pane-page";
pub const BACK: &str = "network-pane-page-back";
/// The section of the page about one's own account that makes invites, which programs carries.
const INVITES: &str = "invites";
const READING: Words = crate::sentences::reading_networks_settings;

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a Operations,
    network: &'a Network,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

/// What a pane shows: how its subject stands beside its title, its sections, and the rows under them.
struct Pane {
    state: Option<State>,
    sections: Vec<Div>,
    rows: Vec<Stateful<Div>>,
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

fn verbs() -> Div {
    div().flex().flex_wrap().gap(design::space::SM)
}

fn danger(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.danger)
        .child(words.into())
}

fn quiet(words: impl Into<SharedString>, on: On) -> Div {
    design::quiet(words, on.theme)
}

#[derive(Clone, Copy)]
enum Elsewhere {
    Software,
    /// Egress's own page in Software, which runs it on a computer of the reader's.
    Egress,
    /// Where a network names the server that introduces its devices.
    Invites,
}

fn opens(on: On, place: Elsewhere) -> Option<Div> {
    let software = updates_contract::PROGRAM;
    let (id, label, (program, path)) = match place {
        Elsewhere::Software => (
            "network-to-software",
            say!(open_software),
            (software, Vec::new()),
        ),
        Elsewhere::Egress => (
            "network-to-egress",
            say!(open_egress_in_software),
            (software, egress_contract::PROGRAM.split('/').collect()),
        ),
        Elsewhere::Invites => (
            "network-to-invites",
            say!(open_invites),
            (programs_contract::PROGRAM, vec![INVITES]),
        ),
    };
    let link = ducklink::mint(&on.view.chain, program, &path)?;
    let open = design::open_button(id, label, link, on.ladder, on.theme);
    Some(div().flex().child(open.kind(design::Kind::Outline)))
}

fn heading(id: &'static str, words: impl Into<SharedString>, on: On) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

fn fact(label: impl Into<SharedString>, value: impl IntoElement, on: On) -> Div {
    design::fact(label, value, on.ladder, on.theme)
}

fn around(on: On, block: u64) -> String {
    say!(around_block, block = on.network.clock.at(block))
}

fn waits_for<'a, T>(
    read: &'a Reread<T>,
    on: On,
    read_again: fn(&mut Operations, &mut Context<Operations>),
    cx: &mut Context<Operations>,
) -> Result<&'a T, Div> {
    match (read.ready(), read.failed()) {
        (Some(read), _) => Ok(read),
        (None, Some(refusal)) => {
            let retry = cx.listener(move |view: &mut Operations, _: &ClickEvent, _, cx| {
                read_again(view, cx);
            });
            let why = say!(this_could_not_be_read, refusal = design::sentence(refusal));
            let refused = design::refused("network-setting", why, on.ladder, on.theme, retry);
            Err(div().child(refused.px_0()))
        }
        (None, None) => {
            let reading = design::reading("network-setting-reading", READING, on.theme);
            Err(div().child(reading))
        }
    }
}

fn caption(on: On) -> String {
    let network = on.network;
    let validators = network.validators.len() as u64;
    let is_short = on.ladder.touch;
    let vote = match (network.votes_here(), network.is_the_readers()) {
        _ if is_short => None,
        (false, _) => None,
        (true, true) if validators == 1 => Some(say!(you_hold_its_vote)),
        (true, _) => Some(say!(you_hold_validator_vote)),
    };
    let said = [
        Some(say!(count_of_validators, validators)),
        Some(say!(computers, computers = network.computers)),
        vote.map(str::to_owned),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn title(view: &Operations) -> &'static str {
    match view.screen {
        Screen::Votes => say!(operations),
        Screen::Settings => say!(network_settings),
    }
}

pub fn gives_the_list_the_keys(window: &mut Window) {
    if !window.touch() {
        window.focus(list::ID);
    }
}

/// Back of a page over its list, and beside it the way to that list where Back leads past it.
fn over_the_list(view: &Operations, cx: &mut Context<Operations>) -> Nav {
    let back = cx.listener(|view: &mut Operations, _: &ClickEvent, window, cx| {
        view.step_back(window, cx);
    });
    if !view.visits.landed_on(1) {
        return Nav::back(1, back);
    }
    let list = cx.listener(|view: &mut Operations, _: &ClickEvent, window, cx| {
        view.step_under(window, cx);
    });
    Nav::landed(1, back, title(view), list)
}

/// The way to the other screen: a pane brought in front by hand stands where it stood, so neither
/// screen may be one a reader can only leave by a link.
fn other_screen(
    view: &Operations,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Operations>,
) -> AnyElement {
    let (id, label, screen) = match view.screen {
        Screen::Votes => (
            "network-to-settings",
            say!(network_settings),
            Screen::Settings,
        ),
        Screen::Settings => ("network-to-votes", say!(operations), Screen::Votes),
    };
    let pressed = cx.listener(move |view: &mut Operations, _: &ClickEvent, _, cx| {
        view.turn_to(screen, cx);
    });
    let verb = design::button(id, label, ladder, theme, pressed);
    verb.kind(design::Kind::Outline).small().into_any_element()
}

fn page(
    view: &Operations,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Operations>,
) -> design::Page {
    let to_nodes = view.offers_nodes.then(|| {
        let press = cx.listener(|view: &mut Operations, _: &ClickEvent, _, cx| {
            view.go_to_nodes(cx);
        });
        design::button(
            "network-to-nodes",
            say!(this_computer_in_nodes),
            ladder,
            theme,
            press,
        )
        .kind(design::Kind::Outline)
        .leads_to(view.nodes_link())
        .small()
    });
    let other = other_screen(view, ladder, theme, cx);
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    design::page(PAGE, title(view), Nav::Child, ladder, theme)
        .over_content(nowhere)
        .when_some(to_nodes, |page, to_nodes| page.trailing(to_nodes))
        .trailing(other)
}

fn side(on: On, chosen: Option<&Place>, cx: &mut Context<Operations>) -> Stateful<Div> {
    match on.view.screen {
        Screen::Votes => operations::side(on, chosen, cx),
        Screen::Settings => settings::side(on, chosen, cx),
    }
}

fn pane(
    on: On,
    place: &Place,
    title: Option<String>,
    cx: &mut Context<Operations>,
) -> Stateful<Div> {
    let shown = match place {
        Place::Vote(id) => operations::pane(on, id, cx),
        Place::Setting(setting) => settings::pane(on, *setting, cx),
    };
    let On { ladder, theme, .. } = on;
    let title = title.map(|title| {
        div()
            .id("network-pane-title")
            .role(Role::Heading)
            .aria_level(2)
            .min_w_0()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(title)
    });
    let status = shown
        .state
        .map(|state| state.shown("network-pane-state", on));
    let line = match title {
        Some(title) => Some(design::status_line(
            title, status, None, None, ladder, theme,
        )),
        None => status.map(|status| div().flex().child(status)),
    };
    let said = on.view.said(place).iter().enumerate();
    let said = said.map(|(at, why)| {
        let line = danger(why.clone(), on).id(format!("network-problem-{at}"));
        div().child(design::alerted(line))
    });
    let mut sections = shown.sections.into_iter();
    let top = design::section(theme)
        .children(line)
        .children(sections.next())
        .children(said);
    div()
        .id("network-pane")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(top)
        .children(sections.map(|section| design::section(theme).child(section)))
        .children(shown.rows)
}

fn shown(on: On, one_page: bool, cx: &mut Context<Operations>) -> AnyElement {
    let On {
        view,
        ladder,
        theme,
        ..
    } = on;
    let page = |cx: &mut Context<Operations>| page(view, ladder, theme, cx).caption(caption(on));
    let Some(place) = view.place() else {
        return page(cx).child(operations::none_open(on)).into_any_element();
    };
    let on_its_page = one_page & view.opened;
    if on_its_page {
        let nav = over_the_list(view, cx);
        let title_of_it = view.title(&place);
        let (head, says) = match &place {
            Place::Vote(_) => (say!(vote).to_owned(), Some(title_of_it)),
            Place::Setting(_) => (title_of_it, None),
        };
        return design::page(PANE_PAGE, head, nav, ladder, theme)
            .caption(title(view))
            .child(pane(on, &place, says, cx))
            .into_any_element();
    }
    if one_page {
        let side = side(on, None, cx).flex_1();
        return page(cx).child(side).into_any_element();
    }
    let side = side(on, Some(&place), cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let body = div().flex().flex_1().min_h(px(0.)).child(side).child(pane(
        on,
        &place,
        Some(view.title(&place)),
        cx,
    ));
    page(cx).child(body).into_any_element()
}

fn not_read(
    view: &Operations,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Operations>,
) -> AnyElement {
    let page = page(view, ladder, theme, cx);
    let Some(refusal) = view.network.failed() else {
        let settings = design::coming("network-reading", READING, ladder, theme);
        let settings = settings.names(design::Lead::Nothing, design::placeholder::PAGE);
        return page.caption("").child(settings.build()).into_any_element();
    };
    let retry = cx.listener(|view: &mut Operations, _: &ClickEvent, _, cx| view.read_again(cx));
    let words = design::sentence(refusal);
    page.child(design::refused("network", words, ladder, theme, retry))
        .into_any_element()
}

impl Render for Operations {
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
        let pops = self.opened && self.visits.pops(1);
        let deeper = one_page && network.is_some() && pops;
        div()
            .id("operations")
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
