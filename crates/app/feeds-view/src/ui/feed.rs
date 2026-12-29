//! A feed's page: a new one's address, how it stands and what to do where it cannot be read, and
//! what came of it, the newest first.
use feeds_contract::{Card, Feed, Held, Source, State, Why, host_of};
use view::Paged;
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{Row, Rows, column, pressed, refused, standing, title, verbs};
use super::{Look, check, empty, list, parts, picker};
use crate::words::{self, Stands, Tone};
use crate::{Feeds, Route};

const ADDRESS: &str = "feeds-address";

pub(super) fn new(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    if view.account.is_none() {
        let (title, hint) = (
            say!(create_an_account_to_follow),
            say!(what_is_followed_here_says),
        );
        return empty("feeds-signed-out", title, hint, look);
    }
    let submit = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.read_it(cx));
    let address = Input::new(ADDRESS, &view.address, say!(address))
        .placeholder(words::ADDRESS_LIKE)
        .required(true)
        .on_submit(submit);
    let address = design::field(address, look.ladder, look.theme).label(say!(address));
    let read = pressed(cx, |view, cx| view.read_it(cx));
    let read = design::button(
        "feeds-read-it",
        say!(read_it),
        look.ladder,
        look.theme,
        read,
    )
    .kind(Kind::Primary)
    .enabled(!view.address.text().trim().is_empty())
    .busy(view.is_busy());
    column(look)
        .children(title("feeds-new-title", say!(new_feed), look))
        .child(design::quiet(
            say!(paste_address_of_calendar_list_or),
            look.theme,
        ))
        .child(address)
        .children(refused(view, look))
        .child(verbs(look).child(read))
        .child(design::quiet(say!(only_what_anyone_can_open), look.theme).pt(design::space::XS))
        .into_any_element()
}

pub(super) fn page(view: &Feeds, card: &Card, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let feed = &card.feed;
    if let Some(draft) = &view.open.draft {
        return check::page(view, feed, draft, look, cx);
    }
    let is_new = view.open.is_new();
    let name = match is_new {
        true => say!(new_feed),
        false => &feed.name,
    };
    let settings = opens_settings(view, look, cx).filter(|_| !look.alone);
    let title = title("feed-title", name, look).map(|title| {
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(title.flex_1().min_w_0())
            .children(settings)
    });
    let page = column(look).children(title).child(what(view, feed, look));
    let page = match (&feed.state, is_new) {
        (State::Reading, _) => page.children(waits(view, look)),
        _ => page.child(stands(feed, look, cx)),
    };
    page.children(why(feed, is_new, look))
        .children(does(view, feed, look, cx))
        .children(refused(view, look))
        .children(tells(view, look))
        .child(things(view, is_new, look, cx))
        .into_any_element()
}

fn what(view: &Feeds, feed: &Feed, look: Look) -> impl IntoElement + use<> {
    let said = match &feed.source {
        Source::Read(address) => match view.open.is_new() {
            true => address.address.clone(),
            false => words::what_it_is(address),
        },
        Source::Brought => words::brought_by(&view.named(feed.by)),
    };
    design::quiet(said, look.theme)
}

fn stands(feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let feed = feed.clone();
    let said = cx.timed(move |now| words::stands_whole(&feed, now));
    standing(said.unwrap_or_default(), look)
}

/// That a computer reads it now, and the name of the service where its address is known here.
fn waits(view: &Feeds, look: Look) -> Vec<AnyElement> {
    let Some(address) = view.open.address() else {
        return Vec::new();
    };
    let reading = words::is_reading(&host_of(&address.address));
    let reads = design::under_way("feed-reading", reading, look.theme);
    let known = view
        .known_as()
        .map(|recipe| design::quiet(words::known_as(&recipe.name), look.theme).into_any_element());
    let reads = Some(reads.into_any_element());
    reads.into_iter().chain(known).collect()
}

/// Why it is not read as it should be, and that what came is not lost with it.
fn why(feed: &Feed, is_new: bool, look: Look) -> Option<impl IntoElement + use<>> {
    let why = words::why(&feed.state)?;
    let is_kept = matches!(why, Why::Gone { .. } | Why::SignIn { .. });
    let goes_on = is_kept & !is_new & (feed.things > 0);
    let said = match goes_on {
        true => format!(
            "{} {}",
            words::why_said(why),
            say!(what_came_before_is_still)
        ),
        false => words::why_said(why),
    };
    let line = div().id("feed-why").child(said);
    let line = line.text_type(look.ladder.body);
    Some(line)
}

