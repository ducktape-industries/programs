//! A page's blocks as the editor draws them, under a pointer and a finger: each block's styled
//! field, its lead, its comments' pin, who is in it, a heading's section's editors and unread
//! count, the blocks changed since read tinted with their words' changes, its mark when changed
//! since a version, its menu and its words' toolbar.
use std::collections::BTreeMap;
use std::sync::Arc;

use view::design::{self, space};
use view::prelude::*;
use view::wire::{Edge, Mark};
use view::{
    Anchor, Div, FontWeight, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Stateful, Textarea,
};

use super::talk::GUTTER;
use crate::doc::{Row, cell_id, field_id};
use crate::edit::Choice;
use crate::history::{Change, word_diff};
use crate::md::Kind;
use crate::sections::Section;
use crate::{Cx, Kit, MenuKind, Pages, words};

/// What the page draws beside its blocks: each block's discussion and each heading's section.
struct Marks {
    comments: BTreeMap<u64, Discussed>,
    sections: BTreeMap<u64, Section>,
}

/// A block's discussion: how many notes its threads hold and whether one of them is open.
#[derive(Clone, Copy, Default)]
struct Discussed {
    notes: usize,
    open: bool,
}

pub(crate) const LANE_ROOM: f32 = 72.;

pub(crate) fn column_w(view: &Pages) -> f32 {
    match view.wide {
        true => 960.,
        false => 720.,
    }
}

pub(crate) fn lane_shown(view: &Pages) -> bool {
    super::pane_width(view) >= column_w(view) + 2. * LANE_ROOM
}

pub(crate) fn paper(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let Some(doc) = &view.doc else {
        return div().id("pages-paper");
    };
    let marks = Marks {
        comments: discussed(view),
        sections: view.sections(),
    };
    let mut column = div()
        .id("pages-paper")
        .role(Role::Document)
        .aria_label(doc.title().unwrap_or_else(|| words::UNTITLED.to_owned()))
        .focusable()
        .w_full()
        .min_w_0()
        .max_w(rem(column_w(view) as f64))
        .px(match k.ladder.touch {
            true => space::BLOCK,
            false => space::XL,
        })
        .py(space::XL)
        .flex()
        .flex_col()
        .gap(space::XS);
    for row in &doc.rows {
        column = column.child(block(view, row, 0, &marks, cx, k));
    }
    let end =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.end_of_page(window, cx));
    column = column.child(
        div()
            .id("pages-end")
            .role(Role::Button)
            .aria_label(words::WRITE_AT_END)
            .focusable()
            .w_full()
            .h(rem(120.))
            .cursor_text()
            .on_click(end),
    );
    let keys = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        selection_key(view, event, window, cx)
    });
    let pressed = cx.listener(|view: &mut Pages, event: &MouseDownEvent, window, cx| {
        view.pressed(None, event.modifiers.shift, window, cx)
    });
    div()
        .id("pages-paper-row")
        .w_full()
        .flex()
        .child(div().id("pages-margin-left").flex_1())
        .child(column.on_key_down(keys).capture_any_mouse_down(pressed))
        .child(div().id("pages-margin-right").flex_1())
}

fn rem(px: f64) -> view::Rems {
    design::rem(px)
}

fn above() -> Div {
    div().absolute().bottom_full().left_0().mb(space::XS)
}

fn below() -> Div {
    div().absolute().top_full().left_0().mt(space::XS)
}

fn discussed(view: &Pages) -> BTreeMap<u64, Discussed> {
    let mut discussed: BTreeMap<u64, Discussed> = BTreeMap::new();
    for threaded in view.talk.threads.ready().into_iter().flatten() {
        let block = discussed.entry(threaded.thread.block).or_default();
        block.notes += threaded.thread.notes as usize;
        block.open |= !threaded.resolved;
    }
    discussed
}

fn selection_key(view: &mut Pages, event: &KeyDownEvent, window: &mut Window, cx: Cx) {
    if view.selected.is_empty() {
        return;
    }
    let key = event.keystroke.key.as_str();
    let command = event.keystroke.modifiers.platform | event.keystroke.modifiers.control;
    let shift = event.keystroke.modifiers.shift;
    match (key, command, shift) {
        ("c", true, _) => view.copy_selected(cx),
        ("backspace" | "delete", false, _) => view.delete_selected(window, cx),
        ("up", true, true) => view.move_selected(false, cx),
        ("down", true, true) => view.move_selected(true, cx),
        ("m", true, true) => view.comment_selected(window, cx),
        ("up", false, true) => view.select_more(false, window, cx),
        ("down", false, true) => view.select_more(true, window, cx),
        ("escape", _, _) => {
            view.selected.clear();
            cx.notify();
        }
        _ => {}
    }
}

