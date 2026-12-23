//! The lines the sidebar draws for Workspace and Resources, and the row an item wears there and in
//! Desk: raised while it is in front, its icon, title and unread dot. It holds nothing: the
//! sidebar hands it each line with what its item wears, and hears what it raises.
use std::rc::Rc;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{AnyElement, Div, Point, Rems, Stateful};

use crate::workspace::Holder;
use crate::{Longer, TRY_AGAIN};

const UNGROUPED: &str = "Ungrouped";

/// One line of Workspace or Resources.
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
    Folder {
        folder: u64,
        name: String,
        unfolded: bool,
        kept: bool,
    },
    Filed {
        address: String,
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
        holds: bool,
        unfolded: bool,
    },
    Entry {
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
    },
    Head(&'static str, &'static str),
    Refused(String),
    Reading(String),
    Held(Holder, String),
    More {
        list: Longer,
        asked: u32,
    },
    Naming,
    End {
        program: String,
        folder: Option<String>,
        words: String,
        failed: bool,
    },
    Ungrouped {
        program: String,
        unfolded: bool,
    },
}

impl Line {
    pub(crate) fn id(&self) -> String {
        match self {
            Line::Shelf { name, .. } => format!("shelf-{name}"),
            Line::Program { program, .. } => format!("program-{program}"),
            Line::Folder { folder, .. } => format!("folder-{folder}"),
            Line::Filed { address, .. } => format!("filed-{address}"),
            Line::Entry { program, item, .. } => format!("entry-{program}/{item}"),
            Line::Head(id, _) => format!("head-{id}"),
            Line::Held(holder, ..) => format!("held-end-{holder:?}"),
            Line::More { list, asked } => list.mark(*asked),
            Line::Naming => "folder-naming".to_owned(),
            Line::Refused(_) => "workspace-refused".to_owned(),
            Line::Reading(id) => id.clone(),
            Line::End { program, .. } => format!("fold-end-{program}"),
            Line::Ungrouped { program, .. } => format!("ungrouped-{program}"),
        }
    }

    pub(crate) fn opens_a_group(&self) -> bool {
        matches!(
            self,
            Line::Shelf { .. } | Line::Folder { .. } | Line::Ungrouped { .. } | Line::Naming
        )
    }
}

/// Where a held line would land, drawn on the line it lands next to: above it, below it or inside
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Above,
    Below,
    Inside,
}

/// What an item's row shows of the item: whether it is in front, whether it is unread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wears {
    pub(crate) front: bool,
    pub(crate) unread: bool,
}

/// What a line raises: hovered, folded, its menu asked for, drawn, or its list scrolled near where
/// it goes on.
pub(crate) enum Raised {
    Hovered(usize),
    Folded(usize),
    Menu(usize, Point<Pixels>),
    Drawn(usize, Bounds<Pixels>),
    Reached(Longer, u32),
}

/// An item a line names: its program, its item and the title the line shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picked {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
}

pub(crate) fn picked(line: &Line) -> Option<Picked> {
    match line {
        Line::Filed {
            program,
            item,
            title,
            ..
        }
        | Line::Entry {
            program,
            item,
            title,
            ..
        } => Some(Picked {
            program: program.clone(),
            item: item.clone(),
            title: title.clone(),
        }),
        _ => None,
    }
}

