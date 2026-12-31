//! The list: who asks to connect, who is connected and who is not yet, and under them who can connect at
//! all and this network's own link.
use crosspond_contract::connect::answers;
use crosspond_contract::{Connection, NetworkId, Position, Stage};
use view::design::{Kind, Nav, Tone, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::{Look, Pane, clicked, named, quiet};
use crate::press::Of;
use crate::{Links, Over, Place, asks_to_connect, words};

const ADDRESS: &str = "crosspond-address";
const DOOR: &str = "crosspond-door";
const WAY: &str = "crosspond-way";

/// The row that leads to `place`.
pub(super) fn row_id(place: Place) -> ElementId {
    match place {
        Place::Network(network) => format!("crosspond-network-{}", abi::hex(&network)).into(),
        Place::Door | Place::List => DOOR.into(),
        Place::Way(_) => WAY.into(),
    }
}

/// The page that says no network is connected, with the two ways to change that.
pub(super) fn nobody(look: Look) -> Pane {
    Pane {
        title: say!(crosspond).to_owned(),
        has_a_mark: false,
        stands: None,
        blocks: vec![nobody_yet(look).into_any_element()],
    }
}

fn nobody_yet(look: Look) -> Stateful<Div> {
    design::empty_state(
        "crosspond-nobody",
        "arrow-right-left",
        say!(no_network_is_connected),
        say!(connect_by_link_or_give_yours, network = look.home()),
        look.ladder(),
        look.theme(),
    )
}

pub(super) fn page(look: Look, is_beside: bool, cx: &mut Context<Links>) -> AnyElement {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let connects = clicked(cx, |view, cx| view.opens(Over::Connect, cx));
    let connects = match ladder.touch {
        true => design::icon_button(
            "crosspond-connect",
            design::icon("plus", ladder.icon),
            say!(connect_with_a_network),
            ladder,
            theme,
            connects,
        )
        .enabled(view.decides())
        .into_any_element(),
        false => design::button(
            "crosspond-connect",
            say!(connect_more),
            ladder,
            theme,
            connects,
        )
        .named(say!(connect_with_a_network))
        .kind(Kind::Outline)
        .enabled(view.decides())
        .small()
        .into_any_element(),
    };
    let chosen = is_beside.then(|| match view.place {
        Place::Door => Some(Place::Door),
        _ => view.network().map(Place::Network),
    });
    let rows = div()
        .id("crosspond-networks")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(networks(look, chosen.flatten(), is_beside, cx));
    design::page("crosspond-list", say!(crosspond), Nav::Child, ladder, theme)
        .over_content(setting_view::Keeps::over_content(view, ladder, theme, cx))
        .trailing(connects)
        .child(rows)
        .child(foot(look, chosen.flatten(), cx))
        .into_any_element()
}

fn networks(
    look: Look,
    chosen: Option<Place>,
    is_beside: bool,
    cx: &mut Context<Links>,
) -> Vec<AnyElement> {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let connected = view.connected.as_ref();
    let failed = connected.and_then(|connected| connected.failed());
    if let Some(refusal) = view.asking.failed().or(failed) {
        let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| view.reads_networks(cx));
        let why = design::sentence(refusal);
        let refused = design::refused("crosspond-networks-refused", why, ladder, theme, again);
        return vec![refused.into_any_element()];
    }
    let connected = connected.filter(|connected| !connected.is_loading());
    let (Some(asking), Some(connected)) = (view.asking.ready(), connected) else {
        let reading = design::coming("crosspond-reading", say!(reading_networks), ladder, theme);
        let rows = reading.rows(design::Lead::Icon, design::placeholder::PAGE);
        return vec![rows.build().into_any_element()];
    };
    let (strangers, wanting): (Vec<_>, Vec<_>) =
        asking.iter().partition(|network| asks_to_connect(network));
    let is_above = |network: &&Connection| {
        let mut above = asking.iter();
        above.any(|asking| asking.network == network.network)
    };
    let rest = connected.rows().iter().filter(|network| !is_above(network));
    let (linked, apart): (Vec<_>, Vec<_>) = rest.partition(|network| network.link.is_some());
    let lines = |networks: Vec<&Connection>| -> Vec<Line> {
        let lines = networks.into_iter().map(|network| Line::of(look, network));
        lines.collect()
    };
    let is_listed = |of: &Of| {
        let mut every = asking.iter().chain(connected.rows());
        every.any(|network| network.network == of.network)
    };
    let put_up = view.put_up().into_iter().filter(|of| !is_listed(of));
    let apart = lines(apart).into_iter().chain(put_up.map(Line::put_up));
    let linked = wanting.into_iter().chain(linked).collect();
    let groups = [
        (
            "crosspond-asking",
            say!(asking_to_connect),
            lines(strangers),
        ),
        ("crosspond-connected", say!(connected), lines(linked)),
        ("crosspond-apart", say!(not_connected), apart.collect()),
    ];
    let groups = groups.into_iter().filter(|(_, _, of)| !of.is_empty());
    let mut drawn: Vec<AnyElement> = Vec::new();
    for (id, title, of) in groups {
        let head = design::section_head(id, title, ladder, theme);
        let rows = of.into_iter().map(|line| row(look, line, chosen, cx));
        let group = div().flex().flex_col().flex_none().child(head);
        drawn.push(group.children(rows).into_any_element());
    }
    if drawn.is_empty() & !is_beside {
        drawn.push(nobody_yet(look).into_any_element());
    }
    let more = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
        if let Some(connected) = &mut view.connected {
            connected.more(cx);
            cx.notify();
        }
    });
    let of = ("crosspond-networks-more", say!(more_networks));
    let more = design::show_more(connected.further(), of, ladder, theme, more);
    drawn.extend(more.map(IntoElement::into_any_element));
    drawn
}

