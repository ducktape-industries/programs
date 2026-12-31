//! One page, one scroll. What the network is and how to get in, beside its people, computers
//! and settings. On a phone the same two columns follow one another.
use view::design::{Kind, space};
use view::methods::{HostShow, Place as AppPlace};
use view::motion::{Follows, Motion, Pose, Scroll};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, StyleRefinement};

use super::list::State;
use super::{On, group, link, quiet, settings};
use crate::{Operations, Screen};

const MARK: view::Rems = design::rem(64.);
const PHONE_MARK: f32 = 56.;
const BUTTON_ROOM: view::Rems = design::rem(164.);
const SCROLL: &str = "network-about";

fn introduction(on: On) -> Div {
    let shown = &on.view.about.introduction;
    let name = design::network_called(&on.view.chain);
    let full = on
        .view
        .chain
        .parse::<ducklink::ChainId>()
        .ok()
        .map(|chain| chain.authority());
    let current = shown.ready().filter(|_| shown.refused().is_none());
    let introduction = current.and_then(Option::as_ref);
    let logo = introduction
        .and_then(|intro| intro.logo)
        .map(|id| format!("sha256:{}", abi::hex(&id)));
    let network = design::Network {
        name,
        logo: logo.as_deref(),
    };
    let side = if on.ladder.touch {
        design::rem(PHONE_MARK.into())
    } else {
        MARK
    };
    let mark = design::network_tile(network, side, on.theme);
    let titles = group()
        .flex_1()
        .min_w_0()
        .gap(space::XXS)
        .child(
            div()
                .text_type(on.ladder.heading)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.to_owned()),
        )
        .children(full.map(|full| {
            design::mono(full)
                .whitespace_normal()
                .text_color(on.theme.muted)
        }));
    let line = div()
        .flex()
        .items_center()
        .gap(space::LG)
        .child(mark)
        .child(titles);
    let bio = introduction
        .map(|intro| intro.bio.trim())
        .filter(|words| !words.is_empty());
    let words = match (bio, current, shown.failed().or(shown.refused())) {
        (Some(words), _, _) => div().child(words.to_owned()),
        (_, Some(_), _) => div().text_color(on.theme.muted).child(say!(no_intro)),
        (_, _, Some(_)) => quiet(say!(intro_unread), on),
        _ => quiet(say!(still_reading), on),
    };
    group()
        .gap(space::LG)
        .child(line)
        .child(words.text_type(on.ladder.body))
}

struct Way {
    id: &'static str,
    icon: &'static str,
    name: &'static str,
}

impl Way {
    fn row(
        self,
        on: On,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let On { ladder, theme, .. } = on;
        let icon = design::icon(self.icon, ladder.icon_row).text_color(theme.muted);
        let row = design::row(self.id, ladder, theme)
            .role(Role::Button)
            .focusable()
            .on_click(click)
            .child(design::lead(icon));
        design::pressed_row(design::focus_shown(row, theme, |style| style), ladder)
    }

    fn fact(
        self,
        on: On,
        value: State,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let On { ladder, theme, .. } = on;
        let heard = design::heard([self.name.to_owned(), value.word.clone()]);
        let id = ElementId::Name(format!("{}-value", self.id).into());
        let words = div()
            .flex()
            .flex_1()
            .flex_wrap()
            .items_center()
            .justify_between()
            .min_w_0()
            .gap(space::XS)
            .child(design::row_title(self.name, ladder, theme))
            .child(value.shown(id, on));
        self.row(on, click)
            .aria_label(heard)
            .child(words)
            .child(design::chevron(ladder, theme))
    }

    fn bring(
        self,
        on: On,
        note: &'static str,
        kind: Kind,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let On { ladder, theme, .. } = on;
        if ladder.touch {
            let heard = design::heard([self.name.to_owned(), note.to_owned()]);
            let words = design::row_words(design::row_title(self.name, ladder, theme))
                .min_w_0()
                .child(design::row_caption(note, ladder, theme).whitespace_normal());
            return self
                .row(on, click)
                .aria_label(heard)
                .min_h(ladder.row_tall)
                .child(words)
                .child(design::chevron(ladder, theme))
                .into_any_element();
        }
        let button = design::button(self.id, self.name, ladder, theme, click)
            .kind(kind)
            .icon(self.icon)
            .wraps();
        design::room(group(), BUTTON_ROOM)
            .child(button)
            .child(quiet(note, on))
            .into_any_element()
    }
}

fn bring(on: On) -> Option<Div> {
    on.view.reader.account?;
    let invite = on
        .view
        .link_to(abi::role::IDENTITY, &[identity_role::link::INVITES]);
    let invite = invite.map(|link| {
        let way = Way {
            id: "network-invite",
            name: say!(invite_someone),
            icon: "user-plus",
        };
        way.bring(on, say!(invites_one), Kind::Primary, move |_, _, cx| {
            cx.host().visit(Visit::to(link.clone(), LinkPlace::Card))
        })
    });
    let device = on.view.device.add.then(|| {
        let way = Way {
            id: "network-add-device",
            name: say!(add_device),
            icon: "smartphone",
        };
        way.bring(on, say!(your_other_device), Kind::Outline, |_, _, cx| {
            cx.host().notify::<HostShow>(AppPlace::AddDevice)
        })
    });
    let ways = match on.ladder.touch {
        true => div().flex().flex_col(),
        false => div()
            .flex()
            .flex_wrap()
            .gap(space::BLOCK)
            .mx(space::BLOCK)
            .py(space::BLOCK),
    };
    Some(ways.children(invite).children(device))
}

