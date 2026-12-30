//! Network settings: a row for each setting with what it stands at, and which pane it opens.
use view::prelude::*;
use view::{Div, Stateful};

use super::list::{self, Row, State};
use super::{On, Pane, kept, link, value, vote};
use crate::network::Network;
use crate::setting::{GROUPS, Setting};
use crate::{Operations, Place, values};

const READING: Words = crate::sentences::still_reading;

type Value = fn(&Network, Setting) -> Option<String>;

/// None for a setting whose program alone can say what it stands at.
fn stands(on: On, setting: Setting, value: Value) -> Option<State> {
    let view = on.view;
    if let Some((_, at)) = values::coming(on.network, setting) {
        let at = on.network.clock.at(at);
        return Some(State::marked(say!(changes_at_at, at)));
    }
    Some(match setting {
        Setting::Following | Setting::Web => return None,
        Setting::Link => return link::stands(on),
        Setting::Logo => match (view.has_a_logo.ready(), view.has_a_logo.failed()) {
            (Some(Some(true)), _) => State::plain(say!(added)),
            (Some(_), _) => State::plain(say!(none)),
            (None, Some(_)) => State::plain(say!(not_known)),
            (None, None) => State::to_come(READING),
        },
        setting => {
            State::plain(value(on.network, setting).unwrap_or_else(|| say!(not_known).to_owned()))
        }
    })
}

fn state(on: On, setting: Setting) -> Option<State> {
    match vote::open_for(on, setting).next() {
        Some(_) => Some(State::marked(say!(in_vote))),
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
        Setting::Link => link::sections(on, cx),
        setting if setting.role().is_some() => kept::sections(on, setting),
        setting => value::sections(on, setting, cx),
    };
    let is_told_below = setting == Setting::Link;
    let state = (!is_told_below).then(|| stands(on, setting, values::stands));
    Pane {
        state: state.flatten(),
        sections,
        rows: Vec::new(),
    }
}