fn block(view: &Pages, row: &Row, depth: usize, marks: &Marks, cx: Cx, k: &Kit) -> AnyElement {
    let id = row.id;
    let theme = k.theme;
    let selected = view.selected.contains(&id);
    let discussed = marks.comments.get(&id).copied().unwrap_or_default();
    let count = discussed.notes;
    let section = marks.sections.get(&id);
    let tinted = view.history.tinted.contains_key(&id);
    let indent = row.block.kind.indent() as usize + depth;
    let pressed = cx.listener(
        move |view: &mut Pages, event: &MouseDownEvent, window, cx| {
            view.pressed(Some(id), event.modifiers.shift, window, cx)
        },
    );
    let up = cx.listener(move |view: &mut Pages, event: &MouseUpEvent, _, cx| {
        let held = event.modifiers;
        let opens = (event.button == MouseButton::Left) & (held.platform | held.control);
        view.clicked(id, opens & !held.shift, cx)
    });
    let moved = cx.listener(
        move |view: &mut Pages, event: &MouseMoveEvent, window, cx| {
            view.moved(id, event.pressed_button.is_some(), window, cx)
        },
    );
    let mut line = div()
        .id(ElementId::Name(format!("pages-row-{id}").into()))
        .relative()
        .flex()
        .items_start()
        .gap(space::SM)
        .pl(rem(24. * indent as f64))
        .rounded_sm()
        .role(Role::Group)
        .aria_label(words::BLOCK)
        .capture_any_mouse_down(pressed)
        .capture_any_mouse_up(up)
        .on_mouse_move(moved)
        .when(discussed.notes > 0, |line| match discussed.open {
            true => line.bg(theme.warning_soft),
            false => line.bg(theme.surface_raised),
        })
        .when(tinted, |line| line.bg(theme.accent_soft))
        .when(selected, |line| line.bg(theme.accent_soft));
    if let Some(lead) = lead(view, row, cx, k) {
        line = line.child(lead);
    }
    line = line.child(kept_words(view, row, cx, k));
    match lane_shown(view) {
        true => line = line.children(lane(view, id, count, section, cx, k)),
        false => {
            let drawn = section.and_then(|section| section_marks(view, id, section, cx, k));
            line = line.children(drawn);
        }
    }
    if view.history.changed.contains_key(&id) {
        line = line.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-8.))
                .w(px(2.))
                .bg(theme.accent),
        );
    }
    if view.reveal.is_some_and(|(row, _)| row == id) {
        let (_, n) = view.reveal.unwrap_or_default();
        line = line.child(
            div()
                .id(ElementId::Name(format!("pages-reveal-{n}").into()))
                .role(Role::Group)
                .aria_label(words::BLOCK)
                .absolute()
                .inset_0()
                .aria_active_descendant(),
        );
    }
    let focused = view.focus == Some(id);
    let has_words = !row.field.selection().is_empty();
    if focused & has_words & !k.ladder.touch & view.menu.is_none() {
        line = line.child(toolbar(cx, k));
    }
    if view.menu.as_ref().is_some_and(|menu| menu.row == id) {
        line = line.child(menu(view, cx, k));
    }
    let link = view.link_under.as_ref().filter(|(row, _)| *row == id);
    if let Some((_, url)) = link.filter(|_| focused & !has_words & view.menu.is_none()) {
        let shown = crate::edit::link_target(url)
            .and_then(|target| view.title_of(target.page()))
            .unwrap_or_else(|| url.clone());
        let url = url.clone();
        let follow = cx
            .listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.follow(url.clone(), cx));
        let chip = div()
            .id("pages-link-chip")
            .px(space::SM)
            .py(space::XXS)
            .flex()
            .items_center()
            .gap(space::XS)
            .bg(theme.surface_raised)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_md()
            .occlude()
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .on_click(follow)
            .aria_label(words::OPEN_PAGE)
            .child(design::icon("arrow-up-right", k.ladder.icon_row).text_color(theme.link))
            .child(div().text_color(theme.link).child(shown));
        line = line.child(super::popup(above(), Anchor::BottomLeft, chip));
    }
    let open = matches!(row.block.kind, Kind::Toggle { open: true });
    let card = super::talk::boxed(view, id, cx, k);
    let changes = (view.history.tinted.get(&id))
        .filter(|_| focused)
        .map(|before| changed_words(id, before.as_deref(), &row.field.text(), k));
    let stacked = (open & !row.children.is_empty()) | changes.is_some() | card.is_some();
    let drawn = match stacked {
        true => div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(line)
            .children(changes)
            .children(card)
            .children(
                (row.children.iter())
                    .filter(|_| open)
                    .map(|child| block(view, child, depth + 1, marks, cx, k)),
            )
            .into_any_element(),
        false => line.into_any_element(),
    };
    let listed = matches!(row.block.kind, Kind::Heading(_)) & (depth == 0);
    match listed {
        true => super::contents::sensed(view, id, drawn, cx),
        false => drawn,
    }
}

fn changed_words(id: u64, before: Option<&str>, now: &str, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let runs = word_diff(before.unwrap_or_default(), now);
    let drawn = runs.into_iter().map(|(change, said)| match change {
        Change::Kept => div().text_color(theme.muted).child(said),
        Change::Cut => div().line_through().text_color(theme.warning).child(said),
        Change::Added => div().bg(theme.accent_soft).child(said),
    });
    div()
        .id(ElementId::Name(format!("pages-row-{id}-changes").into()))
        .role(Role::Group)
        .aria_label(words::CHANGED_SINCE_READ)
        .pl(space::SM)
        .border_l_2()
        .border_color(theme.border)
        .whitespace_normal()
        .flex()
        .flex_wrap()
        .text_size(design::text::SECONDARY)
        .children(drawn)
        .into_any_element()
}

fn section_marks(
    view: &Pages,
    head: u64,
    section: &Section,
    cx: Cx,
    k: &Kit,
) -> Option<AnyElement> {
    let theme = k.theme;
    let quiet = section.editing.is_empty() & section.unread.is_empty();
    if quiet {
        return None;
    }
    let faces = section.editing.iter().map(|by| {
        let name = (view.names.get(by).cloned()).unwrap_or_else(|| by.to_string());
        div()
            .id(ElementId::Name(
                format!("pages-section-{head}-by-{by}").into(),
            ))
            .flex_none()
            .role(Role::Image)
            .aria_label(words::editing_here(&name))
            .child(design::avatar(&name, k.ladder.avatar, &theme))
    });
    let faces: Vec<_> = faces.collect();
    let unread = section.unread.len();
    let changes = (unread > 0).then(|| {
        let open =
            cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.tint_changes(cx));
        design::badge(
            ElementId::Name(format!("pages-section-{head}-unread").into()),
            words::unread(unread),
            &k.ladder,
            theme.accent,
            theme.accent_soft,
        )
        .cursor_pointer()
        .role(Role::Button)
        .focusable()
        .aria_label(words::changed_since_read(unread))
        .on_click(open)
    });
    Some(
        div()
            .id(ElementId::Name(format!("pages-section-{head}").into()))
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XXS)
            .children(faces)
            .children(changes)
            .into_any_element(),
    )
}