pub(crate) type Raise = Rc<dyn Fn(&Raised, &mut Window, &mut App)>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn line(
    at: usize,
    depth: usize,
    line: &Line,
    active: bool,
    landing: Option<Mark>,
    gap: bool,
    wears: Wears,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
    spot: Option<usize>,
    items: &design::Items,
    page: Rems,
) -> AnyElement {
    let id = line.id();
    let row = match line {
        Line::More { list, asked } => {
            let (raised, reached) = (raise.clone(), Raised::Reached(list.clone(), *asked));
            let near = move |_: &Bounds<Pixels>, window: &mut Window, app: &mut App| {
                raised(&reached, window, app)
            };
            return more(id, depth, page, ladder, theme, near).into_any_element();
        }
        Line::Head(id, label) => {
            let head = design::section_head(*id, *label, ladder, theme);
            let drawn = raise.clone();
            let placed = sensor(format!("bounds-head-{id}"), div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(
                    move |bounds: &Bounds<Pixels>, window: &mut Window, app: &mut App| {
                        drawn(&Raised::Drawn(at, *bounds), window, app)
                    },
                );
            let head = div()
                .id(SharedString::from(line.id()))
                .relative()
                .child(head)
                .child(placed);
            let head = design::sidebar_gap(marked(head, landing, theme), gap);
            return head.into_any_element();
        }
        Line::Naming => return div().into_any_element(),
        Line::Shelf { name, unfolded } => folder(
            id.clone(),
            name,
            *unfolded,
            false,
            depth,
            active,
            ladder,
            theme,
        ),
        Line::Folder {
            name,
            unfolded,
            kept,
            ..
        } => folder(
            id.clone(),
            name,
            *unfolded,
            *kept,
            depth,
            active,
            ladder,
            theme,
        ),
        Line::Ungrouped { unfolded, .. } => folder(
            id.clone(),
            UNGROUPED,
            *unfolded,
            false,
            depth,
            active,
            ladder,
            theme,
        ),
        Line::Program {
            label,
            icon,
            lists,
            unfolded,
            ..
        } => {
            let row = indented(
                design::sidebar_row(id.clone(), active, ladder, theme),
                depth,
            );
            let row = titled(row, icon, None, label, true, ladder, theme);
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
        Line::Filed {
            title,
            icon,
            holds,
            unfolded,
            ..
        } => match holds {
            true => {
                let folds = raise.clone();
                let body = opens(&id);
                let fold = div()
                    .id(SharedString::from(format!("{id}-folds")))
                    .role(view::Role::Button)
                    .aria_label(match unfolded {
                        true => "Fold",
                        false => "Unfold",
                    })
                    .cursor_pointer()
                    .consumes_click()
                    .child(design::sidebar_fold(
                        format!("{id}-fold"),
                        *unfolded,
                        ladder,
                        theme,
                    ))
                    .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                        folds(&Raised::Folded(at), window, app)
                    });
                item_row(id.clone(), wears, active, depth, ladder, theme)
                    .aria_expanded(*unfolded)
                    .child(face(body, &id, icon, None, title, wears, ladder, theme))
                    .child(fold)
            }
            false => item(&id, icon, title, wears, depth, active, ladder, theme),
        },
        Line::Entry { title, icon, .. } => {
            item(&id, icon, title, wears, depth, active, ladder, theme)
        }
        Line::Held(_, words)
        | Line::End {
            words,
            failed: true,
            ..
        } => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(
            design::sidebar_caption(words.clone(), theme)
                .text_type(ladder.caption)
                .flex_1()
                .min_w_0(),
        )
        .child(
            design::sidebar_caption(TRY_AGAIN, theme)
                .text_type(ladder.caption)
                .flex_none()
                .text_color(theme.sidebar_foreground),
        ),
        Line::End { words, .. } | Line::Refused(words) => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(design::sidebar_caption(words.clone(), theme).text_type(ladder.caption)),
        Line::Reading(_) => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(design::spinner_after(
            design::sidebar_caption(crate::LOADING, theme)
                .text_type(ladder.caption)
                .id("sidebar-reading"),
            crate::LOADING,
            theme,
        )),
    };
    let name = match line {
        Line::Shelf { name, .. } | Line::Folder { name, .. } => name.clone(),
        Line::Program { label, .. } => label.clone(),
        Line::Filed { title, .. } | Line::Entry { title, .. } => title.clone(),
        Line::Held(_, words)
        | Line::End {
            words,
            failed: true,
            ..
        } => format!("{TRY_AGAIN}: {words}"),
        Line::End { words, .. } | Line::Refused(words) => words.clone(),
        Line::Head(_, label) => (*label).to_owned(),
        Line::Ungrouped { .. } => UNGROUPED.to_owned(),
        Line::Naming => String::new(),
        Line::Reading(_) | Line::More { .. } => crate::LOADING.to_owned(),
    };
    let (hovered, drawn, menu) = (raise.clone(), raise.clone(), raise.clone());
    let hovers = !ladder.touch;
    let placed = sensor(format!("bounds-{id}"), div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(
            move |bounds: &Bounds<Pixels>, window: &mut Window, app: &mut App| {
                drawn(&Raised::Drawn(at, *bounds), window, app)
            },
        );
    let row = design::sidebar_gap(marked(row, landing, theme), gap);
    let row = row
        .relative()
        .child(placed)
        .aria_label(name)
        .aria_selected(wears.front)
        .on_hover(move |over: &bool, window: &mut Window, app: &mut App| {
            if *over & hovers {
                hovered(&Raised::Hovered(at), window, app)
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window: &mut Window, app: &mut App| {
                menu(&Raised::Menu(at, event.position), window, app)
            },
        );
    match spot {
        Some(spot) => items.item(spot, row.cursor_pointer(), view::Role::ListBoxOption),
        None => design::item(row, view::Role::ListBoxOption, active),
    }
    .into_any_element()
}

pub(crate) fn more(
    id: String,
    depth: usize,
    page: Rems,
    ladder: &Ladder,
    theme: &Theme,
    near: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let page_above = sensor(format!("{id}-near"), div().size_full())
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(page)
        .on_bounds(near);
    let row = indented(design::sidebar_row(id, false, ladder, theme), depth)
        .relative()
        .aria_label(crate::LOADING)
        .aria_selected(false)
        .child(design::sidebar_caption(crate::LOADING, theme).text_type(ladder.caption))
        .child(page_above);
    design::item(row, view::Role::ListBoxOption, false)
}

fn marked<E: Styled>(line: E, landing: Option<Mark>, theme: &Theme) -> E {
    match landing {
        Some(Mark::Above) => line.border_t_2().border_color(theme.accent),
        Some(Mark::Below) => line.border_b_2().border_color(theme.accent),
        Some(Mark::Inside) => line.border_2().border_color(theme.accent),
        None => line,
    }
}

fn kept_mark(id: &str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let lock = design::icon("lock", ladder.icon_row);
    div()
        .id(SharedString::from(format!("{id}-kept")))
        .child(design::sidebar_lead(lock, false, theme))
}

#[allow(clippy::too_many_arguments)]
fn folder(
    id: String,
    name: &str,
    unfolded: bool,
    kept: bool,
    depth: usize,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let row = design::sidebar_folder(id.clone(), active, depth, ladder, theme);
    let row = match kept {
        true => row.aria_description("Only you can read what is here"),
        false => row,
    };
    let named = design::sidebar_folder_name(name.to_owned(), ladder.touch, theme);
    let row = match ladder.touch {
        true => {
            let glyph = design::icon("folder", ladder.icon_row);
            row.child(design::sidebar_lead(glyph, true, theme))
                .child(named.text_type(ladder.body))
        }
        false => row.child(named),
    };
    row.aria_expanded(unfolded)
        .children(kept.then(|| kept_mark(&id, ladder, theme)))
        .child(design::sidebar_fold(
            format!("{id}-fold"),
            unfolded,
            ladder,
            theme,
        ))
}

#[allow(clippy::too_many_arguments)]
fn item(
    id: &str,
    icon: &Option<String>,
    title: &str,
    wears: Wears,
    depth: usize,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let body = face(opens(id), id, icon, None, title, wears, ladder, theme);
    item_row(id.to_owned(), wears, active, depth, ladder, theme).child(body)
}

fn opens(id: &str) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{id}-opens")))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .cursor_pointer()
}

pub(crate) fn item_row(
    id: impl Into<SharedString>,
    wears: Wears,
    active: bool,
    depth: usize,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let row = design::sidebar_row(id.into(), wears.front | active, ladder, theme);
    indented(row, depth)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn face<E: ParentElement>(
    into: E,
    key: &str,
    icon: &Option<String>,
    place: Option<&str>,
    title: &str,
    wears: Wears,
    ladder: &Ladder,
    theme: &Theme,
) -> E {
    let strong = wears.front | wears.unread;
    let place = place.map(|name| {
        design::sidebar_title(format!("{name} /"), false, theme)
            .text_type(ladder.body)
            .id(SharedString::from(format!("place-{key}")))
            .text_color(theme.faint)
            .flex_none()
    });
    let into = titled(into, icon, place, title, strong, ladder, theme);
    match wears.unread {
        true => {
            let dot = SharedString::from(format!("unread-{key}"));
            into.child(design::sidebar_mark(dot, None, theme))
        }
        false => into,
    }
}

pub(crate) fn titled<E: ParentElement>(
    into: E,
    icon: &Option<String>,
    place: Option<Stateful<Div>>,
    title: &str,
    strong: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> E {
    let into = match icon {
        Some(icon) => {
            let drawn = view::svg()
                .path(icon.clone())
                .size(ladder.icon_row)
                .flex_none();
            into.child(design::sidebar_lead(drawn, strong, theme))
        }
        None => into,
    };
    let named = design::sidebar_title(title.to_owned(), strong, theme)
        .text_type(ladder.body)
        .min_w_0();
    let Some(place) = place else {
        return into.child(named.flex_1());
    };
    into.child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child(place)
            .child(named),
    )
}

fn indented(row: Stateful<Div>, depth: usize) -> Stateful<Div> {
    match depth {
        0 => row,
        depth => row.pl(design::sidebar_indent(depth)),
    }
}
