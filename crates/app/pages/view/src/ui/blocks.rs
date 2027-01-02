//! A page's blocks as the editor draws them, under a pointer and a finger: each block's styled
//! field, its lead, its comments' count or card or a comment to start, who wrote, changed,
//! commented on or works for it, who is on it now (`here.rs`), its section's editors, marks and menus.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use fence_view::{Fence, Key, Source, Stance};
use pages_contract::TITLE;
use view::design::{self, placeholder, space};
use view::motion::Motion;
use view::prelude::*;
use view::wire::{Edge, Mark, TextMark};
use view::{
    Div, FontWeight, InteractiveText, MouseDownEvent, MouseMoveEvent, MouseUpEvent, RowsMoved,
    Stateful, StyledText, TextField, Textarea,
};

use super::across::{
    column, column_w, in_the_column, lane, least_lane, of_the_page, under_the_words, words_and_lane,
};
use super::reads::{Marks, Reads};
use super::{at_work, here};
use crate::block::{Kind, Shape};
use crate::byline::Byline;
use crate::columns::{Bar, Columns, Sizing, Slid, Slides, Table, Width};
use crate::doc::{Doc, Row};
use crate::edit::Choice;
use crate::find::Place;
use crate::hand::field_id;
use crate::inline::Inline;
use crate::keys::COMMENT;
use crate::page_lines::{Drawn, Laid, Line, blocks_on_line};
use crate::pictures::{To, Upload};
use crate::sight::{Owed, Sight};
use crate::slides::{self, Leaving, Spot};
use crate::ui::light::reads_over;
use crate::ui::{Stands, follows, fresh, offer, talk_line};
use crate::{Cx, Kit, MenuKind, Pages, words};
use working_view::Shown;

const ROWS: &str = "pages-rows";
const PICTURE_WAY: Pixels = px(260.);
const BAND: &str = "pages-row-band";
const MENU: &str = "pages-menu";
const EMBED_MAX_H: f32 = 440.;
const TABLE_BORDERS_PX: f32 = 2.;
const TABLE_BAR_ROOM_PX: f64 = 14.;
const TABLE_BAR_PX: f64 = 6.;
const TABLE_BAR_SHORTEST_PX: f64 = 48.;
const TABLE_BAR_INK: f32 = 0.35;
const FIELD_MARGIN: f32 = 10.;
const INDENT_PX: f64 = 24.;
const END_H: view::Rems = design::rem(120.);
const DIGIT_PX: f64 = 10.;
const HOST_LINE: f32 = 1.618;

pub(crate) fn paper(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let (Some(doc), Some(Drawn { state, laid })) = (view.on_paper(), view.open_page.listed.drawn())
    else {
        return div().id("pages-paper");
    };
    let mut marks = Marks::of(view, view.working_marks(cx), k);
    marks.slid = tables_past_the_page(view, (doc, &laid), &marks, k, cx);
    let marks = Rc::new(marks);
    let reads = Reads::of(view, doc, (&laid, &marks), k);
    let moved = cx.processor(
        |view: &mut Pages, (was, now): (Rc<Reads>, Rc<Reads>), _, _| match view.on_paper() {
            Some(doc) => now.moved_since(&was, doc),
            None => RowsMoved::All,
        },
    );
    let kit = *k;
    let lines_marks = marks.clone();
    let rows = view::list(
        ROWS,
        state,
        cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            let view = &*view;
            let line = laid.lines.get(index).copied().unwrap_or(Line::End);
            let drawn = drawn_line(view, line, &lines_marks, cx, &kit);
            let drawn = match tops(view, index, line) {
                true => div()
                    .id("pages-top-picture")
                    .motion(follows::recedes(ROWS, PICTURE_WAY))
                    .child(drawn)
                    .into_any_element(),
                false => drawn,
            };
            placed(view, (index, line), drawn, cx, &kit)
        }),
    )
    .rows_read(reads, moved)
    .size_full();
    let keys = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        selection_key(view, event, window, cx)
    });
    let comments =
        cx.listener(|view: &mut Pages, _: &KeyDownEvent, _, cx| view.comment_selected(cx));
    let pressed = cx.listener(|view: &mut Pages, _: &MouseDownEvent, _, _| view.page_pressed());
    let released = cx.listener(|view: &mut Pages, _: &MouseUpEvent, _, cx| view.page_released(cx));
    let dropped = takes_files(Line::End, cx);
    let leaving = view.open_page.listed.leaving();
    let leaving = (leaving.iter()).filter_map(|left| leaves(view, left, &marks, cx, k));
    let leaving: Vec<AnyElement> = leaving.collect();
    let asked = view.open_page.listed.asks_the_paper().map(|asked| {
        let name = format!("pages-paper-told-{asked}");
        told_place(name, asked, Spot::Paper, cx)
    });
    let sight = sight_name(view, "pages-paper");
    let sight = sight.map(|name| told_sight(name, Sight::paper_told, cx));
    div()
        .id("pages-paper")
        .relative()
        .role(Role::Document)
        .aria_label(doc.called())
        .focusable()
        .size_full()
        .on_key_down(keys)
        .consumes_keys(crate::undo::keys())
        .capture_any_mouse_down(pressed)
        .capture_any_mouse_up(released)
        .when(!view.only_reads(), |paper| {
            paper.on_own_shortcut(COMMENT, comments)
        })
        .when(!view.only_shows(), |paper| paper.on_file_drop(dropped))
        .child(rows)
        .child(follows::read_line("pages-read", ROWS, k.theme.primary))
        .when(!leaving.is_empty(), |paper| {
            paper.child(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .children(leaving),
            )
        })
        .children(asked)
        .children(sight)
}

fn tops(view: &Pages, index: usize, line: Line) -> bool {
    let Line::Block(id) = line else {
        return false;
    };
    let row = view.on_paper().and_then(|doc| doc.row(id));
    index == 1 && row.is_some_and(|row| matches!(row.block.kind, Kind::Image { .. }))
}

fn told_place(name: String, asked: u64, spot: Spot, cx: Cx) -> AnyElement {
    let told = cx.listener(move |view: &mut Pages, place: &Bounds<Pixels>, _, cx| {
        view.line_told(asked, spot, *place, cx)
    });
    tells_its_place(name, told)
}

fn sight_name(view: &Pages, of: &str) -> Option<String> {
    let page = view.doc.as_ref()?.page.id;
    let asked = view.open_page.sight.asks()?;
    Some(format!("{of}-sight-{page}-{asked}"))
}

fn told_sight(
    name: String,
    tell: fn(&mut Sight, Bounds<Pixels>) -> Option<Owed>,
    cx: Cx,
) -> AnyElement {
    let told = cx.listener(move |view: &mut Pages, place: &Bounds<Pixels>, _, cx| {
        let owed = tell(&mut view.open_page.sight, *place);
        view.brings_into_sight(owed, cx)
    });
    tells_its_place(name, told)
}

fn tells_its_place(
    name: String,
    told: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    sensor(ElementId::Name(name.into()), div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(told)
        .into_any_element()
}

fn leaves(view: &Pages, left: &Leaving, marks: &Marks, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let doc = view.on_paper()?;
    let rows = left.lines.iter().filter_map(|line| match line {
        Line::Block(id) => doc.row(*id),
        _ => None,
    });
    let rows: Vec<&Row> = rows.collect();
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let marks = marks.stilled(&ids);
    let drawn = rows.iter().map(|row| {
        let drawn = block(view, row, 0, &marks, cx, k);
        let column = column(view, k).pt(space::XS).child(drawn);
        in_the_column(Line::Block(row.id), column)
    });
    let id = format!("pages-row-{}-leaves", ids.first()?);
    let left = div()
        .id(ElementId::Name(id.into()))
        .absolute()
        .top_full()
        .left_0()
        .right_0()
        .motion(follows::sinks_from(left.way))
        .children(drawn);
    Some(left.into_any_element())
}

fn drawn_line(view: &Pages, line: Line, marks: &Marks, cx: Cx, k: &Kit) -> AnyElement {
    let row = |id| view.on_paper().and_then(|doc| doc.row(id));
    let (row, at) = match line {
        Line::Block(id) => (row(id), 0),
        Line::Table(id, line) => (row(id), row(id).map_or(0, |row| row.line_at(line))),
        Line::End => {
            let under = under_the_words(view, k).children(offer::line(view, cx, k));
            return under.child(end(view, cx)).into_any_element();
        }
    };
    let Some(row) = row else {
        return div().into_any_element();
    };
    let drawn = match at {
        0 => block(view, row, 0, marks, cx, k),
        at => table_line_row(view, row, (at, 0), marks, cx, k),
    };
    let talk = (line == Line::Block(TITLE)).then(|| talk_line::line(view, cx, k));
    let is_title = row.block.kind == Kind::Title;
    let days = is_title.then(|| days(view, cx, k)).flatten();
    div()
        .id(named_by_line(row, at, "-whole"))
        .child(drawn)
        .children(days)
        .children(talk.flatten())
        .into_any_element()
}

/// By when the page is due and which meetings are about it, under its title.
fn days(view: &Pages, cx: Cx, k: &Kit) -> Option<Div> {
    let lines = days_view::ui::lines(&view.open_page.days, &view.chain, &k.ladder, &k.theme, cx)?;
    Some(under_the_words(view, k).pt(space::SM).child(lines))
}

/// The id of what is drawn around the words of a row's line. Each line of a table goes by its own id,
/// the first one too: a cell stands within the same ids whichever lines come and go above it, so
/// whoever types in it keeps the keyboard.
fn named_by_line(row: &Row, at: usize, part: &str) -> ElementId {
    let named = match row.lines.get(at) {
        Some(line) => format!("pages-row-{}-{}{part}", row.id, line.id),
        None => format!("pages-row-{}{part}", row.id),
    };
    ElementId::Name(named.into())
}

/// The paper of a page still being read: a title and a few lines, where they will stand.
pub(crate) fn unread_paper(view: &Pages, k: &Kit) -> AnyElement {
    let fill = k.theme.surface_raised;
    let line = |share: f32| placeholder::line(k.ladder.body, view::relative(share), fill);
    let shapes = div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(placeholder::line(k.ladder.title, placeholder::TITLE, fill))
        .children([1., 0.9, 0.6].map(line));
    let words = placeholder::pane("pages-reading", words::READING_PAGE, shapes, &k.theme);
    let words = under_the_words(view, k).child(words);
    let column = column(view, k).pt(space::XL).child(words);
    in_the_column(Line::End, column).into_any_element()
}

fn placed(
    view: &Pages,
    (index, line): (usize, Line),
    drawn: AnyElement,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let row = |id| view.on_paper().and_then(|doc| doc.row(id));
    let joined = match line {
        Line::Table(id, line) => row(id).is_some_and(|row| row.line_at(line) > 0),
        Line::Block(_) | Line::End => false,
    };
    let first = index == 0;
    let placing = view.open_page.listed.placing(index);
    let place = div()
        .id("pages-line-place")
        .when_some(placing.lets_go, |place, lets_go| {
            place.motion(slides::motion(lets_go))
        })
        .child(drawn);
    let asked = placing.asked.map(|asked| {
        let name = format!("{}-told-{asked}", line.key());
        told_place(name, asked, Spot::Line(index), cx)
    });
    let column = column(view, k)
        .relative()
        .when_some(placing.below, |column, below| column.top(below))
        .when(first, |column| column.pt(space::XL))
        .when(!first & !joined, |column| column.pt(space::XS))
        .when(line == Line::End, |column| column.pb(space::XL))
        .child(place)
        .children(asked)
        .children(drop_line(view, line, k));
    in_the_column(line, column)
        .when(!view.only_shows(), |line_of| {
            line_of.on_file_drop(takes_files(line, cx))
        })
        .into_any_element()
}

fn takes_files(
    over: Line,
    cx: Cx,
) -> impl Fn(&Vec<Picked>, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Pages, files: &Vec<Picked>, _, cx| {
        view.takes_dropped(over, files, cx)
    })
}

/// Shows where files dragged over a line would be put, under all of what the line is of. It is the
/// last thing the line holds, over the rest and nothing to the pointer.
fn drop_line(view: &Pages, line: Line, k: &Kit) -> Option<Div> {
    let doc = view.doc.as_ref().filter(|_| !view.only_shows())?;
    let edge = k.theme.primary;
    let over = div().absolute().inset_0().border_color(edge.opacity(0.));
    let over = match line {
        Line::Table(table, line) if doc.row(table)?.foot() != line => return None,
        Line::Table(..) | Line::Block(_) => over.border_b_2(),
        Line::End => over.border_t_2(),
    };
    Some(over.file_drag_over(move |style| style.border_color(edge)))
}

fn end(view: &Pages, cx: Cx) -> AnyElement {
    if view.only_shows() {
        return div().h(END_H).into_any_element();
    }
    let end =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.end_of_page(window, cx));
    div()
        .id("pages-end")
        .role(Role::Button)
        .aria_label(words::WRITE_AT_END)
        .focusable()
        .w_full()
        .h(END_H)
        .cursor_text()
        .on_click(end)
        .into_any_element()
}

fn reveal_mark(view: &Pages, row: &Row, line: usize) -> Option<Stateful<Div>> {
    let (block, n) = view.open_page.reveal?;
    let is_there = blocks_on_line(row, line).any(|there| there == block);
    let mark = || {
        div()
            .id(ElementId::Name(format!("pages-reveal-{n}").into()))
            .role(Role::Group)
            .aria_label(view.block_called(block))
            .absolute()
            .inset_0()
            .aria_active_descendant()
    };
    is_there.then(mark)
}

fn changed_bar(view: &Pages, row: &Row, line: usize, k: &Kit) -> Option<Stateful<Div>> {
    let changed = &view.open_page.history.changed;
    let behind = view.open_page.language.behind();
    let is_changed = blocks_on_line(row, line).any(|block| {
        let is_behind = behind.is_some_and(|behind| behind.contains(&block));
        changed.contains_key(&block) | is_behind
    });
    let bar = || {
        div()
            .id(named_by_line(row, line, "-changed"))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-8.))
            .w(px(2.))
            .bg(k.theme.accent)
    };
    is_changed.then(bar)
}

const fn rem(px: f64) -> view::Rems {
    design::rem(px)
}

fn selection_key(view: &mut Pages, event: &KeyDownEvent, window: &mut Window, cx: Cx) {
    let writes = !view.only_shows();
    if let Some(way) = crate::undo::asked_by(event).filter(|_| writes) {
        return view.take_back(way, window, cx);
    }
    if window.key_from_inside() {
        return;
    }
    let key = event.keystroke.key.as_str();
    let command = event.keystroke.modifiers.platform | event.keystroke.modifiers.control;
    let shift = event.keystroke.modifiers.shift;
    let plain = !command & !shift & !event.keystroke.modifiers.alt;
    match (key, plain) {
        ("up", true) => return view.step_selected(false, window, cx),
        ("down", true) => return view.step_selected(true, window, cx),
        _ if view.open_page.selected.is_empty() => return,
        ("enter", true) => return view.enter_selected(window, cx),
        _ => {}
    }
    match (key, command, shift) {
        ("c", true, _) => view.copy_selected(cx),
        ("backspace" | "delete", false, _) if writes => view.delete_selected(window, cx),
        ("up", true, true) if writes => view.move_selected(false, cx),
        ("down", true, true) if writes => view.move_selected(true, cx),
        ("up", false, true) => view.select_more(false, window, cx),
        ("down", false, true) => view.select_more(true, window, cx),
        ("escape", _, _) => {
            view.open_page.selected.clear();
            cx.notify();
        }
        _ => {}
    }
}

fn presses(
    block: u64,
    cx: Cx,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(
        move |view: &mut Pages, event: &MouseDownEvent, window, cx| {
            view.pressed(block, event.modifiers.shift, window, cx)
        },
    )
}

fn opens_link(
    at: Place,
    cx: Cx,
) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Pages, event: &MouseUpEvent, _, cx| {
        let held = event.modifiers;
        let opens = (event.button == MouseButton::Left) & (held.platform | held.control);
        if opens & !held.shift {
            view.clicked(at, cx);
        }
    })
}

fn link_chip(view: &Pages, at: Place, kind: &Kind, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let (place, leads) = view.open_page.link_under.as_ref()?;
    if *place != at {
        return None;
    }
    let one = cx.rem_size();
    let clear = (one * first_line(kind, &k.ladder).0, one * space::XS.0);
    let chip = super::linking::chip(view, at, leads, cx, k);
    Some(super::popup_by(Stands::Over, clear, chip))
}

fn block(view: &Pages, row: &Row, depth: usize, marks: &Marks, cx: Cx, k: &Kit) -> AnyElement {
    let id = row.id;
    let theme = k.theme;
    let selected = view.open_page.selected.contains(&id);
    let section = marks.sections.get(&id);
    let indent = row.block.kind.indent() as usize + depth;
    let ground = match (selected, is_all_commented_on(row, 0, marks)) {
        (true, _) => Some(theme.accent_soft),
        (false, true) => Some(theme.surface_raised),
        (false, false) => None,
    };
    let pressed = presses(id, cx);
    let moved = cx.listener(
        move |view: &mut Pages, event: &MouseMoveEvent, window, cx| {
            view.moved(id, event.pressed_button.is_some(), window, cx)
        },
    );
    let told = view.told(k).filter(|_| !marks.still);
    let edited = told.and_then(|fresh| fresh.edited(row, 0));
    let kind = &row.block.kind;
    let (role, said) = match (selected, kind) {
        (true, _) => {
            let chosen = view.open_page.selected.ids().len();
            (Role::Group, words::chosen(view.block_called(id), chosen))
        }
        (false, Kind::Title | Kind::Heading(_)) => {
            (Role::Heading, words::or_kind(&row.field.text(), kind))
        }
        (false, kind) if kind.is_table() => (Role::Group, words::table_row(0, row.lines.len())),
        (false, kind) => (Role::Group, words::kind(kind)),
    };
    let level = match kind {
        Kind::Heading(level) => usize::from(*level),
        _ => 1,
    };
    let came = cx.listener(move |view: &mut Pages, within: &bool, _, cx| {
        view.keys_came_to(Place::Block(id), *within, cx)
    });
    let mut line = div()
        .id(named_by_line(row, 0, ""))
        .on_focus_within(came)
        .relative()
        .flex()
        .items_start()
        .gap(space::SM)
        .pl(rem(INDENT_PX * indent as f64))
        .role(role)
        .aria_label(said)
        .when(role == Role::Heading, |line| line.aria_level(level))
        .when(view.open_page.selected.led_by_keys_to(id), |line| {
            line.aria_active_descendant()
        })
        .on_mouse_move(moved)
        .when(holds_caret(view, id), |line| hears_presses_off(line, cx))
        .when_some(ground, |line, ground| line.bg(ground))
        .children(edited.map(|edited| fresh::light(edited, &theme)));
    line = line.children(read_light(row, 0, marks, k));
    let framed = matches!(&row.block.kind, Kind::Embed { link, .. } if view.embed_open(id, link));
    line = if framed {
        line.child(
            div()
                .id(ElementId::Name(format!("pages-grip-{id}").into()))
                .role(Role::Image)
                .aria_label(words::DRAG_TO_CHOOSE)
                .flex_none()
                .capture_any_mouse_down(pressed)
                .child(design::icon("grip-vertical", k.ladder.icon_row)),
        )
    } else {
        line.capture_any_mouse_down(pressed)
            .when(kind.has_inline(), |line| {
                line.capture_any_mouse_up(opens_link(Place::Block(id), cx))
            })
    };
    if let Some(lead) = lead(view, row, cx, k) {
        line = line.child(lead);
    }
    let ground = ground.unwrap_or(theme.background);
    line = line.child(match marks.still {
        true => still_words(view, row, ground, k),
        false => drawn_words(view, row, (depth, marks), ground, cx, k),
    });
    if !k.margins_hold_faces {
        line = line.children(section.map(|section| section_marks(view, id, section, k)));
    }
    line = line
        .children(changed_bar(view, row, 0, k))
        .children(reveal_mark(view, row, 0));
    let people = (marks.here.get(&(id, 0))).filter(|_| !marks.still);
    let people = people.map(Vec::as_slice).unwrap_or_default();
    let first = first_line(&row.block.kind, &k.ladder);
    let one = cx.rem_size();
    let clear = (one * first.0, one * space::XS.0);
    line = line
        .children(here::beside(view, (id, 0), people, first, k))
        .children(edited.map(|edited| fresh::name_tag(view, edited, people, k)));
    let is_at_words = view.open_page.focus.is_at_the_words_of(id);
    let has_words = !row.field.selection().is_empty();
    let linking = view.open_page.linking.as_ref().map(|open| open.row) == Some(id);
    let is_title = row.block.kind == Kind::Title;
    let has_bar = is_at_words & has_words & !is_title & view.open_page.menu.is_none();
    let bar = match (k.ladder.touch, linking) {
        (true, _) => None,
        (false, true) => super::linking::floating(view, cx, k),
        (false, false) => has_bar.then(|| toolbar(row, cx, k)),
    };
    if let Some(bar) = bar {
        line = line.child(super::popup_by(Stands::Over, clear, bar));
    }
    let open_menu = view.open_page.menu.as_ref().filter(|menu| menu.row == id);
    if open_menu.is_some_and(|_| is_at_words) {
        line = line.child(super::popup_by(
            Stands::Under,
            clear,
            menu(view, first, cx, k),
        ));
    }
    line = line.children(link_chip(view, Place::Block(id), kind, cx, k));
    let beside = lane_and_the_least_it_keeps(view, row, 0, marks, cx, k);
    let line = band(view, named_by_line(row, 0, "-band"), line, beside, k);
    let line = under_its_count(view, row, line, marks, cx, k);
    let line = over_its_box(view, row, 0, line, marks, cx, k);
    let open = !row.is_folded();
    let has_lines_after_it = row.block.kind.is_table() & (depth == 0);
    let holds = !row.children.is_empty() & !has_lines_after_it;
    let is_inside = (depth > 0) & !marks.still;
    let lines_after: Vec<_> = (1..row.lines.len())
        .filter(|_| is_inside)
        .map(|at| table_line_row(view, row, (at, depth), marks, cx, k))
        .collect();
    let inside = holds.then(|| inside(view, row, open, depth, marks, cx, k));
    match lines_after.is_empty() & inside.is_none() {
        true => line,
        false => div()
            .flex()
            .flex_col()
            .child(line)
            .children(lines_after)
            .children(inside)
            .into_any_element(),
    }
}