fn lane(
    view: &Pages,
    id: u64,
    count: usize,
    section: Option<&Section>,
    cx: Cx,
    k: &Kit,
) -> Option<AnyElement> {
    let theme = k.theme;
    let other = |by: &u64| Some(*by) != view.me;
    let changed_by = view.history.changed.get(&id).copied().flatten();
    let live = view.editor_of(id).filter(other);
    let at_the_head = |by: u64| section.is_some_and(|section| section.editing.contains(&by));
    let face = match (live, live.is_some_and(at_the_head)) {
        (_, true) => None,
        (Some(by), false) => Some((by, true)),
        (None, false) => changed_by.map(|by| (by, false)),
    };
    let section = section.and_then(|section| section_marks(view, id, section, cx, k));
    if face.is_none() & (count == 0) & section.is_none() {
        return None;
    }
    let face = face.map(|(by, live)| {
        let name = (view.names.get(&by).cloned()).unwrap_or_else(|| by.to_string());
        let label = match live {
            true => words::editing(&name),
            false => words::written_by(&name),
        };
        div()
            .id(ElementId::Name(format!("pages-row-{id}-face").into()))
            .flex_none()
            .when(!live, |face| face.opacity(0.6))
            .role(Role::Image)
            .aria_label(label)
            .child(design::avatar(&name, k.ladder.avatar, &theme))
    });
    let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_comments(id, window, cx)
    });
    let bubble = (count > 0).then(|| {
        div()
            .id(ElementId::Name(format!("pages-row-{id}-comments").into()))
            .flex_none()
            .cursor_pointer()
            .on_click(open)
            .role(Role::Button)
            .focusable()
            .aria_label(words::COMMENTS)
            .flex()
            .items_center()
            .gap(space::XXS)
            .text_color(theme.muted)
            .child(design::icon("message-square", k.ladder.icon_row))
            .child(words::count(count))
    });
    Some(
        div()
            .id(ElementId::Name(format!("pages-row-{id}-lane").into()))
            .absolute()
            .top_0()
            .left_full()
            .ml(px(GUTTER))
            .flex()
            .items_center()
            .gap(space::XS)
            .children(bubble)
            .children(face)
            .children(section)
            .into_any_element(),
    )
}

fn lead(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let id = row.id;
    let theme = k.theme;
    let mark = |text: String| {
        div()
            .flex_none()
            .min_w(rem(18.))
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    match &row.block.kind {
        Kind::Bullet { .. } => Some(mark("•".into())),
        Kind::Numbered { number, .. } => Some(mark(format!("{number}."))),
        Kind::Todo { done, .. } => {
            let check =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.check(id, cx));
            Some(
                design::tick_box(
                    ElementId::Name(format!("pages-check-{id}").into()),
                    words::TODO,
                    *done,
                    true,
                    &k.ladder,
                    &theme,
                    check,
                )
                .flex_none()
                .into_any_element(),
            )
        }
        Kind::Toggle { open } => {
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.toggle(id, cx));
            let glyph = match open {
                true => "chevron-down",
                false => "chevron-right",
            };
            Some(
                design::icon_button(
                    ElementId::Name(format!("pages-toggle-{id}").into()),
                    design::icon(glyph, k.ladder.icon_row),
                    words::BLOCKS,
                    &k.ladder,
                    &theme,
                    toggle,
                )
                .into_any_element(),
            )
        }
        Kind::Callout(kind) => {
            let glyph = match kind.as_str() {
                "WARNING" | "CAUTION" => "triangle-alert",
                "TIP" => "lightbulb",
                "IMPORTANT" => "circle-alert",
                _ => "info",
            };
            Some(
                design::icon(glyph, k.ladder.icon_row)
                    .flex_none()
                    .text_color(theme.muted)
                    .into_any_element(),
            )
        }
        _ => {
            let _ = view;
            None
        }
    }
}

#[derive(PartialEq)]
struct WordsLook {
    block: crate::md::Block,
    field: view::TextField,
    cells: Vec<Vec<view::TextField>>,
    focused: bool,
    menu_open: bool,
    picture: Option<usize>,
}

fn kept_words(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let id = row.id;
    let picture = match &row.block.kind {
        Kind::Image { url } => loaded(view, url).map(|image| Arc::as_ptr(&image) as usize),
        _ => None,
    };
    let look = WordsLook {
        block: row.block.clone(),
        field: row.field.detached(),
        cells: (row.cells.iter())
            .map(|cells| cells.iter().map(view::TextField::detached).collect())
            .collect(),
        focused: view.focus == Some(id),
        menu_open: view.menu.as_ref().is_some_and(|menu| menu.row == id),
        picture,
    };
    let k = *k;
    let words_id = ElementId::Name(format!("pages-row-{id}-words").into());
    cx.memo(words_id.clone(), look, move |view, _, cx| {
        let view = &*view;
        let row = view.doc.as_ref().and_then(|doc| doc.row(id));
        let drop = row.and_then(|row| todo_drop(&row.block.kind, &k.ladder));
        div()
            .id(words_id)
            .flex_1()
            .min_w_0()
            .when_some(drop, |words, drop| words.pt(drop))
            .children(row.map(|row| body(view, row, cx, &k)))
    })
    .into_any_element()
}

fn loaded(view: &Pages, url: &str) -> Option<Arc<Image>> {
    let path = crate::edit::picture_path(url)?;
    (view.pictures.get(&path)).and_then(|loaded| loaded.ready().cloned().flatten())
}

