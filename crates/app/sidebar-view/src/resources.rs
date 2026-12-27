//! The lines the sidebar draws for Workspace, Resources and the groups of Desk, and the row an item
//! wears in all three: raised while it is in front, its icon, title and unread dot. It holds
//! nothing: the sidebar hands it each line as it shows (`Shown`), and hears what it raises.
use std::rc::Rc;

use view::design::{self, Ladder, placeholder};
use view::prelude::*;
use view::{Div, Point, Rems, Stateful, relative};

use crate::workspace::Holder;
use crate::{Longer, words};

const NOTHING: Words = Words::new("Nothing here", "비어 있습니다");
const DESK_GROUP: &str = "desk-group-";
const FOLDER: &str = "folder-";

/// One line of Workspace or Resources, or the head of a group of Desk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Group {
        name: String,
        unfolded: bool,
        hides_unread: bool,
    },
    Shelf {
        name: String,
        unfolded: bool,
    },
    Program {
        program: String,
        label: String,
        icon: Option<String>,
        on_desk: bool,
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
        title: Option<String>,
        icon: Option<String>,
        holds: bool,
        unfolded: bool,
        ended: bool,
    },
    Entry {
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
    },
    Head(&'static str, Words),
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
    Nothing {
        program: String,
    },
}

impl Line {
    pub(crate) fn id(&self) -> String {
        match self {
            Line::Group { name, .. } => desk_group_id(name),
            Line::Shelf { name, .. } => format!("shelf-{name}"),
            Line::Program { program, .. } => format!("program-{program}"),
            Line::Folder { folder, .. } => folder_id(*folder),
            Line::Filed { address, .. } => filed_id(address),
            Line::Entry { program, item, .. } => format!("entry-{program}/{item}"),
            Line::Head(id, _) => format!("head-{id}"),
            Line::Held(holder, ..) => format!("held-end-{holder:?}"),
            Line::More { list, asked } => list.mark(*asked),
            Line::Naming => "folder-naming".to_owned(),
            Line::Refused(_) => "workspace-refused".to_owned(),
            Line::Reading(id) => id.clone(),
            Line::End { program, .. } => format!("fold-end-{program}"),
            Line::Ungrouped { program, .. } => format!("ungrouped-{program}"),
            Line::Nothing { program } => format!("nothing-{program}"),
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Line::Group { name, .. } | Line::Shelf { name, .. } | Line::Folder { name, .. } => {
                name.clone()
            }
            Line::Program { label, .. } => label.clone(),
            Line::Filed { title, .. } => title.clone().unwrap_or_else(|| words::READING.to_owned()),
            Line::Entry { title, .. } => title.clone(),
            Line::Held(_, words)
            | Line::End {
                words,
                failed: true,
                ..
            } => format!("{}: {words}", design::TRY_AGAIN),
            Line::Refused(words) => format!("{}: {words}", design::DISMISS),
            Line::End { words, .. } => words.clone(),
            Line::Head(_, label) => (*label).to_owned(),
            Line::Ungrouped { .. } => words::UNGROUPED.to_owned(),
            Line::Nothing { .. } => NOTHING.to_owned(),
            Line::Naming => String::new(),
            Line::Reading(_) | Line::More { .. } => words::READING.to_owned(),
        }
    }

    pub(crate) fn opens_a_group(&self) -> bool {
        matches!(
            self,
            Line::Group { .. }
                | Line::Shelf { .. }
                | Line::Folder { .. }
                | Line::Ungrouped { .. }
                | Line::Naming
        )
    }
}

pub(crate) fn desk_group_id(name: &str) -> String {
    format!("{DESK_GROUP}{name}")
}

pub(crate) fn desk_group(id: &str) -> Option<&str> {
    id.strip_prefix(DESK_GROUP)
}

pub(crate) fn folder_id(folder: u64) -> String {
    format!("{FOLDER}{folder}")
}

pub(crate) fn folder_of(id: &str) -> Option<u64> {
    id.strip_prefix(FOLDER)?.parse().ok()
}

pub(crate) fn filed_id(address: &str) -> String {
    format!("filed-{address}")
}

/// What an item's row shows of the item: whether it is in front, whether it is unread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wears {
    pub(crate) front: bool,
    pub(crate) unread: bool,
}