fn inside(
    view: &Pages,
    row: &Row,
    open: bool,
    depth: usize,
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let pressed = view.open_page.folding == Some(row.id);
    let slides_within = view.open_page.listed.slides_within();
    let lets_go = slides_within.is_some_and(|line| {
        let doc = view.on_paper();
        doc.and_then(|doc| doc.line_of(row.id)) == Some(line)
    });
    let held = (row.children.iter().enumerate()).filter(|_| open);
    let held: Vec<_> = held
        .map(|(at, child)| {
            let rests = match child.block.kind.is_list() {
                true => slides::motion(lets_go),
                false => Motion::default(),
            };
            let turn = pressed.then_some(at);
            div()
                .id(ElementId::Name(
                    format!("pages-row-{}-place", child.id).into(),
                ))
                .pt(space::XS)
                .motion(design::joins(design::appears_in_turn(turn, rests)))
                .child(block(view, child, depth + 1, marks, cx, k))
        })
        .collect();
    div()
        .id(ElementId::Name(
            format!("pages-row-{}-inside", row.id).into(),
        ))
        .motion(match pressed {
            true => design::folds(),
            false => design::stands_as_tall(),
        })
        .children(held)
}

fn section_marks(view: &Pages, head: u64, editing: &BTreeSet<u64>, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let faces = editing.iter().map(|by| {
        let name = view.name_of(*by);
        div()
            .id(ElementId::Name(
                format!("pages-section-{head}-by-{by}").into(),
            ))
            .flex_none()
            .role(Role::Image)
            .aria_label(words::editing_here(&name))
            .child(design::face(view.faces().of(*by), k.ladder.avatar, &theme))
    });
    let faces: Vec<_> = faces.collect();
    div()
        .id(ElementId::Name(format!("pages-section-{head}").into()))
        .max_w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XXS)
        .children(faces)
}

pub(super) fn tipped(face: Stateful<Div>, said: SharedString, theme: Theme) -> Stateful<Div> {
    face.tooltip(move |_, cx| {
        let said = said.clone();
        cx.new(|_| Tip { said, theme }).into()
    })
}

struct Tip {
    said: SharedString,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(space::SM)
            .py(space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_type(design::text::SECONDARY)
            .child(self.said.clone())
    }
}

fn faces(view: &Pages, id: u64, byline: &Byline, k: &Kit) -> Vec<Stateful<Div>> {
    let theme = k.theme;
    let author = view.name_of(byline.author);
    let changer = byline.changer.map(|by| (by, view.name_of(by)));
    let said: SharedString =
        words::byline(&author, changer.as_ref().map(|(_, name)| name.as_str())).into();
    let ring = changer.map(|(by, _)| {
        div()
            .id(ElementId::Name(
                format!("pages-row-{id}-changed-by-{by}").into(),
            ))
            .absolute()
            .right(-space::XXS)
            .bottom(-space::XXS)
            .rounded_full()
            .border_2()
            .border_color(theme.accent)
            .child(design::face(
                view.faces().of(by),
                k.ladder.avatar_inline,
                &theme,
            ))
    });
    let wearer = view.faces().of(byline.author);
    let written = div()
        .id(ElementId::Name(
            format!("pages-row-{id}-by-{}", byline.author).into(),
        ))
        .relative()
        .flex_none()
        .role(Role::Image)
        .aria_label(said.clone())
        .child(design::face(wearer, k.ladder.avatar, &theme))
        .children(ring);
    let mut faces = vec![tipped(written, said, theme)];
    if byline.commenters.is_empty() {
        return faces;
    }
    let commenters = byline.commenters.iter().map(|by| {
        let name = view.name_of(*by);
        let said: SharedString = words::commented(&name).into();
        let face = div()
            .id(ElementId::Name(
                format!("pages-row-{id}-commented-by-{by}").into(),
            ))
            .flex_none()
            .ml(-space::SM)
            .role(Role::Image)
            .aria_label(said.clone())
            .child(design::face(view.faces().of(*by), k.ladder.avatar, &theme));
        tipped(face, said, theme)
    });
    faces.push(
        div()
            .id(ElementId::Name(format!("pages-row-{id}-commenters").into()))
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_y(space::XXS)
            .pl(space::SM)
            .children(commenters),
    );
    faces
}

fn block_open_under(view: &Pages, row: &Row, line: usize) -> Option<u64> {
    let open = view.open_page.talk.open?;
    let is_under = match open == row.id {
        true => row.line_id(line) == row.foot(),
        false => blocks_on_line(row, line).any(|block| block == open),
    };
    is_under.then_some(open)
}

fn over_its_box(
    view: &Pages,
    row: &Row,
    line: usize,
    drawn: AnyElement,
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let card = block_open_under(view, row, line)
        .and_then(|block| Some((block, super::discussion::bubble(view, block, cx, k)?)));
    let Some((block, card)) = card else {
        return drawn;
    };
    let has_a_line_after_it = line + 1 < row.lines.len();
    let below = under_the_words(view, k)
        .id(ElementId::Name(
            format!("pages-bubble-{block}-place").into(),
        ))
        .flex()
        .flex_col()
        .pt(space::XS)
        .when(has_a_line_after_it, |below| below.pb(space::XS))
        .child(card);
    let sight = sight_name(view, &format!("pages-row-{block}"));
    let sight = sight.filter(|_| !marks.still);
    let sight = sight.map(|name| told_sight(name, Sight::box_told, cx));
    div()
        .relative()
        .flex()
        .flex_col()
        .child(drawn)
        .child(below)
        .children(sight)
        .into_any_element()
}

fn comments_mark_w(view: &Pages, id: u64, count: usize, k: &Kit) -> Option<view::Rems> {
    let has_a_mark = (count > 0) | offers_comment(view, id, k);
    has_a_mark.then(|| mark_w(count, k))
}

/// The least a block's lane takes: the mark of its comments and the faces of the agents at work
/// there, which stand beside its words on every pane.
fn least_lane_of(view: &Pages, id: u64, (comments, agents): (usize, usize), k: &Kit) -> view::Rems {
    let comments = comments_mark_w(view, id, comments, k);
    let both = comments.into_iter().chain(at_work::faces_w(agents));
    let held = both.reduce(|before, after| view::Rems(before.0 + space::XS.0 + after.0));
    least_lane(held, k.ladder.touch)
}

/// A phone has no room beside a table that its columns don't need, so the count of the comments on
/// the whole table stands over it there.
fn counts_over(row: &Row, k: &Kit) -> bool {
    row.block.kind.is_table() & k.ladder.touch & !k.margins_hold_faces
}

fn most_beside(row: &Row, marks: &Marks, k: &Kit) -> (usize, usize) {
    let over = counts_over(row, k).then_some(row.id);
    marks.most_beside_a_line_of(row.id, over)
}

fn under_its_count(
    view: &Pages,
    row: &Row,
    drawn: AnyElement,
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let count = marks.comments_on(row.id, (row.id, 0));
    if !(counts_over(row, k) & (count > 0)) {
        return drawn;
    }
    let mark = comments(view, (row.id, row.id), count, marks, cx, k);
    let over = under_the_words(view, k)
        .flex()
        .justify_end()
        .pb(space::XXS)
        .child(mark);
    div()
        .flex()
        .flex_col()
        .child(over)
        .child(drawn)
        .into_any_element()
}

fn is_all_commented_on(row: &Row, line: usize, marks: &Marks) -> bool {
    let on_the_block = marks.comments_on(row.id, (row.id, 0));
    let on_the_line = marks.comments_on(row.line_id(line), (row.id, line));
    on_the_block + on_the_line > 0
}

/// The light that passes over a line while an agent at work there reads.
fn read_light(row: &Row, line: usize, marks: &Marks, k: &Kit) -> Option<Stateful<Div>> {
    let is_read = marks.at_work((row.id, line)).iter().any(Shown::reads);
    is_read.then(|| reads_over(named_by_line(row, line, "-read"), k.theme.highlight))
}

fn lane_and_the_least_it_keeps(
    view: &Pages,
    row: &Row,
    line: usize,
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> (Option<Stateful<Div>>, view::Rems) {
    let (id, at) = (row.id, (row.id, line));
    let least = least_lane_of(view, id, most_beside(row, marks, k), k);
    let is_first = line == 0;
    let (mut beside, mut blocks_beside) = (Vec::new(), Vec::new());
    for block in blocks_on_line(row, line) {
        let byline = marks.bylines.get(&block);
        let byline = byline.into_iter().flat_map(|by| faces(view, block, by, k));
        let count = marks.comments_on(block, at);
        let stands_over = counts_over(row, k) & (block == id);
        let said =
            ((count > 0) & !stands_over).then(|| comments(view, (id, block), count, marks, cx, k));
        let stood = beside.len();
        beside.extend(byline.map(IntoElement::into_any_element));
        beside.extend(said);
        blocks_beside.extend((beside.len() > stood).then_some(block));
    }
    let section = (marks.sections.get(&id)).filter(|_| is_first & k.margins_hold_faces);
    let says_what_it_does =
        section.is_none() && at_work::says_what_it_does(view, at, &blocks_beside, marks, cx);
    let working = at_work::faces(view, at, marks, says_what_it_does, cx, k);
    beside.extend(working.into_iter().map(IntoElement::into_any_element));
    let has_none = is_first & (marks.comments_on(id, at) == 0);
    let to_say = has_none && offers_comment(view, id, k);
    beside.extend(to_say.then(|| comment_to_say(view, id, cx, k)));
    let section = section.map(|section| section_marks(view, id, section, k));
    beside.extend(section.map(IntoElement::into_any_element));
    let lane = (!beside.is_empty()).then(|| {
        let first = first_line(&row.block.kind, &k.ladder);
        lane(named_by_line(row, line, "-lane"), least, first)
            .when(says_what_it_does, |lane| lane.flex_nowrap())
            .children(beside)
    });
    (lane, least)
}

fn offers_comment(view: &Pages, id: u64, k: &Kit) -> bool {
    if view.only_reads() | (id == TITLE) {
        return false;
    }
    if !k.ladder.touch {
        return true;
    }
    let row = view.on_paper().and_then(|doc| doc.row(id));
    let takes_the_caret = row.is_some_and(|row| row.block.kind.takes_the_caret());
    let would_wrap_them_anew = takes_the_caret & !k.margins_hold_faces;
    (view.open_page.in_hand == Some(id)) & !would_wrap_them_anew
}

fn band(
    view: &Pages,
    id: ElementId,
    line: Stateful<Div>,
    beside: (Option<Stateful<Div>>, view::Rems),
    k: &Kit,
) -> AnyElement {
    words_and_lane(view, line, beside, k)
        .id(id)
        .group(BAND)
        .into_any_element()
}

fn shown_when_pointed_at(control: Stateful<Div>) -> Stateful<Div> {
    control
        .opacity(0.)
        .hover(|look| look.opacity(1.))
        .group_hover(BAND, |look| look.opacity(1.))
        .focus(|look| look.opacity(1.))
}

fn bubble_opens_right(view: &Pages, id: u64, marks: &Marks, cx: &App) -> bool {
    let commenters = marks.bylines.get(&id).map_or(0, |by| by.commenters.len());
    super::across::margin_holds_a_bubble(view, commenters, cx)
}

fn count_w(count: usize, k: &Kit) -> view::Rems {
    let digits = rem(DIGIT_PX * words::count(count).len() as f64);
    view::Rems(k.ladder.icon_row.0 + space::XXS.0 + digits.0)
}

fn opens_comments(
    view: &Pages,
    (row, block): (u64, u64),
    (part, says): (&str, &str),
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let open =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open_comments(block, cx));
    div()
        .id(ElementId::Name(format!("pages-row-{block}-{part}").into()))
        .flex_none()
        .capture_any_mouse_down(presses(row, cx))
        .on_click(open)
        .role(Role::Button)
        .focusable()
        .aria_label(words::on(says, &view.block_called(block)))
        .flex()
        .items_center()
        .gap(space::XXS)
        .text_color(k.theme.muted)
}

fn comment_to_say(view: &Pages, id: u64, cx: Cx, k: &Kit) -> AnyElement {
    opens_comments(view, (id, id), ("comment", &words::COMMENT), cx, k)
        .size(rem(24.))
        .justify_center()
        .m(rem(-4.))
        .when(!k.ladder.touch, shown_when_pointed_at)
        .child(design::icon("message-square-plus", k.ladder.icon_row))
        .into_any_element()
}

fn comments(
    view: &Pages,
    (row, block): (u64, u64),
    count: usize,
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let says = words::comments(count);
    let mark = opens_comments(view, (row, block), ("comments", &says), cx, k)
        .w(count_w(count, k))
        .min_h(rem(24.))
        .aria_expanded(view.open_page.talk.open == Some(block))
        .child(design::icon("message-square", k.ladder.icon_row))
        .child(words::count(count));
    let told = view.told(k).filter(|_| !marks.still);
    let bubble = told.and_then(|fresh| fresh.said(block)).and_then(|said| {
        let opens_right = bubble_opens_right(view, block, marks, cx);
        fresh::bubble(view, block, said, opens_right, cx, k)
    });
    div()
        .id(ElementId::Name(format!("pages-row-{block}-said").into()))
        .relative()
        .flex_none()
        .child(mark)
        .children(bubble)
        .into_any_element()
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
        Kind::Todo { .. } => {
            let check = cx.listener(move |view: &mut Pages, event: &ClickEvent, window, cx| {
                view.check(id, cx);
                view.goes_on_writing(event, window);
            });
            Some(
                design::tick_box(
                    ElementId::Name(format!("pages-check-{id}").into()),
                    words::or_kind(&row.field.text(), &row.block.kind),
                    row.block.checked,
                    !view.only_shows(),
                    &k.ladder,
                    &theme,
                    check,
                )
                .flex_none()
                .into_any_element(),
            )
        }
        Kind::Toggle { .. } => {
            let open = !row.is_folded();
            let toggle = cx.listener(move |view: &mut Pages, event: &ClickEvent, window, cx| {
                view.toggle(id, cx);
                view.goes_on_writing(event, window);
            });
            Some(
                design::icon_button(
                    ElementId::Name(format!("pages-toggle-{id}").into()),
                    design::fold_mark(open, k.ladder.icon_row),
                    words::or_kind(&row.field.text(), &row.block.kind),
                    &k.ladder,
                    &theme,
                    toggle,
                )
                .opened(open)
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
                div()
                    .id(ElementId::Name(format!("pages-callout-{id}").into()))
                    .flex_none()
                    .h(first_line(&row.block.kind, &k.ladder))
                    .flex()
                    .items_center()
                    .text_color(theme.muted)
                    .child(design::icon(glyph, k.ladder.icon_row))
                    .into_any_element(),
            )
        }
        _ => {
            let _ = view;
            None
        }
    }
}

fn fence_key(view: &Pages, row: u64) -> String {
    let page = view.doc.as_ref().map_or(0, |doc| doc.page.id);
    format!("pages-{page}-row-{row}-fence")
}

fn fence(view: &Pages, row: &Row, lang: &str, code: AnyElement, cx: Cx, k: &Kit) -> AnyElement {
    let is_in_hand = view.open_page.focus.row() == Some(row.id);
    let source = match (view.only_shows(), is_in_hand) {
        (true, _) => Source::Read,
        (false, true) => Source::Edited,
        (false, false) => Source::Editable,
    };
    let code = match view.only_shows() {
        true => {
            let boxed = div().p(space::MD).bg(k.theme.surface).child(code);
            boxed.into_any_element()
        }
        false => code,
    };
    let key = fence_key(view, row.id);
    let fence = Fence {
        key: Key::of_one_place(&key),
        lang,
        text: &row.field.text(),
        source,
        stance: Stance::Boxed,
        written: None,
        asks_its_reader: false,
        code,
    };
    view.fences.draw(fence, &k.ladder, &k.theme, cx)
}

fn drawn_words(
    view: &Pages,
    row: &Row,
    (depth, marks): (usize, &Marks),
    ground: Hsla,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let words = body(view, row, (depth, marks), cx, k);
    let words = match view.open_page.struck.contains(&row.id) {
        true => div()
            .relative()
            .child(words)
            .child(not_yet_struck(row, ground, k))
            .into_any_element(),
        false => words,
    };
    let drop = drop_to_the_mark(&row.block.kind, &k.ladder);
    div()
        .id(named_by_line(row, 0, "-words"))
        .flex_1()
        .min_w_0()
        .when_some(drop, |words, drop| words.pt(drop))
        .child(words)
        .into_any_element()
}

fn still_words(view: &Pages, row: &Row, ground: Hsla, k: &Kit) -> AnyElement {
    let is_done = row.block.checked;
    let words = copied_words(row, k).when(is_done, |words| {
        words.text_color(k.theme.muted).line_through()
    });
    let is_struck = view.open_page.struck.contains(&row.id);
    div()
        .flex_1()
        .min_w_0()
        .when_some(
            drop_to_the_mark(&row.block.kind, &k.ladder),
            |words, drop| words.pt(drop),
        )
        .child(
            div()
                .relative()
                .child(words)
                .children(is_struck.then(|| not_yet_struck(row, ground, k))),
        )
        .into_any_element()
}

fn copied_words(row: &Row, k: &Kit) -> Div {
    let inline = &row.block.inline;
    let words = StyledText::new(inline.text.clone())
        .with_highlights(inline.looks(&k.theme))
        .with_marks(inline.code());
    div()
        .pr(px(FIELD_MARGIN))
        .text_color(k.theme.foreground)
        .child(words)
}

fn not_yet_struck(row: &Row, ground: Hsla, k: &Kit) -> Stateful<Div> {
    let cover = copied_words(row, k).size_full().bg(ground);
    let id = ElementId::Name(format!("pages-row-{}-strikes", row.id).into());
    design::wipes_off(id, cover, design::STRIKE)
}

/// What an embedded link opens, whole in a box of its own, as its program's view draws it.
fn in_place(row: u64, link: &str, k: &Kit) -> AnyElement {
    let given = view::Given {
        inline: true,
        ..view::Given::default()
    };
    let shown = view::embed(format!("pages-embed-{row}"), link)
        .given(given.to_bytes())
        .flows()
        .w_full();
    let as_tall_as_one_row = div().min_h(k.ladder.row_tall);
    div()
        .flex_1()
        .min_w_0()
        .p(space::MD)
        .border_1()
        .border_color(k.theme.border)
        .child(as_tall_as_one_row.child(shown))
        .into_any_element()
}

fn embedded(view: &Pages, row: u64, link: &str, cx: Cx, k: &Kit) -> AnyElement {
    if view.in_place.shows(link) {
        return in_place(row, link, k);
    }
    let folded = link.to_owned();
    let toggle = cx.listener(move |view: &mut Pages, event: &ClickEvent, window, cx| {
        view.toggle_embed(row, &folded, cx);
        view.goes_on_writing(event, window);
    });
    let opened = link.to_owned();
    let open =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.follow(opened.clone(), cx));
    let under = view.labels.under(link);
    let title = view.labels.title(link);
    let shows = match crate::blocks::names_a_page(link, &view.renames()) {
        true => design::LinkShows::Drawn(None),
        false => design::LinkShows::Framed(|_| px(EMBED_MAX_H)),
    };
    let card = design::LinkCard {
        link,
        label: title.as_deref(),
        caption: Some(&under),
        standing: None,
        unfolded: view.embed_open(row, link),
        shows,
        arriving: false,
        slim: false,
    };
    let id = format!("pages-embed-{row}");
    div()
        .flex_1()
        .min_w_0()
        .child(design::link_card(
            &id, card, &k.ladder, &k.theme, toggle, open,
        ))
        .into_any_element()
}

fn loaded(view: &Pages, url: &str) -> Option<crate::store::Picture> {
    view.open_page.pictures.get(url)?.shown.clone()
}