fn body(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    match &row.block.kind {
        Kind::Divider => div()
            .flex_1()
            .my(space::SM)
            .h(px(1.))
            .bg(theme.border)
            .into_any_element(),
        Kind::Table { .. } => table(row, cx, k),
        Kind::Image { url } => picture(view, row, url, k),
        kind => {
            let area = field(view, row, cx, k);
            let area = match kind_type(kind, &k.ladder) {
                Some(role) => area.text_type(role),
                None => area,
            };
            let styled = match kind {
                Kind::Title => area.font_weight(FontWeight::BOLD),
                Kind::Heading(_) => area.font_weight(FontWeight::SEMIBOLD),
                Kind::Code { lang } => area
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::MONO)
                    .language(lang.clone()),
                Kind::Raw => area
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::MONO),
                Kind::Todo { done: true, .. } => area.text_color(theme.muted).line_through(),
                _ => area,
            };
            let boxed = div().flex_1().min_w_0().child(styled.w_full());
            match kind {
                Kind::Quote => boxed
                    .border_l_2()
                    .border_color(theme.border_strong)
                    .pl(space::MD),
                Kind::Callout(_) => boxed.bg(theme.surface).p(space::MD).rounded_md(),
                Kind::Code { lang } => boxed.bg(theme.surface).p(space::MD).rounded_md().when(
                    !lang.is_empty(),
                    |code| {
                        code.child(
                            div()
                                .text_size(design::text::CAPTION)
                                .text_color(theme.muted)
                                .child(lang.clone()),
                        )
                    },
                ),
                _ => boxed,
            }
            .into_any_element()
        }
    }
}

fn todo_drop(kind: &Kind, ladder: &design::Ladder) -> Option<view::Rems> {
    let Kind::Todo { .. } = kind else {
        return None;
    };
    let line = ladder.body.line?;
    (ladder.hit.0 > line.0).then(|| view::Rems((ladder.hit.0 - line.0) / 2.))
}

fn kind_type(kind: &Kind, ladder: &design::Ladder) -> Option<design::Type> {
    let touch = ladder.touch;
    let role = match kind {
        Kind::Title if touch => ladder.big_title,
        Kind::Title => design::Type::size(rem(32.)),
        Kind::Heading(1) if touch => ladder.heading,
        Kind::Heading(1) => design::Type::size(rem(26.)),
        Kind::Heading(2) if touch => ladder.title,
        Kind::Heading(2) => design::Type::size(rem(21.)),
        Kind::Heading(_) if touch => ladder.body,
        Kind::Heading(_) => design::Type::size(rem(17.)),
        _ => return None,
    };
    Some(role)
}

fn field(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> Textarea {
    let id = row.id;
    let menu_open = view.menu.as_ref().is_some_and(|menu| menu.row == id);
    let (anywhere, edges) = crate::keys::claims(&row.block.kind, menu_open);
    let label = match row.block.kind {
        Kind::Title => words::TITLE,
        Kind::Heading(_) => words::HEADING,
        _ => words::PAGES,
    };
    let placeholder = match (&row.block.kind, view.focus == Some(id)) {
        (Kind::Title, _) => words::UNTITLED,
        (Kind::Paragraph, true) => words::TYPE_HERE,
        _ => "",
    };
    let changed = cx.listener(
        move |view: &mut Pages, change: &view::wire::TextChange, window, cx| {
            view.changed(id, change, window, cx)
        },
    );
    let keyed = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, window, cx| {
        let key = view::wire::keyboard::KeyState::from(&event.keystroke);
        view.keyed(id, &key, window, cx)
    });
    let area = Textarea::new(ElementId::Name(field_id(id).into()), &row.field, label)
        .quiet()
        .caret_only()
        .placeholder(placeholder)
        .claims(anywhere)
        .on_change(changed)
        .on_key(keyed);
    let _ = k;
    edges
        .into_iter()
        .fold(area, |area, (edge, claim): (Edge, _)| {
            area.claim_at(edge, claim)
        })
}

fn table(row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let id = row.id;
    let theme = k.theme;
    let columns = row.cells.iter().map(Vec::len).max().unwrap_or(0);
    let shares: Vec<f32> = (0..columns)
        .map(|column| {
            let longest = (row.cells.iter())
                .filter_map(|cells| cells.get(column))
                .map(|cell| cell.text().chars().count())
                .max();
            longest.unwrap_or(0).max(1) as f32
        })
        .collect();
    let lines = row.cells.iter().enumerate().map(|(line, cells)| {
        div()
            .flex()
            .when(line > 0, |line| {
                line.border_t_1().border_color(theme.border)
            })
            .when(line == 0, |head| {
                head.font_weight(FontWeight::SEMIBOLD).bg(theme.surface)
            })
            .children(cells.iter().enumerate().map(|(column, cell)| {
                let changed =
                    cx.listener(move |view: &mut Pages, _: &view::wire::TextChange, _, cx| {
                        view.cell_changed(id, line, column, cx)
                    });
                let mut boxed = div().px(space::SM).py(space::XS).when(column > 0, |boxed| {
                    boxed.border_l_1().border_color(theme.border)
                });
                boxed.style().flex_grow = shares.get(column).copied();
                boxed.style().flex_shrink = Some(1.);
                boxed.style().flex_basis = Some(px(0.).into());
                boxed.child(
                    Textarea::new(
                        ElementId::Name(cell_id(id, line, column).into()),
                        cell,
                        words::TABLE_CELL,
                    )
                    .quiet()
                    .caret_only()
                    .on_change(changed),
                )
            }))
    });
    div()
        .id(ElementId::Name(format!("pages-table-{id}").into()))
        .flex_1()
        .min_w_0()
        .border_1()
        .border_color(theme.border)
        .flex()
        .overflow_x_scroll()
        .child(div().flex_1().flex().flex_col().children(lines))
        .into_any_element()
}

