//! Network settings: a row for each setting with what it stands at, and which pane it opens.
use view::prelude::*;
use view::{Div, Stateful};

use super::list::{self, Row, State};
use super::{On, Pane, following, link, value, vote, web};
use crate::network::Network;
use crate::setting::{GROUPS, Setting};
use crate::{Operations, Place, values};

const READING: Words = crate::sentences::reading;

type Value = fn(&Network, Setting) -> Option<String>;

fn stands(on: On, setting: Setting, value: Value) -> State {
    let view = on.view;
    if let Some((_, at)) = values::coming(on.network, setting) {
        return State::marked(say!(changes_at_at, at = on.network.clock.at(at)));
    }
    match setting {
        Setting::Following => {
            let following = view.following.ready().and_then(Option::as_ref);
            let caption = following.map(|following| following.caption());
            caption.map_or_else(|| State::to_come(READING), State::plain)
        }
        Setting::Link => match view.link.ready().and_then(Option::as_ref) {
            Some(link) => link::state(link.state),
            None => State::to_come(READING),
        },
        Setting::Web => match view.web.ready().and_then(Option::as_ref) {
            Some(web) => web::state(web.state),
            None => State::to_come(READING),
        },
        Setting::Logo => {
            let logo = view.logo.as_ref();
            let is_added = logo.and_then(|logo| logo.read(logo_view::Logo::is_added));
            match is_added {
                Some(true) => State::plain(say!(added)),
                Some(false) => State::plain(say!(none)),
                None => State::to_come(READING),
            }
        }
        setting => {
            State::plain(value(on.network, setting).unwrap_or_else(|| say!(not_known).to_owned()))
        }
    }
}

fn state(on: On, setting: Setting) -> State {
    match vote::open_for(on, setting).next() {
        Some(_) => State::marked(say!(in_vote)),
        None => stands(on, setting, values::in_short),
    }
}

fn row(on: On, setting: Setting) -> Row {
    Row {
        place: Place::Setting(setting),
        icon: Some(setting.icon()),
        title: setting.title().to_owned(),
        note: setting.note().to_owned(),
        state: state(on, setting),
    }
}

pub fn side(on: On, chosen: Option<&Place>, cx: &mut Context<Operations>) -> Stateful<Div> {
    let listed = on.view.listed();
    let groups = GROUPS.into_iter().map(|(id, name, settings)| {
        let listed = listed.iter().filter(|each| settings.contains(each));
        let rows: Vec<Row> = listed.map(|setting| row(on, *setting)).collect();
        (Some((id, name.said())), rows)
    });
    let groups = groups.filter(|(_, rows)| !rows.is_empty()).collect();
    list::side(on, chosen, groups, cx)
}

pub fn pane(on: On, setting: Setting, cx: &mut Context<Operations>) -> Pane {
    let sections = match setting {
        Setting::Following => following::sections(on, cx),
        Setting::Link => link::sections(on, cx),
        Setting::Web => web::sections(on, cx),
        Setting::Logo => vec![div().children(on.view.logo.clone())],
        setting => value::sections(on, setting, cx),
    };
    Pane {
        state: Some(stands(on, setting, values::stands)),
        sections,
        rows: Vec::new(),
    }
}
