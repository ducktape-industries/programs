//! The list of settings: the votes that wait first, then each group, then what is still to come; and
//! which pane each row opens.
use view::design::{Items, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{On, coming, danger, following, software, value, vote, web};
use crate::network::Network;
use crate::setting::{GROUPS, Place, Setting};
use crate::votes::Vote;
use crate::words::{self, of_needed};
use crate::{NetworkSettings, schedule, values};

pub const ID: &str = "network-list";

const WAITING: &str = "Waiting for votes";
const COMING: &str = "Coming changes";
const NOT_KNOWN: &str = "Not known";
const THE_WEB: &str = "Whether agents here can open web pages";
const THE_SENDERS: &str = "What this network takes from another";
const THE_SOFTWARE: &str = "A vote on what every computer runs";

struct Row {
    place: Place,
    title: String,
    note: String,
    word: String,
    tone: Option<Tone>,
}

fn state(on: On, setting: Setting) -> (String, Option<Tone>) {
    let view = on.view;
    let plain = |word: &str| (word.to_owned(), None);
    if let Some((_, at)) = values::coming(on.network, setting) {
        let changes = format!("Changes at {}", on.network.clock.at(at));
        return (changes, Some(Tone::Warning));
    }
    match setting {
        Setting::Software => match (view.software.ready(), view.software.failed()) {
            (Some(software), _) => {
                let (word, tone) = software.state();
                (word.to_owned(), tone)
            }
            (None, Some(_)) => plain("Not checked"),
            (None, None) => plain(super::reading()),
        },
        Setting::Following => {
            let following = view.following.ready().and_then(Option::as_ref);
            plain(
                &following
                    .map(|following| following.caption())
                    .unwrap_or_default(),
            )
        }
        Setting::Web => {
            let web = view.web.ready().and_then(Option::as_ref);
            web.map(|web| web::state(web.state)).unwrap_or_default()
        }
        Setting::Logo => {
            let logo = view
                .logo
                .as_ref()
                .and_then(|logo| logo.read(logo_view::Logo::is_added));
            plain(match logo {
                Some(true) => "Added",
                Some(false) => "None",
                None => super::reading(),
            })
        }
        setting => {
            let stands = values::stands(on.network, setting);
            plain(stands.as_deref().unwrap_or(NOT_KNOWN))
        }
    }
}

fn setting_row(on: On, setting: Setting) -> Row {
    let (word, tone) = state(on, setting);
    let software = on
        .view
        .software
        .ready()
        .filter(|_| setting == Setting::Software);
    let note = software.and_then(|software| software.note());
    Row {
        place: Place::Setting(setting),
        title: setting.title().to_owned(),
        note: note.unwrap_or(setting.note()).to_owned(),
        word,
        tone,
    }
}

fn waiting_note(network: &Network, setting: Setting, vote: &Vote) -> String {
    match setting {
        Setting::Software => THE_SOFTWARE.to_owned(),
        Setting::Following => THE_SENDERS.to_owned(),
        Setting::Web => THE_WEB.to_owned(),
        _ => words::title(network, vote),
    }
}

fn waiting(on: On) -> Vec<Row> {
    let network = on.network;
    let mut rows: Vec<Row> = Vec::new();
    for vote in &network.votes {
        let place = on.view.place_of(vote);
        let is_there = rows.iter().any(|row| row.place == place);
        if is_there {
            continue;
        }
        let votes = on.view.votes_at(network, &place);
        let votes = votes.iter().map(|vote| vote.voters.len()).max();
        let (title, note) = match &place {
            Place::Setting(setting) => {
                let note = waiting_note(network, *setting, vote);
                (setting.title().to_owned(), note)
            }
            _ => (words::title(network, vote), "A vote by itself".to_owned()),
        };
        rows.push(Row {
            place,
            title,
            note,
            word: of_needed(votes.unwrap_or_default(), network.needed),
            tone: Some(Tone::Warning),
        });
    }
    rows
}

fn coming_rows(on: On) -> Vec<Row> {
    let Some(schedule) = on.view.schedule.ready() else {
        return Vec::new();
    };
    let rows = schedule.changes.iter().map(|change| Row {
        place: Place::Coming {
            at: change.height,
            program: change.change.program().to_owned(),
        },
        title: schedule::words(&change.change),
        note: format!("Made by {}", schedule.by(change)),
        word: match schedule.is_due(change) {
            true => "Getting ready".to_owned(),
            false => on.network.clock.at(change.height),
        },
        tone: None,
    });
    rows.collect()
}

fn icon(place: &Place) -> &'static str {
    match place {
        Place::Setting(setting) => setting.icon(),
        Place::Vote(_) => "vote",
        Place::Coming { .. } => "calendar-clock",
    }
}

