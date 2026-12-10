//! Resources: every program on the rail at the first level, a program's list a level at a time, each
//! level stacked over the one it came from, which stays as a band at the left. It holds nothing: the
//! sidebar hands it the bands and lines it draws and hears each press it raises.
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::design::{self, Ladder};
use view::prelude::*;
use view::{AnyElement, Div, Stateful};

/// A level stacked in Resources: one of the rail's groups, or a program's list at its top or in one
/// of its folders, with the title its band shows and the folder's own item, if it has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stage {
    Shelf(String),
    Level {
        program: String,
        folder: Option<String>,
        title: String,
        own: Option<String>,
    },
}

/// One line of the level on top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Shelf {
        name: String,
    },
    Program {
        program: String,
        label: String,
        icon: Option<String>,
        lists: bool,
    },
    Own {
        title: String,
    },
    Folder {
        path: String,
        title: String,
    },
    Entry {
        item: String,
        title: String,
    },
    End {
        words: String,
        more: bool,
    },
}

/// A glyph Resources draws: one of the design's icons by name, or a program's own drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    Named(&'static str),
    Drawn(String),
}

/// A level under the top one, drawn as a band: its name and its glyph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Band {
    pub(crate) title: String,
    pub(crate) glyph: Glyph,
}

/// What Resources raises to the sidebar: a line pressed, a line under the pointer, a band pressed.
pub(crate) enum Raised {
    Pressed(usize),
    Hovered(usize),
    Band(usize),
}

pub(crate) type Raise = Rc<dyn Fn(&Raised, &mut Window, &mut App)>;

pub(crate) fn bands(bands: &[Band], ladder: &Ladder, theme: &Theme, raise: &Raise) -> Div {
    let theme = *theme;
    let drawn = bands.iter().enumerate().map(|(depth, band)| {
        let raise = raise.clone();
        let hovered = theme.sidebar_raised;
        div()
            .id(SharedString::from(format!("band-{depth}")))
            .w(ladder.hit)
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(design::space::SM)
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .text_color(theme.sidebar_muted)
            .cursor_pointer()
            .hover(move |style| style.bg(hovered))
            .role(view::Role::Button)
            .aria_label(format!("Back to {}", band.title))
            .focusable()
            .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                raise(&Raised::Band(depth), window, app)
            })
            .child(glyph(&band.glyph, ladder))
    });
    div().flex().flex_none().h_full().children(drawn)
}

pub(crate) fn line(
    level: &str,
    at: usize,
    line: &Line,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
) -> AnyElement {
    let id = match line {
        Line::Shelf { name } => format!("shelf-{name}"),
        Line::Program { program, .. } => format!("program-{program}"),
        Line::Own { .. } => format!("own-{level}"),
        Line::Folder { path, .. } => format!("folder-{level}/{path}"),
        Line::Entry { .. } => format!("entry-{level}-{at}"),
        Line::End { .. } => format!("fold-end-{level}"),
    };
    let row = design::sidebar_row(SharedString::from(id), active, ladder, theme);
    let row = match line {
        Line::Shelf { name } => stacks(row, &Glyph::Named("folder"), name, ladder, theme),
        Line::Program {
            label, icon, lists, ..
        } => {
            let glyph = icon.clone().map(Glyph::Drawn);
            let row = match &glyph {
                Some(glyph) => row.child(design::sidebar_lead(drawn(glyph, ladder), true, theme)),
                None => row,
            };
            let row = row.child(design::sidebar_title(label.clone(), false, theme).flex_1());
            match lists {
                true => row.child(design::chevron(ladder, theme)),
                false => row,
            }
        }
        Line::Own { title } => {
            row.child(design::sidebar_title(title.clone(), true, theme).flex_1())
        }
        Line::Folder { title, .. } => stacks(row, &Glyph::Named("folder"), title, ladder, theme),
        Line::Entry { title, .. } => {
            row.child(design::sidebar_title(title.clone(), false, theme).flex_1())
        }
        Line::End { words, .. } => row.child(design::sidebar_caption(words.clone(), theme)),
    };
    let presses = !matches!(line, Line::End { more: false, .. });
    let name = match line {
        Line::Shelf { name } => name.clone(),
        Line::Program { label, .. } => label.clone(),
        Line::Own { title } | Line::Folder { title, .. } | Line::Entry { title, .. } => {
            title.clone()
        }
        Line::End { words, .. } => words.clone(),
    };
    let (pressed, hovered) = (raise.clone(), raise.clone());
    let row = row.aria_label(name).aria_selected(active).on_hover(
        move |over: &bool, window: &mut Window, app: &mut App| {
            if *over {
                hovered(&Raised::Hovered(at), window, app)
            }
        },
    );
    let row = match presses {
        true => row.cursor_pointer().on_click(
            move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                pressed(&Raised::Pressed(at), window, app)
            },
        ),
        false => row,
    };
    design::item(row, view::Role::ListBoxOption, active).into_any_element()
}

fn stacks(
    row: Stateful<Div>,
    lead: &Glyph,
    title: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    row.child(design::sidebar_lead(drawn(lead, ladder), false, theme))
        .child(design::sidebar_title(title.to_owned(), false, theme).flex_1())
        .child(design::chevron(ladder, theme))
}

fn drawn(glyph: &Glyph, ladder: &Ladder) -> view::Svg {
    match glyph {
        Glyph::Named(name) => design::icon(name, ladder.icon_row),
        Glyph::Drawn(path) => view::svg().path(path.clone()).size(ladder.icon_row),
    }
}

fn glyph(glyph: &Glyph, ladder: &Ladder) -> view::Svg {
    drawn(glyph, ladder).flex_none()
}
