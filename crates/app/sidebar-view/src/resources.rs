//! The lines the sidebar draws for Workspace, an app's list and the groups of Desk, and the row an item
//! wears in all three: raised while it is in front, its icon, title and unread dot. It holds
//! nothing: the sidebar hands it each line as it shows (`Shown`), and hears what it raises.
use std::rc::Rc;

use view::design::{self, Ladder, placeholder};
use view::prelude::*;
use view::{Div, Point, Rems, Stateful, relative};

use crate::workspace::{Holder, Refused};
use crate::{Longer, made, words};

const NOTHING: Words = crate::sentences::nothing_here;
const DESK_GROUP: &str = "desk-group-";
const FOLDER: &str = "folder-";

/// One line of Workspace or of an app's list, or the head of a group of Desk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Group {
        name: String,
        unfolded: bool,
        hides_unread: bool,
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
    },
    Entry {
        program: String,
        item: String,
        title: String,
        icon: Option<String>,
    },
    Head(&'static str, Words),
    Refused(Refused),
    Reading(String),
    Held(Holder, String),
    More {
        list: Longer,
        asked: u32,
    },
    Naming,
    End {
        program: String,
        words: String,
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
            Line::Folder { folder, .. } => folder_id(*folder),
            Line::Filed { address, .. } => filed_id(address),
            Line::Entry { program, item, .. } => format!("entry-{program}/{item}"),
            Line::Head(id, _) => format!("head-{id}"),
            Line::Held(holder, ..) => format!("held-end-{holder:?}"),
            Line::More { list, asked } => list.mark(*asked),
            Line::Naming => "folder-naming".to_owned(),
            Line::Refused(_) => "workspace-refused".to_owned(),
            Line::Reading(id) => id.clone(),
            Line::End { program, .. } => format!("list-end-{program}"),
            Line::Ungrouped { program, .. } => format!("ungrouped-{program}"),
            Line::Nothing { program } => format!("nothing-{program}"),
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Line::Group { name, .. } | Line::Folder { name, .. } => name.clone(),
            Line::Filed { title, .. } => title.clone().unwrap_or_else(|| words::READING.to_owned()),
            Line::Entry { title, .. } => title.clone(),
            Line::Held(_, words) | Line::End { words, .. } => {
                format!("{}: {words}", design::TRY_AGAIN)
            }
            Line::Refused(refused) => format!("{}: {}", design::DISMISS, refused.says),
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
            Line::Group { .. } | Line::Folder { .. } | Line::Ungrouped { .. } | Line::Naming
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
/// says. One that `is_newly_made` is selected: only to such a row does an app bring the list by itself
/// after a press of a pointer or a finger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) line: Line,
    pub(crate) address: Option<String>,
    pub(crate) of: Option<String>,
    pub(crate) wears: Wears,
    pub(crate) stands: Stands,
    pub(crate) is_newly_made: bool,
    pub(crate) measures_gear: bool,
}

/// What a line raises: hovered, folded, its menu asked for, or read whole.
pub(crate) enum Raised {
    Hovered,
    Folded,
    Menu(Point<Pixels>),
    Gear,
    Read,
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

pub(crate) fn line(
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
    anchor: Option<AnyElement>,
) -> Stateful<Div> {
    let Shown {
        line,
        wears,
        stands,
        is_newly_made,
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
                Some(gear(&id, name, ladder, theme, raise, anchor)),
                depth,
                active,
                ladder,
                theme,
            )
            .when(!ladder.touch && !ladder.narrow, |row| row.pr(DESK_GAP))
        }
        Line::Folder {
            name,
            unfolded,
            kept,
            ..
        } => {
            let mark = kept.then(|| kept_mark(&id, ladder, theme));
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
                true => row.aria_description(say!(only_you_can_read_what)),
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
        Line::Filed {
            title,
            icon,
            holds,
            unfolded,
            ..
        } => match holds {
            true => {
                let title = title.as_deref();
                let folds = raise.clone();
                let body = opens(&id);
                let fold = div()
                    .id(SharedString::from(format!("{id}-folds")))
                    .role(view::Role::Button)
                    .aria_label(match unfolded {
                        true => say!(fold),
                        false => say!(unfold),
                    })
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
                    .child(face(
                        body,
                        &id,
                        icon,
                        Name::Item(title),
                        wears,
                        ladder,
                        theme,
                    ))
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
        Line::Held(_, words) | Line::End { words, .. } => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(whole(words, ladder, theme))
        .child(
            design::sidebar_caption(design::TRY_AGAIN, ladder, theme)
                .text_type(ladder.secondary)
                .flex_none()
                .text_color(theme.sidebar_foreground),
        ),
        Line::Refused(refused) => indented(
            design::sidebar_row(id.clone(), active, ladder, theme),
            depth,
        )
        .child(goes_once_read(
            refused,
            whole(&refused.says, ladder, theme),
            raise,
        ))
        .child(
            design::icon("x", ladder.icon_row)
                .flex_none()
                .text_color(theme.sidebar_muted),
        ),
        Line::Nothing { .. } => indented(design::sidebar_line(id.clone(), ladder, theme), depth)
            .child(design::sidebar_caption(NOTHING, ladder, theme).text_type(ladder.secondary)),
        Line::Reading(_) => indented(design::sidebar_line(id.clone(), ladder, theme), depth)
            .child(name_to_come("sidebar-reading", ladder, theme)),
    };
    let name = match line {
        Line::Group {
            hides_unread: true, ..
        } => say!(line_unread_inside, line = line.name()),
        Line::Filed { .. } | Line::Entry { .. } => said(&line.name(), wears.unread),
        _ => line.name(),
    };
    let (hovered, menu) = (raise.clone(), raise.clone());
    let hovers = !ladder.touch;
    let row = design::sidebar_gap(row, stands.gap)
        .aria_label(name)
        .aria_level(depth + 1)
        .aria_selected(wears.front | *is_newly_made)
        .when(*is_newly_made, |row| {
            row.relative().child(made::light(theme))
        })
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
        true => say!(title_unread, title),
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
        .child(a_name(ladder, theme).id("shapes").motion(design::pulses()))
        .child(page_above);
    design::item(row, view::Role::TreeItem, false)
}

fn a_name(ladder: &Ladder, theme: &Theme) -> Div {
    placeholder::line(ladder.body, relative(0.6), theme.sidebar_raised)
}

fn name_to_come(id: &'static str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    placeholder::region(id, words::READING, a_name(ladder, theme)).w_full()
}

/// What says that a Personal Workspace is one, on its row and while it is named.
pub(crate) fn kept_mark(id: &str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let glyph = design::icon("lock", ladder.icon_row);
    div()
        .id(SharedString::from(format!("{id}-kept")))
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

fn gear(
    id: &str,
    name: &str,
    ladder: &Ladder,
    theme: &Theme,
    raise: &Raise,
    anchor: Option<AnyElement>,
) -> Stateful<Div> {
    let ink = match ladder.touch {
        true => theme.muted,
        false => theme.faint,
    };
    let glyph = design::icon("settings", ladder.icon_row).text_color(ink);
    let opens = raise.clone();
    end_mark(
        format!("{id}-gear"),
        glyph,
        say!(name_options, name),
        ladder,
    )
    .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
        opens(&Raised::Gear, window, app)
    })
    .when_some(anchor, |gear, anchor| gear.relative().child(anchor))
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
    let body = face(opens(id), id, icon, Name::Item(title), wears, ladder, theme);
    item_row(id.to_owned(), wears, active, depth, ladder, theme).child(body)
}

fn opens(id: &str) -> Stateful<Div> {
    design::beside(div())
        .id(SharedString::from(format!("{id}-opens")))
        .flex()
        .items_center()
        .gap(design::space::SM)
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

pub(crate) enum Name<'a> {
    Item(Option<&'a str>),
    Desk {
        folder: Option<&'a str>,
        title: &'a str,
    },
}

pub(crate) fn face(
    into: Stateful<Div>,
    key: &str,
    icon: &Option<String>,
    name: Name<'_>,
    wears: Wears,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let strong = wears.front | wears.unread;
    let lead = icon.as_ref().map(|icon| {
        let drawn = view::svg()
            .path(icon.clone())
            .size(ladder.icon_row)
            .flex_none();
        design::sidebar_lead(drawn, strong, theme)
    });
    let into = match name {
        Name::Item(title) => into
            .children(lead)
            .child(named(title, strong, ladder, theme).flex_1()),
        Name::Desk { folder, title } => desk_lead(into, lead, ladder)
            .child(desk_name(folder, key, title, strong, ladder, theme)),
    };
    match wears.unread {
        true => {
            let dot = SharedString::from(format!("unread-{key}"));
            into.child(design::sidebar_mark(dot, None, theme))
        }
        false => into,
    }
}

pub(crate) fn desk_lead<E: Styled + ParentElement>(
    row: E,
    lead: Option<Div>,
    ladder: &Ladder,
) -> E {
    if ladder.narrow {
        return row.gap(design::space::SM).children(lead);
    }
    row.gap(DESK_GAP)
        .children(lead.map(|lead| lead.w(ladder.icon_row)))
}

fn named(title: Option<&str>, strong: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let named = match title {
        Some(title) => {
            design::sidebar_title(title.to_owned(), strong, ladder, theme).text_type(ladder.body)
        }
        None => div().child(name_to_come("title-reading", ladder, theme)),
    };
    named.min_w_0()
}

pub(crate) const DESK_GAP: Rems = design::space::XXS;
pub(crate) const DESK_SEPARATION: Rems = design::space::HAIR;
const READABLE_PREFIX: Rems = design::rem(48.);
const READABLE_TITLE: Rems = design::rem(120.);
const PREFIX_YIELDS: f32 = 1000.;

pub(crate) fn desk_actions(ladder: &Ladder) -> Rems {
    let right = if ladder.narrow {
        design::space::SM
    } else {
        DESK_GAP
    };
    ladder.hit * 2. + right
}

pub(crate) fn desk_folders(ladder: &Ladder, cx: &App) -> bool {
    if ladder.narrow {
        return true;
    }
    let lead = design::sidebar_indent(0) + ladder.icon_row + DESK_GAP;
    let actions = DESK_SEPARATION + desk_actions(ladder);
    let names = READABLE_PREFIX + DESK_SEPARATION + READABLE_TITLE;
    let rem = cx.rem_size();
    let least = lead.to_pixels(rem) + names.to_pixels(rem) + actions.to_pixels(rem);
    let width = least + design::bar_room(ladder.touch);
    cx.measure(move |pane| pane.width >= width)
}

/// The prefix column asks for the full name. Its one flexible child can shrink to zero;
/// the zero-height measure supplies the minimum, the actual prefix capped at READABLE_PREFIX.
fn desk_name(
    folder: Option<&str>,
    key: &str,
    title: &str,
    strong: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let named = named(Some(title), strong, ladder, theme);
    let Some(folder) = folder else {
        return named.flex_1();
    };
    let words = |words: String| {
        design::sidebar_title(words, false, ladder, theme)
            .text_type(if ladder.narrow {
                ladder.body
            } else {
                ladder.secondary
            })
            .text_color(theme.muted)
    };
    let prefix = || {
        div()
            .flex()
            .min_w_0()
            .gap_x(design::space::XXS)
            .child(words(folder.to_owned()).min_w_0())
            .child(words("/".to_owned()).flex_none())
    };
    let place = prefix().id(SharedString::from(format!("place-{key}")));
    let room = design::wraps(div().flex_1().min_w_0().flex(), ladder).items_center();
    if ladder.narrow {
        return room
            .gap_x(design::space::XS)
            .child(place.flex_none().max_w_full())
            .child(named);
    }
    let least = prefix().invisible().h(view::px(0.)).max_w(READABLE_PREFIX);
    let full = div()
        .flex()
        .flex_wrap()
        .child(place.flex_1().flex_basis(view::px(0.)));
    let folder = div()
        .flex()
        .flex_col()
        .flex_shrink(PREFIX_YIELDS)
        .child(full)
        .child(least);
    room.gap_x(DESK_SEPARATION).child(folder).child(named)
}

pub(crate) fn goes_once_read(
    refused: &Refused,
    shown: impl IntoElement,
    raise: &Raise,
) -> AnyElement {
    if refused.holds_what_they_wrote {
        return shown.into_any_element();
    }
    let raise = raise.clone();
    let goes = move |_: &(), window: &mut Window, cx: &mut App| raise(&Raised::Read, window, cx);
    design::goes_once_read(refused.says.clone(), shown, goes).into_any_element()
}

/// What a line says went wrong, never cut short: it is all a person has to go on.
fn whole(words: &str, ladder: &Ladder, theme: &Theme) -> Div {
    design::beside(div())
        .py(design::space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.sidebar_muted)
        .child(words.to_owned())
}

fn indented(row: Stateful<Div>, depth: usize) -> Stateful<Div> {
    match depth {
        0 => row,
        depth => row.pl(design::sidebar_indent(depth)),
    }
}