fn row(
    on: On,
    shown: Row,
    chosen: Option<&Place>,
    (items, index): (&Items, usize),
) -> Stateful<Div> {
    let On { ladder, theme, .. } = on;
    let is_picked = chosen == Some(&shown.place);
    let key = key(&shown.place);
    let heard = design::heard([shown.title.clone(), shown.word.clone(), shown.note.clone()]);
    let status = match shown.tone {
        Some(tone) => {
            let id = ElementId::Name(format!("network-state-{key}").into());
            design::status(id, shown.word, tone, theme).into_any_element()
        }
        None => div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(shown.word)
            .into_any_element(),
    };
    let title = design::row_title(shown.title.clone(), ladder, theme);
    let head = design::wraps(div().flex(), ladder)
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .child(design::one_line(div().min_w_0(), ladder).child(title))
        .child(status);
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(shown.note, ladder, theme));
    let lead = design::icon(icon(&shown.place), ladder.icon_row).text_color(theme.muted);
    let row = design::row(ElementId::Name(key.into()), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .items_start()
        .child(design::lead(lead))
        .child(words);
    let row = design::pressed(row, ladder)
        .when(is_picked, |row| row.bg(theme.accent_soft))
        .aria_label(heard)
        .aria_selected(is_picked);
    items.item(index, row, Role::ListBoxOption)
}

fn key(place: &Place) -> String {
    match place {
        Place::Setting(setting) => setting.key().to_owned(),
        Place::Vote(id) => format!("vote-{id}"),
        Place::Coming { at, program } => format!("coming-{at}-{program}"),
    }
}

pub fn side(on: On, chosen: Option<&Place>, cx: &mut Context<NetworkSettings>) -> Stateful<Div> {
    let waiting = waiting(on);
    let is_free = |setting: &Setting| {
        let place = Place::Setting(*setting);
        let waits = waiting.iter().any(|row| row.place == place);
        on.view.is_listed(*setting) && !waits
    };
    let mut groups: Vec<(&str, Vec<Row>)> = Vec::new();
    for (name, settings) in GROUPS {
        let free = settings.iter().filter(|setting| is_free(setting));
        let rows = free.map(|setting| setting_row(on, *setting)).collect();
        groups.push((name, rows));
    }
    groups.insert(0, (WAITING, waiting));
    groups.push((COMING, coming_rows(on)));
    let mut side = div()
        .id("network-settings-list")
        .flex()
        .flex_col()
        .overflow_y_scroll();
    if let Some(refusal) = on.view.schedule.failed() {
        let why = design::sentence(refusal);
        let unread = format!("The coming changes could not be read: {why}");
        let retry = cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.read_schedule(cx);
        });
        let refused = design::refused("network-coming", unread, on.ladder, on.theme, retry);
        side = side.child(refused);
    }
    groups.retain(|(_, rows)| !rows.is_empty());
    side.child(rows_of(on, chosen, groups, cx))
}

