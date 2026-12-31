//! What the Nodes panes add to the kit: a table row that keeps its first columns on a phone and is
//! read down where no column fits, a split bar of two shares and the tone a member's state reads in.
use view::design::{Column, Ladder, Tone, WidthClass};
use view::prelude::*;
use view::{Div, Stateful};

use crate::row::Status;
use crate::{Nodes, words};

/// What a cell of a table holds: words, a node by the short form of its key, or programs, drawn by
/// the last part of their names, which tells them apart where the column cuts them, and read whole.
pub(super) enum Cell {
    Words(String),
    Key(String),
    Programs(Vec<String>),
}

impl Cell {
    fn read(&self) -> String {
        match self {
            Self::Words(words) => words.clone(),
            Self::Key(key) => design::spelled(key),
            Self::Programs(programs) => programs.join(", "),
        }
    }

    fn drawn(self) -> AnyElement {
        match self {
            Self::Words(words) => words.into_any_element(),
            Self::Key(key) => design::mono(key).into_any_element(),
            Self::Programs(programs) => words::short_names(&programs).into_any_element(),
        }
    }
}

/// The columns a table is drawn in, or none where each row is read down instead.
#[derive(Clone, Copy)]
pub(super) struct Columns<'a> {
    names: &'a [&'static str],
    shown: Option<usize>,
}

impl<'a> Columns<'a> {
    pub(super) fn of(names: &'a [&'static str], wide: usize, ladder: &Ladder, cx: &App) -> Self {
        let rem = cx.rem_size();
        let is_compact =
            cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Compact);
        let (shown, is_read_down) = match ladder.touch {
            true => (wide, ladder.narrow),
            false => (names.len(), is_compact),
        };
        Self {
            names,
            shown: (!is_read_down).then_some(shown),
        }
    }
}

pub(super) fn table_head(
    id: &'static str,
    columns: Columns,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let shown = columns.shown?;
    let head = design::table_head(ladder, theme).id(id).min_h(ladder.row);
    let names = columns.names.iter().map(|name| (*name).into_any_element());
    Some(head.children(across(names, shown)))
}

pub(super) fn table_row(
    id: String,
    columns: Columns,
    cells: Vec<Cell>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let read = columns.names.iter().zip(&cells);
    let read = read.map(|(name, cell)| format!("{name} {}", cell.read()));
    let read: Vec<String> = read.collect();
    let line = design::table_row(ElementId::Name(id.into()), ladder, theme);
    let line = design::read_as(line, read.join(", "));
    let Some(shown) = columns.shown else {
        return line
            .h_auto()
            .py(design::space::XS)
            .child(down(columns.names, cells, theme));
    };
    line.children(across(cells.into_iter().map(Cell::drawn), shown))
}

fn across(cells: impl Iterator<Item = AnyElement>, shown: usize) -> impl Iterator<Item = Div> {
    cells.take(shown).enumerate().map(|(index, cell)| {
        let share = if index == 0 { FIRST } else { 1. };
        design::cell(Column::Share(share), cell)
    })
}

fn down(names: &[&'static str], cells: Vec<Cell>, theme: &Theme) -> Div {
    let mut column = div().flex().flex_col().flex_1().min_w_0();
    for (index, (name, cell)) in names.iter().zip(cells).enumerate() {
        let name = div().text_color(theme.muted).child(*name);
        column = column.child(match index {
            0 => div().child(cell.drawn()),
            _ => div()
                .flex()
                .flex_wrap()
                .gap_x(design::space::SM)
                .child(name)
                .child(cell.drawn()),
        });
    }
    column
}

pub(super) fn title(id: &'static str, title: Div) -> Stateful<Div> {
    title.id(id).role(Role::Heading).aria_level(2)
}

pub(super) fn unread(id: &'static str, words: String, theme: &Theme) -> Stateful<Div> {
    design::announced(design::quiet(words, theme).id(id))
}

#[derive(Clone, Copy)]
pub(super) enum Elsewhere {
    Software,
    NetworkSettings,
    /// About this network, from beside what they hold back.
    WhatHoldsItBack,
    /// Where the network's files are kept.
    Storage,
    /// The screen of whatever runs builds on a computer, where what they use of it shows.
    Runner,
}

fn link(view: &Nodes, place: Elsewhere) -> Option<String> {
    let seats = &view.seats;
    let (seat, path): (&view::Seat, &[&str]) = match place {
        Elsewhere::Software => (&seats.software, &[]),
        Elsewhere::NetworkSettings | Elsewhere::WhatHoldsItBack => (&seats.votes, &["settings"]),
        Elsewhere::Storage => (&seats.blobs, &[]),
        Elsewhere::Runner => (&seats.runner, &[]),
    };
    seat.mint(view.chain.as_deref()?, path)
}

/// The app's own page in Software, whose route is the id it runs by.
pub(super) fn link_to_app(view: &Nodes, app: &str) -> Option<String> {
    let path = software_trait::page_of(app);
    view.seats.software.mint(view.chain.as_deref()?, &path)
}

/// A page of Nodes itself, for a press that Back returns from to where it was.
pub(super) fn link_here(view: &Nodes, path: &[&str]) -> Option<String> {
    ducklink::mint(view.chain.as_deref()?, halo_contract::PROGRAM, path)
}

pub(super) fn opens(
    view: &Nodes,
    place: Elsewhere,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + use<>>> {
    let (id, label) = match place {
        Elsewhere::Software => ("nodes-to-software", say!(open_software)),
        Elsewhere::NetworkSettings => ("nodes-to-network-settings", say!(open_network_settings)),
        Elsewhere::WhatHoldsItBack => ("nodes-to-what-holds-it-back", say!(open_network_settings)),
        Elsewhere::Storage => ("nodes-to-storage", say!(open_storage)),
        Elsewhere::Runner => ("nodes-to-runner", say!(see_what_is_used)),
    };
    let link = link(view, place)?;
    Some(design::open_button(id, label, link, ladder, theme))
}

const FIRST: f32 = 1.6;

pub(super) fn split(
    id: impl Into<ElementId>,
    label: &'static str,
    parts: [f32; 2],
    reading: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let [first, second] = parts.map(|part| part.clamp(0., 1.));
    let free = (1. - first - second).max(0.);
    let track = design::share_track(id, theme)
        .child(design::share_part(first).bg(theme.foreground))
        .child(design::share_part(second).bg(theme.muted))
        .child(design::share_part(free));
    design::share_row(label, track, reading, ladder, theme)
}

pub(super) fn share(part: u64, whole: u64) -> f32 {
    match whole {
        0 => 0.,
        whole => (part as f64 / whole as f64) as f32,
    }
}

pub(super) fn tone(status: &Status, answering: bool) -> Tone {
    if !answering {
        return Tone::Quiet;
    }
    match status {
        Status::InSync => Tone::Good,
        Status::Behind(_) => Tone::Warning,
        Status::Quiet { .. } => Tone::Danger,
        Status::Blank => Tone::Quiet,
    }
}