/// How it stands, in a line: what it asks for, what is in use, or how far connecting has come.
pub(super) fn stands(look: Look, network: &Connection) -> String {
    let apps = look.known.every_app();
    let titles = |roles: &[String]| words::titles(roles.iter().map(String::as_str), apps);
    let asked = network
        .asks
        .as_ref()
        .map(|asked| look.asked_for(&asked.roles));
    let asked = asked.filter(|asked| !asked.is_empty());
    match (asks_to_connect(network), asked) {
        (true, Some(asked)) => return titles(&asked),
        (true, None) => return say!(it_asks_for_nothing_here).to_owned(),
        (false, Some(asked)) => return say!(apps_asked, apps = titles(&asked)),
        (false, None) => {}
    }
    if network.link.is_some() {
        let used = look.in_use(network);
        return match used.is_empty() {
            true => say!(nothing_is_on_for_it).to_owned(),
            false => words::titles(used, apps),
        };
    }
    let stage = network.connecting.as_ref();
    let stage = match stage.map(|connecting| &connecting.stage) {
        Some(Stage::Finding) => say!(looking_for_it),
        Some(Stage::Asking { .. }) => match network.stuck.as_deref() {
            None => say!(waiting_for_its_answer),
            Some(answers::IS_SHUT) => say!(it_takes_no_requests),
            Some(_) => say!(it_wasnt_asked_yet),
        },
        Some(Stage::Declined) => say!(it_said_no),
        Some(Stage::Unreached { .. }) => say!(it_was_not_reached),
        None if network.theirs.is_some() => say!(it_disconnected),
        None => say!(let_in_and_not_connected),
    };
    stage.to_owned()
}

/// What the list says of a network.
struct Line {
    network: NetworkId,
    name: String,
    stands: String,
    asks: bool,
    is_stuck: bool,
}

impl Line {
    fn of(look: Look, network: &Connection) -> Self {
        Self {
            network: network.network,
            name: named(network),
            stands: stands(look, network),
            asks: network.asks.is_some(),
            is_stuck: network.link.is_some() & network.stuck.is_some(),
        }
    }

    /// One an open vote would connect.
    fn put_up(of: Of) -> Self {
        Self {
            network: of.network,
            name: of.name,
            stands: say!(waits_for_approval_here).to_owned(),
            asks: false,
            is_stuck: false,
        }
    }
}