fn body(view: &Pages, row: &Row, (depth, marks): (usize, &Marks), cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    match &row.block.kind {
        Kind::Divider => div()
            .flex_1()
            .my(space::SM)
            .h(px(1.))
            .bg(theme.border)
            .into_any_element(),
        Kind::Table { .. } | Kind::SizedTable { .. } => {
            table_head(view, row, (depth, marks), cx, k)
        }
        Kind::Image { url } => picture(view, row, url, cx, k),
        Kind::Embed { link, .. } => embedded(view, row.id, link, cx, k),
        kind => {
            let id = row.id;
            let boxed = div().id(words_box(id)).flex_1().min_w_0();
            let boxed = match view.only_shows() {
                true => boxed.child(block_to_read(view, row, cx, k)),
                false => {
                    let came = cx.listener(move |view: &mut Pages, within: &bool, _, cx| {
                        view.came_to_words(id, *within, cx)
                    });
                    let area = as_its_kind(field(view, row, cx), row, k).w_full();
                    boxed.on_focus_within(came).child(area)
                }
            };
            match kind {
                Kind::Quote => boxed
                    .border_l_2()
                    .border_color(theme.border_strong)
                    .pl(space::MD),
                Kind::Callout(_) => boxed.bg(theme.surface).p(space::MD),
                Kind::Title => match view.done_of(row, k) {
                    Some(done) => {
                        fresh::done_after_the_titles_last_word(boxed, &row.field.text(), done, k)
                    }
                    None => boxed,
                },
                Kind::Code { lang } if kind.is_a_picture() => {
                    return fence(view, row, lang, boxed.into_any_element(), cx, k);
                }
                Kind::Code { lang } => {
                    let code = boxed.p(space::MD).when(!lang.is_empty(), |code| {
                        code.child(
                            div()
                                .text_type(design::text::SECONDARY)
                                .text_color(theme.muted)
                                .child(lang.clone()),
                        )
                    });
                    return div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .bg(theme.surface)
                        .child(code)
                        .child(copy_code(view, row.id, cx, k))
                        .into_any_element();
                }
                _ => boxed,
            }
            .into_any_element()
        }
    }
}

/// The words of a block as its kind has them, whether they stand in a field or as a text.
fn as_its_kind<E: Styled>(words: E, row: &Row, k: &Kit) -> E {
    let kind = &row.block.kind;
    let words = match kind_type(kind, &k.ladder) {
        Some(role) => words.text_type(role),
        None => words,
    };
    match kind {
        Kind::Title => words.font_weight(FontWeight::BOLD),
        Kind::Heading(_) => words.font_weight(FontWeight::SEMIBOLD),
        Kind::Code { .. } => words
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(design::text::SECONDARY)
            .whitespace_nowrap(),
        Kind::Raw => words
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(design::text::SECONDARY),
        Kind::Todo { .. } if row.block.checked => words.text_color(k.theme.muted).line_through(),
        _ => words,
    }
}

fn block_to_read(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let inline = &row.block.inline;
    let is_untitled = (row.block.kind == Kind::Title) & inline.text.trim().is_empty();
    let untitled = is_untitled.then(|| Inline::plain(words::UNTITLED.said()));
    let inline = untitled.as_ref().unwrap_or(inline);
    let code = match &row.block.kind {
        Kind::Code { lang } => Some(lang.as_str()),
        Kind::Raw => Some(""),
        _ => None,
    };
    let words = words_to_read(view, Place::Block(row.id), (inline, code), cx, k);
    let words = as_its_kind(words, row, k);
    if !matches!(row.block.kind, Kind::Code { .. }) {
        return words.w_full().into_any_element();
    }
    div()
        .id(ElementId::Name(format!("pages-row-{}-code", row.id).into()))
        .flex()
        .items_start()
        .pb(space::MD)
        .overflow_x_scroll()
        .child(words.flex_none())
        .into_any_element()
}

/// The words at `place` for someone who only reads (`Pages::only_reads`), `code` being the language of
/// those that are code: a text that looks as their field does, whose links open as they are pressed. It
/// is no field, so nothing the page offers at a caret, a mark, a menu, one more row, is offered them.
fn words_to_read(
    view: &Pages,
    place: Place,
    (inline, code): (&Inline, Option<&str>),
    cx: Cx,
    k: &Kit,
) -> InteractiveText {
    let links = match code {
        Some(_) => Vec::new(),
        None => inline.links(),
    };
    let (links, leads): (Vec<_>, Vec<String>) = links.into_iter().unzip();
    let linked = links.iter().zip(&leads).map(|(range, leads)| TextMark {
        range: range.clone().into(),
        mark: Mark::Link(view.leads_to(leads)),
    });
    let marks: Vec<TextMark> = inline.code().chain(linked).collect();
    let looks = inline.with_found(view.found_at(place)).looks(&k.theme);
    let said = StyledText::new(inline.text.clone())
        .with_highlights(looks)
        .with_marks(marks);
    let said = match code {
        Some(language) => said.language(language),
        None => said,
    };
    let press = cx.listener(move |view: &mut Pages, at: &usize, _, cx| {
        if let Some(leads) = leads.get(*at) {
            view.follow(leads.clone(), cx);
        }
    });
    InteractiveText::new(ElementId::Name(place.field().into()), said)
        .on_click(links, move |at, window, app| press(&at, window, app))
}

fn copy_code(view: &Pages, id: u64, cx: Cx, k: &Kit) -> impl IntoElement + use<> {
    let control = crate::edit::code_copy(id);
    let answer = view.open_page.answers.of(&control, cx);
    let copy = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.copy_code(id, cx));
    design::icon_button(
        ElementId::Name(control.into()),
        design::done_icon("copy", words::COPIED, answer, k.ladder.icon_row, &k.theme),
        words::COPY_CODE,
        &k.ladder,
        &k.theme,
        copy,
    )
}

fn drop_to_the_mark(kind: &Kind, ladder: &design::Ladder) -> Option<view::Rems> {
    let (Kind::Todo { .. } | Kind::Toggle { .. }) = kind else {
        return None;
    };
    let line = ladder.body.line?;
    (ladder.hit.0 > line.0).then(|| view::Rems((ladder.hit.0 - line.0) / 2.))
}

fn first_line(kind: &Kind, ladder: &design::Ladder) -> view::Rems {
    if *kind == Kind::Divider {
        return view::Rems(2. * space::SM.0 + rem(1.).0);
    }
    let role = kind_type(kind, ladder).unwrap_or(ladder.body);
    let line = role.line.map_or(role.size.0 * HOST_LINE, |line| line.0);
    let inset = match kind {
        Kind::Callout(_) | Kind::Code { .. } => space::MD.0,
        Kind::Table { .. } | Kind::SizedTable { .. } => space::XS.0,
        Kind::Todo { .. } | Kind::Toggle { .. } => {
            drop_to_the_mark(kind, ladder).map_or(0., |drop| drop.0)
        }
        _ => 0.,
    };
    view::Rems(line + 2. * inset)
}

/// The title and the headings of a document, which somebody writes to be read through: larger than any
/// words of the app's own, so that whoever leafs through finds a part of it.
#[expect(
    clippy::disallowed_methods,
    reason = "a document has more depths of heading than a screen has sizes"
)]
const fn of_the_document(size: f64, line: Option<f64>) -> design::Type {
    let line = match line {
        Some(line) => Some(rem(line)),
        None => None,
    };
    design::Type::off_the_scale(rem(size), line)
}

pub(super) fn title_type(ladder: &design::Ladder) -> design::Type {
    match ladder.touch {
        true => of_the_document(22., Some(27.)),
        false => of_the_document(32., None),
    }
}

fn kind_type(kind: &Kind, ladder: &design::Ladder) -> Option<design::Type> {
    let role = match (kind, ladder.touch) {
        (Kind::Title, _) => title_type(ladder),
        (Kind::Heading(1), true) => of_the_document(20., Some(24.)),
        (Kind::Heading(1), false) => of_the_document(26., None),
        (Kind::Heading(2), true) => of_the_document(17., Some(21.)),
        (Kind::Heading(2), false) => of_the_document(21., None),
        (Kind::Heading(_), true) => ladder.body,
        (Kind::Heading(_), false) => of_the_document(17., None),
        _ => return None,
    };
    Some(role)
}

/// The box around the words of a block, which is told as the keys come to them.
fn words_box(block: u64) -> ElementId {
    ElementId::Name(format!("{}-box", field_id(block)).into())
}

fn field(view: &Pages, row: &Row, cx: Cx) -> Textarea {
    let id = row.id;
    let (kind, menu) = (&row.block.kind, view.menu_keys(id));
    let (anywhere, edges) = crate::keys::claims(kind, menu, view.host_gives_up_tab);
    let label = words::kind(&row.block.kind);
    let placeholder = match (&row.block.kind, view.open_page.focus.row() == Some(id)) {
        (Kind::Title, _) => words::UNTITLED.said(),
        (Kind::Paragraph, true) => words::TYPE_HERE.said(),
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
        .walks(MENU)
        .placeholder(placeholder)
        .found(view.found_at(Place::Block(id)))
        .found(view.words_being_linked(id).map(|words| (words, true)))
        .claims(anywhere)
        .claims(crate::keys::shortcuts(cx))
        .on_change(changed)
        .on_key(keyed);
    let area = match kind {
        Kind::Code { lang } => area.language(lang.clone()),
        _ => area,
    };
    edges
        .into_iter()
        .fold(area, |area, (edge, claim): (Edge, _)| {
            area.claim_at(edge, claim)
        })
}

fn beside_a_table(depth: usize) -> f32 {
    let borders = rem(f64::from(TABLE_BORDERS_PX)).0;
    let indent = rem(INDENT_PX * depth as f64).0;
    borders + indent
}

fn mark_w(comments: usize, k: &Kit) -> view::Rems {
    match comments {
        0 => k.ladder.icon_row,
        comments => count_w(comments, k),
    }
}

fn cell_insets() -> f32 {
    2. * space::SM.0
}

fn table_of(view: &Pages, row: &Row, (depth, least_lane): (usize, view::Rems), k: &Kit) -> Table {
    let count = (row.lines.iter()).map(|line| line.cells.len()).max();
    let count = count.unwrap_or(0);
    let dragged = (view.open_page.sizing.as_ref())
        .filter(|sizing| sizing.table == row.id)
        .filter(|sizing| sizing.from.len() == count);
    let least = design::least_column(k.ladder.body).0;
    Table {
        columns: match dragged {
            Some(sizing) => Columns::all_kept(sizing.widths()),
            None => Columns::of(count, row.block.kind.kept_widths(), least),
        },
        beside: beside_a_table(depth),
        least_lane,
    }
}

/// The tables that reach past the page, each as far as it is slid there. The paper alone asks it, of
/// every table at once, so that a line of one that fits is drawn once for every width of the pane.
fn tables_past_the_page(
    view: &Pages,
    (doc, laid): (&Doc, &Laid),
    marks: &Marks,
    k: &Kit,
    cx: &App,
) -> BTreeMap<u64, Slid> {
    let tables = laid.tables.iter().filter_map(|(id, depth)| {
        let row = doc.row(*id)?;
        let least = least_lane_of(view, *id, most_beside(row, marks, k), k);
        let table = table_of(view, row, (*depth, least), k);
        Some((*id, table, view.slid_to(*id)))
    });
    let tables: Vec<_> = tables.collect();
    of_the_page(view, cx, move |page| {
        let slid = tables
            .iter()
            .map(|(id, table, at)| (*id, table.slid_on(page, *at)));
        slid.filter(|(_, slid)| slid.slide.most > 0.).collect()
    })
}

/// As wide as its column, whatever is in it: one that shares starts from its least, which its insets
/// are part of. Started from nothing it would start from its insets, and a line that has no cell in a
/// column has none there.
fn as_wide<E: Styled>(drawn: E, width: Width) -> E {
    let drawn = drawn.min_w_0();
    match width {
        Width::Kept(width) => drawn.flex_none().w(view::Rems(width)),
        Width::Shared { least } => {
            (drawn.flex_grow(1.).flex_shrink_0()).flex_basis(view::Rems(least))
        }
    }
}

/// The edges of a table's columns, each at the end of its own over the table's head.
fn column_edges(view: &Pages, id: u64, table: &Rc<Table>, cx: Cx, k: &Kit) -> AnyElement {
    let widths = table.columns.widths();
    let last = widths.len().saturating_sub(1);
    let columns = widths.iter().enumerate().map(|(column, width)| {
        let inner = column < last;
        let edge = match view.only_shows() {
            true => at_the_end_of_its_column(edge_line(inner, k)),
            false => column_edge((id, column), inner, table, cx, k),
        };
        as_wide(div().relative(), *width).child(edge)
    });
    let columns: Vec<_> = columns.collect();
    div()
        .absolute()
        .inset_0()
        .flex()
        .children(columns)
        .into_any_element()
}

fn edge_line(inner: bool, k: &Kit) -> Div {
    div()
        .w(px(1.))
        .h_full()
        .when(inner, |drawn| drawn.bg(k.theme.border))
}

fn at_the_end_of_its_column(edge: impl IntoElement) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(view::relative(1.))
        .flex()
        .child(edge)
        .into_any_element()
}

fn column_edge(
    (id, column): (u64, usize),
    inner: bool,
    table: &Rc<Table>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let edge = format!("pages-table-{id}-edge-{column}");
    let table = Rc::clone(table);
    let begun = move |view: &Pages, cx: &App| {
        let widths = table.widths_on(of_the_page(view, cx, |page| page));
        Sizing::begun(id, column, widths, cell_insets())
    };
    let begins = begun.clone();
    let dragged = cx.listener(
        move |view: &mut Pages, delta: &(Pixels, Pixels), window, cx| {
            let moved = f32::from(delta.0) / f32::from(window.rem_size());
            view.drag_column(begins(view, cx), moved, cx)
        },
    );
    let released = cx.listener(|view: &mut Pages, _: &(), _, cx| view.release_column(cx));
    let stepped = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, _, cx| {
        let step = match event.keystroke.modifiers.shift {
            true => 4. * space::SM.0,
            false => space::SM.0,
        };
        let moved = match event.keystroke.key.as_str() {
            "left" => -step,
            "right" => step,
            _ => return,
        };
        view.step_column(begun(view, cx), moved, cx)
    });
    let handle = view::resize_handle(ElementId::Name(edge.into()), edge_line(inner, k))
        .on_drag(dragged)
        .on_release(released)
        .role(Role::Splitter)
        .aria_label(words::RESIZE_COLUMN)
        .aria_orientation(design::Orientation::Vertical)
        .focusable()
        .on_key_down(stepped);
    at_the_end_of_its_column(handle)
}

fn table_head(
    view: &Pages,
    row: &Row,
    (depth, marks): (usize, &Marks),
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let least = least_lane_of(view, row.id, most_beside(row, marks, k), k);
    let table = Rc::new(table_of(view, row, (depth, least), k));
    let edges = column_edges(view, row.id, &table, cx, k);
    table_line(view, row, 0, (table, Some(edges)), marks, cx, k)
}

fn heads(table: &Row) -> Vec<String> {
    let first = table.lines.first().into_iter();
    let cells = first.flat_map(|line| &line.cells);
    cells.map(|cell| cell.field.text()).collect()
}

fn table_bar(table: u64, Slid { slide, room }: Slid, cx: Cx, k: &Kit) -> AnyElement {
    let bar = Bar::of(slide, room, rem(TABLE_BAR_SHORTEST_PX).0);
    let drawn = div()
        .w(view::Rems(bar.thumb))
        .h(rem(TABLE_BAR_PX))
        .bg(k.theme.foreground.opacity(TABLE_BAR_INK));
    let dragged = cx.listener(
        move |view: &mut Pages, delta: &(Pixels, Pixels), window, cx| {
            let moved = f32::from(delta.0) / f32::from(window.rem_size());
            view.drag_table(table, moved * bar.slid_by_a_rem, slide, cx)
        },
    );
    let step = design::least_column(k.ladder.body).0;
    let keyed = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, _, cx| {
        let by = match event.keystroke.key.as_str() {
            "left" => -step,
            "right" => step,
            "home" => -slide.most,
            "end" => slide.most,
            _ => return,
        };
        view.slide_table(table, by, slide, cx)
    });
    let name = format!("pages-table-{table}-bar");
    let thumb = view::resize_handle(ElementId::Name(name.into()), drawn)
        .cursor(view::CursorStyle::Arrow)
        .on_drag(dragged)
        .role(Role::Slider)
        .aria_label(words::SCROLL_TABLE)
        .aria_orientation(design::Orientation::Horizontal)
        .aria_numeric_value(f64::from(100. * slide.rems / slide.most))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .focusable()
        .on_key_down(keyed);
    let at = div()
        .absolute()
        .top(rem((TABLE_BAR_ROOM_PX - TABLE_BAR_PX) / 2.))
        .left(view::Rems(bar.before))
        .child(thumb);
    div()
        .relative()
        .w_full()
        .h(rem(TABLE_BAR_ROOM_PX))
        .child(at)
        .into_any_element()
}

/// It clips only where its table slides. What clips shows where its box ends, so the app draws it anew
/// wherever that is another pixel, and with it all that it clips.
fn table_line(
    view: &Pages,
    row: &Row,
    line: usize,
    (table, edges): (Rc<Table>, Option<AnyElement>),
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let (id, line_id) = (row.id, row.line_id(line));
    let theme = k.theme;
    let last = line + 1 >= row.lines.len();
    let is_over_a_box = block_open_under(view, row, line).is_some();
    let is_chosen = view.open_page.selected.contains(&id);
    let slid = marks.slid.get(&id).copied().unwrap_or_default();
    let slide = slid.slide;
    let ways = slide.slides();
    let has_a_bar = last & !k.ladder.touch & (ways != Slides::Nowhere);
    let bar = has_a_bar.then(|| table_bar(id, slid, cx, k));
    let line_h = k.ladder.body.line.unwrap_or(k.ladder.body.size).0;
    let slides = Rc::clone(&table);
    let panned = cx.listener(
        move |view: &mut Pages, event: &view::ScrollEvent, window, cx| {
            let rem = f32::from(window.rem_size());
            let moved = event.delta.pixel_delta(px(line_h * rem));
            let (table, at) = (Rc::clone(&slides), view.slid_to(id));
            let slide = of_the_page(view, cx, move |page| table.slid_on(page, at).slide);
            view.slide_table(id, -f32::from(moved.x) / rem, slide, cx)
        },
    );
    let heads = heads(row);
    let is_the_head = edges.is_some();
    let cells = row.lines.get(line).map_or(&[][..], |line| &line.cells);
    let said = row.block.rows.get(line).map_or(&[][..], Vec::as_slice);
    let cells = table
        .columns
        .widths()
        .iter()
        .enumerate()
        .map(|(column, width)| {
            let divided = !is_the_head & (column > 0);
            let Some(cell) = cells.get(column) else {
                return as_wide(div(), *width)
                    .when(divided, |cell| divides(cell, k))
                    .into_any_element();
            };
            let at = Place::Cell(id, cell.id);
            let head = heads.get(column).map_or("", String::as_str);
            let named = words::cell(line, column, head);
            let is_commented_on = marks.comments_on(cell.id, (id, line)) > 0;
            let boxed = as_wide(div().id(words_box(cell.id)), *width)
                .when(is_commented_on & !is_chosen, |cell| {
                    cell.bg(theme.surface_raised)
                })
                .px(space::SM)
                .py(space::XS);
            let boxed = match view.only_shows() {
                true => {
                    let said = said.get(column).map(|said| (said, None));
                    let said = said.map(|said| words_to_read(view, at, said, cx, k).w_full());
                    boxed.role(Role::Group).aria_label(named).children(said)
                }
                false => {
                    let hovered = cx.listener(move |view: &mut Pages, over: &bool, _, _| {
                        view.hand_on_cell(at, *over)
                    });
                    let came = cx.listener(move |view: &mut Pages, within: &bool, _, cx| {
                        view.came_to_cell(at, *within, cx)
                    });
                    boxed
                        .on_hover(hovered)
                        .on_focus_within(came)
                        .capture_any_mouse_up(opens_link(at, cx))
                        .child(cell_field(view, at, &cell.field, named, cx))
                        .children(link_chip(view, at, &row.block.kind, cx, k))
                }
            };
            boxed
                .when(divided, |cell| divides(cell, k))
                .into_any_element()
        });
    let cells: Vec<_> = cells.collect();
    let narrowest = view::Rems(table.columns.narrowest() + rem(TABLE_BORDERS_PX.into()).0);
    let grid = div()
        .relative()
        .flex_none()
        .map(|grid| match table.columns.some_share() {
            true => grid.w_full().min_w(narrowest),
            false => grid.w(narrowest),
        })
        .flex()
        .border_x_1()
        .border_t_1()
        .when(last | is_over_a_box, |grid| grid.border_b_1())
        .border_color(theme.border)
        .when(is_the_head, |head| {
            head.font_weight(FontWeight::SEMIBOLD).bg(theme.surface)
        })
        .ml(view::Rems(-slide.rems))
        .text_type(k.ladder.body)
        .children(cells)
        .children(edges);
    let foot = last.then(|| super::tables::foot(view, id, cx, k)).flatten();
    let drawn = div()
        .id(ElementId::Name(
            format!("pages-table-{id}-{line_id}").into(),
        ))
        .w_full()
        .min_w_0()
        .flex()
        .map(|line| match ways {
            Slides::Nowhere => line,
            Slides::OneWay(way) => line.overflow_hidden().on_scroll_wheel(panned).pans(way),
            Slides::EitherWay => line.overflow_hidden().on_scroll_wheel(panned),
        })
        .when(bar.is_some(), |line| line.flex_col().items_start())
        .child(grid)
        .children(bar);
    match foot {
        Some(foot) => div().child(drawn).child(foot).into_any_element(),
        None => drawn.into_any_element(),
    }
}

