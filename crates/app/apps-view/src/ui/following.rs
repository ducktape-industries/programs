//! The pane of Updates from: a row for each network this one can take updates from, with following
//! it and the switch that installs what it sends by itself (README).
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{On, danger};
use crate::following::{self, Act, Followed, Following, Network, Press, Stands};
use crate::pack;
use crate::{Apps, Busy};

const NO_LONGER_LINKED: &str = "No longer linked, so nothing comes from here";
const AFTER_UPDATE_ALL: &str = "Available after Update all";

#[derive(Clone, Copy)]
struct Shown<'a> {
    on: On<'a>,
    following: &'a Following,
    network: &'a Network,
}

fn votes(shown: Shown, act: Act) -> Option<String> {
    let votes = shown.following.votes(shown.network, act)?;
    let (votes, needed) = (
        design::grouped(votes),
        design::grouped(shown.following.needed),
    );
    Some(match act {
        Act::Unfollow => format!("Waiting for more votes to unfollow ({votes} of {needed})"),
        Act::Follow | Act::TurnOn | Act::TurnOff => {
            format!("Waiting for more votes ({votes} of {needed})")
        }
    })
}

fn turn(shown: Shown) -> Act {
    match shown.following.is_automatic(shown.network) {
        true => Act::TurnOff,
        false => Act::TurnOn,
    }
}

fn comes_with_update_all(shown: Shown) -> bool {
    let shelf = shown.on.shelf;
    let release = shown.following.releaser.program.as_str();
    let needs = [programs_contract::PROGRAM, release];
    let waits = |id: &&str| shelf.packed(id) == Some(pack::Stands::Differs);
    is_too_old(shown.following) && needs.iter().any(waits)
}

fn notes(shown: Shown) -> Vec<String> {
    let Some(followed) = &shown.network.followed else {
        return votes(shown, Act::Follow).into_iter().collect();
    };
    let stands = match &followed.stands {
        Stands::LinkClosed => Some(NO_LONGER_LINKED.to_owned()),
        Stands::Refused(why) => Some(format!("It does not send its updates here: {why}")),
        Stands::Sends => comes_with_update_all(shown).then(|| AFTER_UPDATE_ALL.to_owned()),
    };
    let turning = votes(shown, turn(shown)).filter(|_| has_a_switch(followed));
    let unfollowing = votes(shown, Act::Unfollow);
    [stands, turning, unfollowing]
        .into_iter()
        .flatten()
        .collect()
}

fn has_a_switch(followed: &Followed) -> bool {
    followed.stands != Stands::LinkClosed
}

fn is_too_old(following: &Following) -> bool {
    following.way.is_some() && following.installer.is_none()
}

fn is_switched(shown: Shown) -> bool {
    let Shown {
        following, network, ..
    } = shown;
    let is_theirs = following.press(network, turn(shown)) != Press::NotTheirs;
    let has_one = network.followed.as_ref().is_some_and(has_a_switch);
    has_one && (is_theirs || is_too_old(following))
}

fn button(
    shown: Shown,
    act: Act,
    label: &'static str,
    cx: &mut Context<Apps>,
) -> Option<AnyElement> {
    let Shown {
        on,
        following,
        network,
    } = shown;
    let press = following.press(network, act);
    if press == Press::NotTheirs {
        return None;
    }
    let link = network.link;
    let pressed = {
        let network = network.clone();
        cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
            view.follow(network.clone(), act, cx);
        })
    };
    let busy = on.view.busy;
    let id = format!("{}-{}", label.to_lowercase(), network.key());
    let button = design::button(
        ElementId::Name(id.into()),
        label,
        on.ladder,
        on.theme,
        pressed,
    )
    .enabled(press == Press::Goes && busy.is_none())
    .busy(busy == Some(Busy::Following { link, act }));
    Some(button.into_any_element())
}

fn word(on: On, word: &'static str) -> AnyElement {
    let word = div().text_type(on.ladder.secondary).child(word);
    word.into_any_element()
}

fn switch(shown: Shown, cx: &mut Context<Apps>) -> AnyElement {
    let Shown {
        on,
        following,
        network,
    } = shown;
    let act = turn(shown);
    let is_on = act == Act::TurnOff;
    let press = following.press(network, act);
    if !is_switched(shown) {
        return match is_on {
            true => word(on, "Automatic"),
            false => word(on, "By hand"),
        };
    }
    let turned = {
        let network = network.clone();
        cx.listener(move |view: &mut Apps, _: &ClickEvent, _, cx| {
            view.follow(network.clone(), act, cx);
        })
    };
    let label = format!("Install updates from {} automatically", network.title());
    let id = ElementId::Name(format!("automatic-{}", network.key()).into());
    let enabled = press == Press::Goes && on.view.busy.is_none();
    design::switch(id, label, is_on, enabled, on.ladder, on.theme, turned).into_any_element()
}

fn controls(shown: Shown, cx: &mut Context<Apps>) -> Vec<AnyElement> {
    let Some(followed) = &shown.network.followed else {
        let follow = button(shown, Act::Follow, "Follow", cx);
        let theme = shown.on.theme;
        let not_followed = || {
            let word = div().text_type(shown.on.ladder.secondary);
            let word = word.text_color(theme.muted).child("Not followed");
            word.into_any_element()
        };
        return vec![follow.unwrap_or_else(not_followed)];
    };
    let unfollow = button(shown, Act::Unfollow, "Unfollow", cx);
    let switch = has_a_switch(followed).then(|| switch(shown, cx));
    unfollow.into_iter().chain(switch).collect()
}

fn row(shown: Shown, cx: &mut Context<Apps>) -> Div {
    let On { ladder, theme, .. } = shown.on;
    let title = design::row_title(shown.network.title(), ladder, theme);
    let notes = notes(shown).into_iter().map(|words| {
        div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(words)
    });
    div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .min_h(ladder.row_tall)
        .child(design::row_words(title).children(notes))
        .children(controls(shown, cx))
}

pub fn pane(on: On, following: &Following, cx: &mut Context<Apps>) -> Stateful<Div> {
    let (ladder, theme) = (on.ladder, on.theme);
    let title = (!ladder.touch).then(|| {
        design::row_title(following::TITLE, ladder, theme).font_weight(FontWeight::MEDIUM)
    });
    let shown = |network| Shown {
        on,
        following,
        network,
    };
    let mut networks = following.networks.iter();
    let has_a_switch = networks.any(|network| is_switched(shown(network)));
    let head = has_a_switch.then(|| {
        div()
            .flex()
            .justify_end()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child("Automatic")
    });
    let mut rows = Vec::new();
    for network in &following.networks {
        rows.push(row(shown(network), cx));
    }
    let said = on.view.said_of_following().iter();
    let said = said.map(|why| danger(why.clone(), on));
    let section = design::section(theme)
        .children(title)
        .children(head)
        .children(rows)
        .children(said);
    div()
        .id("apps-detail")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(section)
}