fn about(on: On, cx: &Context<Operations>) -> Div {
    let upper = group()
        .gap(space::BLOCK)
        .p(space::BLOCK)
        .child(introduction(on));
    let lead = link::lead(on, cx).map(|lead| {
        div()
            .border_t_1()
            .border_color(on.theme.border)
            .pt(space::BLOCK)
            .child(lead)
    });
    let upper = upper.children(lead);
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(upper)
        .children(bring(on).map(|ways| ways.border_t_1().border_color(on.theme.border)))
}

fn operations(on: On, cx: &Context<Operations>) -> Stateful<Div> {
    let way = Way {
        id: "network-to-votes",
        name: say!(operations),
        icon: "vote",
    };
    let votes = &on.network.votes;
    let count = votes.len() as u64;
    let waits = votes
        .iter()
        .any(|vote| vote.open.waits_on(on.view.reader.account));
    let value = match (count, waits) {
        (0, _) => State::plain(say!(nothing_waiting)),
        (_, true) => State::marked(say!(how_many_waiting, count)),
        (_, false) => State::plain(say!(how_many_waiting, count)),
    };
    let press =
        cx.listener(|view: &mut Operations, _: &ClickEvent, _, cx| view.turn_to(Screen::Votes, cx));
    way.fact(on, value, press)
}

fn facts(on: On, cx: &mut Context<Operations>) -> Div {
    let members = on.view.link_to(abi::role::IDENTITY, &[]).map(|link| {
        let way = Way {
            id: "network-to-members",
            name: say!(members),
            icon: "users",
        };
        let asked = &on.view.about.members;
        let value = match (asked.ready(), asked.failed().or(asked.refused())) {
            (Some(Some(members)), None) => State::plain(say!(
                members_count,
                people = members.people,
                agents = members.agents
            )),
            (None, None) => State::to_come(say!(still_reading)),
            _ => State::plain(say!(not_known)),
        };
        way.fact(on, value, move |_, _, cx| cx.host().open_link(&link))
    });
    let nodes = on.view.link_to(abi::role::HALO, &[]).map(|link| {
        let way = Way {
            id: "network-nodes",
            name: say!(nodes),
            icon: "server",
        };
        let value = State::plain(say!(nodes_count, count = on.network.computers));
        way.fact(on, value, move |_, _, cx| cx.host().open_link(&link))
    });
    let here = on.view.device.networks.then(|| {
        let name = if on.ladder.touch {
            say!(on_this_phone)
        } else {
            say!(on_this_computer)
        };
        let way = Way {
            id: "network-here",
            name,
            icon: if on.ladder.touch {
                "smartphone"
            } else {
                "monitor-cog"
            },
        };
        let value = State::plain(say!(connection_leaving));
        way.fact(on, value, |_, _, cx| {
            cx.host()
                .notify::<HostShow>(AppPlace::Page("networks".into()))
        })
        .mt(space::LG)
        .border_t_1()
    });
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .children(members)
        .children(nodes)
        .child(operations(on, cx))
        .child(settings::side(on, None, cx))
        .children(here)
}

fn body(on: On, one_page: bool, cx: &mut Context<Operations>) -> Stateful<Div> {
    let about = about(on, cx);
    let facts = facts(on, cx);
    let content = match one_page {
        true => div().flex().flex_col().child(about).child(facts),
        false => div()
            .flex()
            .p(space::BLOCK)
            .child(about.flex_1().pr(space::LG))
            .child(
                facts
                    .flex_1()
                    .pl(space::LG)
                    .pt(space::LG)
                    .border_l_1()
                    .border_color(on.theme.border),
            ),
    };
    div()
        .id(SCROLL)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(content)
}

fn as_the_logo_leaves(start: StyleRefinement) -> Motion {
    Motion {
        follows: Some(Follows {
            pose: Pose {
                style: Some(start),
                ..Default::default()
            },
            scroll: Some(Scroll {
                of: Some(SCROLL.into()),
                distance: Some(PHONE_MARK),
                from_pose: true,
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn screen(on: On, one_page: bool, cx: &mut Context<Operations>) -> AnyElement {
    let On {
        view,
        ladder,
        theme,
        ..
    } = on;
    let content = body(on, one_page, cx);
    if !ladder.touch {
        return super::page(view, ladder, theme, cx)
            .child(content)
            .into_any_element();
    }
    let title = design::heading("network-page-heading", super::title(view), 1, theme)
        .flex_1()
        .min_w_0()
        .text_type(ladder.title)
        .font_weight(FontWeight::MEDIUM)
        .motion(as_the_logo_leaves(StyleRefinement::default().opacity(0.)));
    let bare = StyleRefinement::default().border_color(theme.border.opacity(0.));
    let header = design::title_row(
        "network-page-title",
        design::TitleRow::default(),
        ladder,
        theme,
    )
    .when(ladder.narrow, Styled::flex_wrap)
    .border_b_1()
    .border_color(theme.border)
    .motion(as_the_logo_leaves(bare))
    .child(design::one_line(title, ladder))
    .children(super::nodes_button(view, ladder, theme, cx));
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    div()
        .id(super::PAGE)
        .size_full()
        .flex()
        .flex_col()
        .child(header)
        .children(nowhere)
        .child(content)
        .into_any_element()
}