fn cell_field(view: &Pages, at: Place, held: &TextField, named: String, cx: Cx) -> Textarea {
    let (table, cell) = (at.row(), at.words());
    let keyed = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, window, cx| {
        let key = view::wire::keyboard::KeyState::from(&event.keystroke);
        view.cell_keyed(at, &key, window, cx)
    });
    let changed = cx.listener(
        move |view: &mut Pages, change: &view::wire::TextChange, _, cx| {
            view.cell_changed(table, cell, change, cx)
        },
    );
    let (anywhere, edges) = crate::keys::cell_claims();
    let area = Textarea::new(ElementId::Name(at.field().into()), held, named)
        .quiet()
        .caret_only()
        .found(view.found_at(at))
        .claims(anywhere)
        .claims(COMMENT.claims(cx))
        .on_change(changed)
        .on_key(keyed);
    edges
        .into_iter()
        .fold(area, |area, (edge, claim)| area.claim_at(edge, claim))
}

/// The line between a cell and the one before it.
fn divides<E: ParentElement>(cell: E, k: &Kit) -> E {
    let drawn = div().absolute().top_0().bottom_0().left_0().w(px(1.));
    cell.child(drawn.bg(k.theme.border))
}

fn holds_caret(view: &Pages, block: u64) -> bool {
    let caret = view.open_page.focus.caret();
    caret.is_some_and(|words| words.block == block)
}

fn line_holds_caret(view: &Pages, table: &Row, line: usize) -> bool {
    let line = table.lines.get(line);
    line.is_some_and(|line| holds_caret(view, line.id))
}

fn hears_presses_off(words: Stateful<Div>, cx: Cx) -> Stateful<Div> {
    words.on_mouse_down_out(cx.listener(|view: &mut Pages, _: &MouseDownEvent, _, cx| {
        view.press_lands(None, cx);
    }))
}

fn table_line_row(
    view: &Pages,
    row: &Row,
    (line, depth): (usize, usize),
    marks: &Marks,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let id = row.id;
    let people = (marks.here.get(&(id, line))).map_or(&[][..], Vec::as_slice);
    let theme = k.theme;
    let (lane, least) = lane_and_the_least_it_keeps(view, row, line, marks, cx, k);
    let table = Rc::new(table_of(view, row, (depth, least), k));
    let pressed = presses(id, cx);
    let moved = cx.listener(
        move |view: &mut Pages, event: &MouseMoveEvent, window, cx| {
            view.moved(id, event.pressed_button.is_some(), window, cx)
        },
    );
    let drawn = table_line(view, row, line, (table, None), marks, cx, k);
    let said = words::table_row(line, row.lines.len());
    let first = first_line(&row.block.kind, &k.ladder);
    let here = here::beside(view, (id, line), people, first, k);
    let has_caret = line_holds_caret(view, row, line);
    let edited = view.told(k).and_then(|fresh| fresh.edited(row, line));
    let at = div()
        .id(named_by_line(row, line, ""))
        .relative()
        .flex()
        .items_start()
        .gap(space::SM)
        .pl(rem(INDENT_PX * depth as f64))
        .role(Role::Group)
        .aria_label(said)
        .on_mouse_move(moved)
        .when(has_caret, |at| hears_presses_off(at, cx))
        .when(is_all_commented_on(row, line, marks), |at| {
            at.bg(theme.surface_raised)
        })
        .when(view.open_page.selected.contains(&id), |at| {
            at.bg(theme.accent_soft)
        })
        .capture_any_mouse_down(pressed)
        .children(edited.map(|edited| fresh::light(edited, &theme)))
        .children(read_light(row, line, marks, k))
        .child(
            div()
                .id(named_by_line(row, line, "-words"))
                .flex_1()
                .min_w_0()
                .child(drawn),
        )
        .children(changed_bar(view, row, line, k))
        .children(reveal_mark(view, row, line))
        .children(here)
        .children(edited.map(|edited| fresh::name_tag(view, edited, people, k)));
    let at = band(
        view,
        named_by_line(row, line, "-band"),
        at,
        (lane, least),
        k,
    );
    over_its_box(view, row, line, at, marks, cx, k)
}

fn is_being_read(view: &Pages, url: &str) -> bool {
    let picture = view.open_page.pictures.get(url);
    let is_read = picture.is_some_and(|picture| picture.is_read);
    !is_read & view.picture_path(url).is_some()
}

fn picture(view: &Pages, row: &Row, url: &str, cx: Cx, k: &Kit) -> AnyElement {
    let upload = view.upload_to(row.id);
    let going = upload.and_then(|upload| Some((upload, upload.went()?)));
    let Some((upload, went)) = going else {
        let stopped = upload.and_then(Upload::stopped);
        return match url.is_empty() {
            true => picture_place(view, row.id, stopped, cx, k),
            false => picture_in_files(view, row, url, None, cx, k),
        };
    };
    let is_in_files = loaded(view, url).is_some();
    let shown = match is_in_files {
        true => picture_in_files(view, row, url, upload.shown.clone(), cx, k),
        false => stands_in(upload.shown.clone(), &k.theme),
    };
    let was = view.uploads.before(row.id, went, cx);
    in_its_shape(div(), view, upload.size)
        .id(ElementId::Name(
            format!("pages-image-{}-upload", row.id).into(),
        ))
        .when(!is_in_files, |picture| {
            picture
                .role(Role::Image)
                .aria_label(words::going_up(&upload.name))
        })
        .relative()
        .child(shown)
        .children(design::covered(went, was, &k.theme))
        .into_any_element()
}

/// The place of a picture that has none: what became of it, and for a writer a way to choose one.
fn picture_place(view: &Pages, block: u64, stopped: Option<&str>, cx: Cx, k: &Kit) -> AnyElement {
    let theme = &k.theme;
    let (said, ink) = match stopped {
        Some(why) => (why, theme.danger),
        None => (words::NO_PICTURE_YET.said(), theme.muted),
    };
    let part = |part: &str| ElementId::Name(format!("pages-image-{block}-{part}").into());
    let chooses = (!view.only_shows()).then(|| {
        let picks = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
            view.picks_pictures(To::Place(block), cx)
        });
        let words = words::CHOOSE_PICTURE;
        design::button(part("choose"), words, &k.ladder, theme, picks)
    });
    let words = div()
        .id(part("words"))
        .min_w_0()
        .text_color(ink)
        .child(said.to_owned());
    let beside = div().flex_1().min_w_0().flex();
    let beside = match k.ladder.touch {
        true => beside.flex_col().items_start().gap(space::MD).child(words),
        false => beside.items_center().gap(space::MD).child(words.flex_1()),
    };
    div()
        .id(part("place"))
        .flex_1()
        .min_w_0()
        .flex()
        .gap(space::SM)
        .p(space::MD)
        .bg(theme.surface)
        .map(|place| match k.ladder.touch {
            true => place.items_start(),
            false => place.items_center(),
        })
        .child(design::icon("image", k.ladder.icon_row).text_color(theme.muted))
        .child(beside.children(chooses))
        .into_any_element()
}

/// `picture`, and where it moves how far it has played, on a line that hangs from it.
fn as_it_plays(
    view: &Pages,
    row: &Row,
    (url, size): (&str, (u32, u32)),
    picture: view::Img,
    cx: Cx,
    k: &Kit,
) -> (Stateful<view::Img>, Option<AnyElement>) {
    let id = ElementId::Name(format!("pages-image-{}", row.id).into());
    let read = view.open_page.pictures.get(url);
    let played = read.map(|read| read.played.clone()).unwrap_or_default();
    let (hears, acts) = (url.to_owned(), url.to_owned());
    let told = cx.listener(move |view: &mut Pages, state: &MediaState, _, cx| {
        view.picture_told(&hears, state, cx)
    });
    let does = cx.listener(move |view: &mut Pages, act: &design::PlayAct, _, cx| {
        view.play_picture(&acts, act.clone(), cx)
    });
    let line = format!("pages-image-{}-play", row.id);
    let line = design::play_line(line, id.clone(), &played, does);
    let (width, _) = view::picture::fit(size, (column_w(view), f32::INFINITY));
    let line = line.and_then(|line| line.under(width, &k.ladder, &k.theme, cx));
    (played.of_a_picture(id, picture, told), line)
}

/// As wide as the picture is, at most the page's column and what the page has for it, in the picture's
/// own shape.
fn in_its_shape<E: Styled>(drawn: E, view: &Pages, size: (u32, u32)) -> E {
    let (width, height) = view::picture::fit(size, (column_w(view), f32::INFINITY));
    drawn
        .w(rem(f64::from(width)))
        .max_w_full()
        .aspect_ratio(width / height)
        .flex_none()
}

/// What stands where a picture is until it is read: the picture itself as its writer gave it, while
/// this view has it.
fn stands_in(given: Option<Arc<Image>>, theme: &Theme) -> AnyElement {
    match given {
        Some(given) => img(given)
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => div().size_full().bg(theme.surface).into_any_element(),
    }
}

pub(crate) fn picture_in_files(
    view: &Pages,
    row: &Row,
    url: &str,
    given: Option<Arc<Image>>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let theme = k.theme;
    let alt = row.block.inline.text.clone();
    let words = match alt.is_empty() {
        true => url.to_owned(),
        false => alt.clone(),
    };
    let said = words::opens(&words::or_kind(&alt, &row.block.kind));
    let link = url.to_owned();
    let leads = view.leads_to(url);
    let opens =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.follow(link.clone(), cx));
    let quiet = move |words: String| {
        div()
            .flex_1()
            .p(space::MD)
            .bg(theme.surface)
            .text_color(theme.muted)
            .child(words)
    };
    let Some(picture) = loaded(view, url) else {
        let line = quiet(words)
            .id(ElementId::Name(
                format!("pages-image-{}-words", row.id).into(),
            ))
            .role(Role::Link)
            .aria_label(said)
            .focusable()
            .resource(leads)
            .on_click(opens);
        return match is_being_read(view, url) {
            true => design::spinner_after(line, &theme).into_any_element(),
            false => line
                .child(design::quiet(words::NOT_SHOWN, &theme))
                .into_any_element(),
        };
    };
    let fallback = words.clone();
    let drawn = in_its_shape(blob_img(picture.blobs), view, picture.size);
    let (drawn, line) = as_it_plays(view, row, (url, picture.size), drawn, cx, k);
    let drawn = drawn
        .role(Role::Link)
        .aria_label(said)
        .focusable()
        .resource(leads)
        .on_click(opens)
        .object_fit(ObjectFit::Contain)
        .with_loading(move || stands_in(given.clone(), &theme))
        .with_fallback(move || {
            let words = quiet(fallback.clone());
            words
                .child(design::quiet(words::NOT_SHOWN, &theme))
                .into_any_element()
        });
    in_its_shape(div().relative(), view, picture.size)
        .child(drawn)
        .children(line)
        .into_any_element()
}

/// A mark's button on either bar stands lit while all the chosen words have its mark.
pub(super) fn says_if_on<F>(
    button: design::IconButton<F>,
    is_on: bool,
    theme: &Theme,
) -> design::IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let button = button.toggled(is_on);
    match is_on {
        true => button.bg(theme.accent_soft).text_color(theme.foreground),
        false => button,
    }
}

fn toolbar(row: &Row, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let mark = |id: &'static str, glyph: &'static str, label: Words, mark: Mark, cx: Cx| {
        let is_on = row.is_marked(&mark);
        let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.mark_selection(mark.clone(), window, cx)
        });
        let button = design::icon_button(
            id,
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            press,
        );
        says_if_on(button, is_on, &theme)
            .enabled(row.block.kind.has_inline())
            .into_any_element()
    };
    let turn =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.turn_into_menu(window, cx));
    let comment = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.start_comment(cx));
    let rule = || div().w(px(1.)).h(rem(18.)).bg(theme.border);
    let bar = div()
        .id("pages-format")
        .flex()
        .items_center()
        .gap(space::XXS)
        .p(space::XXS)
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
        ));
    super::linking::raised(bar, k)
}

fn menu(view: &Pages, line: view::Rems, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(open) = view.open_page.menu.as_ref() else {
        return div().into_any_element();
    };
    let choices: Rc<[Choice]> = view.menu_choices().into();
    let picked = open.highlight.picked(choices.len());
    let title = match open.kind {
        MenuKind::Pages => words::PAGES_TO_LINK,
        MenuKind::People => words::PEOPLE,
        MenuKind::TurnInto => words::TURN_INTO,
        MenuKind::Blocks => words::BLOCKS,
    };
    let pick =
        cx.listener(|view: &mut Pages, index: &usize, window, cx| view.pick(*index, window, cx));
    let list = design::composite(MENU, Role::ListBox, title)
        .active(picked.unwrap_or_default(), choices.len())
        .on_press(move |press, window, app| pick(&press.index, window, app));
    let items = list.items();
    let ladder = k.ladder;
    let looking = match open.kind {
        MenuKind::People => view.people.is_loading(),
        MenuKind::Pages => view.linkable.is_looking(),
        MenuKind::Blocks | MenuKind::TurnInto => false,
    };
    let empty = choices.is_empty() && !looking;
    let rows = uniform_list("pages-menu-rows", choices.len(), move |range, _, _| {
        range
            .map(|index| {
                let row = menu_item(
                    &choices[index],
                    (index, picked == Some(index)),
                    &theme,
                    &ladder,
                );
                items.item(index, row, Role::ListBoxOption)
            })
            .collect::<Vec<_>>()
    })
    .track_scroll(open.highlight.scroll())
    .with_sizing_behavior(ListSizingBehavior::Infer)
    .flex_shrink(1.)
    .min_h(px(0.));
    let one = cx.rem_size();
    let (wide, tall) = cx.measure(move |pane| {
        let inside = |side: Pixels, most: view::Rems| {
            let room = side / one - 2. * space::SM.0;
            view::Rems(room.clamp(0., most.0))
        };
        let strips = 2. * ladder.header.0;
        let beside = (pane.height / one - strips - line.0) / 2. - space::XS.0 - space::SM.0;
        let two_rows = 2. * ladder.row.0;
        (
            inside(pane.width, rem(280.)),
            view::Rems(beside.clamp(two_rows, rem(320.).0)),
        )
    });
    let frame = list
        .build()
        .w(wide)
        .max_h(tall)
        .flex()
        .flex_col()
        .py(space::XS)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .shadow_md()
        .occlude()
        .child(design::eyebrow(title, &k.ladder, &theme).px(space::MD))
        .child(rows)
        .when(empty, |menu| {
            menu.child(
                div()
                    .px(space::MD)
                    .text_color(theme.muted)
                    .child(words::NO_MATCH),
            )
        });
    frame.into_any_element()
}

fn menu_item(
    choice: &Choice,
    (index, selected): (usize, bool),
    theme: &Theme,
    ladder: &design::Ladder,
) -> Stateful<Div> {
    let (glyph, label, hint, picture): (_, SharedString, _, _) = match choice {
        Choice::Block(label, glyph, _) => (Some(*glyph), (*label).into(), None, None),
        Choice::SubPage => (Some("file-plus"), words::SUB_PAGE.into(), None, None),
        Choice::Embed(_) => (Some("app-window"), words::EMBED.into(), None, None),
        Choice::Page(_, title) => {
            let shown = words::shown_title(title);
            (Some("file-text"), shown.into(), None, None)
        }
        Choice::Person(person) => (
            None,
            person.shown().into(),
            person.hint.clone().map(SharedString::from),
            person.picture.clone(),
        ),
    };
    let item = mention_view::Item {
        id: ElementId::Name(format!("pages-menu-{index}").into()),
        glyph: glyph.map(SharedString::from),
        label,
        hint,
        picture,
        network: match choice {
            Choice::Person(person) => person.network.clone(),
            _ => None,
        },
        logo: match choice {
            Choice::Person(person) => person.logo.clone(),
            _ => None,
        },
        selected,
    }
    .drawn(theme);
    match ladder.touch {
        true => design::pressed_row(item.h(ladder.row).text_type(ladder.body), ladder),
        false => item,
    }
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
            Some(of_the_document(32., None))
        );
        assert_eq!(kind_type(&Kind::Paragraph, &design::TOUCH), None);
    }

    #[test]
    fn under_a_finger_the_first_line_beside_a_mark_that_is_pressed_sits_centred_in_its_hit() {
        let ladder = design::TOUCH;
        let line = ladder.body.line.expect("a finger's body has a line");
        for marked in [Kind::Todo { indent: 0 }, Kind::Toggle { open: false }] {
            let drop = drop_to_the_mark(&marked, &ladder).expect("the hit is taller than a line");
            assert_eq!(drop.0 * 2. + line.0, ladder.hit.0, "{marked:?}");
            assert_eq!(first_line(&marked, &ladder).0, ladder.hit.0, "{marked:?}");
            assert_eq!(drop_to_the_mark(&marked, &design::POINTER), None);
        }
        assert_eq!(drop_to_the_mark(&Kind::Paragraph, &ladder), None);
    }
}

#[cfg(test)]
mod row_tests {
    mod by_hand;
    mod by_keys;
    mod comment_box;
    mod page_menu;
    mod panel_heads;
    mod standing;
    mod tables;
    mod to_dos;
    mod toggles;

    use std::rc::Rc;

    use view::accounts::Accounts;
    use view::methods::{LinkPlace, LinkVisit, Visit};
    use view::prelude::*;
    use view::testing::TestAppContext;

    use view::wire::Node;
    use view::wire::keyboard::{Key, Named};

    use crate::block::Kind;
    use crate::columns::Width;
    use crate::doc::Doc;
    use crate::find::Place;
    use crate::focus::Focus;
    use crate::sync::{Sync, Tree};
    use crate::ui::blocks::first_line;
    use crate::{Menu, MenuKind, Pages};

    fn person(number: u64, name: &str) -> identity_role::Known {
        identity_role::Known::from(identity_role::Profile {
            number,
            name: name.into(),
            kind: identity_role::Kind::User,
        })
    }