fn row(look: Look, line: Line, chosen: Option<Place>, cx: &mut Context<Links>) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let Line {
        network,
        name,
        stands,
        asks,
        is_stuck,
    } = line;
    let place = Place::Network(network);
    let is_open = chosen == Some(place);
    let says = [
        Some(stands.clone()),
        asks.then(|| say!(is_asked_something).to_owned()),
        is_stuck.then(|| say!(is_not_reached_now).to_owned()),
    ];
    let tile = design::Network {
        name: &name,
        logo: None,
    };
    let tile = design::network_tile(tile, design::size::AVATAR, theme);
    let words = design::row_words(design::row_title(name.clone(), ladder, theme));
    let row = design::row(row_id(place), ladder, theme)
        .min_h(ladder.row_tall)
        .when(is_open, |row| row.bg(theme.accent_soft))
        .child(design::lead(tile))
        .child(words.child(design::row_caption(stands, ladder, theme)))
        .when(is_stuck, |row| row.child(design::dot(Tone::Warning, theme)))
        .when(asks, |row| {
            let dot = design::dot(Tone::Quiet, theme).bg(theme.accent);
            row.child(dot)
        });
    let picks = clicked(cx, move |view, cx| view.picks(place, cx));
    design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(say!(open_name, name))
        .aria_description(design::heard(says.into_iter().flatten()))
        .aria_toggled(is_open.into())
        .focusable()
        .on_click(picks)
}

pub(super) fn door_words(position: &Position) -> &'static str {
    match position {
        Position::Shut => say!(nobody_by_itself),
        Position::Ask => say!(anyone_may_ask),
        Position::Open { .. } => say!(anyone),
    }
}

/// A row under the list, with what it is about under its name.
fn under(
    look: Look,
    id: impl Into<ElementId>,
    icon: &str,
    (title, says): (String, String),
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder(), look.theme());
    let icon = design::icon(icon, ladder.icon).text_color(theme.muted);
    let words = design::row_words(design::row_title(title, ladder, theme));
    design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(icon))
        .child(words.child(design::row_caption(says, ladder, theme)))
}

fn foot(look: Look, chosen: Option<Place>, cx: &mut Context<Links>) -> Div {
    let (known, ladder, theme) = (look.known, look.ladder(), look.theme());
    let is_open = chosen == Some(Place::Door);
    let says = door_words(&known.position);
    let title = say!(who_can_connect);
    let words = (title.to_owned(), says.to_owned());
    let door = under(look, DOOR, "door-open", words).when(is_open, |row| row.bg(theme.accent_soft));
    let picks = clicked(cx, |view, cx| view.picks(Place::Door, cx));
    let door = design::pressed(door, ladder)
        .role(Role::Button)
        .aria_label(title)
        .aria_description(says)
        .aria_toggled(is_open.into())
        .focusable()
        .on_click(picks);
    let foot = div()
        .flex()
        .flex_col()
        .flex_none()
        .border_t_1()
        .border_color(theme.border)
        .child(door);
    let name = look.home();
    let Some(address) = known.address.clone() else {
        let nothing = quiet(say!(nothing_carries_yet, network = name), look);
        return foot.child(nothing.px(space::BLOCK).py(space::MD));
    };
    let shown = address.split('#').next().unwrap_or_default().to_owned();
    let answer = look.view.answers.of(ADDRESS, cx);
    let mark = design::done_icon("copy", say!(copied), answer, ladder.icon, theme);
    let copies = clicked(cx, move |_, cx| {
        design::copies(address.clone(), ADDRESS, |view| &mut view.answers, cx);
    });
    let link = under(look, ADDRESS, "link", (say!(names_link, name), shown)).child(mark);
    let link = design::pressed(link, ladder)
        .role(Role::Button)
        .aria_label(say!(copy_names_link, name))
        .aria_description(say!(give_the_link_to_somebody))
        .focusable()
        .on_click(copies);
    foot.child(link)
}