/// What a person can do about a feed that is not read: nothing where it may pass by itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    AskAnAgent,
    ChangeAddress,
    CheckTheParts,
    ReadNow,
}

fn does_about(state: &State) -> &'static [Does] {
    match state {
        State::Reading | State::Asked | State::Following { .. } | State::Failing(_) => &[],
        State::Unread(why) => match why {
            Why::Unknown { .. } | Why::Unreadable { .. } => {
                &[Does::AskAnAgent, Does::ChangeAddress]
            }
            Why::Gone { .. } | Why::SignIn { .. } => &[Does::ChangeAddress],
            Why::PartGone { .. } => &[Does::CheckTheParts, Does::ChangeAddress],
            Why::NoAnswer { .. }
            | Why::AskedToWait { .. }
            | Why::ComputerSilent { .. }
            | Why::NoComputer
            | Why::BrokeOff { .. }
            | Why::Empty { .. } => &[Does::ReadNow, Does::ChangeAddress],
        },
        State::Stopped(kept) => match &kept.why {
            Why::PartGone { .. } => &[Does::CheckTheParts],
            Why::Unreadable { .. } => &[Does::CheckTheParts, Does::AskAnAgent],
            Why::Unknown { .. } => &[Does::AskAnAgent, Does::ChangeAddress],
            Why::Gone { .. }
            | Why::SignIn { .. }
            | Why::NoAnswer { .. }
            | Why::AskedToWait { .. }
            | Why::ComputerSilent { .. }
            | Why::NoComputer
            | Why::BrokeOff { .. }
            | Why::Empty { .. } => &[Does::ChangeAddress, Does::ReadNow],
        },
    }
}

