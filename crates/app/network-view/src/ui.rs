//! The network page leads to a page per setting. Operations shows a vote beside its list
//! where they fit and one at a time on a phone.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use self::list::State;
use crate::network::Network;
use crate::{Operations, Place, Screen};

mod about;
mod kept;
mod link;
mod list;
mod operations;
mod settings;
mod value;
mod vote;

const PAGE: &str = "network-page";
pub const START: &str = "network-start";
const PANE_PAGE: &str = "network-pane-page";
pub const BACK: &str = "network-pane-page-back";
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

/// The way to what the program that fills `role` shows at `tail`, none where no program does.
fn opens(
    on: On,
    (id, label): (&'static str, &'static str),
    role: &str,
    tail: &[&str],
) -> Option<Div> {
    let link = on.view.link_to(role, tail)?;
    let open = design::open_button(id, label, link, on.ladder, on.theme);
    Some(div().flex().child(open.kind(design::Kind::Outline)))
}

fn opens_software(on: On) -> Option<Div> {
    let button = ("network-to-software", say!(open_software));
    opens(on, button, software_trait::NAME, &[])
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

fn title(view: &Operations) -> String {
    match view.screen {
        Screen::Votes => say!(operations).to_owned(),
        Screen::Settings => design::network_called(&view.chain).to_owned(),
    }
}

pub fn return_the_keys(window: &mut Window) {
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

fn nodes_button(
    view: &Operations,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Operations>,
) -> Option<AnyElement> {
    view.offers_nodes.then(|| {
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
        .into_any_element()
    })
}

fn page(
    view: &Operations,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Operations>,
) -> design::Page {
    let to_nodes = nodes_button(view, ladder, theme, cx);
    let other = (view.screen == Screen::Votes).then(|| {
        let pressed = cx.listener(|view: &mut Operations, _: &ClickEvent, _, cx| {
            view.turn_to(Screen::Settings, cx)
        });
        design::button(
            "network-to-settings",
            say!(network_settings),
            ladder,
            theme,
            pressed,
        )
        .small()
    });
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    design::page(PAGE, title(view), Nav::Child, ladder, theme)
        .over_content(nowhere)
        .when_some(to_nodes, |page, to_nodes| page.trailing(to_nodes))
        .when_some(other, |page, other| page.trailing(other))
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
    let is_about = view.screen == Screen::Settings;
    let on_main = is_about && !view.opened;
    if on_main {
        return about::screen(on, one_page, cx);
    }
    let page = |cx: &mut Context<Operations>| page(view, ladder, theme, cx).caption(caption(on));
    let Some(place) = view.place() else {
        return page(cx).child(operations::none_open(on)).into_any_element();
    };
    let on_its_page = (is_about || one_page) && view.opened;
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
        let side = operations::side(on, None, cx).flex_1();
        return page(cx).child(side).into_any_element();
    }
    let side = operations::side(on, Some(&place), cx)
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
        let separate = self.screen == Screen::Settings || one_page;
        let deeper = separate && network.is_some() && pops;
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