    fn agent(number: u64) -> identity_role::Known {
        identity_role::Known::from(identity_role::Profile {
            number,
            name: format!("agent {number}"),
            kind: identity_role::Kind::Program {
                manager: 15,
                category: identity_role::Category::Agent,
                standing: identity_role::Standing::Active,
                script: None,
            },
        })
    }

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
        let block = |id, kind, text: &str, pos, by| pages::PageBlock {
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

    /// The view's host where nothing is answered yet, on a network with a program for what is said and
    /// one for its files.
    fn on_a_network() -> TestAppContext {
        let cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<files_trait::Asked>>();
        host.never::<view::methods::Query<programs_role::Contract>>();
        host.fills(files_trait::NAME, Some("ducktape-industries/files"));
        cx
    }

    #[test]
    fn a_blocks_words_keep_their_box_whatever_is_drawn_beside_them() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        let mut words = Vec::new();
        for state in 0..5 {
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
                view.open_page.focus = Focus::on((state == 1).then_some(5));
                view.accounts.meet([agent(17)]);
                view.open_page.present = Default::default();
                if state == 2 {
                    view.hears_editing(17, 5, cx);
                }
                view.open_page.history.changed = Rc::new(match state == 3 {
                    true => [(5, 17)].into(),
                    false => Default::default(),
                });
                view.chain = CHAIN.into();
                view.open_page.talk.open = (state == 4).then_some(5);
                cx.notify();
            });
            cx.run_until_parked();
            words.push(cx.style("pages-row-5-words").clone());
            assert!(cx.find("pages-row-5-by-17").is_some(), "state {state}");
            if state == 4 {
                assert!(cx.find("pages-bubble-5").is_some());
            }
        }
        assert!(words.windows(2).all(|pair| pair[0] == pair[1]));
    }

    #[test]
    fn a_code_blocks_lines_keep_whole_and_every_other_block_wraps() {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let code = pages::Kind::Code {
            lang: String::new(),
        };
        let blocks = Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, "words that wrap", 2),
            block(
                6,
                code,
                "+--------+     +--------+\n| a wide |---->| diagram|",
                3,
            ),
        ]);
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        for (touch, width, height) in [(false, 1800., 1000.), (true, 390., 844.)] {
            cx.simulate_touch(touch);
            cx.simulate_resize(width, height);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, blocks.clone()), 100));
                cx.notify();
            });
            cx.run_until_parked();
            let nowrap = Some(view::wire::gpui::WhiteSpace::Nowrap);
            let code = cx.style("pages-block-6").text.white_space;
            let words = cx.style("pages-block-5").text.white_space;
            assert_eq!(code, nowrap, "touch {touch}");
            assert_ne!(words, nowrap, "touch {touch}");
        }
    }

    #[test]
    fn a_long_line_of_code_scrolls_in_its_box_for_who_only_reads_and_other_words_fill_theirs() {
        let code = pages::Kind::Code {
            lang: "rust".into(),
        };
        let long = "a line of code that is longer than the page is wide";
        let blocks = vec![(5, pages::Kind::Paragraph, "Before"), (6, code, long)];
        let (mut cx, pages) = with_blocks(blocks);
        cx.update(&pages, |view, _, cx| {
            view.key = Some(view::methods::KeyState::Absent);
            cx.notify();
        });
        cx.run_until_parked();
        let scrolls = Some(view::wire::gpui::Overflow::Scroll);
        let boxed = cx.style("pages-row-6-code");
        assert_eq!(boxed.overflow.x, scrolls);
        assert!(
            boxed.padding.bottom.is_some(),
            "the bar stands under the words"
        );
        let code = cx.style("pages-block-6").size.width;
        let words = cx.style("pages-block-5").size.width;
        assert_eq!(code, None, "as wide as its longest line");
        assert!(words.is_some());
    }

    fn linked() -> Tree {
        let block = |id, kind, text: &str, marks, pos| pages::PageBlock {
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
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", Vec::new(), 1),
            block(
                5,
                pages::Kind::Paragraph,
                "see https://x.y/a",
                vec![link_marked("https://x.y/a")],
                2,
            ),
        ])
    }

    fn link_marked(leads: &str) -> pages::Marked {
        pages::Marked {
            start: 4,
            end: 17,
            style: pages::Style::Link(leads.into()),
        }
    }

    #[test]
    fn a_command_click_opens_the_link_under_the_caret_and_an_arrow_onto_one_opens_nothing() {
        let mut cx = on_a_network();
        let host = cx.host();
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
        let opened = || host.visited(view::methods::LinkPlace::Here);
        let pressed = MouseDownEvent {
            modifiers: command,
            ..Default::default()
        };
        cx.simulate_mouse_down("pages-block-5", pressed);
        cx.simulate_select("pages-block-5", 8..8);
        cx.run_until_parked();
        cx.simulate_mouse_up("pages-block-5", up(view::Modifiers::default()));
        assert!(opened().is_empty());
        cx.simulate_mouse_up("pages-block-5", up(command));
        assert_eq!(opened(), ["https://x.y/a".to_owned()]);
        cx.simulate_select("pages-block-5", 10..10);
        cx.run_until_parked();
        assert_eq!(opened().len(), 1);
    }

    #[test]
    fn the_header_leads_to_history_under_a_pointer_and_a_finger() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        for me in [17, 15] {
            cx.update(&pages, |view, _, cx| {
                view.me = Some(me);
                view.accounts = Accounts::holding([person(15, "orthory")]);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.find("pages-history").is_some(), "{me}");
        }
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        assert!(
            cx.find("pages-history").is_none(),
            "its title's menu has it"
        );
        cx.simulate_click("pages-page-open");
        cx.run_until_parked();
        assert!(cx.find(crate::more::HISTORY_ITEM).is_some());
    }

    fn table_of(lines: &[&[&str]]) -> Tree {
        table_after((pages::Kind::Paragraph, None), lines)
    }

    fn table_after(under: (pages::Kind, Option<u64>), lines: &[&[&str]]) -> Tree {
        Tree::of(table_blocks(under, lines))
    }

    fn table_blocks(
        (kind, parent): (pages::Kind, Option<u64>),
        lines: &[&[&str]],
    ) -> Vec<pages::PageBlock> {
        let block = |id, parent, kind, text: &str, pos| pages::PageBlock {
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
        let columns = lines.iter().map(|cells| cells.len()).max().unwrap_or(0);
        let table = pages::Kind::Table {
            aligns: vec![String::new(); columns],
        };
        let mut blocks = vec![
            block(pages::TITLE, None, pages::Kind::Title, "T", 1),
            block(5, None, kind, "words that stay put", 2),
            block(6, parent, table, "", 3),
        ];
        let mut id = 7;
        for (line, cells) in (2..).zip(lines) {
            let row = id;
            blocks.push(block(row, Some(6), pages::Kind::Row, "", line));
            id += 1;
            for (column, text) in (2..).zip(cells.iter().copied()) {
                blocks.push(block(id, Some(row), pages::Kind::Cell, text, column));
                id += 1;
            }
        }
        blocks
    }

    fn line_of(columns: usize, line: usize) -> u64 {
        7 + (line * (columns + 1)) as u64
    }

    fn cell_of(columns: usize, line: usize, column: usize) -> String {
        crate::hand::field_id(line_of(columns, line) + 1 + column as u64)
    }

    fn table() -> Tree {
        table_of(&[&["When", "What"], &["Tuesday", "the plan for tomorrow"]])
    }

    /// How wide the app lays out the columns of the table 6 where it stands so deep, with so many
    /// comments beside it, in pixels.
    fn columns_laid_out(
        cx: &mut TestAppContext,
        pages: &Entity<Pages>,
        stood: (usize, usize),
    ) -> Vec<f32> {
        let rem = f32::from(cx.rem_size());
        let widths = cx.update(pages, |view, _, cx| {
            let k = crate::ui::kit(view, design::POINTER, cx);
            let row = view.doc.as_ref().and_then(|doc| doc.row(6));
            let (depth, comments) = stood;
            let least = super::least_lane_of(view, 6, (comments, 0), &k);
            let table = super::table_of(view, row.expect("the table"), (depth, least), &k);
            table.widths_on(super::of_the_page(view, cx, |page| page))
        });
        widths.into_iter().map(|width| width * rem).collect()
    }

    /// The width a cell or a column's edge is laid out by, every part of it that says one.
    fn width_of(style: &view::StyleRefinement) -> impl PartialEq + std::fmt::Debug + use<> {
        (
            (style.size.width, style.min_size.width),
            (style.flex_grow, style.flex_shrink, style.flex_basis),
        )
    }

    #[test]
    fn a_long_table_lowers_every_line_so_the_app_measures_the_whole_page() {
        let words: Vec<[String; 2]> = (0..150)
            .map(|line| [format!("when {line}"), format!("what {line}")])
            .collect();
        let cells: Vec<[&str; 2]> = (words.iter())
            .map(|[when, what]| [when.as_str(), what.as_str()])
            .collect();
        let lines: Vec<&[&str]> = cells.iter().map(|cells| cells.as_slice()).collect();
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table_of(&lines)), 100));
            cx.notify();
        });
        cx.run_until_parked();
        let drawn = |cx: &TestAppContext, line: usize| cx.find(&cell_of(2, line, 0)).is_some();
        let lowered = (0..150).filter(|line| drawn(&cx, *line)).count();
        assert_eq!(lowered, 150, "every line of the table is lowered");
    }

    #[test]
    fn a_caret_sent_to_a_block_far_below_lands_in_its_field() {
        let block = |id: u64, kind, text: String, pos: u8| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text,
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let mut blocks = vec![block(pages::TITLE, pages::Kind::Title, "T".into(), 1)];
        blocks.extend((0..150u8).map(|at| {
            let words = format!("line {at}");
            block(5 + u64::from(at), pages::Kind::Paragraph, words, at + 2)
        }));
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, Tree::of(blocks)), 1000));
            cx.notify();
        });
        cx.run_until_parked();
        let far = crate::hand::field_id(145);
        cx.update(&pages, |view, _, cx| {
            view.open_page.pending_focus = Some(Place::Block(145));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.focused().and_then(Node::key), Some(far.as_str()));
    }

    #[test]
    fn every_rows_cells_start_where_the_headers_do_and_share_the_page_whatever_word_a_cell_holds() {
        let cipher = "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519";
        let blocks = table_of(&[
            &["What", "Suite", "Threat"],
            &["Sealed folders", cipher, "HNDL"],
            &[
                "Delivery",
                "X25519",
                "HNDL. the ciphertext stays public on the chain",
            ],
        ]);
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        for (width, height) in [(1800., 1000.), (390., 844.)] {
            cx.simulate_resize(width, height);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, blocks.clone()), 100));
                cx.notify();
            });
            cx.run_until_parked();
            let least = design::least_column(design::POINTER.body).0;
            for (line, column) in (0..3).flat_map(|line| [(line, 0), (line, 1), (line, 2)]) {
                let style = cx.style(&format!("{}-box", cell_of(3, line, column)));
                let at = format!("width {width}, line {line}, column {column}");
                assert_eq!(
                    view::testing::drawn_px(style.min_size.width),
                    Some(0.),
                    "{at}"
                );
                assert_eq!(style.overflow.x, None, "{at}");
                let mut shared = super::as_wide(div(), Width::Shared { least });
                assert_eq!(width_of(style), width_of(shared.style()), "{at}");
            }
            let laid_out = columns_laid_out(&mut cx, &pages, (0, 0));
            assert_eq!(laid_out, [laid_out[0]; 3], "width {width}");
        }
    }

    /// A page of what is as wide as the page itself: a table, one with a kept column, a picture.
    fn as_wide_as_the_page(view: &mut Pages, cx: &mut Context<Pages>) {
        let url = "/shared/design/a.png";
        let lines: [&[&str]; 2] = [&["When", "What"], &["Tuesday", "keys"]];
        let mut blocks = table_blocks((pages::Kind::Paragraph, None), &lines);
        let after = |id, parent, kind, text: &str| pages::PageBlock {
            id,
            parent,
            pos: vec![id as u8],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let sized = pages::Kind::SizedTable {
            aligns: vec![String::new(); 2],
            widths: vec![1000],
        };
        blocks.extend([
            after(20, None, sized, ""),
            after(21, Some(20), pages::Kind::Row, ""),
            after(22, Some(21), pages::Kind::Cell, "Who"),
            after(23, Some(21), pages::Kind::Cell, "Where"),
            after(24, None, pages::Kind::Image { url: url.into() }, "a canvas"),
        ]);
        view.me = Some(15);
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, Tree::of(blocks)), 100));
        let mut picture = crate::open_page::Picture::read(url.into(), url.into(), cx);
        picture.shown = Some(crate::store::Picture {
            blobs: vec![CHAIN.into()],
            size: (1440, 900),
        });
        view.open_page.pictures.insert(url.into(), picture);
    }

    const WIDE_LINES: [&str; 4] = [
        "pages-table-6-7",
        "pages-table-6-10",
        "pages-table-20-21",
        "pages-image-24",
    ];

    /// Whether the last frame brought a cell, or the picture, anew.
    fn brings_a_wide_line(cx: &TestAppContext) -> bool {
        let patches = format!("{:?}", cx.last_frame().patches);
        ["-box", "pages-image-24"]
            .iter()
            .any(|part| patches.contains(part))
    }

    #[test]
    fn a_line_as_wide_as_the_page_is_drawn_once_for_every_width_of_it() {
        let (mut cx, pages) = paged(700., false, |_| {});
        cx.host()
            .never::<view::methods::Query<files_trait::Asked>>();
        cx.update(&pages, |view, _, cx| {
            as_wide_as_the_page(view, cx);
            cx.notify();
        });
        cx.run_until_parked();
        for line in WIDE_LINES {
            assert!(cx.find(line).is_some(), "{line}");
        }
        let renders = cx.renders();
        for width in 500..700 {
            cx.simulate_resize(width as f32, 1000.);
            cx.run_until_parked();
        }
        assert_eq!(cx.renders(), renders);
        cx.memo_checks(false);
        cx.update(&pages, |view, _, cx| {
            view.side = crate::Side::History;
            cx.notify();
        });
        cx.simulate_resize(1100., 1000.);
        cx.run_until_parked();
        for dragged in [-10., -20., 15.] {
            cx.simulate_drag("pages-side-resize", dragged, 0.);
            assert!(!brings_a_wide_line(&cx), "dragged by {dragged}");
        }
    }

    #[test]
    fn a_dragged_column_edge_widens_its_column_in_every_line_and_its_release_keeps_the_widths() {
        let mut cx = on_a_network();
        let host = cx.host();
        host.never::<view::methods::Submit<pages::Pages>>();
        host.handle::<view::methods::HostRandom>(|len| Ok(vec![14; len as usize]));
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let mut doc = Doc::of(page(), Sync::of(1, 0, table()), 100);
            doc.by = view.me;
            view.doc = Some(doc);
            cx.notify();
        });
        cx.run_until_parked();
        let rem = f32::from(cx.rem_size());
        let width = |cx: &TestAppContext, line: usize, column: usize| {
            let style = cx.style(&format!("{}-box", cell_of(2, line, column)));
            view::testing::drawn_px(style.size.width).expect("a cell draws its own width")
        };
        let before = columns_laid_out(&mut cx, &pages, (0, 0));
        cx.simulate_drag("pages-table-6-edge-0", 40., 0.);
        cx.run_until_parked();
        for line in 0..2 {
            assert!(
                (width(&cx, line, 0) - before[0] - 40.).abs() < 0.05,
                "line {line}"
            );
            assert!(
                (width(&cx, line, 1) - before[1]).abs() < 0.05,
                "line {line}"
            );
        }
        let sent = || host.requests::<view::methods::Submit<pages::Pages>>();
        assert!(sent().is_empty(), "a drag sends nothing until it is let go");
        cx.simulate_release("pages-table-6-edge-0");
        cx.run_until_parked();
        let edits: Vec<pages::BlockEdit> = (sent().into_iter())
            .flat_map(|op| match op {
                pages::Op::Edit { edits, .. } => edits,
                _ => Vec::new(),
            })
            .collect();
        let [
            pages::BlockEdit::SetKind {
                block: 6,
                kind: pages::Kind::SizedTable { aligns, widths },
            },
        ] = edits.as_slice()
        else {
            panic!("{edits:?}");
        };
        assert_eq!(aligns, &vec![String::new(); 2]);
        let kept: Vec<f32> = (widths.iter())
            .map(|width| *width as f32 / 100. * rem)
            .collect();
        assert!((kept[0] - before[0] - 40.).abs() < 0.2, "{kept:?}");
        assert!((kept[1] - before[1]).abs() < 0.2, "{kept:?}");
        assert!(
            (width(&cx, 1, 0) - kept[0]).abs() < 0.2,
            "the kept width is what is drawn"
        );
    }

    #[test]
    fn every_line_of_a_table_takes_the_pages_width_as_it_turns_wide_and_back() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        for (wide, column) in [(false, 720.), (true, 960.), (false, 720.)] {
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                if view.doc.is_none() {
                    view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
                }
                view.wide = wide;
                cx.notify();
            });
            cx.run_until_parked();
            let words = Some(words_in(column).into());
            for line in ["pages-row-5", "pages-row-6-7", "pages-row-6-10"] {
                assert_eq!(cx.style(line).size.width, words, "{line} wide {wide}");
            }
        }
    }

    #[test]
    fn an_arrow_on_a_focused_column_edge_keeps_one_step_at_once() {
        let mut cx = on_a_network();
        let host = cx.host();
        host.never::<view::methods::Submit<pages::Pages>>();
        host.handle::<view::methods::HostRandom>(|len| Ok(vec![14; len as usize]));
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let mut doc = Doc::of(page(), Sync::of(1, 0, table()), 100);
            doc.by = view.me;
            view.doc = Some(doc);
            cx.notify();
        });
        cx.run_until_parked();
        let second = columns_laid_out(&mut cx, &pages, (0, 0))[1];
        cx.simulate_focus("pages-table-6-edge-1");
        cx.simulate_key_down("pages-table-6-edge-1", "left");
        cx.run_until_parked();
        let sent = host.requests::<view::methods::Submit<pages::Pages>>();
        let edits: Vec<pages::BlockEdit> = (sent.into_iter())
            .flat_map(|op| match op {
                pages::Op::Edit { edits, .. } => edits,
                _ => Vec::new(),
            })
            .collect();
        let [
            pages::BlockEdit::SetKind {
                block: 6,
                kind: pages::Kind::SizedTable { widths, .. },
            },
        ] = edits.as_slice()
        else {
            panic!("{edits:?}");
        };
        let rem = f32::from(cx.rem_size());
        let step_px = design::space::SM.0 * rem;
        let kept = widths[1] as f32 / 100. * rem;
        assert!(
            (kept - (second - step_px)).abs() < 0.2,
            "{kept} after {second}"
        );
    }

    fn swiped(cx: &mut TestAppContext, by: f32) {
        let (x, y) = (view::px(by), view::px(0.));
        let event = view::ScrollEvent {
            delta: view::ScrollDelta::Pixels(view::Point { x, y }),
            touch_phase: view::TouchPhase::Moved,
            source: view::ScrollSource::Touch,
            ..Default::default()
        };
        cx.simulate_scroll_wheel("pages-table-6-7", event);
        cx.run_until_parked();
    }

    #[test]
    fn a_table_takes_a_sideways_swipe_only_the_ways_it_still_slides_and_clips_only_then() {
        use view::wire::Pans;
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(390., 844.);
        let drawn = |cx: &mut TestAppContext, columns: usize| {
            let line = vec!["cell"; columns];
            let tree = table_of(&[&line, &line]);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
                cx.notify();
            });
            cx.run_until_parked();
        };
        let takes = |cx: &TestAppContext, columns: usize| {
            [0, 1].map(|line| {
                let line = line_of(columns, line);
                let line = cx.interactivity(&format!("pages-table-6-{line}"));
                (line.on_scroll_wheel.is_some(), line.pans)
            })
        };
        let clips = |cx: &TestAppContext, columns: usize| {
            [0, 1].map(|line| {
                let line = line_of(columns, line);
                let style = cx.style(&format!("pages-table-6-{line}"));
                style.overflow.x.is_some()
            })
        };
        for columns in [2, 3] {
            drawn(&mut cx, columns);
            assert_eq!(
                takes(&cx, columns),
                [(false, None); 2],
                "{columns} columns fit"
            );
            assert_eq!(clips(&cx, columns), [false; 2], "{columns} columns fit");
        }
        drawn(&mut cx, 60);
        assert_eq!(clips(&cx, 60), [true; 2]);
        assert_eq!(
            takes(&cx, 60),
            [(true, Some(Pans::Left)); 2],
            "at its start"
        );
        swiped(&mut cx, -40.);
        assert_eq!(takes(&cx, 60), [(true, None); 2], "in its middle");
        swiped(&mut cx, -40_000.);
        assert_eq!(takes(&cx, 60), [(true, Some(Pans::Right)); 2], "at its end");
        swiped(&mut cx, 40_000.);
        assert_eq!(
            takes(&cx, 60),
            [(true, Some(Pans::Left)); 2],
            "back at its start"
        );
    }

    #[test]
    fn at_phone_width_the_words_take_the_pane_and_the_table_draws_in_it() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(390., 844.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            view.accounts.meet([agent(17)]);
            view.hears_editing(17, 5, cx);
            cx.notify();
        });
        cx.run_until_parked();
        let wrote = format!("pages-row-{}-by-15", pages::TITLE);
        assert!(cx.find(&wrote).is_none(), "no margin for faces");
        let editing = format!("pages-section-{}-by-17", pages::TITLE);
        assert!(cx.find(&editing).is_some());
        let paper = cx.style("pages-paper");
        assert_eq!(paper.padding.right, paper.padding.left);
        let frame = cx.node("pages-table-6-7").style();
        assert!(frame.is_some());
    }

    fn drawn_deferred(node: &Node, deferred: bool, key: &str) -> Option<bool> {
        let deferred = deferred | matches!(node, Node::Deferred { .. });
        if node.key() == Some(key) {
            return Some(deferred);
        }
        (node.children().iter()).find_map(|child| drawn_deferred(child, deferred, key))
    }

    fn holds_picture(node: &Node) -> bool {
        matches!(node, Node::Image { fallback: true, .. })
            || node.children().iter().any(holds_picture)
    }

    #[test]
    fn a_row_drawn_before_its_writers_picture_lands_draws_it_once_it_does() {
        let mut cx = on_a_network();
        let host = cx.host();
        host.handle::<view::methods::BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nface".to_vec())));
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.accounts.meet([identity_role::Known {
                avatar: Some(files_trait::BlobId::Sha256([17; 32])),
                ..person(17, "chief")
            }]);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(holds_picture(cx.node("pages-row-5-by-17")));
    }

    #[test]
    fn a_picture_is_drawn_from_its_files_blobs_at_the_columns_width_and_no_bytes_cross() {
        const OBJECT: [u8; 32] = [6; 32];
        const CHUNK: [u8; 32] = [9; 32];
        let named = |digest: &[u8; 32]| format!("sha256:{}", abi::hex(&digest[..]));
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.extend(13u32.to_be_bytes());
        png.extend(b"IHDR");
        png.extend(2296u32.to_be_bytes());
        png.extend(1488u32.to_be_bytes());
        let mut cx = on_a_network();
        let host = cx.host();
        host.handle::<view::methods::Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::Begins { .. } => {
                Ok(files_trait::Reply::Contents(files_trait::Contents {
                    snapshot: files_trait::Snapshot::named(files_trait::BlobId::Sha256(OBJECT)),
                    bytes: png.clone(),
                    ends: false,
                }))
            }
            files_trait::Query::Stands { path } => {
                let entry = files_trait::EntryInfo {
                    path,
                    node: files_trait::Node::File {
                        file: files_trait::BlobId::Sha256(OBJECT),
                        size: 3,
                        exec: false,
                    },
                    meta: Default::default(),
                };
                Ok(files_trait::Reply::Stood(files_trait::Stood {
                    snapshot: None,
                    entry: Some(entry),
                }))
            }
            files_trait::Query::Held { .. } => {
                Ok(files_trait::Reply::Held(Some(files_trait::Held {
                    size: 3,
                    meta: Default::default(),
                    sealed: false,
                    pieces: vec![files_trait::Piece {
                        blob: files_trait::BlobId::Sha256(CHUNK),
                        len: 3,
                    }],
                })))
            }
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let pictured = pages::PageBlock {
                id: 5,
                parent: None,
                pos: vec![2],
                kind: pages::Kind::Image {
                    url: "/shared/design/a.png".into(),
                },
                text: "a canvas".into(),
                marks: Vec::new(),
                checked: false,
                rev: 1,
                by: 17,
            };
            view.doc = Some(Doc::of(
                page(),
                Sync::of(1, 0, Tree::of(vec![pictured])),
                100,
            ));
            cx.notify();
        });
        cx.run_until_parked();
        let Node::Image { data, .. } = cx.node("pages-image-5") else {
            panic!("the picture is an image");
        };
        assert_eq!(
            data,
            &Some(view::wire::ImageData::Blobs(vec![named(&CHUNK)]))
        );
        assert!(host.requests::<view::methods::BlobGet>().is_empty());
        let style = cx.style("pages-image-5");
        assert_eq!(style.size.width, Some(super::rem(720.).into()));
        assert_eq!(style.max_size.width, Some(view::relative(1.).into()));
    }

    fn two_blocks() -> Tree {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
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

    const FRAME_LINK: &str =
        "duck://dognet-b5b6ea90/@ducktape-industries/files/shared/design/x.grida/frame-1";

    fn with_blocks(blocks: Vec<(u64, pages::Kind, &str)>) -> (TestAppContext, Entity<Pages>) {
        let mut cx = on_a_network();
        let host = cx.host();
        host.never::<view::methods::Submit<pages::Pages>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        let mut rows = vec![(pages::TITLE, pages::Kind::Title, "T")];
        rows.extend(blocks);
        let rows = (rows.into_iter().enumerate())
            .map(|(at, (id, kind, text))| pages::PageBlock {
                id,
                parent: None,
                pos: vec![at as u8 + 1],
                kind,
                text: text.into(),
                marks: Vec::new(),
                checked: false,
                rev: 1,
                by: 15,
            })
            .collect();
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, Tree::of(rows)), 100));
            cx.notify();
        });
        cx.run_until_parked();
        (cx, pages)
    }

    #[test]
    fn a_shift_press_inside_a_frame_does_not_extend_the_document_selection() {
        let embed = pages::Kind::Embed {
            link: FRAME_LINK.into(),
            show: pages::Show::Live,
        };
        let (mut cx, pages) =
            with_blocks(vec![(5, pages::Kind::Paragraph, "Before"), (7, embed, "")]);
        cx.update(&pages, |view, _, cx| {
            view.open_page.focus = Focus::on(Some(5));
            cx.notify();
        });
        cx.run_until_parked();
        let shift = || MouseDownEvent {
            modifiers: view::Modifiers {
                shift: true,
                ..Default::default()
            },
            ..Default::default()
        };
        cx.simulate_mouse_down("pages-embed-7", shift());
        cx.update(&pages, |view, _, _| {
            assert!(view.open_page.selected.is_empty())
        });
        cx.simulate_mouse_down("pages-grip-7", shift());
        cx.update(&pages, |view, _, _| {
            assert!(view.open_page.selected.contains(&7))
        });
        cx.simulate_focus("pages-embed-7-open");
        cx.simulate_key_down("pages-embed-7-open", "delete");
        cx.update(&pages, |view, _, _| {
            assert!(view.doc.as_ref().unwrap().row(5).is_some())
        });
    }

    #[test]
    fn another_page_listed_in_a_page_opens_in_a_pane_of_its_own() {
        const ANOTHER: &str = "duck://dognet-b5b6ea90/@ducktape-industries/pages/2";
        let embed = pages::Kind::Embed {
            link: ANOTHER.into(),
            show: pages::Show::Card,
        };
        let (mut cx, pages) = with_blocks(vec![(7, embed, "")]);
        cx.update(&pages, |view, _, _| view.chain = CHAIN.into());
        cx.simulate_click("pages-embed-7-open");
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Beside), [ANOTHER]);
        let shown = pages.read(|view| view.doc.as_ref().map(|doc| doc.page.id));
        assert_eq!(shown, Some(1));
    }

    #[test]
    fn a_canvas_embed_starts_open_in_its_card_and_its_title_row_folds_or_opens_it() {
        let embed = pages::Kind::Embed {
            link: FRAME_LINK.into(),
            show: pages::Show::Picture,
        };
        let (mut cx, _) = with_blocks(vec![(7, embed, "")]);
        let Node::Embed { link, .. } = cx.node("pages-embed-7").clone() else {
            panic!("a canvas starts open, live");
        };
        assert_eq!(link, FRAME_LINK);
        assert!(cx.find("pages-embed-show-7").is_none(), "no Show as button");
        cx.simulate_click("pages-embed-7-open");
        cx.run_until_parked();
        assert_eq!(
            cx.host().visited(view::methods::LinkPlace::Here),
            [FRAME_LINK.to_owned()]
        );
        cx.simulate_click("pages-embed-7-unfold");
        cx.run_until_parked();
        assert!(cx.find("pages-embed-7").is_none(), "its chevron folds it");
    }

    #[test]
    fn a_block_holding_one_duck_link_turns_into_an_embed_of_it() {
        let link = format!("  {FRAME_LINK} ");
        let room = |name: &str| format!("duck://example-0a1b2c3d/@ducktape-industries/chat/{name}");
        let typed = room("pond@3");
        let (more, beside) = (format!("{typed} and more"), format!("{typed}에서"));
        let (mut cx, pages) = with_blocks(vec![
            (5, pages::Kind::Paragraph, &link),
            (6, pages::Kind::Paragraph, "https://example.com"),
            (7, pages::Kind::Paragraph, &typed),
            (8, pages::Kind::Paragraph, &more),
            (9, pages::Kind::Paragraph, &beside),
        ]);
        let embed_offered = |cx: &mut TestAppContext, row: u64| {
            cx.update(&pages, |view, window, cx| {
                view.open_page.focus = Focus::on(Some(row));
                view.turn_into_menu(window, cx);
            });
            cx.run_until_parked();
            cx.update(&pages, |view, _, _| {
                let mut choices = view.menu_choices().into_iter().enumerate();
                choices.find_map(|(at, choice)| match choice {
                    crate::edit::Choice::Embed(link) => Some((at, link)),
                    _ => None,
                })
            })
        };
        cx.host().never::<view::methods::Submit<pages::Pages>>();
        assert_eq!(embed_offered(&mut cx, 6), None, "a web link is no embed");
        let (_, spelled) = embed_offered(&mut cx, 7).expect("a typed link is one");
        assert_eq!(spelled, room("pond%403"));
        for row in [8, 9] {
            assert_eq!(embed_offered(&mut cx, row), None, "{row} says more");
        }
        let (at, _) = embed_offered(&mut cx, 5).expect("a block of one duck link offers an embed");
        cx.update(&pages, |view, window, cx| view.pick(at, window, cx));
        cx.run_until_parked();
        let kind = cx.update(&pages, |view, _, _| {
            let row = view.doc.as_ref().and_then(|doc| doc.row(5)).expect("row 5");
            (row.block.kind.clone(), row.block.inline.text.clone())
        });
        assert_eq!(
            kind,
            (
                crate::block::Kind::Embed {
                    link: FRAME_LINK.into(),
                    show: pages::Show::Live,
                },
                String::new()
            ),
            "a new embed is live"
        );
    }

    #[test]
    fn any_other_embed_starts_folded_and_its_chevron_runs_it_live() {
        let task = "duck://dognet-b5b6ea90/@ducktape-industries/task/1175";
        let embed = pages::Kind::Embed {
            link: task.into(),
            show: pages::Show::Card,
        };
        let (mut cx, pages) = with_blocks(vec![(7, embed, "")]);
        cx.update(&pages, |view, _, cx| {
            view.chain = "testnet#0a1b2c3d".into();
            view.settle_labels(cx);
            cx.notify();
        });
        cx.run_until_parked();
        for said in ["Task", "dognet · 1175"] {
            let texts = cx.texts();
            assert!(
                cx.has_text(said),
                "where it leads and no address: {texts:?}"
            );
        }
        assert!(
            cx.find("pages-embed-7").is_none(),
            "a folded card runs no view"
        );
        cx.simulate_click("pages-embed-7-unfold");
        cx.run_until_parked();
        let Node::Embed { link, .. } = cx.node("pages-embed-7").clone() else {
            panic!("unfolded, it runs its view live");
        };
        assert_eq!(link, task);
    }

    #[test]
    fn a_page_embedded_in_a_page_is_its_card_alone() {
        let page = "duck://dognet-b5b6ea90/@ducktape-industries/pages/1175";
        let embed = pages::Kind::Embed {
            link: page.into(),
            show: pages::Show::Live,
        };
        let (cx, _) = with_blocks(vec![(7, embed, "")]);
        assert!(cx.find("pages-embed-7-open").is_some(), "the card stands");
        assert!(
            cx.find("pages-embed-7-unfold").is_none(),
            "the app frames no page in a page, so there is nothing to unfold"
        );
    }

    #[test]
    fn a_blocks_menu_paints_after_every_block_and_takes_the_press_over_them() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.open_page.focus.types_in(Place::Block(5), 5);
            view.open_page.menu = Some(Menu {
                row: 5,
                kind: MenuKind::TurnInto,
                from: 0,
                highlight: Default::default(),
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(drawn_deferred(cx.root(), false, "pages-menu"), Some(true));
        assert!(cx.interactivity("pages-menu").occlude);
        assert_eq!(drawn_deferred(cx.root(), false, "pages-row-6"), Some(false));
    }

    fn hung(node: &Node, key: &str) -> Option<(view::wire::Anchor, f32)> {
        let holds = drawn_deferred(node, false, key).is_some();
        let within = node.children().iter().find_map(|child| hung(child, key));
        match node {
            Node::Anchored {
                anchor,
                offset: Some([_, down]),
                ..
            } if holds & within.is_none() => Some((*anchor, *down)),
            _ => within,
        }
    }

    fn opens_a_menu(cx: &mut TestAppContext, pages: &Entity<Pages>, kind: MenuKind) {
        cx.update(pages, |view, _, cx| {
            let row = view.doc.as_ref().and_then(|doc| doc.row(5));
            let caret = row.expect("the page holds block 5").selection().start;
            view.open_page.focus.types_in(Place::Block(5), 5);
            view.open_page.menu = Some(Menu {
                row: 5,
                kind,
                from: caret,
                highlight: Default::default(),
            });
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[test]
    fn a_menu_and_a_links_chip_leave_their_line_to_be_read_on_either_side_of_it() {
        let (mut cx, pages) = opened_on_two_blocks();
        let line = cx.update(&pages, |_, window, cx| {
            let line = first_line(&Kind::Paragraph, &window.ladder());
            f32::from(cx.rem_size() * line.0)
        });
        opens_a_menu(&mut cx, &pages, MenuKind::Blocks);
        let (anchor, down) = hung(cx.root(), "pages-menu").expect("the menu hangs at its line");
        assert_eq!(anchor, view::wire::Anchor::TopLeft);
        assert!(down > line / 2., "{down} clears half of {line}");
        cx.update(&pages, |view, _, cx| {
            view.open_page.menu = None;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_input("pages-block-5", "see https://example.org");
        cx.simulate_select("pages-block-5", 8..8);
        cx.run_until_parked();
        let (anchor, down) = hung(cx.root(), "pages-link-chip").expect("the chip hangs over it");
        assert_eq!(anchor, view::wire::Anchor::BottomLeft);
        assert!(-down > line / 2., "{down} clears half of {line}");
    }

    #[test]
    fn a_menu_is_no_taller_than_one_side_of_its_line_always_holds() {
        let (mut cx, pages) = opened_on_two_blocks();
        opens_a_menu(&mut cx, &pages, MenuKind::Blocks);
        let (line, head) = cx.update(&pages, |_, window, cx| {
            let ladder = window.ladder();
            let one = cx.rem_size();
            let line = first_line(&Kind::Paragraph, &ladder);
            (f32::from(one * line.0), f32::from(one * ladder.header.0))
        });
        for tall in [440., 600., 1000.] {
            cx.simulate_resize(1000., tall);
            cx.run_until_parked();
            let menu = cx.style("pages-menu").max_size.height;
            let menu = view::testing::drawn_px(menu).expect("the menu has a most");
            let larger_side = (tall - head - line) / 2.;
            assert!(menu < larger_side, "{menu} in {larger_side} of {tall}");
        }
    }

    #[test]
    fn a_callouts_sign_stands_beside_its_first_line_and_not_at_the_top_of_its_box() {
        let callout = pages::Kind::Callout("TIP".into());
        let (mut cx, pages) = with_blocks(vec![(5, callout, "Mind the step")]);
        for touch in [false, true] {
            cx.simulate_touch(touch);
            cx.run_until_parked();
            let line_and_box = cx.update(&pages, |_, window, cx| {
                let line = first_line(&Kind::Paragraph, &window.ladder());
                f32::from(cx.rem_size() * (line.0 + 2. * view::design::space::MD.0))
            });
            let sign = view::testing::drawn_px(cx.style("pages-callout-5").size.height);
            let sign = sign.expect("the sign's box has a height");
            assert!((sign - line_and_box).abs() < 0.1, "{sign} {line_and_box}");
        }
    }

    #[test]
    fn a_name_too_long_for_its_menu_ends_in_dots() {
        let (mut cx, pages) = opened_on_two_blocks();
        opens_a_menu(&mut cx, &pages, MenuKind::TurnInto);
        let lead = &cx.node("pages-menu-0").children()[0];
        let name = lead.children().last().and_then(Node::style);
        let name = name.expect("a choice's name has a style");
        let mut cut = div().truncate();
        assert_eq!(
            cx.styles()[name].text.text_overflow,
            cut.style().text.text_overflow
        );
    }

    #[test]
    fn a_menus_row_is_as_tall_under_a_finger_as_the_phones_other_rows() {
        let (mut cx, pages) = opened_on_two_blocks();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        opens_a_menu(&mut cx, &pages, MenuKind::TurnInto);
        let tall = cx.style("pages-menu-0").size.height;
        assert_eq!(
            view::testing::drawn_px(tall),
            view::testing::drawn_px(Some(design::TOUCH.row.into()))
        );
    }

    fn opened_on_two_blocks() -> (TestAppContext, Entity<Pages>) {
        let mut cx = on_a_network();
        let host = cx.host();
        host.never::<view::methods::Submit<pages::Pages>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        (cx, pages)
    }

    fn picked(cx: &TestAppContext, row: usize) -> Option<bool> {
        cx.interactivity(&format!("pages-menu-{row}")).aria.selected
    }

    fn claims_anywhere(cx: &TestAppContext, block: u64, key: Named) -> bool {
        let Node::Field { claims, .. } = cx.node(&crate::hand::field_id(block)) else {
            panic!("block {block} is a field");
        };
        claims.iter().any(|claim| claim.key == Key::Named(key))
    }

    #[test]
    fn the_blocks_menu_is_picked_from_the_keyboard_and_its_picked_row_shows_in_either_theme() {
        let (mut cx, pages) = opened_on_two_blocks();
        let field = crate::hand::field_id(5);
        let words = "the block a menu opens from ";
        cx.simulate_input(&field, words);
        cx.run_until_parked();
        cx.simulate_input(&field, &format!("{words}/"));
        cx.run_until_parked();
        assert!(
            claims_anywhere(&cx, 5, Named::ArrowDown),
            "the open menu takes the arrows"
        );
        assert!(claims_anywhere(&cx, 5, Named::Enter));
        assert_eq!(picked(&cx, 0), Some(true));
        for dark in [false, true] {
            cx.simulate_theme(dark);
            cx.run_until_parked();
            assert_ne!(
                cx.style("pages-menu-0").background,
                cx.style("pages-menu").background,
                "the picked row stands off the menu, dark {dark}"
            );
        }
        cx.simulate_field_key(&field, "down");
        cx.simulate_field_key(&field, "down");
        cx.run_until_parked();
        assert_eq!(picked(&cx, 2), Some(true));
        assert_eq!(picked(&cx, 0), Some(false));
        let heard = |row: usize| cx.interactivity(&format!("pages-menu-{row}")).aria.clone();
        assert!(heard(2).active_descendant & !heard(0).active_descendant);
        let Node::Field { options, .. } = cx.node(&field) else {
            panic!("the block is a field");
        };
        let menu = view::wire::ElementIdWire::Name(super::MENU.into());
        assert_eq!(
            options.walks,
            Some(menu),
            "the field says whose rows it is on"
        );
        cx.simulate_input(&field, &format!("{words}/h"));
        cx.run_until_parked();
        assert_eq!(
            picked(&cx, 0),
            Some(true),
            "a narrowed list starts on its first row"
        );
        cx.simulate_field_key(&field, "down");
        cx.simulate_field_key(&field, "enter");
        cx.run_until_parked();
        let (menu, kind) = cx.update(&pages, |view, _, _| {
            let row = view.doc.as_ref().and_then(|doc| doc.row(5));
            (
                view.open_page.menu.clone(),
                row.map(|row| row.block.kind.clone()),
            )
        });
        assert_eq!(menu, None);
        assert_eq!(kind, Some(Kind::Heading(2)));
    }

    #[test]
    fn the_picked_row_stays_drawn_as_the_arrows_go_past_what_the_menu_shows() {
        let (mut cx, _pages) = opened_on_two_blocks();
        let field = crate::hand::field_id(5);
        cx.simulate_input(&field, "the block a menu opens from ");
        cx.run_until_parked();
        cx.simulate_input(&field, "the block a menu opens from /");
        cx.run_until_parked();
        let last = crate::keys::KINDS.len();
        for _ in 0..=last {
            cx.simulate_field_key(&field, "down");
        }
        cx.run_until_parked();
        assert_eq!(
            picked(&cx, last),
            Some(true),
            "down on the last row stays there"
        );
        cx.simulate_field_key(&field, "up");
        cx.run_until_parked();
        assert_eq!(picked(&cx, last - 1), Some(true));
    }

    #[test]
    fn escape_shuts_the_menu_and_a_menu_with_nothing_to_pick_leaves_the_arrows_to_the_block() {
        let (mut cx, pages) = opened_on_two_blocks();
        let field = crate::hand::field_id(6);
        let words = "the block drawn after it ";
        cx.simulate_input(&field, words);
        cx.run_until_parked();
        cx.simulate_input(&field, &format!("{words}/"));
        cx.run_until_parked();
        cx.simulate_input(&field, &format!("{words}/zz"));
        cx.run_until_parked();
        assert!(cx.find("pages-menu").is_some());
        assert!(cx.find("pages-menu-0").is_none());
        assert!(!claims_anywhere(&cx, 6, Named::ArrowDown));
        cx.simulate_field_key(&field, "escape");
        cx.run_until_parked();
        let (menu, text) = cx.update(&pages, |view, _, _| {
            let row = view.doc.as_ref().and_then(|doc| doc.row(6));
            (view.open_page.menu.clone(), row.map(|row| row.field.text()))
        });
        assert_eq!(menu, None);
        assert_eq!(
            text,
            Some(format!("{words}/zz")),
            "escape keeps what was typed"
        );
        assert!(cx.find("pages-menu").is_none());
    }

    #[test]
    fn a_heading_shows_who_else_is_editing_its_section() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        for width in [1800., 600.] {
            cx.simulate_resize(width, 1000.);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
                view.accounts.meet([agent(17)]);
                view.hears_editing(17, 5, cx);
                view.hears_editing(15, pages::TITLE, cx);
                cx.notify();
            });
            cx.run_until_parked();
            let title = pages::TITLE;
            for drawn in ["", "-by-17"] {
                let id = format!("pages-section-{title}{drawn}");
                assert!(cx.find(&id).is_some(), "{id} at {width}");
            }
            let mine = format!("pages-section-{title}-by-15");
            assert!(cx.find(&mine).is_none(), "at {width}");
        }
    }

    #[test]
    fn the_lane_shows_who_wrote_each_run_who_else_changed_a_block_and_who_commented_on_it() {
        let mut cx = on_a_network();
        let pages = cx.open::<Pages>();
        let written = |id, pos, by| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind: pages::Kind::Paragraph,
            text: format!("words {id}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by,
        };
        let mut title = written(pages::TITLE, 1, 15);
        title.kind = pages::Kind::Title;
        let blocks = vec![
            title,
            written(5, 2, 17),
            written(6, 3, 17),
            written(7, 4, 15),
            written(8, 5, 15),
        ];
        for width in [1800., 600.] {
            cx.simulate_resize(width, 1000.);
            cx.update(&pages, |view, _, cx| {
                view.me = Some(15);
                let heard = Tree::of(blocks.clone());
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, heard), 100));
                view.open_page.history.since = Some(1);
                let changed = [(6, 18), (8, 15)];
                view.open_page.history.changed = Rc::new(changed.into());
                let commented = crate::discussion::Commenters {
                    asked: 2,
                    by: vec![19, 15],
                };
                view.open_page.talk.commenters = [(7, commented)].into();
                cx.notify();
            });
            cx.run_until_parked();
            let laned = width == 1800.;
            let title = format!("pages-row-{}-by-15", pages::TITLE);
            let drawn = [
                (title.as_str(), true),
                ("pages-row-5-by-17", true),
                ("pages-row-6-by-17", true),
                ("pages-row-6-changed-by-18", true),
                ("pages-row-7-by-15", true),
                ("pages-row-7-commented-by-19", true),
                ("pages-row-7-commented-by-15", false),
                ("pages-row-8-by-15", false),
                ("pages-row-8-changed-by-15", false),
            ];
            for (key, shown) in drawn {
                assert_eq!(cx.find(key).is_some(), shown & laned, "{key} at {width}");
            }
        }
    }

    #[test]
    fn a_field_the_host_echoes_at_a_newer_revision_is_drawn_again_before_its_line_stands() {
        let mut cx = on_a_network();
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
        cx.simulate_input(&crate::hand::field_id(6), &text);
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.chain = CHAIN.into();
            view.open_comments(5, cx)
        });
        cx.run_until_parked();
        assert!(cx.find("pages-bubble-5").is_some());
        assert_eq!(cx.field_text(&crate::hand::field_id(6)), Some(text));
    }

    fn folded() -> Tree {
        let block = |id, parent, kind, text: &str, pos| pages::PageBlock {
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

    const CHAIN: &str = "dognet#b5b6ea90";

    fn heard(block: u64, count: u64) -> messaging_trait::Head {
        messaging_trait::Head {
            newest: Some(count),
            shown: Some(count),
            ..messaging_trait::Head::at(pages::discussed::block_address(1, block))
        }
    }

    fn discussed(width: f32, set: impl FnOnce(&mut Pages)) -> TestAppContext {
        discussed_on(width, false, set)
    }

    fn words_in(column: f64) -> view::Rems {
        let paper = crate::ui::blocks::rem(column).0;
        view::Rems(paper - 2. * view::design::space::XL.0)
    }

    fn discussed_on(width: f32, touch: bool, set: impl FnOnce(&mut Pages)) -> TestAppContext {
        paged(width, touch, set).0
    }

    fn paged(
        width: f32,
        touch: bool,
        set: impl FnOnce(&mut Pages),
    ) -> (TestAppContext, view::Entity<Pages>) {
        let mut cx = on_a_network();
        let host = cx.host();
        host.never::<view::methods::Query<agents_trait::Asked>>();
        let pages = cx.open::<Pages>();
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.chain = CHAIN.into();
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, two_blocks()), 100));
            view.accounts.meet([agent(17)]);
            set(view);
            cx.notify();
        });
        cx.run_until_parked();
        (cx, pages)
    }

    fn conversation(block: u64) -> Option<String> {
        let at = pages::discussed::block_address(1, block);
        view::talk::link_to(CHAIN, messaging_trait::NAME, &at, None)
    }

    fn framed(cx: &mut TestAppContext, key: &str) -> Option<String> {
        cx.find(key)?;
        match cx.node(key).clone() {
            Node::Embed { link, given, .. } => {
                let given = conversation::frame::decode::<conversation::frame::Given>(&given)
                    .expect("the frame is handed a given");
                assert_eq!(
                    given,
                    conversation::frame::Given {
                        close_only: key.starts_with("pages-bubble-"),
                        compose: given.compose,
                        ..Default::default()
                    },
                    "only a block asks for a close button"
                );
                Some(link)
            }
            _ => None,
        }
    }

    #[test]
    fn a_page_beside_its_discussion_is_built_again_only_as_its_faces_come_or_go() {
        let mut cx = discussed(1600., |view| view.side = crate::Side::Discussion);
        let renders = cx.renders();
        for width in 1300..1600 {
            cx.simulate_resize(width as f32, 1000.);
        }
        assert_eq!(cx.renders(), renders);
        let hold = cx.hold("pages-side-resize").expect("the line's hold");
        assert_eq!(hold.max, 1599. - 340., "the page keeps its least");
        cx.simulate_resize(1200., 1000.);
        assert_eq!(cx.renders(), renders + 1, "no room for the faces");
    }

    fn embed_and_table(width: f32, touch: bool) -> TestAppContext {
        embed_and_table_as(false, width, touch)
    }

    fn embed_and_table_as(only_reads: bool, width: f32, touch: bool) -> TestAppContext {
        let block = |id, parent, kind, text: &str, pos| pages::PageBlock {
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
        let embed = pages::Kind::Embed {
            link: "duck://catnet-b5b6ea90/@ducktape-industries/files/shared/design/x.grida/frame-1"
                .into(),
            show: pages::Show::Picture,
        };
        let table = pages::Kind::Table {
            aligns: vec![String::new(); 2],
        };
        let tree = Tree::of(vec![
            block(pages::TITLE, None, pages::Kind::Title, "T", 1),
            block(5, None, embed, "", 2),
            block(6, None, table, "", 3),
            block(7, Some(6), pages::Kind::Row, "", 1),
            block(8, Some(7), pages::Kind::Cell, "When", 1),
            block(9, Some(7), pages::Kind::Cell, "What", 2),
        ]);
        discussed_on(width, touch, |view| {
            view.key = only_reads.then_some(view::methods::KeyState::Absent);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
            *view.open_page.talk.parts = Loadable::Ready(Vec::new());
        })
    }

    #[test]
    fn who_only_reads_is_offered_nothing_that_writes_on_the_page() {
        let writes = ["pages-end", "pages-row-6-comment", "pages-table-6-edge-0"];
        let takes_words = |cx: &TestAppContext, key: &str| match cx.node(key) {
            Node::Field {
                options, on_change, ..
            } => !options.read_only && on_change.is_some(),
            Node::RichText { .. } => false,
            _ => panic!("{key} holds words"),
        };
        for only_reads in [false, true] {
            let mut cx = embed_and_table_as(only_reads, 2000., false);
            for control in writes {
                assert_eq!(cx.find(control).is_some(), !only_reads, "{control}");
            }
            for field in ["pages-block-0", "pages-block-8"] {
                assert_eq!(takes_words(&cx, field), !only_reads, "{field}");
            }
            assert!(cx.find("pages-history").is_some(), "its history is read");
            cx.simulate_click("pages-history");
            cx.run_until_parked();
            assert_eq!(cx.find("pages-freeze").is_some(), !only_reads);
        }
    }

    /// A page with a link in a paragraph and one in a table's cell.
    fn linked_in_a_table() -> Tree {
        let block = |id, parent, kind, text: &str, marks, pos| pages::PageBlock {
            id,
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks,
            checked: false,
            rev: 1,
            by: 15,
        };
        let table = pages::Kind::Table {
            aligns: vec![String::new()],
        };
        let (said, in_a_cell) = ("see https://x.y/a", "see https://x.y/b");
        let marked = |leads| vec![link_marked(leads)];
        let said = block(
            5,
            None,
            pages::Kind::Paragraph,
            said,
            marked("https://x.y/a"),
            2,
        );
        let cell = pages::Kind::Cell;
        Tree::of(vec![
            block(pages::TITLE, None, pages::Kind::Title, "T", Vec::new(), 1),
            said,
            block(6, None, table, "", Vec::new(), 3),
            block(7, Some(6), pages::Kind::Row, "", Vec::new(), 1),
            block(8, Some(7), cell, in_a_cell, marked("https://x.y/b"), 1),
        ])
    }

    fn sales(messages: [&str; 2]) -> Tree {
        let mut blocks = table_blocks(
            (pages::Kind::Paragraph, None),
            &[
                &["Day", "From", "For", "Received", "Original"],
                &["Monday", "Jo", "Chairs", "$195", "Message"],
                &["Tuesday", "Bo", "Desk", "$140", "Message"],
            ],
        );
        let cells = blocks.iter_mut().filter(|block| block.text == "Message");
        for (cell, url) in cells.zip(messages) {
            cell.marks.push(pages::Marked {
                start: 0,
                end: 7,
                style: pages::Style::Link(url.into()),
            });
        }
        Tree::of(blocks)
    }

    #[test]
    fn each_message_opens_and_copies_its_own_link_without_leaving_the_table() {
        use view::methods::ClipboardWrite;
        let messages = [
            "duck://example-0a1b2c3d/@ducktape-industries/chat/sales/3",
            "duck://example-0a1b2c3d/@ducktape-industries/chat/sales/4",
        ];
        for (width, touch) in [(1800., false), (390., true)] {
            let (mut cx, _pages) = paged(width, touch, |view| {
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, sales(messages)), 100));
            });
            let host = cx.host();
            host.handle::<ClipboardWrite>(|_| Ok(()));
            host.never::<view::methods::Submit<pages::Pages>>();
            if touch {
                swiped(&mut cx, -1000.);
                let last = cx.interactivity("pages-table-6-19");
                assert_eq!(last.pans, Some(view::wire::Pans::Right));
            }
            let monday = cell_of(5, 1, 4);
            let tuesday = cell_of(5, 2, 4);
            for field in [&monday, &tuesday] {
                cx.simulate_focus(field);
                cx.simulate_select(field, 3..3);
                cx.run_until_parked();
                let cell = cx.node(&format!("{field}-box"));
                assert!(hung(cell, "pages-link-chip").is_some());
                assert!(cx.find("pages-table-add-row").is_some());
                assert!(cx.find("pages-link-change").is_none());
                assert!(cx.find("pages-link-unlink").is_none());
                cx.simulate_press("pages-link-copy");
                cx.run_until_parked();
                cx.simulate_press("pages-link-chip");
                cx.run_until_parked();
            }
            assert_eq!(host.requests::<ClipboardWrite>(), messages);
            assert_eq!(host.visited(LinkPlace::Here), messages);
            cx.simulate_focus(&tuesday);
            let release = || view::MouseUpEvent {
                button: MouseButton::Left,
                modifiers: view::Modifiers {
                    control: true,
                    ..Default::default()
                },
                ..Default::default()
            };
            cx.simulate_mouse_up(&monday, release());
            cx.simulate_mouse_up(&tuesday, release());
            assert_eq!(
                host.visited(LinkPlace::Here),
                [messages[0], messages[1], messages[1]]
            );
            cx.simulate_select(&tuesday, 0..7);
            cx.run_until_parked();
            assert!(cx.find("pages-link").is_none());
            cx.simulate_select(&tuesday, 4..4);
            cx.run_until_parked();
            assert!(cx.find("pages-link").is_some());
            cx.simulate_focus(&cell_of(5, 2, 3));
            cx.run_until_parked();
            assert!(cx.find("pages-link").is_none());
            cx.simulate_focus(&tuesday);
            cx.simulate_input(&tuesday, "Paid");
            cx.run_until_parked();
            assert_eq!(cx.field_text(&tuesday).as_deref(), Some("Paid"));
            assert!(cx.find("pages-link").is_none());
        }
    }

    #[test]
    fn who_only_reads_opens_a_link_by_a_press_and_is_offered_no_row_and_no_comment_there() {
        for (width, touch) in [(2000., false), (390., true)] {
            let mut cx = discussed_on(width, touch, |view| {
                view.key = Some(view::methods::KeyState::Absent);
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, linked_in_a_table()), 100));
                *view.open_page.talk.parts = Loadable::Ready(Vec::new());
            });
            for block in ["pages-block-5", "pages-block-8"] {
                cx.simulate_rich_click(block, 0);
                cx.run_until_parked();
            }
            let opened = cx.host().visited(view::methods::LinkPlace::Here);
            assert_eq!(opened, ["https://x.y/a", "https://x.y/b"], "touch {touch}");
            for control in ["pages-link", "pages-table-add-row"] {
                assert!(cx.find(control).is_none(), "{control}, touch {touch}");
            }
        }
    }

    #[test]
    fn a_page_drawn_before_it_is_told_that_no_key_opens_turns_to_words_to_read() {
        let place = pages::Kind::Image { url: String::new() };
        let blocks = vec![(5, pages::Kind::Paragraph, "Before"), (7, place, "")];
        let (mut cx, pages) = with_blocks(blocks);
        let is_a_field =
            |cx: &TestAppContext| matches!(cx.node("pages-block-5"), Node::Field { .. });
        assert!(is_a_field(&cx));
        assert!(cx.find("pages-image-7-choose").is_some());
        cx.update(&pages, |view, _, cx| {
            view.key = Some(view::methods::KeyState::Absent);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(!is_a_field(&cx));
        assert!(cx.find("pages-image-7-place").is_some(), "where it goes");
        assert!(cx.find("pages-image-7-choose").is_none());
        assert!(cx.has_text("Before"), "{:?}", cx.texts());
    }

    #[test]
    fn the_comment_shortcut_opens_a_box_to_write_in_for_whoever_writes_alone() {
        for only_reads in [false, true] {
            let blocks = vec![(5, pages::Kind::Paragraph, "Before")];
            let (mut cx, pages) = with_blocks(blocks);
            cx.update(&pages, |view, _, cx| {
                view.key = only_reads.then_some(view::methods::KeyState::Absent);
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_focus("pages-paper");
            for key in ["down", "down", "ctrl-shift-m"] {
                cx.simulate_key_down("pages-paper", key);
                cx.run_until_parked();
            }
            pages.read(|view| {
                assert!(!view.open_page.selected.is_empty());
                assert_eq!(view.open_page.talk.open.is_some(), !only_reads);
            });
        }
    }

    #[test]
    fn who_only_reads_is_offered_no_page_of_their_own_and_no_new_one() {
        for (touch, new) in [(false, "pages-shared-new"), (true, "pages-new")] {
            for only_reads in [false, true] {
                let (cx, _) = paged(900., touch, |view| {
                    view.doc = None;
                    view.me = Some(15).filter(|_| !only_reads);
                    view.key = only_reads.then_some(view::methods::KeyState::Absent);
                });
                assert!(cx.find("pages-shared").is_some());
                for control in [new, "pages-mine"] {
                    assert_eq!(cx.find(control).is_some(), !only_reads, "{control} {touch}");
                }
            }
        }
    }

    #[test]
    fn under_a_pointer_every_blocks_comment_is_laid_out_and_the_pointer_only_shows_it() {
        let mut cx = embed_and_table(2000., false);
        for (id, line) in [(5, "pages-row-5"), (6, "pages-row-6-7")] {
            let comment = format!("pages-row-{id}-comment");
            let (band, lane) = (format!("{line}-band"), format!("{line}-lane"));
            assert!(holds(&cx, &lane, &comment), "in the lane");
            assert_eq!(
                cx.style(&comment).opacity,
                Some(0.),
                "unseen until pointed at"
            );
            let reacts = cx.interactivity(&comment);
            let own = reacts.hover.map(|look| cx.styles()[look].opacity);
            let banded = (reacts.group_hover.as_ref())
                .map(|band| (band.group.to_string(), cx.styles()[band.style].opacity));
            assert_eq!(own, Some(Some(1.)), "its own hover shows it");
            assert_eq!(
                banded,
                Some((super::BAND.to_owned(), Some(1.))),
                "and its band's"
            );
            assert_eq!(cx.interactivity(&band).group.as_deref(), Some(super::BAND));
            assert!(holds(&cx, &band, &lane), "over the lane");
        }
        cx.simulate_click("pages-row-5-comment");
        cx.run_until_parked();
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
    }

    #[test]
    fn under_a_finger_a_pressed_embed_offers_its_comment_beside_it() {
        let mut cx = embed_and_table(390., true);
        assert!(cx.find("pages-row-5-comment").is_none());
        cx.simulate_mouse_down("pages-grip-5", MouseDownEvent::default());
        cx.run_until_parked();
        assert!(holds(&cx, "pages-row-5-lane", "pages-row-5-comment"));
        assert_eq!(
            cx.style("pages-row-5-comment").opacity,
            None,
            "seen once pressed"
        );
        cx.simulate_mouse_down("pages-end", MouseDownEvent::default());
        assert!(
            cx.find("pages-row-5-comment").is_some(),
            "a press is off every block once it comes up"
        );
        cx.simulate_mouse_up("pages-end", view::MouseUpEvent::default());
        assert!(cx.find("pages-row-5-comment").is_none());
    }

    #[test]
    fn under_a_finger_words_as_wide_as_the_pane_stay_as_they_wrap_and_the_bar_comments_on_them() {
        let mut cx = discussed_on(390., true, |view| {
            *view.open_page.talk.parts = Loadable::Ready(Vec::new());
        });
        cx.simulate_mouse_down("pages-row-5", MouseDownEvent::default());
        cx.simulate_select(&crate::hand::field_id(5), 1..1);
        cx.run_until_parked();
        assert!(cx.find("pages-row-5-comment").is_none(), "the words stay");
        cx.simulate_press("pages-bar-comment");
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        for width in [390., 800.] {
            let mut cx = embed_and_table(width, true);
            cx.simulate_mouse_down("pages-row-6-7", MouseDownEvent::default());
            cx.run_until_parked();
            assert!(cx.find("pages-row-6-comment").is_none(), "nor a table");
        }
    }

    #[test]
    fn under_a_finger_a_blocks_comment_opens_wherever_it_is_drawn_beside_the_block() {
        for (width, block, hears, lane) in [
            (390., 5, "pages-grip-5", "pages-row-5-lane"),
            (1000., 5, "pages-grip-5", "pages-row-5-lane"),
            (1000., 6, "pages-row-6-7", "pages-row-6-7-lane"),
        ] {
            let mut cx = embed_and_table(width, true);
            cx.simulate_mouse_down(hears, MouseDownEvent::default());
            let comment = format!("pages-row-{block}-comment");
            assert!(holds(&cx, lane, &comment), "{block} at {width}");
            cx.simulate_press(&comment);
            let opened = framed(&mut cx, &format!("pages-bubble-{block}-frame"));
            assert_eq!(opened, conversation(block), "{block} at {width}");
        }
    }

    #[test]
    fn under_a_finger_each_way_to_a_pages_comments_opens_them() {
        let phone = |talk: Vec<messaging_trait::Head>| {
            discussed_on(390., true, move |view| {
                view.open_page.focus = Focus::on(Some(5));
                *view.open_page.talk.parts = Loadable::Ready(talk);
            })
        };
        let mut cx = phone(vec![heard(5, 2)]);
        cx.simulate_press("pages-row-5-comments");
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        let mut cx = phone(Vec::new());
        cx.simulate_press("pages-bar-comment");
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        let mut cx = phone(Vec::new());
        cx.simulate_press("pages-discussion");
        assert_eq!(
            framed(&mut cx, "pages-discussion-frame"),
            conversation(pages::TITLE)
        );
    }

    #[test]
    fn a_blocks_count_opens_its_conversation_in_a_bubble_on_the_block_and_close_shuts_it() {
        let mut cx = discussed(2000., |view| {
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        assert!(cx.find("pages-row-6-comments").is_none());
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert!(conversation(5).is_some());
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        assert!(cx.find("pages-discussion-frame").is_none());
        cx.simulate_frame_ask(
            "pages-bubble-5-frame",
            None,
            conversation::frame::CLOSE,
            Vec::new(),
        );
        cx.run_until_parked();
        assert!(cx.find("pages-bubble-5").is_none());
    }

    #[test]
    fn with_the_panel_open_a_count_opens_its_box_on_the_block_and_the_panel_keeps_the_pages_own() {
        let mut cx = discussed(2000., |view| {
            view.side = crate::Side::Discussion;
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        assert_eq!(
            framed(&mut cx, "pages-discussion-frame"),
            conversation(pages::TITLE)
        );
        assert!(cx.find("pages-bubble-5-panel").is_none());
        assert!(cx.find("pages-discussion-back").is_none());
        assert!(cx.find("pages-discussion-bubble").is_none());
    }

    fn fits(cx: &TestAppContext, name: &str) -> bool {
        matches!(cx.node(name), view::wire::Node::Embed { fits: true, .. })
    }

    #[test]
    fn a_blocks_open_comments_fit_their_frame() {
        let mut cx = discussed(2000., |view| {
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert!(fits(&cx, "pages-bubble-5-frame"));
    }

    #[test]
    fn a_blocks_comments_stand_at_what_they_hold_up_to_their_most_then_as_tall_as_dragged() {
        let mut cx = discussed(2000., |view| {
            view.side = crate::Side::Discussion;
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        let bubble = cx.style("pages-bubble-5");
        assert_eq!(
            (bubble.size.height, bubble.max_size.height),
            (None, None),
            "the box stands at what its frame holds"
        );
        let frame = cx.style("pages-bubble-5-frame");
        assert_eq!(
            frame.flex_grow, None,
            "the frame grows no taller than it holds"
        );
        assert_eq!(view::testing::drawn_px(frame.max_size.height), Some(440.));
        assert!(
            fits(&cx, "pages-bubble-5-frame"),
            "and asks to fit what it holds"
        );
        cx.simulate_bounds("pages-bubble-5-drawn", (0., 0.), (600., 150.));
        cx.simulate_drag("pages-bubble-5-resize", 0., 120.);
        cx.run_until_parked();
        let tall =
            |cx: &TestAppContext| view::testing::drawn_px(cx.style("pages-bubble-5").size.height);
        assert_eq!(
            tall(&cx),
            Some(270.),
            "a drag moves the box from the height it was drawn at"
        );
        let frame = cx.style("pages-bubble-5-frame");
        assert_eq!(frame.flex_grow, Some(1.), "a dragged box's frame fills it");
        assert_eq!((frame.size.height, frame.max_size.height), (None, None));
        assert!(!fits(&cx, "pages-bubble-5-frame"));
        cx.simulate_drag("pages-bubble-5-resize", 0., -900.);
        cx.run_until_parked();
        assert_eq!(tall(&cx), Some(0.));
        let panel = cx.style("pages-discussion-frame");
        assert_eq!(panel.max_size.height, None);
        assert_eq!(panel.flex_grow, Some(1.));
        assert!(
            !fits(&cx, "pages-discussion-frame"),
            "the panel's frame fills the column"
        );
        assert!(cx.find("pages-discussion-room").is_none());
    }

    fn at_work(block: u64, agent: u64) -> agents_trait::Work {
        agents_trait::Work {
            at: Some(pages::discussed::block_address(1, block)),
            ..agents_trait::Work::of(agent, agent * 10)
        }
    }

    fn working(view: &mut Pages) {
        view.accounts = agent_named();
        view.open_page.working = view::Reread::from(Loadable::Ready(vec![at_work(5, 17)]));
    }

    fn agent_named() -> Accounts {
        Accounts::holding([person(17, "ada")])
    }

    fn mark_on(block: u64, work: &agents_trait::Work) -> String {
        format!("pages-row-{block}-working-{}", working_view::mark_key(work))
    }

    fn holds(cx: &TestAppContext, outer: &str, inner: &str) -> bool {
        fn within(node: &Node, key: &str) -> bool {
            (node.key() == Some(key)) | node.children().iter().any(|child| within(child, key))
        }
        within(cx.node(outer), inner)
    }

    fn does(work: &agents_trait::Work) -> String {
        format!("{}-does", mark_on(5, work))
    }

    fn told_by(cx: &TestAppContext, mark: &str) -> String {
        let said = cx.interactivity(mark).aria.label.clone();
        said.expect("an agent at work is named").to_string()
    }

    fn goes_round(cx: &TestAppContext, mark: &str) -> bool {
        holds(cx, mark, "goes-round")
    }

    #[test]
    fn an_agent_a_blocks_mention_woke_stands_right_of_its_words_on_every_width() {
        let work = at_work(5, 17);
        let mark = mark_on(5, &work);
        for (width, touch) in [
            (2000., false),
            (1124., false),
            (1123., false),
            (863., false),
            (390., true),
        ] {
            let cx = discussed_on(width, touch, working);
            assert!(holds(&cx, "pages-row-5-lane", &mark), "{width}");
            assert!(goes_round(&cx, &mark), "{width}");
            assert_eq!(told_by(&cx, &mark), "ada · thinking", "{width}");
            let says_it = cx.find(&does(&work)).is_some();
            assert_eq!(says_it, width >= 1124., "{width}: {:?}", cx.texts());
            assert_eq!(cx.has_text("thinking"), says_it, "{width}");
        }
        let cx = discussed(2000., |_| {});
        assert!(cx.find(&mark).is_none(), "no one works");
    }

    #[test]
    fn what_an_agent_does_shows_and_goes_with_the_room_of_an_open_pane() {
        let work = at_work(5, 17);
        let mut cx = discussed(1124., working);
        assert!(cx.find(&does(&work)).is_some());
        for (width, says_it) in [(1123., false), (1124., true)] {
            cx.simulate_resize(width, 1000.);
            cx.run_until_parked();
            assert_eq!(cx.find(&does(&work)).is_some(), says_it, "{width}");
        }
    }

    #[test]
    fn a_ring_goes_round_an_agent_only_while_its_turn_runs() {
        use agents_trait::ActivityState;
        for (state, runs) in [
            (ActivityState::Preparing, true),
            (ActivityState::Answering, true),
            (ActivityState::Held, false),
            (ActivityState::Stopped, false),
        ] {
            let marked = agents_trait::mock::Mark {
                conversation: 170,
                agent: 17,
                at: pages::discussed::block_address(1, 5),
                state,
            };
            let work = marked.work();
            let mark = mark_on(5, &work);
            let (mut cx, pages) = paged(2000., false, |view| {
                view.accounts = agent_named();
                view.open_page.working = Loadable::Ready(vec![work]).into();
            });
            let agents = agents_trait::mock::Agents {
                marks: vec![marked],
                ..Default::default()
            };
            agents_are_at(&mut cx, &pages, agents);
            assert_eq!(goes_round(&cx, &mark), runs, "{}", told_by(&cx, &mark));
        }
    }

    #[test]
    fn nothing_that_stood_beside_a_block_moves_as_an_agent_comes_to_work_there() {
        let (mut cx, pages) = paged(2000., false, |view| {
            view.accounts = agent_named();
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        let order = |cx: &TestAppContext| -> Vec<String> {
            let beside = cx.node("pages-row-5-lane").children().iter();
            beside
                .filter_map(|child| child.key().map(str::to_owned))
                .collect()
        };
        let alone = order(&cx);
        cx.update(&pages, |view, _, cx| {
            working(view);
            cx.notify();
        });
        cx.run_until_parked();
        let mut with_the_agent = alone.clone();
        with_the_agent.push(mark_on(5, &at_work(5, 17)));
        assert_eq!(order(&cx), with_the_agent);
    }

    #[test]
    fn a_working_agents_face_opens_its_conversation_beside_the_page_at_a_press() {
        let mark = mark_on(5, &at_work(5, 17));
        for (width, touch) in [(2000., false), (390., true)] {
            let mut cx = discussed_on(width, touch, working);
            cx.host().handle::<LinkVisit>(|_| Ok(()));
            cx.simulate_click(&mark);
            cx.run_until_parked();
            let link = working_view::work_link(CHAIN, agents_trait::NAME, 17, 170)
                .expect("a conversation's link");
            let beside = Visit::to(link, LinkPlace::Beside);
            assert_eq!(cx.host().requests::<LinkVisit>(), [beside], "{width}");
        }
    }

    #[test]
    fn what_stands_by_a_block_goes_on_to_a_next_line_and_never_past_the_panes_edge() {
        let mut row = div().flex_wrap().max_w_full().flex_1().min_w_0();
        let row = row.style().clone();
        let words = Some(words_in(720.).into());
        let (the_comments_mark, a_face, gap) = (30., 26., 6.);
        let kept = the_comments_mark + 2. * (gap + a_face);
        for (width, shows_faces) in [(864., true), (2000., true), (863., false), (600., false)] {
            let (mut cx, pages) = paged(width, false, |view| {
                view.accounts = agent_named();
                let held = agents_trait::Work {
                    is_held: true,
                    ..at_work(5, 17)
                };
                view.open_page.working =
                    view::Reread::from(Loadable::Ready(vec![held, at_work(5, 18)]));
                view.open_page.talk.commenters = [(
                    5,
                    crate::discussion::Commenters {
                        asked: 2,
                        by: (18..28).collect(),
                    },
                )]
                .into();
                *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
            });
            cx.update(&pages, |view, _, cx| {
                for by in 28..38 {
                    view.hears_editing(by, 5, cx);
                }
                cx.notify();
            });
            cx.run_until_parked();
            for agent in [17, 18] {
                let work = at_work(5, agent);
                let mark = mark_on(5, &work);
                assert!(holds(&cx, "pages-row-5-lane", &mark), "{width}");
                assert!(cx.find(&does(&work)).is_none(), "two by their faces");
            }
            let held = mark_on(5, &at_work(5, 17));
            assert_eq!(told_by(&cx, &held), "ada · received, waiting its turn");
            let editors = format!("pages-section-{}", pages::TITLE);
            let wraps = |many: &str| {
                let many = cx.style(many);
                assert_eq!(many.flex_wrap, row.flex_wrap, "{width}");
                assert_eq!(many.max_size.width, row.max_size.width, "{width}");
                assert_eq!(many.flex_shrink, None, "{width}");
            };
            wraps(&editors);
            assert!(holds(&cx, "pages-row-5-lane", "pages-row-5-comments"));
            let lane = cx.style("pages-row-5-lane");
            assert_eq!(lane.position, None, "in the row's flow: {width}");
            assert_eq!(lane.flex_wrap, row.flex_wrap, "{width}");
            assert_eq!(
                lane.flex_grow, row.flex_grow,
                "the lane is the room right of the words: {width}"
            );
            let least = view::testing::drawn_px(lane.min_size.width);
            let least = least.expect("a least width");
            assert!((least - kept).abs() < 0.05, "{width}: {least}");
            let words_beside = cx.style("pages-row-5");
            assert_eq!(words_beside.size.width, words, "{width}");
            assert_eq!(words_beside.min_size.width, row.min_size.width, "{width}");
            let commenters = cx.find("pages-row-5-commenters");
            assert_eq!(commenters.is_some(), shows_faces, "{width}");
            if !shows_faces {
                continue;
            }
            wraps("pages-row-5-commenters");
            let overlap = view::design::space::SM;
            let commenters = cx.style("pages-row-5-commenters");
            assert_eq!(commenters.padding.left, Some(overlap.into()));
            for by in 18..28 {
                let face = cx.style(&format!("pages-row-5-commented-by-{by}"));
                assert_eq!(
                    face.margin.left,
                    Some((-overlap).into()),
                    "first on a line or not"
                );
            }
            assert!(holds(
                &cx,
                "pages-row-5-lane",
                "pages-row-5-commented-by-19"
            ));
        }
    }

    #[test]
    fn who_wrote_a_block_shows_only_where_the_pane_has_its_room_at_the_size_it_is_drawn() {
        let wrote = format!("pages-row-{}-by-17", pages::TITLE);
        let mut cx = discussed(864., |_| {});
        assert!(cx.find(&wrote).is_some());
        cx.simulate_rem_size(16.);
        assert!(cx.find(&wrote).is_none(), "drawn larger");
        cx.simulate_resize(1063., 1000.);
        assert!(cx.find(&wrote).is_none());
        cx.simulate_resize(1064., 1000.);
        assert!(cx.find(&wrote).is_some());
    }

    fn agents_are_at(
        cx: &mut TestAppContext,
        pages: &Entity<Pages>,
        agents: agents_trait::mock::Agents,
    ) {
        cx.host()
            .handle::<view::methods::Query<agents_trait::Asked>>(move |query| {
                let answer = agents.answer(&query);
                Ok(answer.unwrap_or_else(|| panic!("unexpected question of agents: {query:?}")))
            });
        cx.update(pages, |view, _, cx| view.follow_turns(cx));
        cx.run_until_parked();
    }

    fn turns_now(cx: &mut TestAppContext, pages: &Entity<Pages>, kind: agents_trait::ToolKind) {
        let mut now = agents_trait::mock::turned(170, 1, "pages");
        let turn = now.turn.as_mut().expect("a turn that called a tool");
        turn.kind = Some(kind);
        let agents = agents_trait::mock::Agents {
            now: vec![now],
            ..Default::default()
        };
        agents_are_at(cx, pages, agents);
    }

    #[test]
    fn a_light_passes_over_a_block_only_while_an_agent_there_reads() {
        for (kind, read) in [
            (agents_trait::ToolKind::Looks, true),
            (agents_trait::ToolKind::Writes, false),
        ] {
            let (mut cx, pages) = paged(2000., false, |view| {
                view.accounts = agent_named();
                view.open_page.working = Loadable::Ready(vec![at_work(5, 17)]).into();
            });
            assert!(cx.find("pages-row-5-read").is_none(), "no turn is read yet");
            turns_now(&mut cx, &pages, kind);
            assert_eq!(cx.find("pages-row-5-read").is_some(), read);
            assert!(cx.find("pages-row-6-read").is_none(), "no one is there");
        }
    }

    #[test]
    fn the_light_over_a_table_goes_with_the_agent_that_read_it() {
        let (mut cx, pages) = paged(2000., false, |view| {
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            view.accounts = agent_named();
            view.open_page.working = Loadable::Ready(vec![at_work(6, 17)]).into();
        });
        turns_now(&mut cx, &pages, agents_trait::ToolKind::Looks);
        let stands_in =
            |cx: &TestAppContext, line: &str, key: &str| drawn_deferred(cx.node(line), false, key);
        let (head, foot) = ("pages-row-6-7-whole", "pages-row-6-10-whole");
        assert!(stands_in(&cx, head, "pages-row-6-7-read").is_some());
        let mark = mark_on(6, &at_work(6, 17));
        assert!(stands_in(&cx, head, &mark).is_some());
        assert!(stands_in(&cx, foot, &mark).is_none());
        cx.update(&pages, |view, _, cx| {
            view.open_page.working = Loadable::Ready(Vec::new()).into();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-row-6-7-read").is_none());
        assert!(cx.find(&mark).is_none());
    }

    #[test]
    fn an_agent_called_in_a_cell_stands_right_of_the_line_the_cell_is_in() {
        let cell = 11;
        let work = at_work(cell, 17);
        let mark = mark_on(6, &work);
        for (width, touch) in [(2000., false), (390., true)] {
            let (mut cx, pages) = paged(width, touch, |view| {
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
                view.accounts = agent_named();
                view.open_page.working = Loadable::Ready(vec![work.clone()]).into();
            });
            turns_now(&mut cx, &pages, agents_trait::ToolKind::Looks);
            assert!(holds(&cx, "pages-row-6-10-lane", &mark), "{width}");
            assert!(!holds(&cx, "pages-row-6-7-whole", &mark), "{width}");
            assert!(cx.find("pages-row-6-10-read").is_some(), "{width}");
            assert!(cx.find("pages-row-6-7-read").is_none(), "{width}");
            cx.host().handle::<LinkVisit>(|_| Ok(()));
            cx.simulate_click(&mark);
            cx.run_until_parked();
            let link = working_view::work_link(CHAIN, agents_trait::NAME, 17, 170)
                .expect("a conversation's link");
            let beside = Visit::to(link, LinkPlace::Beside);
            assert_eq!(cx.host().requests::<LinkVisit>(), [beside], "{width}");
        }
    }

    #[test]
    fn every_line_of_a_table_gives_way_to_an_agent_that_comes_to_work_there() {
        let (mut cx, pages) = paged(600., false, |view| {
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            view.accounts = agent_named();
        });
        let head = |cx: &TestAppContext| {
            let lane = cx.style("pages-row-6-7-lane");
            view::testing::drawn_px(lane.min_size.width).expect("the lane's least")
        };
        let foot = |cx: &TestAppContext| {
            let words = cx.style("pages-row-6-10");
            let kept = view::testing::drawn_px(words.margin.right);
            kept.expect("the room kept for the lane")
        };
        let gutter = foot(&cx) - head(&cx);
        let alone = head(&cx);
        cx.update(&pages, |view, _, cx| {
            view.open_page.working = Loadable::Ready(vec![at_work(6, 17)]).into();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(head(&cx) > alone);
        assert!((foot(&cx) - head(&cx) - gutter).abs() < 0.05);
    }

    #[test]
    fn one_agent_working_in_one_thread_of_a_block_and_held_in_another_stands_there_twice() {
        let in_thread = |root, is_held| agents_trait::Work {
            at: Some(pages::discussed::block_address(1, 5).threaded(Some(root))),
            is_held,
            ..at_work(5, 17)
        };
        let both = vec![in_thread(3, false), in_thread(7, true)];
        let marks: Vec<String> = (both.iter()).map(|work| mark_on(5, work)).collect();
        let cx = discussed(2000., move |view| {
            view.accounts = agent_named();
            view.open_page.working = view::Reread::from(Loadable::Ready(both));
        });
        for mark in &marks {
            assert!(cx.find(mark).is_some(), "{mark}: {:?}", cx.texts());
        }
        assert_eq!(told_by(&cx, &marks[0]), "ada · thinking");
        assert_eq!(told_by(&cx, &marks[1]), "ada · received, waiting its turn");
    }

    #[test]
    fn on_a_phone_a_blocks_count_opens_its_box_the_pages_width_in_its_flow() {
        let mut full = div().w_full();
        let full = full.style().size.width;
        let mut cx = discussed_on(390., true, |view| {
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
        });
        assert!(cx.find("pages-page").is_some(), "the phone's page");
        assert!(holds(&cx, "pages-row-5-lane", "pages-row-5-comments"));
        assert!(cx.find("pages-row-6-comments").is_none());
        let wrote = format!("pages-row-{}-by-17", pages::TITLE);
        assert!(cx.find(&wrote).is_none(), "no faces on a phone");
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert!(
            !matches!(
                cx.node("pages-bubble-5"),
                Node::Deferred { .. } | Node::Anchored { .. }
            ),
            "in the page's flow"
        );
        assert_eq!(cx.style("pages-bubble-5").size.width, full);
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
        let frame = cx.style("pages-bubble-5-frame");
        assert_eq!(frame.size.width, full);
        assert_eq!(frame.flex_grow, None, "the frame stands at what it holds");
        assert!(
            fits(&cx, "pages-bubble-5-frame"),
            "up to the box less its head"
        );
        let most = cx.style("pages-bubble-5-frame").max_size.height;
        assert_eq!(view::testing::drawn_px(most), Some(440.));
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        let shut = cx.find("pages-bubble-5").is_none();
        assert!(shut, "the count shuts it again");
    }

    #[test]
    fn on_a_phone_the_discussion_sheets_body_fills_the_sheet_and_holds_the_pages_conversation() {
        let mut full = div().h_full();
        let full = full.style().size.height;
        let mut cx = discussed_on(390., true, |view| view.side = crate::Side::Discussion);
        assert!(cx.find("pages-discussion-sheet").is_some());
        assert_eq!(cx.style("pages-discussion-panel").size.height, full);
        assert_eq!(
            framed(&mut cx, "pages-discussion-frame"),
            conversation(pages::TITLE)
        );
        assert_eq!(cx.style("pages-discussion-frame").flex_grow, Some(1.));
    }

    #[test]
    fn the_pages_own_conversation_is_its_resources_with_no_block_in_its_address() {
        assert_eq!(
            pages::discussed::block_address(1, pages::TITLE),
            messaging_trait::Address::of(pages::discussed::resource(1))
        );
        let mut cx = discussed(2000., |view| view.side = crate::Side::Discussion);
        assert_eq!(
            framed(&mut cx, "pages-discussion-frame"),
            conversation(pages::TITLE)
        );
    }

    #[test]
    fn an_open_box_sits_in_the_page_under_its_block_and_the_page_stays_centred() {
        let mut full = div().w_full();
        let full = full.style().size.width;
        let mut absolute = div().absolute();
        let absolute = absolute.style().position;
        let cases = [
            (720., two_blocks(), 5, true),
            (2000., two_blocks(), 5, true),
            (2000., two_blocks(), 9, false),
            (2000., folded(), 6, false),
        ];
        for (width, tree, on, drawn) in cases {
            let cx = discussed(width, |view| {
                view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
                view.open_page.talk.open = Some(on);
            });
            let bubble = format!("pages-bubble-{on}");
            assert_eq!(cx.find(&bubble).is_some(), drawn, "{width} {on}");
            if drawn {
                let style = cx.style(&bubble);
                assert_eq!(style.size.width, full, "the page's width: {width}");
                assert_ne!(style.position, absolute, "in the page's flow: {width}");
                assert!(
                    !matches!(
                        cx.node(&bubble),
                        Node::Deferred { .. } | Node::Anchored { .. }
                    ),
                    "{width}"
                );
            }
            stands_in_the_middle(&cx, width);
        }
    }

    fn stands_in_the_middle(cx: &TestAppContext, width: f32) {
        let drawn = view::testing::drawn_px;
        let mut centred = div().justify_center();
        let centred = centred.style().justify_content;
        let title = crate::page_lines::Line::Block(pages::TITLE).key();
        let (row, column) = (cx.style(&title), cx.style("pages-column"));
        let [left, _] = cx.node(&title).children() else {
            panic!("the margin and the column at {width}");
        };
        let left = &cx.styles()[left.style().expect("a style")];
        assert_eq!(row.justify_content, centred, "{width}");
        assert_eq!(left.flex_grow, Some(1.), "{width}");
        assert_eq!(drawn(left.max_size.width), Some(300.), "{width}");
        assert_eq!(column.flex_grow, Some(1.), "{width}");
        assert_eq!(drawn(column.flex_basis), Some(720.), "{width}");
        assert_eq!(drawn(column.max_size.width), Some(1020.), "{width}");
    }

    #[test]
    fn where_the_margins_hold_a_side_no_part_of_a_row_is_as_wide_as_the_pane() {
        for width in [720., 863., 864., 1319., 1320., 5000.] {
            stands_in_the_middle(&discussed(width, |_| {}), width);
        }
        let mut cx = discussed(1320., |_| {});
        let renders = cx.renders();
        for width in 1320..1600 {
            cx.simulate_resize(width as f32, 1000.);
        }
        assert_eq!(cx.renders(), renders);
    }
}