fn does(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> Vec<AnyElement> {
    let id = feed.id;
    let mut under = Vec::new();
    let mut made = verbs(look);
    let mut has_some = false;
    if view.account.is_none() {
        return Vec::new();
    }
    for verb in does_about(&feed.state) {
        let is_first = !has_some;
        let drawn = match verb {
            Does::AskAnAgent => match (view.may_ask_an_agent(), view.asked_here()) {
                (false, _) => continue,
                (true, Some(asked)) => {
                    under.push(asked_of(view, asked.conversation, look));
                    continue;
                }
                (true, None) => picker::button(view, look, cx).into_any_element(),
            },
            Does::ChangeAddress => {
                let press = pressed(cx, move |view, cx| view.go(Route::Settings(id), cx));
                verb_of("feed-address", say!(change_address), is_first, press, look)
            }
            Does::CheckTheParts => {
                let press = pressed(cx, |view, cx| view.check_the_parts(cx));
                verb_of("feed-check", say!(check_parts), is_first, press, look)
            }
            Does::ReadNow => {
                let press = pressed(cx, |view, cx| view.read_now(cx));
                verb_of("feed-read", say!(read_now), is_first, press, look)
            }
        };
        has_some = true;
        made = made.child(drawn);
    }
    if view.open.is_new() {
        has_some = true;
        made = made.child(leaves(view, look, cx));
    }
    let verbs = has_some.then(|| made.into_any_element());
    under.into_iter().chain(verbs).collect()
}

fn verb_of(
    id: &'static str,
    said: &'static str,
    is_first: bool,
    press: parts::Press,
    look: Look,
) -> AnyElement {
    let kind = match is_first {
        true => Kind::Outline,
        false => Kind::Quiet,
    };
    design::button(id, said, look.ladder, look.theme, press)
        .kind(kind)
        .into_any_element()
}

/// That an agent was asked how to read it, and the way to what it answers.
fn asked_of(view: &Feeds, conversation: Option<u64>, look: Look) -> AnyElement {
    let link = conversation.and_then(|n| view.conversation_with_it(n));
    let said = match conversation {
        Some(_) => design::quiet(say!(agent_was_asked_it_goes), look.theme).into_any_element(),
        None => design::under_way("feed-asking", say!(asking_agent), look.theme).into_any_element(),
    };
    let opens = link.map(|link| {
        let named = say!(open_conversation);
        design::open_button("feed-asked", named, link, look.ladder, look.theme)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(said)
        .children(opens.map(|opens| verbs(look).child(opens)))
        .into_any_element()
}

/// The way out of a feed not followed yet, which nothing is lost with. One that was goes on by its
/// settings.
pub(super) fn leaves(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let is_new = view.open.is_new();
    let leave = pressed(cx, move |view, cx| match is_new {
        true => view.unfollow(cx),
        false => view.step_back(cx),
    });
    design::button("feeds-cancel", say!(cancel), look.ladder, look.theme, leave)
        .kind(Kind::Quiet)
        .enabled(!view.is_busy())
        .into_any_element()
}

pub(super) fn opens_settings(
    view: &Feeds,
    look: Look,
    cx: &mut Context<Feeds>,
) -> Option<AnyElement> {
    let feed = view.open.feed()?;
    let may = view.account.is_some() & !view.open.is_new();
    let id = feed.id;
    may.then(|| {
        let open = pressed(cx, move |view, cx| view.go(Route::Settings(id), cx));
        let icon = design::icon("settings-2", look.ladder.icon);
        let (ladder, theme) = (look.ladder, look.theme);
        design::icon_button("feed-settings", icon, say!(settings), ladder, theme, open)
            .into_any_element()
    })
}

fn tells(view: &Feeds, look: Look) -> Option<impl IntoElement + use<>> {
    let rooms = view.open.tells.ready()?;
    let rooms: Vec<String> = rooms.iter().map(|room| room.name.clone()).collect();
    (!rooms.is_empty()).then(|| design::quiet(words::tells(&rooms), look.theme))
}

fn things(view: &Feeds, is_new: bool, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let nothing = div().into_any_element();
    let Some(things) = view.open.things.as_ref().filter(|_| !is_new) else {
        return nothing;
    };
    if let Some(refusal) = things.failed() {
        let why = words::unread(say!(this_did_not_read), &design::sentence(refusal));
        let retry = pressed(cx, |view, cx| list::reread(view.open.things.as_mut(), cx));
        return design::refused("feed-things", why, look.ladder, look.theme, retry)
            .into_any_element();
    }
    if things.is_loading() {
        return parts::to_come(look)
            .rows(design::Lead::Icon, design::placeholder::ROWS)
            .build()
            .into_any_element();
    }
    let is_followed = view.open.feed().is_some_and(|feed| feed.state.is_read_on());
    if things.rows().is_empty() {
        return match is_followed {
            true => design::quiet(say!(nothing_is_listed_there_yet), look.theme).into_any_element(),
            false => nothing,
        };
    }
    came(view, things, look, cx)
}

fn came(
    view: &Feeds,
    things: &Paged<Held, Feeds>,
    look: Look,
    cx: &mut Context<Feeds>,
) -> AnyElement {
    let Some(feed) = view.route.feed() else {
        return div().into_any_element();
    };
    let mut rows = Vec::new();
    for held in things.rows() {
        let n = held.n;
        let said = words::about(held, look.year);
        let about = Stands {
            said,
            tone: Tone::Quiet,
        };
        rows.push(Row {
            id: format!("thing-{n}"),
            lead: Some(lead(held, look)),
            title: held.thing.called().to_owned(),
            about,
            is_open: false,
            address: view.link_to(Route::Thing(feed, n)),
            press: pressed(cx, move |view, cx| view.go(Route::Thing(feed, n), cx)),
        });
    }
    let named = Rows {
        id: "feed-things",
        named: say!(feeds),
        goes_on: things.goes_on(),
        stands: |view| &mut view.open.stand,
    };
    let more = pressed(cx, |view, cx| list::more(view.open.things.as_mut(), cx));
    let names = ("feed-things-more", say!(of_them));
    let more = design::show_more(things.further(), names, look.ladder, look.theme, more);
    div()
        .flex()
        .flex_col()
        .pt(design::space::SM)
        .child(named.drawn(&view.open.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

/// Whether more may come of a thing.
fn lead(held: &Held, look: Look) -> AnyElement {
    let (icon, ink) = match held.thing.over {
        true => ("circle-slash", look.theme.muted),
        false => ("circle", look.theme.foreground),
    };
    design::icon(icon, look.ladder.icon_row)
        .text_color(ink)
        .into_any_element()
}