/// How a row stands in its list: how deep, whether the pointer or a key is on it, whether it is the
/// one the list's focus speaks of, and whether a gap parts it from the row above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stands {
    pub(crate) depth: usize,
    pub(crate) active: bool,
    pub(crate) leads: bool,
    pub(crate) gap: bool,
}

/// All a line draws, so it is lowered again only once one of these moved. `address` is what it is
/// carried by, which names the network and so comes later than the line where that is not known yet.
/// `of` is what a filed line's program is called, or App on an app's own, which only a screen reader
/// says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) line: Line,
    pub(crate) address: Option<String>,
    pub(crate) of: Option<String>,
    pub(crate) wears: Wears,
    pub(crate) stands: Stands,
}

/// What a line raises: hovered, folded, its program's own view opened, its program put on Desk or
/// taken off, or its menu asked for.
pub(crate) enum Raised {
    Hovered,
    Folded,
    Opened,
    Put,
    Menu(Point<Pixels>),
}

/// An item a line names: its program, its item and the title the line shows, empty until read.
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
        } => Some(Picked {
            program: program.clone(),
            item: item.clone(),
            title: title.clone().unwrap_or_default(),
        }),
        Line::Entry {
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

pub(crate) fn line(shown: &Shown, ladder: &Ladder, theme: &Theme, raise: &Raise) -> Stateful<Div> {
    let Shown {
        line,
        wears,
        stands,
        ..
    } = shown;
    let (wears, stands) = (*wears, *stands);
    let (depth, active) = (stands.depth, stands.active);
    let id = line.id();
    let row = match line {
        Line::Head(head, label) => {
            let head = design::section_head(*head, *label, ladder, theme);
            let head = div().id(SharedString::from(id)).child(head);
            return design::sidebar_gap(head, stands.gap);
        }
        Line::Naming | Line::More { .. } => return div().id(SharedString::from(id)),
        Line::Group {
            name,
            unfolded,
            hides_unread,
        } => {
            let dot = SharedString::from(format!("unread-{id}"));
            let mark = hides_unread.then(|| design::sidebar_mark(dot, None, theme));
            folder(
                id.clone(),
                name,
                *unfolded,
                mark,
                Some(gear(&id, name, ladder, theme, raise)),
                depth,
                active,
                ladder,
                theme,
            )
        }
        Line::Shelf { name, unfolded } => folder(
            id.clone(),
            name,
            *unfolded,
            None,
            None,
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
        } => {
            let mark = kept.then(|| standing_mark(format!("{id}-kept"), "lock", ladder, theme));
            let row = folder(
                id.clone(),
                name,
                *unfolded,
                mark,
                None,
                depth,
                active,
                ladder,
                theme,
            );
            match kept {
                true => row.aria_description(says!(
                    "Only you can read what is here",
                    "여기 있는 내용은 나만 읽을 수 있습니다"
                )),
                false => row,
            }
        }
        Line::Ungrouped { unfolded, .. } => folder(
            id.clone(),
            &words::UNGROUPED,
            *unfolded,
            None,
            None,
            depth,
            active,
            ladder,
            theme,
        ),
        Line::Program {
            label,
            icon,
            on_desk,
            lists,
            unfolded,
            ..
        } => {
            let row = indented(
                design::sidebar_row(id.clone(), active, ladder, theme),
                depth,
            );
            let row = titled(row, icon, None, Some(label.as_str()), true, ladder, theme);
            let ends = ends().child(put(&id, label, *on_desk, ladder, theme, raise));
            match lists {
                true => {
                    let door = door(&id, label, ladder, theme, raise);
                    let fold = design::sidebar_fold(format!("{id}-fold"), *unfolded, ladder, theme);
                    row.aria_expanded(*unfolded)
                        .child(ends.child(door).child(fold))
                }
                false => {
                    let blank = || div().size(ladder.hit).flex_none();
                    row.child(ends.child(blank()).child(blank()))
                }
            }
        }
        Line::Filed {
            title,
            icon,
            holds,
            unfolded,
            ended,
            ..
        } => match holds {
            true => {
                let archived = ended
                    .then(|| standing_mark(format!("{id}-archived"), "archive", ladder, theme));
                let title = title.as_deref();
                let folds = raise.clone();
                let body = opens(&id);
                let fold = div()
                    .id(SharedString::from(format!("{id}-folds")))
                    .role(view::Role::Button)
                    .aria_label(match unfolded {
                        true => says!("Fold", "접기"),
                        false => says!("Unfold", "펼치기"),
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
                        folds(&Raised::Folded, window, app)
                    });
                item_row(id.clone(), wears, active, depth, ladder, theme)
                    .aria_expanded(*unfolded)
                    .child(face(body, &id, icon, None, title, wears, ladder, theme))
                    .children(archived)
                    .child(fold)
            }
            false => {
                let title = title.as_deref();
                item(&id, icon, title, wears, depth, active, ladder, theme)
            }
        },
        Line::Entry { title, icon, .. } => {
            let title = Some(title.as_str());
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
        .child(whole(words, ladder, theme))
        .child(
            design::sidebar_caption(design::TRY_AGAIN, ladder, theme)
                .text_type(ladder.caption)
                .flex_none()
                .text_color(theme.sidebar_foreground),
        ),
        Line::Refused(words) => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(whole(words, ladder, theme))
        .child(
            design::icon("x", ladder.icon_row)
                .flex_none()
                .text_color(theme.sidebar_muted),
        ),
        Line::End { words, .. } => indented(design::sidebar_line(id.clone(), ladder, theme), depth)
            .child(whole(words, ladder, theme)),
        Line::Nothing { .. } => indented(design::sidebar_line(id.clone(), ladder, theme), depth)
            .child(design::sidebar_caption(NOTHING, ladder, theme).text_type(ladder.caption)),
        Line::Reading(_) => {
            indented(design::sidebar_line(id.clone(), ladder, theme), depth).child(design::reading(
                design::sidebar_caption(words::READING, ladder, theme)
                    .text_type(ladder.caption)
                    .id("sidebar-reading"),
                theme,
            ))
        }
    };
    let name = match line {
        Line::Group {
            hides_unread: true, ..
        } => says!(
            format!("{}, unread inside", line.name()),
            format!("{}, 읽지 않은 항목이 있는 그룹", line.name())
        ),
        Line::Filed { .. } | Line::Entry { .. } => said(&line.name(), wears.unread),
        _ => line.name(),
    };
    let (hovered, menu) = (raise.clone(), raise.clone());
    let hovers = !ladder.touch;
    let row = design::sidebar_gap(row, stands.gap)
        .aria_label(name)
        .aria_level(depth + 1)
        .aria_selected(wears.front)
        .on_hover(move |over: &bool, window: &mut Window, app: &mut App| {
            if *over & hovers {
                hovered(&Raised::Hovered, window, app)
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window: &mut Window, app: &mut App| {
                menu(&Raised::Menu(event.position), window, app)
            },
        );
    design::item(row, view::Role::TreeItem, stands.leads)
}

pub(crate) fn said(title: &str, unread: bool) -> String {
    match unread {
        true => says!(format!("{title}, unread"), format!("{title}, 읽지 않음")),
        false => title.to_owned(),
    }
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
    let row = indented(design::sidebar_line(id, ladder, theme), depth)
        .relative()
        .aria_label(words::READING)
        .aria_level(depth + 1)
        .aria_selected(false)
        .aria_disabled(true)
        .aria_busy(true)
        .child(design::sidebar_caption(words::READING, ladder, theme).text_type(ladder.caption))
        .child(page_above);
    design::item(row, view::Role::TreeItem, false)
}

fn standing_mark(id: String, glyph: &'static str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let glyph = design::icon(glyph, ladder.icon_row);
    div()
        .id(SharedString::from(id))
        .child(design::sidebar_lead(glyph, false, theme))
}

#[allow(clippy::too_many_arguments)]
fn folder(
    id: String,
    name: &str,
    unfolded: bool,
    mark: Option<Stateful<Div>>,
    gear: Option<Stateful<Div>>,
    depth: usize,
    active: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let row = design::sidebar_folder(id.clone(), active, depth, ladder, theme);
    let named = design::sidebar_folder_name(name.to_owned(), ladder.touch, ladder, theme);
    let row = match ladder.touch {
        true => {
            let glyph = design::icon("folder", ladder.icon_row);
            let words = design::beside(div())
                .flex()
                .items_center()
                .gap(design::space::SM);
            row.child(
                words
                    .child(design::sidebar_lead(glyph, true, theme))
                    .child(named.flex_1().text_type(ladder.body)),
            )
        }
        false => row.child(named),
    };
    let fold = design::sidebar_fold(format!("{id}-fold"), unfolded, ladder, theme);
    row.aria_expanded(unfolded)
        .children(mark)
        .child(ends().children(gear).child(fold))
}

fn gear(id: &str, name: &str, ladder: &Ladder, theme: &Theme, raise: &Raise) -> Stateful<Div> {
    let ink = match ladder.touch {
        true => theme.muted,
        false => theme.faint,
    };
    let glyph = design::icon("settings", ladder.icon_row).text_color(ink);
    let opens = raise.clone();
    end_mark(
        format!("{id}-gear"),
        glyph,
        says!(format!("{name} options"), format!("{name} 메뉴")),
        ladder,
    )
    .on_click(
        move |press: &ClickEvent, window: &mut Window, app: &mut App| {
            opens(&Raised::Menu(press.position()), window, app)
        },
    )
}

fn door(id: &str, label: &str, ladder: &Ladder, theme: &Theme, raise: &Raise) -> Stateful<Div> {
    let glyph = design::icon("arrow-up-right", ladder.icon_row).text_color(theme.faint);
    let opens = raise.clone();
    end_mark(
        format!("{id}-door"),
        glyph,
        says!(format!("Open {label}"), format!("{label} 열기")),
        ladder,
    )
    .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
        opens(&Raised::Opened, window, app)
    })
}

fn put(
    id: &str,
    label: &str,
    on_desk: bool,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
) -> Stateful<Div> {
    let (glyph, ink) = match on_desk {
        true => ("check", theme.sidebar_foreground),
        false => ("plus", theme.faint),
    };
    let glyph = design::icon(glyph, ladder.icon_row).text_color(ink);
    let puts = raise.clone();
    end_mark(format!("{id}-desk"), glyph, puts_on_desk(label), ladder)
        .aria_toggled(on_desk.into())
        .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            puts(&Raised::Put, window, app)
        })
}

