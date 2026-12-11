//! Resources: every program on the rail at the first level, a program's list unfolding under it in
//! place and each of its folders the same, the lines above staying as they were. It holds nothing:
//! the sidebar hands it the lines it draws and hears each press it raises.
use std::rc::Rc;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{AnyElement, Div, Stateful};

/// One line of Resources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Shelf {
        name: String,
        unfolded: bool,
    },
    Program {
        program: String,
        label: String,
        icon: Option<String>,
        lists: bool,
        unfolded: bool,
    },
    Own {
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
    },
    Folder {
        program: String,
        path: String,
        title: String,
        unfolded: bool,
    },
    Entry {
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
    },
    End {
        program: String,
        folder: Option<String>,
        words: String,
        more: bool,
    },
}

/// What Resources raises to the sidebar: a line pressed, a line under the pointer.
pub(crate) enum Raised {
    Pressed(usize),
    Hovered(usize),
}

pub(crate) type Raise = Rc<dyn Fn(&Raised, &mut Window, &mut App)>;

pub(crate) fn line(
    at: usize,
    depth: usize,
    line: &Line,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
) -> AnyElement {
    let id = match line {
        Line::Shelf { name, .. } => format!("shelf-{name}"),
        Line::Program { program, .. } => format!("program-{program}"),
        Line::Own { program, item, .. } => format!("own-{program}/{item}"),
        Line::Folder { program, path, .. } => format!("folder-{program}/{path}"),
        Line::Entry { program, item, .. } => format!("entry-{program}/{item}"),
        Line::End {
            program, folder, ..
        } => match folder {
            None => format!("fold-end-{program}"),
            Some(path) => format!("fold-end-{program}/{path}"),
        },
    };
    let row = match line {
        Line::Shelf { name, unfolded } => folder(id, name, *unfolded, depth, active, ladder, theme),
        Line::Folder {
            title, unfolded, ..
        } => folder(id, title, *unfolded, depth, active, ladder, theme),
        Line::Program {
            label,
            icon,
            lists,
            unfolded,
            ..
        } => {
            let row = item(id.clone(), icon, label, true, depth, active, ladder, theme);
            match lists {
                true => row.aria_expanded(*unfolded).child(design::sidebar_fold(
                    format!("{id}-fold"),
                    *unfolded,
                    ladder,
                    theme,
                )),
                false => row,
            }
        }
        Line::Own { title, icon, .. } => item(id, icon, title, true, depth, active, ladder, theme),
        Line::Entry { title, icon, .. } => {
            item(id, icon, title, false, depth, active, ladder, theme)
        }
        Line::End { words, .. } => indented(design::sidebar_row(id, active, ladder, theme), depth)
            .child(design::sidebar_caption(words.clone(), theme)),
    };
    let presses = !matches!(line, Line::End { more: false, .. });
    let name = match line {
        Line::Shelf { name, .. } => name.clone(),
        Line::Program { label, .. } => label.clone(),
        Line::Own { title, .. } | Line::Folder { title, .. } | Line::Entry { title, .. } => {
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

fn folder(
    id: String,
    name: &str,
    unfolded: bool,
    depth: usize,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::sidebar_folder(id.clone(), active, depth, ladder, theme)
        .aria_expanded(unfolded)
        .child(design::sidebar_folder_name(name.to_owned(), false, theme))
        .child(design::sidebar_fold(
            format!("{id}-fold"),
            unfolded,
            ladder,
            theme,
        ))
}

#[allow(clippy::too_many_arguments)]
fn item(
    id: String,
    icon: &Option<String>,
    title: &str,
    strong: bool,
    depth: usize,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let row = indented(design::sidebar_row(id, active, ladder, theme), depth);
    let row = match icon {
        Some(icon) => {
            let drawn = view::svg()
                .path(icon.clone())
                .size(ladder.icon_row)
                .flex_none();
            row.child(design::sidebar_lead(drawn, strong, theme))
        }
        None => row,
    };
    row.child(
        design::sidebar_title(title.to_owned(), strong, theme)
            .flex_1()
            .min_w_0(),
    )
}

fn indented(row: Stateful<Div>, depth: usize) -> Stateful<Div> {
    match depth {
        0 => row,
        depth => row.pl(design::sidebar_indent(depth)),
    }
}