fn rows_of(
    on: On,
    chosen: Option<&Place>,
    groups: Vec<(&str, Vec<Row>)>,
    cx: &mut Context<NetworkSettings>,
) -> Stateful<Div> {
    let places = groups.iter().flat_map(|(_, rows)| rows);
    let places: Vec<Place> = places.map(|row| row.place.clone()).collect();
    let stands = on.view.place();
    let active = places.iter().position(|place| *place == stands);
    let is_beside = chosen.is_some();
    let (moved, pressed) = (places.clone(), places);
    let list = design::composite(ID, Role::ListBox, super::TITLE)
        .active(active.unwrap_or_default(), moved.len())
        .on_move(
            cx.processor(move |view: &mut NetworkSettings, index: usize, _, cx| {
                let place = moved[index].clone();
                match is_beside {
                    true => view.select(place, cx),
                    false => view.point(place, cx),
                }
            }),
        )
        .on_press(cx.listener(
            move |view: &mut NetworkSettings, press: &design::Press, window, cx| {
                view.select(pressed[press.index].clone(), cx);
                let is_away = is_beside || window.touch();
                if !is_away {
                    window.focus(super::BACK);
                }
            },
        ));
    let items = list.items();
    let mut list = list.build().flex_none().flex().flex_col();
    let mut index = 0;
    for (name, rows) in groups {
        let is_counted = [WAITING, COMING].contains(&name);
        let count = is_counted.then(|| design::grouped(rows.len() as u64));
        let id = ElementId::Name(format!("network-group-{name}").into());
        let head = design::section_head(id, name, on.ladder, on.theme)
            .flex_shrink_0()
            .children(count);
        list = list.child(head);
        for shown in rows {
            list = list.child(row(on, shown, chosen, (&items, index)));
            index += 1;
        }
    }
    list
}

fn sections(on: On, place: &Place, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    match place {
        Place::Setting(Setting::Software) => software::sections(on, cx),
        Place::Setting(Setting::Following) => following::sections(on, cx),
        Place::Setting(Setting::Web) => web::sections(on, cx),
        Place::Setting(Setting::Logo) => vec![div().children(on.view.logo.clone())],
        Place::Setting(setting) => value::sections(on, *setting, cx),
        Place::Vote(id) => vote::by_itself(on, id, cx),
        Place::Coming { at, program } => coming::sections(on, *at, program, cx),
    }
}

fn pane_state(on: On, place: &Place) -> Option<(String, Option<Tone>)> {
    let waits = || (WAITING.to_owned(), Some(Tone::Warning));
    match place {
        Place::Setting(setting) => {
            let has_a_vote = !on.view.votes_at(on.network, place).is_empty();
            Some(match has_a_vote && *setting != Setting::Software {
                true => waits(),
                false => state(on, *setting),
            })
        }
        Place::Vote(id) => on.network.vote(id).map(|_| waits()),
        Place::Coming { at, program } => {
            let schedule = on.view.schedule.ready()?;
            let change = schedule.change(*at, program)?;
            let word = match schedule.is_due(change) {
                true => "Getting ready".to_owned(),
                false => format!("Lands at {}", on.network.clock.at(*at)),
            };
            Some((word, None))
        }
    }
}

pub fn pane(on: On, place: &Place, cx: &mut Context<NetworkSettings>) -> Stateful<Div> {
    let On { ladder, theme, .. } = on;
    let status = pane_state(on, place).map(|(word, tone)| match tone {
        Some(tone) => design::status("network-setting-state", word, tone, theme).into_any_element(),
        None => div()
            .text_type(ladder.secondary)
            .child(word)
            .into_any_element(),
    });
    let title = design::row_title(on.view.title(place), ladder, theme)
        .id("network-setting-title")
        .role(Role::Heading)
        .aria_level(2)
        .font_weight(FontWeight::MEDIUM);
    let line = design::status_line(title, status, None, None, ladder, theme);
    let said = on.view.said(place).iter().enumerate();
    let said = said.map(|(at, why)| {
        let line = danger(why.clone(), on).id(format!("network-problem-{at}"));
        div().child(design::alerted(line))
    });
    let mut sections = sections(on, place, cx).into_iter();
    let top = design::section(theme)
        .child(line)
        .children(sections.next())
        .children(said);
    div()
        .id("network-setting")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(top)
        .children(sections.map(|section| design::section(theme).child(section)))
}
