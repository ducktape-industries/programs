//! The list a screen keeps at its side: one Tab stop, a row for each vote or setting, and which pane
//! each opens.
use view::design::{Items, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use super::On;
use crate::{Operations, Place};

pub const ID: &str = "network-list";

/// A group's head: its id, and its name.
pub type Head = (&'static str, &'static str);

/// A vote for several things names them, so its title may need a second line.
const TITLE_LINES: usize = 2;

/// How something stands, with a dot where the reader has something to do or something is on its way.
/// A vote's is a word or two; a setting's may be a sentence, which breaks within its line.
pub struct State {
    pub word: String,
    pub tone: Option<Tone>,
    is_read: bool,
}

pub struct Row {
    pub place: Place,
    pub icon: Option<&'static str>,
    pub title: String,
    pub note: String,
    pub state: Option<State>,
}

impl State {
    pub fn plain(word: impl Into<String>) -> Self {
        Self {
            word: word.into(),
            tone: None,
            is_read: true,
        }
    }

    pub fn to_come(word: impl Into<String>) -> Self {
        Self {
            is_read: false,
            ..Self::plain(word)
        }
    }

    pub fn marked(word: impl Into<String>) -> Self {
        Self {
            tone: Some(Tone::Warning),
            ..Self::plain(word)
        }
    }

    pub fn shown(self, id: impl Into<ElementId>, on: On) -> AnyElement {
        match (self.is_read, self.tone) {
            (false, _) => design::reading(id, self.word, on.theme).into_any_element(),
            (true, Some(tone)) => design::status(id, self.word, tone, on.theme).into_any_element(),
            (true, None) => div()
                .flex_none()
                .max_w_full()
                .text_type(on.ladder.secondary)
                .text_color(on.theme.muted)
                .child(self.word)
                .into_any_element(),
        }
    }
}

pub fn head(on: On, (id, name): Head) -> Stateful<Div> {
    design::section_head(id, name, on.ladder, on.theme).flex_shrink_0()
}

fn key(place: &Place) -> String {
    match place {
        Place::Setting(setting) => setting.key().to_owned(),
        Place::Vote(id) => format!("vote-{id}"),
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
    let word = shown.state.as_ref().map(|state| state.word.clone());
    let heard = design::heard([
        shown.title.clone(),
        word.unwrap_or_default(),
        shown.note.clone(),
    ]);
    let id = ElementId::Name(format!("network-state-{key}").into());
    let status = shown.state.map(|state| state.shown(id, on));
    let title = design::row_title(shown.title, ladder, theme);
    let title = match ladder.narrow {
        true => title,
        false => title.whitespace_normal().line_clamp(TITLE_LINES),
    };
    let is_setting = matches!(shown.place, Place::Setting(_));
    let head = design::wraps(div().flex(), ladder)
        .when(is_setting, |head| head.flex_wrap())
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .child(div().min_w_0().child(title))
        .children(status);
    let words = design::row_words(head)
        .min_w(px(0.))
        .when(!is_setting, |row| {
            row.child(design::row_caption(shown.note, ladder, theme))
        });
    let icon = shown.icon;
    let lead = icon.map(|icon| design::icon(icon, ladder.icon_row).text_color(theme.muted));
    let row = design::row(ElementId::Name(key.into()), ladder, theme)
        .when(!is_setting, |row| row.min_h(ladder.row_tall).items_start())
        .flex_none()
        .children(lead.map(design::lead))
        .child(words)
        .when(is_setting, |row| row.child(design::chevron(ladder, theme)));
    let row = design::pressed(row, ladder)
        .when(is_picked, |row| row.bg(theme.accent_soft))
        .aria_label(heard)
        .aria_selected(is_picked);
    items.item(index, row, Role::ListBoxOption)
}

/// The rows of a screen, in groups with a head each, or in one with none.
pub fn side(
    on: On,
    chosen: Option<&Place>,
    groups: Vec<(Option<Head>, Vec<Row>)>,
    cx: &mut Context<Operations>,
) -> Stateful<Div> {
    let places = groups.iter().flat_map(|(_, rows)| rows);
    let places: Vec<Place> = places.map(|row| row.place.clone()).collect();
    let stands = on.view.place();
    let active = places
        .iter()
        .position(|place| Some(place) == stands.as_ref());
    let is_beside = chosen.is_some();
    let (moved, pressed) = (places.clone(), places);
    let name = match on.view.screen {
        crate::Screen::Votes => say!(operations),
        crate::Screen::Settings => say!(settings_list),
    };
    let list = design::composite(ID, Role::ListBox, name)
        .active(active.unwrap_or_default(), moved.len())
        .on_move(
            cx.processor(move |view: &mut Operations, index: usize, _, cx| {
                let place = moved[index].clone();
                match is_beside {
                    true => view.select(place, cx),
                    false => view.point(place, cx),
                }
            }),
        )
        .on_press(cx.listener(
            move |view: &mut Operations, press: &design::Press, window, cx| {
                view.select(pressed[press.index].clone(), cx);
                let is_away = is_beside | window.touch();
                if !is_away {
                    window.focus(super::BACK);
                }
            },
        ));
    let items = list.items();
    let mut list = list.build().flex_none().flex().flex_col();
    let mut index = 0;
    for (name, rows) in groups {
        let head = name.map(|name| head(on, name));
        list = list.children(head);
        for shown in rows {
            list = list.child(row(on, shown, chosen, (&items, index)));
            index += 1;
        }
    }
    div()
        .id("network-side")
        .flex()
        .flex_col()
        .when(on.view.screen == crate::Screen::Votes, |side| {
            side.overflow_y_scroll()
        })
        .child(list)
}