fn picture(view: &Pages, row: &Row, url: &str, k: &Kit) -> AnyElement {
    let image = loaded(view, url);
    let alt = row.block.inline.text.clone();
    match image {
        Some(image) => img(image)
            .id(ElementId::Name(format!("pages-image-{}", row.id).into()))
            .max_w_full()
            .rounded_md()
            .into_any_element(),
        None => div()
            .flex_1()
            .p(space::MD)
            .bg(k.theme.surface)
            .rounded_md()
            .text_color(k.theme.muted)
            .child(match alt.is_empty() {
                true => url.to_owned(),
                false => alt,
            })
            .into_any_element(),
    }
}

fn toolbar(cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let mark = |id: &'static str, glyph: &'static str, label: &'static str, mark: Mark, cx: Cx| {
        let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.mark_selection(mark.clone(), window, cx)
        });
        design::icon_button(
            id,
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            press,
        )
        .into_any_element()
    };
    let turn = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.turn_into_menu(cx));
    let comment =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.start_comment(window, cx));
    let rule = || div().w(px(1.)).h(rem(18.)).bg(theme.border);
    let frame = div()
        .id("pages-format")
        .flex()
        .items_center()
        .gap(space::XXS)
        .p(space::XXS)
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .child(
            design::button(
                "pages-format-turn",
                words::TURN_INTO,
                &k.ladder,
                &theme,
                turn,
            )
            .small(),
        )
        .child(rule())
        .child(mark(
            "pages-format-bold",
            "bold",
            words::BOLD,
            Mark::Strong,
            cx,
        ))
        .child(mark(
            "pages-format-italic",
            "italic",
            words::ITALIC,
            Mark::Emphasis,
            cx,
        ))
        .child(mark(
            "pages-format-strike",
            "strikethrough",
            words::STRIKE,
            Mark::Strikethrough,
            cx,
        ))
        .child(mark(
            "pages-format-code",
            "code",
            words::CODE,
            Mark::Code,
            cx,
        ))
        .child(mark(
            "pages-format-link",
            "link",
            words::LINK,
            Mark::Link(String::new()),
            cx,
        ))
        .child(rule())
        .child(design::icon_button(
            "pages-format-comment",
            design::icon("message-square-plus", k.ladder.icon),
            words::COMMENT,
            &k.ladder,
            &theme,
            comment,
        ))
        .occlude();
    super::popup(above(), Anchor::BottomLeft, frame)
}

fn menu(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let choices = view.menu_choices();
    let active = view.menu.as_ref().map_or(0, |menu| menu.active);
    let title = match view.menu.as_ref().map(|menu| menu.kind) {
        Some(MenuKind::Pages) => words::PAGES_TO_LINK,
        Some(MenuKind::People) => words::PEOPLE,
        Some(MenuKind::TurnInto) => words::TURN_INTO,
        _ => words::BLOCKS,
    };
    let rows = choices.iter().enumerate().map(|(index, choice)| {
        let pick = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.pick(index, window, cx)
        });
        let (glyph, label) = match choice {
            Choice::Block(label, glyph, _) => (*glyph, (*label).to_owned()),
            Choice::SubPage => ("file-plus", words::SUB_PAGE.to_owned()),
            Choice::Page(_, title) => ("file-text", title.clone()),
            Choice::Person(person) => {
                let click: mention_view::Click = Box::new(pick);
                return mention_view::Item {
                    id: ElementId::Name(format!("pages-menu-{index}").into()),
                    label: person.shown().into(),
                    hint: person.hint.clone().map(Into::into),
                    picture: person.picture.clone(),
                    selected: index == active,
                    on_click: Some(click),
                }
                .into_any_element();
            }
        };
        div()
            .id(ElementId::Name(format!("pages-menu-{index}").into()))
            .min_h(k.ladder.row)
            .px(space::MD)
            .flex()
            .items_center()
            .gap(space::MD)
            .cursor_pointer()
            .when(index == active, |row| row.bg(theme.accent_soft))
            .hover(move |style| style.bg(theme.surface))
            .on_click(pick)
            .child(design::icon(glyph, k.ladder.icon_row).text_color(theme.muted))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .into_any_element()
    });
    let empty = choices.is_empty();
    let frame = div()
        .id("pages-menu")
        .w(rem(280.))
        .max_h(rem(320.))
        .overflow_y_scroll()
        .py(space::XS)
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .occlude()
        .role(Role::ListBox)
        .aria_label(title)
        .child(design::eyebrow(title, &k.ladder, &theme).px(space::MD))
        .children(rows)
        .when(empty, |menu| {
            menu.child(
                div()
                    .px(space::MD)
                    .text_color(theme.muted)
                    .child(words::NO_MATCH),
            )
        });
    super::popup(below(), Anchor::TopLeft, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_a_finger_every_sized_kind_carries_its_own_line() {
        for kind in [
            Kind::Title,
            Kind::Heading(1),
            Kind::Heading(2),
            Kind::Heading(3),
        ] {
            let role = kind_type(&kind, &design::TOUCH).expect("a sized kind");
            assert!(role.line.is_some(), "{kind:?}");
        }
        assert_eq!(
            kind_type(&Kind::Title, &design::POINTER),
            Some(design::Type::size(rem(32.)))
        );
        assert_eq!(kind_type(&Kind::Paragraph, &design::TOUCH), None);
    }

    #[test]
    fn under_a_finger_a_todos_first_line_sits_centred_in_its_boxs_hit() {
        let todo = Kind::Todo {
            indent: 0,
            done: false,
        };
        let ladder = design::TOUCH;
        let drop = todo_drop(&todo, &ladder).expect("the hit is taller than a line");
        let line = ladder.body.line.expect("a finger's body has a line");
        assert_eq!(drop.0 * 2. + line.0, ladder.hit.0);
        assert_eq!(todo_drop(&todo, &design::POINTER), None);
        assert_eq!(todo_drop(&Kind::Paragraph, &ladder), None);
    }
}

