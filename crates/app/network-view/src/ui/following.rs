//! The pane of Updates from: a row for each network this one can take updates from, with following it
//! and the switch that installs what it sends by itself (README).
use view::Div;
use view::prelude::*;

use super::{On, group, quiet, vote, waits_for};
use crate::following::{Act, Followed, Following, Network, Press, Stands};
use crate::{Busy, NetworkSettings};

const NO_LONGER_LINKED: &str = "No longer linked, so nothing comes from here";
const AFTER_AN_UPDATE: &str = "By itself once Programs and Release are updated in Apps";
const ABOUT: &str = "New versions of this network’s software and apps come from the networks it follows. An automatic one installs what fits by itself; what does not fit waits in Apps.";
const NONE: &str = "This network can take no updates from another yet.";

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

fn notes(shown: Shown) -> Vec<String> {
    let Some(followed) = &shown.network.followed else {
        return votes(shown, Act::Follow).into_iter().collect();
    };
    let stands = match &followed.stands {
        Stands::LinkClosed => Some(NO_LONGER_LINKED.to_owned()),
        Stands::Refused(why) => Some(format!("It does not send its updates here: {why}")),
        Stands::Sends => is_too_old(shown.following).then(|| AFTER_AN_UPDATE.to_owned()),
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
    cx: &mut Context<NetworkSettings>,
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
        cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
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
    .named(format!("{label} {}", network.title()))
    .enabled(press == Press::Goes && busy.is_none())
    .busy(busy == Some(Busy::Following { link, act }));
    Some(button.into_any_element())
}

fn word(on: On, word: &'static str) -> AnyElement {
    let word = div().text_type(on.ladder.secondary).child(word);
    word.into_any_element()
}

fn switch(shown: Shown, cx: &mut Context<NetworkSettings>) -> AnyElement {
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
        cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.follow(network.clone(), act, cx);
        })
    };
    let label = format!("Install updates from {} automatically", network.title());
    let id = ElementId::Name(format!("automatic-{}", network.key()).into());
    let enabled = press == Press::Goes && on.view.busy.is_none();
    design::switch(id, label, is_on, enabled, on.ladder, on.theme, turned).into_any_element()
}

fn controls(shown: Shown, cx: &mut Context<NetworkSettings>) -> Vec<AnyElement> {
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

fn row(shown: Shown, cx: &mut Context<NetworkSettings>) -> Div {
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
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .min_h(ladder.row_tall)
        .child(design::row_words(title).children(notes))
        .children(controls(shown, cx))
}

pub fn sections(on: On, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let following = match waits_for(&on.view.following, on, NetworkSettings::read_following, cx) {
        Ok(Some(following)) => following,
        Ok(None) => return vec![quiet(NONE, on)],
        Err(waits) => return vec![waits],
    };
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
            .text_type(on.ladder.caption)
            .text_color(on.theme.muted)
            .child("Automatic")
    });
    let mut rows = Vec::new();
    for network in &following.networks {
        rows.push(row(shown(network), cx));
    }
    let about = group().child(quiet(ABOUT, on));
    let body = about.children(head).children(rows);
    let is_anothers = following.way.is_none();
    let decides = is_anothers.then(|| vote::who_decides(on));
    [body].into_iter().chain(decides).collect()
}
