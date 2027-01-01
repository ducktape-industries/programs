//! A row for each network this one can take updates from, with following it and the switch that installs what it sends by
//! itself, and the votes that change either.
use schedule_view::Way;
use setting_view::Keeps;
use setting_view::ui::{self, On, group, quiet};
use validators_role::Motion;
use view::Div;
use view::design::Ladder;
use view::prelude::*;
use vote_view::ui::NEEDS_AN_ACCOUNT;

use crate::UpdatesFrom;
use crate::following::{Act, Followed, Following, Network, Press, Stands, is_the_same};
use crate::switch;

const NONE: Words = crate::sentences::this_network_can_take_no;

#[derive(Clone, Copy)]
struct Shown<'a> {
    on: On<'a>,
    following: &'a Following,
    network: &'a Network,
}

/// Whether a vote for just this is open.
fn is_in_a_vote(shown: Shown, act: Act) -> bool {
    let is_open = |motion: &Motion| {
        let mut votes = shown.on.open.votes.iter();
        votes.any(|vote| is_the_same(vote, motion))
    };
    match shown.following.press(shown.network, act) {
        Press::Asks(motion) => is_open(&motion),
        Press::Sends(_) | Press::Seeks(_) | Press::NotTheirs => false,
    }
}

fn turn(shown: Shown) -> Act {
    match shown.following.is_automatic(shown.network) {
        true => Act::TurnOff,
        false => Act::TurnOn,
    }
}

fn notes(shown: Shown) -> Vec<String> {
    let in_a_vote = |act| is_in_a_vote(shown, act).then(|| say!(in_vote).to_owned());
    let Some(followed) = &shown.network.followed else {
        return in_a_vote(Act::Follow).into_iter().collect();
    };
    let stands = match &followed.stands {
        Stands::LinkClosed => Some(say!(no_longer_linked_so_nothing).to_owned()),
        Stands::Refused(why) => Some(say!(it_does_not_send_its, why)),
        Stands::Unlinked(None) => Some(say!(followed_as_soon_as_two).to_owned()),
        Stands::Unlinked(Some(why)) => Some(say!(not_linked_yet_why, why)),
        Stands::NeedsEgress => Some(say!(not_linked_yet_no_egress).to_owned()),
        Stands::Sends => None,
    };
    let turning = in_a_vote(turn(shown)).filter(|_| has_a_switch(followed));
    let waits = turning.or_else(|| in_a_vote(Act::Unfollow));
    [stands, waits].into_iter().flatten().collect()
}

fn has_a_switch(followed: &Followed) -> bool {
    followed.stands != Stands::LinkClosed
}

fn needs_egress(network: &Network) -> bool {
    let followed = network.followed.as_ref();
    followed.is_some_and(|followed| followed.stands == Stands::NeedsEgress)
}

fn is_switched(shown: Shown) -> bool {
    let Shown {
        following, network, ..
    } = shown;
    let is_theirs = following.press(network, turn(shown)) != Press::NotTheirs;
    let has_one = network.followed.as_ref().is_some_and(has_a_switch);
    has_one & is_theirs
}

fn button(
    shown: Shown,
    act: Act,
    label: &'static str,
    cx: &mut Context<UpdatesFrom>,
) -> Option<AnyElement> {
    let Shown {
        on,
        following,
        network,
    } = shown;
    if following.press(network, act) == Press::NotTheirs {
        return None;
    }
    let id = act.on(network);
    let is_on_its_way = on.setting.is_busy_with(&id);
    let pressed = {
        let network = network.clone();
        cx.listener(move |view: &mut UpdatesFrom, _: &ClickEvent, _, cx| {
            view.follow(&network, act, cx);
        })
    };
    let button = design::button(
        ElementId::Name(id.into()),
        label,
        on.ladder,
        on.theme,
        pressed,
    )
    .named(format!("{label} {}", network.name_and_channel()))
    .enabled(!on.setting.is_busy() & !is_in_a_vote(shown, act))
    .busy(is_on_its_way);
    Some(button.into_any_element())
}