pub(crate) fn puts_on_desk(label: &str) -> String {
    says!(
        format!("Put {label} on Desk"),
        format!("{label} 데스크에 놓기")
    )
}

pub(crate) fn ends() -> Div {
    div().flex().flex_none().items_center()
}

pub(crate) fn end_mark(
    id: String,
    glyph: impl IntoElement,
    name: impl Into<SharedString>,
    ladder: &Ladder,
) -> Stateful<Div> {
    let mark = div()
        .id(SharedString::from(id))
        .size(ladder.hit)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .role(view::Role::Button)
        .aria_label(name)
        .cursor_pointer()
        .consumes_click()
        .child(glyph);
    design::pressed(mark, ladder)
}

#[allow(clippy::too_many_arguments)]
fn item(
    id: &str,
    icon: &Option<String>,
    title: Option<&str>,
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
    design::beside(div())
        .id(SharedString::from(format!("{id}-opens")))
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
    title: Option<&str>,
    wears: Wears,
    ladder: &Ladder,
    theme: &Theme,
) -> E {
    let strong = wears.front | wears.unread;
    let place = place.map(|name| {
        design::sidebar_title(format!("{name} /"), false, ladder, theme)
            .text_type(ladder.body)
            .id(SharedString::from(format!("place-{key}")))
            .text_color(theme.muted)
            .flex_none()
            .max_w_full()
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
    title: Option<&str>,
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
    let named = match title {
        Some(title) => {
            design::sidebar_title(title.to_owned(), strong, ladder, theme).text_type(ladder.body)
        }
        None => {
            let bar = placeholder::line(ladder.body, relative(0.6), theme.sidebar_raised);
            div().child(placeholder::region("title-reading", words::READING, bar))
        }
    };
    let named = named.min_w_0();
    let Some(place) = place else {
        return into.child(named.flex_1());
    };
    into.child(
        design::wraps(div().flex_1().min_w_0().flex(), ladder)
            .items_center()
            .gap_x(design::space::XS)
            .child(place)
            .child(named),
    )
}

/// What a line says went wrong, never cut short: it is all a person has to go on.
fn whole(words: &str, ladder: &Ladder, theme: &Theme) -> Div {
    design::beside(div())
        .py(design::space::XS)
        .text_type(ladder.caption)
        .text_color(theme.sidebar_muted)
        .child(words.to_owned())
}

fn indented(row: Stateful<Div>, depth: usize) -> Stateful<Div> {
    match depth {
        0 => row,
        depth => row.pl(design::sidebar_indent(depth)),
    }
}