#[cfg(test)]
mod row_tests {
    use view::StyleRefinement;
    use view::prelude::*;
    use view::testing::TestAppContext;

    use view::wire::Node;

    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};
    use crate::{Menu, MenuKind, Pages};

    fn page() -> pages::Page {
        pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        }
    }

    fn tree() -> Tree {
        let block = |id, kind, text: &str, pos, by| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by,
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1, 15),
            block(5, pages::Kind::Paragraph, "words that stay put", 2, 17),
        ])
    }

    #[test]
    fn a_blocks_words_keep_their_box_whatever_is_drawn_beside_them() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        let mut words = Vec::new();
        for state in 0..5 {
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                let mut sync = Sync::of(1, 0, tree());
                sync.authors = [(5, [(17, 1)].into())].into();
                view.doc = Some(Doc::of(page(), sync, 100));
                view.focus = (state == 1).then_some(5);
                view.editing = match state == 2 {
                    true => Loadable::Ready(vec![pages::Editor { block: 5, by: 17 }]),
                    false => Loadable::Idle,
                };
                view.history.changed = match state == 3 {
                    true => [(5, Some(17))].into(),
                    false => Default::default(),
                };
                view.talk.open = ((state == 4).then(|| (5, Default::default())))
                    .into_iter()
                    .collect();
                cx.notify();
            });
            cx.run_until_parked();
            words.push(cx.style("pages-row-5-words").clone());
            match state {
                0 | 1 => assert!(cx.find("pages-row-5-lane").is_none(), "state {state}"),
                2 => assert!(cx.find("pages-row-5-lane").is_some(), "state {state}"),
                4 => assert!(cx.find("pages-talk-5").is_some(), "state {state}"),
                _ => {}
            }
        }
        assert!(words.windows(2).all(|pair| pair[0] == pair[1]));
    }

    fn linked() -> Tree {
        let block = |id, kind, text: &str, marks, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks,
            checked: false,
            rev: 1,
            by: 15,
        };
        let link = pages::Marked {
            start: 4,
            end: 17,
            style: pages::Style::Link("https://x.y/a".into()),
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", Vec::new(), 1),
            block(
                5,
                pages::Kind::Paragraph,
                "see https://x.y/a",
                vec![link],
                2,
            ),
        ])
    }

    fn caret_at(shown: &Pages, at: usize) -> view::wire::TextChange {
        let row = shown.doc.as_ref().and_then(|doc| doc.row(5));
        view::wire::TextChange {
            generation: row.expect("block 5").field.generation(),
            revision: 1,
            edit: None,
            text: "see https://x.y/a".into(),
            cursor: view::wire::TextRange::caret(at),
            preedit: None,
            tokens: Vec::new(),
            marks: Some(vec![view::wire::TextMark {
                range: view::wire::TextRange { start: 4, end: 17 },
                mark: view::wire::Mark::Link("https://x.y/a".into()),
            }]),
        }
    }

    #[test]
    fn a_command_click_opens_the_link_under_the_caret_and_an_arrow_onto_one_opens_nothing() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, linked()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        let command = view::Modifiers {
            platform: true,
            ..Default::default()
        };
        let up = |modifiers| view::MouseUpEvent {
            button: MouseButton::Left,
            modifiers,
            ..Default::default()
        };
        let opened = || host.requests::<view::methods::LinkOpen>();
        let pressed = MouseDownEvent {
            modifiers: command,
            ..Default::default()
        };
        cx.simulate_mouse_down("pages-row-5", pressed);
        cx.update(&pages, |view, window, cx| {
            let onto = caret_at(view, 8);
            view.changed(5, &onto, window, cx)
        });
        cx.simulate_mouse_up("pages-row-5", up(view::Modifiers::default()));
        assert!(opened().is_empty());
        cx.simulate_mouse_up("pages-row-5", up(command));
        assert_eq!(opened(), ["https://x.y/a".to_owned()]);
        cx.update(&pages, |view, window, cx| {
            let onto = caret_at(view, 10);
            view.changed(5, &onto, window, cx)
        });
        assert_eq!(opened().len(), 1);
    }

    #[test]
    fn the_header_draws_history_and_the_draft_says_whom_it_notifies() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        for (me, told) in [
            (17, "Notifies orthory"),
            (15, "Notifies no one: @name someone"),
        ] {
            cx.update(&pages, |view, _, cx| {
                view.me = Some(me);
                view.names = [(15, "orthory".to_owned())].into();
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
                view.talk.open = [(5, Default::default())].into();
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.find("pages-history").is_some(), "{me}");
            assert!(cx.texts().iter().any(|text| text == told), "{me}");
        }
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        assert!(cx.find("pages-history").is_some());
    }

    fn table() -> Tree {
        let block = |id, parent, kind, text: &str, pos| pages::Block {
            id,
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let table = pages::Kind::Table {
            aligns: vec![String::new(); 2],
        };
        Tree::of(vec![
            block(pages::TITLE, None, pages::Kind::Title, "T", 1),
            block(5, None, pages::Kind::Paragraph, "words that stay put", 2),
            block(6, None, table, "", 3),
            block(7, Some(6), pages::Kind::Row, "", 1),
            block(8, Some(7), pages::Kind::Cell, "When", 1),
            block(9, Some(7), pages::Kind::Cell, "What", 2),
            block(10, Some(6), pages::Kind::Row, "", 2),
            block(11, Some(10), pages::Kind::Cell, "Tuesday", 1),
            block(12, Some(10), pages::Kind::Cell, "the plan for tomorrow", 2),
        ])
    }

    #[test]
    fn at_phone_width_the_words_take_the_pane_and_a_column_keeps_its_longest_word() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(390., 844.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            view.editing = Loadable::Ready(vec![pages::Editor { block: 5, by: 17 }]);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-row-5-lane").is_none());
        let editing = format!("pages-section-{}-by-17", pages::TITLE);
        assert!(cx.find(&editing).is_some());
        let paper = cx.style("pages-paper");
        assert_eq!(paper.padding.right, paper.padding.left);
        let frame = cx.node("pages-table-6").style();
        assert!(frame.is_some());
    }

    fn drawn_deferred(node: &Node, deferred: bool, key: &str) -> Option<bool> {
        let deferred = deferred | matches!(node, Node::Deferred { .. });
        if node.key() == Some(key) {
            return Some(deferred);
        }
        (node.children().iter()).find_map(|child| drawn_deferred(child, deferred, key))
    }

    fn two_blocks() -> Tree {
        let block = |id, kind, text: &str, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 17,
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, "the block a menu opens from", 2),
            block(6, pages::Kind::Paragraph, "the block drawn after it", 3),
        ])
    }

    #[test]
    fn a_blocks_menu_paints_after_every_block_and_takes_the_press_over_them() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.focus = Some(5);
            view.menu = Some(Menu {
                row: 5,
                kind: MenuKind::TurnInto,
                from: 0,
                active: 0,
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(drawn_deferred(cx.root(), false, "pages-menu"), Some(true));
        assert!(cx.interactivity("pages-menu").occlude);
        assert_eq!(drawn_deferred(cx.root(), false, "pages-row-6"), Some(false));
    }

    #[test]
    fn a_heading_shows_who_else_is_editing_its_section_and_a_count_of_what_others_changed_since_read()
     {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        for width in [1800., 600.] {
            cx.simulate_resize(width, 1000.);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                let mut sync = Sync::of(1, 0, tree());
                sync.authors = [(pages::TITLE, [(15, 1)].into()), (5, [(17, 3)].into())].into();
                view.doc = Some(Doc::of(page(), sync, 100));
                view.history.read_through = Some(2);
                view.editing = Loadable::Ready(vec![
                    pages::Editor { block: 5, by: 17 },
                    pages::Editor {
                        block: pages::TITLE,
                        by: 15,
                    },
                ]);
                cx.notify();
            });
            cx.run_until_parked();
            let title = pages::TITLE;
            for drawn in ["", "-by-17", "-unread"] {
                let id = format!("pages-section-{title}{drawn}");
                assert!(cx.find(&id).is_some(), "{id} at {width}");
            }
            let mine = format!("pages-section-{title}-by-15");
            assert!(cx.find(&mine).is_none(), "at {width}");
            let laned = width == 1800.;
            assert_eq!(cx.find("pages-row-5-face").is_some(), laned, "at {width}");
        }
        cx.update(&pages, |view, _, cx| {
            view.history.read_through = Some(3);
            cx.notify();
        });
        cx.run_until_parked();
        let id = format!("pages-section-{}-unread", pages::TITLE);
        assert!(cx.find(&id).is_none());
    }

    #[test]
    fn a_block_changed_since_read_is_tinted_and_shows_its_words_changes_while_focused() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
            view.history.tinted = [(5, Some("words that moved".to_owned()))].into();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-row-5").is_some());
        assert!(cx.find("pages-row-5-changes").is_none());
        cx.update(&pages, |view, _, cx| {
            view.focus = Some(5);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-row-5-changes").is_some());
    }

    #[test]
    fn with_a_discussion_open_under_its_block_every_blocks_lane_stays_drawn() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.editing = Loadable::Ready(vec![
                pages::Editor { block: 5, by: 17 },
                pages::Editor { block: 6, by: 17 },
            ]);
            view.talk.open = [(5, Default::default())].into();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            drawn_deferred(cx.root(), false, "pages-talk-5"),
            Some(false)
        );
        assert!(cx.interactivity("pages-talk-5").occlude);
        assert!(cx.find("pages-row-5-lane").is_some());
        assert!(cx.find("pages-row-6-lane").is_some());
    }

    const NAV: f32 = 240.;

    #[test]
    fn boxes_open_under_their_blocks_stay_open_together_and_each_closes_on_its_own() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.open_box(5, cx);
            view.open_box(6, cx);
        });
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5-head").is_some());
        assert!(cx.find("pages-talk-6-head").is_some());
        assert_eq!(
            drawn_deferred(cx.root(), false, "pages-talk-5"),
            Some(false)
        );
        cx.update(&pages, |view, _, cx| view.close_box(5, cx));
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5-head").is_none());
        assert!(cx.find("pages-talk-6-head").is_some());
        cx.update(&pages, |view, _, cx| {
            view.close_box(6, cx);
            assert_eq!(view.pending_focus, Some(6));
            view.open_box(5, cx);
            view.open_box(6, cx);
            view.show_side(crate::Side::Discussion, cx);
        });
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5-head").is_some());
        assert!(cx.find("pages-talk-6-head").is_some());
    }

    #[test]
    fn a_box_whose_note_is_still_landing_offers_no_close_and_stays_open_until_it_settles() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        let pending = crate::Pending {
            sent: 1,
            text: "why".into(),
            marks: Vec::new(),
            typed: "why".into(),
            tokens: Vec::new(),
            frame: None,
            known: 0,
        };
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            let opened = crate::Opened {
                pending: Some(pending),
                ..Default::default()
            };
            view.talk.open = [(5, opened)].into();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5-close").is_none());
        cx.update(&pages, |view, _, cx| view.close_box(5, cx));
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5").is_some());
        cx.update(&pages, |view, _, cx| {
            if let Some(opened) = view.talk.open.get_mut(&5) {
                opened.pending = None;
            }
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5-close").is_some());
        cx.update(&pages, |view, _, cx| view.close_box(5, cx));
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5").is_none());
    }

    #[test]
    fn opening_and_closing_a_box_keeps_every_other_blocks_words_as_they_were_drawn() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        for open in [true, false] {
            cx.update(&pages, |view, _, cx| match open {
                true => view.open_box(5, cx),
                false => view.close_box(5, cx),
            });
            cx.run_until_parked();
            assert_eq!(cx.find("pages-talk-5").is_some(), open);
            let anew = cx.memos_lowered();
            assert!(
                !anew.iter().any(|memo| memo == "pages-row-6-words"),
                "open {open}: {anew:?}"
            );
            let kept = cx.memos_kept();
            assert!(
                kept.iter().any(|memo| memo == "pages-row-6-words"),
                "open {open}: {kept:?}"
            );
        }
    }

    #[test]
    fn a_field_the_host_echoes_at_a_newer_revision_draws_its_words_again_before_they_are_kept() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        let text = cx.update(&pages, |view, _, _| {
            let row = view.doc.as_ref().and_then(|doc| doc.row(6));
            row.map(|row| row.field.text()).unwrap_or_default()
        });
        cx.simulate_input(&crate::doc::field_id(6), &text);
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.open_box(5, cx));
        cx.run_until_parked();
        assert!(cx.find("pages-talk-5").is_some());
        let kept = cx.memos_kept();
        assert!(
            kept.iter().any(|memo| memo == "pages-row-6-words"),
            "{kept:?}"
        );
    }

    fn talk_at(width: f32, wide: bool, tree: Tree, on: Option<u64>) -> TestAppContext {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(width, 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.wide = wide;
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
            view.talk.open = on
                .into_iter()
                .map(|block| (block, Default::default()))
                .collect();
            cx.notify();
        });
        cx.run_until_parked();
        cx
    }

    #[test]
    fn a_click_on_a_highlighted_block_opens_its_box_and_a_click_elsewhere_leaves_it_open() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        let opening = pages::Note {
            n: 0,
            by: 17,
            height: 1,
            time: None,
            text: "why".into(),
            marks: Vec::new(),
        };
        let thread = pages::Thread {
            thread: 1,
            block: 5,
            by: 17,
            height: 1,
            notes: 1,
        };
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.talk.threads = Loadable::Ready(vec![pages::Threaded {
                thread,
                resolved: false,
                opening,
            }]);
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_mouse_down("pages-row-5", view::MouseDownEvent::default());
        cx.run_until_parked();
        let open = |view: &Pages| view.talk.open.keys().copied().collect::<Vec<_>>();
        cx.update(&pages, |view, _, _| assert_eq!(open(view), [5]));
        cx.simulate_mouse_down("pages-row-6", view::MouseDownEvent::default());
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| assert_eq!(open(view), [5]));
    }

    #[test]
    fn a_resolved_thread_leaves_its_block_a_faint_wash_and_its_box_still_opens_from_the_block() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(2000., 1000.);
        let on = |thread: u64, block: u64, resolved: bool| pages::Threaded {
            thread: pages::Thread {
                thread,
                block,
                by: 17,
                height: 1,
                notes: 2,
            },
            resolved,
            opening: pages::Note {
                n: 0,
                by: 17,
                height: 1,
                time: None,
                text: "why".into(),
                marks: Vec::new(),
            },
        };
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.talk.threads = Loadable::Ready(vec![on(1, 5, true), on(2, 6, false)]);
            cx.notify();
        });
        cx.run_until_parked();
        let resolved = cx.style("pages-row-5").background.clone();
        let open = cx.style("pages-row-6").background.clone();
        assert!(resolved.is_some());
        assert!(open.is_some());
        assert_ne!(format!("{resolved:?}"), format!("{open:?}"));
        assert!(cx.find("pages-row-5-comments").is_some());
        assert!(cx.find("pages-row-6-comments").is_some());
        cx.simulate_mouse_down("pages-row-5", view::MouseDownEvent::default());
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert!(view.talk.open.contains_key(&5))
        });
    }

    #[test]
    fn an_open_box_sits_in_the_page_under_its_block_and_the_page_stays_centred() {
        for (width, wide) in [(NAV + 720., false), (2000., false), (2000., true)] {
            let cx = talk_at(width, wide, two_blocks(), Some(5));
            assert!(cx.find("pages-talk-5").is_some(), "{width}");
            let absolute = StyleRefinement::default().absolute().position;
            assert_ne!(cx.style("pages-talk-5").position, absolute, "{width}");
            let left = cx.style("pages-margin-left");
            let right = cx.style("pages-margin-right");
            assert_eq!(left.flex_grow, right.flex_grow, "{width}");
            assert_eq!(right.min_size.width, None, "{width}");
        }
    }

    fn folded() -> Tree {
        let block = |id, parent, kind, text: &str, pos| pages::Block {
            id,
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 17,
        };
        Tree::of(vec![
            block(pages::TITLE, None, pages::Kind::Title, "T", 1),
            block(
                5,
                None,
                pages::Kind::Toggle { open: false },
                "a closed toggle",
                2,
            ),
            block(
                6,
                Some(5),
                pages::Kind::Paragraph,
                "the block folded in it",
                1,
            ),
        ])
    }

    #[test]
    fn a_card_whose_block_is_not_drawn_leaves_the_page_centred() {
        let width = 2000.;
        for (tree, on) in [(two_blocks(), 9), (folded(), 6)] {
            let cx = talk_at(width, false, tree, Some(on));
            assert!(cx.find(&format!("pages-talk-{on}")).is_none(), "{on}");
            assert_eq!(cx.style("pages-margin-right").min_size.width, None, "{on}");
        }
    }
}