fn word(on: On, word: &'static str) -> AnyElement {
    let word = div().text_type(on.ladder.secondary).child(word);
    word.into_any_element()
}

fn switch(shown: Shown, cx: &mut Context<UpdatesFrom>) -> AnyElement {
    let Shown { on, network, .. } = shown;
    let act = turn(shown);
    let is_on = act == Act::TurnOff;
    if !is_switched(shown) {
        return match is_on {
            true => word(on, say!(automatic)),
            false => word(on, say!(by_hand)),
        };
    }
    let turned = {
        let network = network.clone();
        cx.listener(move |view: &mut UpdatesFrom, _: &ClickEvent, _, cx| {
            view.follow(&network, act, cx);
        })
    };
    let label = say!(
        install_updates_from_network_automatically,
        network = network.name_and_channel()
    );
    let id = ElementId::Name(format!("automatic-{}", network.key()).into());
    let enabled = !on.setting.is_busy() & !is_in_a_vote(shown, act);
    design::switch(id, label, is_on, enabled, on.ladder, on.theme, turned).into_any_element()
}

fn controls(shown: Shown, cx: &mut Context<UpdatesFrom>) -> Vec<AnyElement> {
    let Some(followed) = &shown.network.followed else {
        let follow = button(shown, Act::Follow, say!(follow), cx);
        let theme = shown.on.theme;
        let not_followed = || {
            let word = div().text_type(shown.on.ladder.secondary);
            let word = word.text_color(theme.muted).child(say!(not_followed));
            word.into_any_element()
        };
        return vec![follow.unwrap_or_else(not_followed)];
    };
    let seek = button(shown, Act::Seek, say!(try_again), cx);
    let unfollow = button(shown, Act::Unfollow, say!(unfollow), cx);
    let switch = has_a_switch(followed).then(|| switch(shown, cx));
    [seek, unfollow, switch].into_iter().flatten().collect()
}

fn row(shown: Shown, cx: &mut Context<UpdatesFrom>) -> Div {
    let On { ladder, theme, .. } = shown.on;
    let title = design::row_title(shown.network.name_and_channel(), ladder, theme);
    let notes = notes(shown).into_iter().map(|words| {
        div()
            .text_type(ladder.secondary)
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

fn sections(
    view: &UpdatesFrom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<UpdatesFrom>,
) -> Vec<Div> {
    let on = match ui::on(view, ladder, theme, cx) {
        Ok(on) => on,
        Err(waits) => return vec![waits],
    };
    let following = match ui::read(&view.following, UpdatesFrom::read, ladder, theme, cx) {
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
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(say!(automatic))
    });
    let mut rows = Vec::new();
    for network in &following.networks {
        rows.push(row(shown(network), cx));
    }
    let needs_egress = following.networks.iter().any(needs_egress);
    let egress = following.egress.as_deref().filter(|_| needs_egress);
    let to_egress = egress.and_then(|egress| {
        let opens = ("to-egress", say!(open_egress_in_software));
        ui::opens_software(on, opens, Some(egress))
    });
    let about = group().child(quiet(say!(new_versions_of_this_networks), on));
    let starts = match following.way {
        Some(Way::Held) => say!(turning_automatic_on_starts_vote).to_owned(),
        Some(Way::Vote) => ui::comes_of_it(on),
        None => NEEDS_AN_ACCOUNT.said().to_owned(),
    };
    let body = about.children(head).children(rows).children(to_egress);
    let body = body.child(quiet(starts, on));
    let open = on.open.votes.iter();
    let votes = open.filter_map(|vote| Some(ui::vote(on, following.says(vote)?, vote)));
    [body].into_iter().chain(votes).collect()
}

impl Render for UpdatesFrom {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let sections = match self.switch {
            Some(_) => vec![switch::drawn(self, &ladder, &theme, cx)],
            None => sections(self, &ladder, &theme, cx),
        };
        ui::screen(self, say!(updates_from), sections, &ladder, &theme, cx)
    }
}
