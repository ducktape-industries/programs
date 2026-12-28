//! One line of the list: under a pointer its notice's dot, its program's icon and three short lines;
//! under a finger its program's tile, and the words with more room. One that stands over others of the
//! same thing says how many, and those are drawn beneath it with what is their own alone. The heading
//! of a day stands over its first line, where a pointer is, so a line and what heads it come and go as
//! one.
use view::design::{self, Ladder, Presses, Rows, space};
use view::methods::HeldNotice;
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Rems, Stateful};

use crate::folds::{Line, Stands};
use crate::{Emptying, Notices, emptied, ui, words};

/// The round ground a pointer's row draws its program's icon on, and the icon's side.
const GROUND: Rems = design::rem(28.);
const GLYPH: Rems = design::rem(14.);
const POINTER_DOT: Rems = design::rem(5.);
const TILE: Rems = design::rem(32.);
const TOUCH_DOT: Rems = design::rem(8.);

/// What the presses of each row do: the second of one that stands over others shows them, and the last
/// row's last lets go of what was read, where the list has no foot to say it at.
pub(crate) fn presses(view: &Notices, ladder: &Ladder, cx: &mut Context<Notices>) -> Vec<Presses> {
    let (rows, lines) = (view.held.rows(), view.held.lines());
    let clears = ui::clears_in_the_last_row(view, ladder);
    let presses = lines.iter().enumerate().map(|(at, line)| {
        let id = rows[line.at].id;
        let open = cx.listener(move |view: &mut Notices, click: &ClickEvent, window, cx| {
            view.open(id, click, window, cx);
        });
        let key = rows[line.named_by()].id;
        let presses = Presses::of(key.to_string()).press(open);
        let presses = match line.stands {
            Stands::Over { .. } => {
                let fold = cx.listener(move |view: &mut Notices, _: &ClickEvent, _, cx| {
                    view.fold(id, cx);
                });
                presses.press(fold)
            }
            Stands::Alone | Stands::Beneath { .. } => presses,
        };
        if !clears | (at + 1 < lines.len()) {
            return presses;
        }
        let clear = cx.listener(|view: &mut Notices, _: &ClickEvent, _, cx| view.clear_read(cx));
        presses.press(clear)
    });
    presses.collect()
}

pub(crate) fn row(
    view: &Notices,
    at: usize,
    made: &Rows,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Option<Stateful<Div>> {
    let (rows, lines) = (view.held.rows(), view.held.lines());
    let line = *lines.get(at)?;
    let notice = &rows[line.at];
    let id = notice.id;
    let key = rows[line.named_by()].id;
    let above = at.checked_sub(1).map(|above| rows[lines[above].at].at);
    let below = lines.get(at + 1).map(|below| below.stands);
    let is_folds_end = !matches!(below, Some(Stands::Beneath { .. }));
    let said = words::heard(notice, line.is_read);
    let face = match (line.stands, ladder.touch) {
        (Stands::Beneath { newest }, _) => {
            slim_face(notice, &rows[newest].title, is_folds_end, ladder, theme)
        }
        (_, true) => tall_face(notice, line, ladder, theme),
        (_, false) => face(notice, line, ladder, theme),
    };
    let face = design::pressed(face.id(format!("notice-{id}")), ladder)
        .when(!ladder.touch, |face| {
            face.hover(|face| face.bg(theme.hover))
        })
        .when(made.is_lit(at), |face| face.bg(theme.hover))
        .aria_label(said.clone())
        .aria_description(described(notice, cx));
    let folds = match line.stands {
        Stands::Over { more, is_open, .. } => {
            let turns = turns(notice, key, (more, is_open), ladder, theme);
            Some(made.press(at, 1, turns, Role::Button))
        }
        Stands::Alone | Stands::Beneath { .. } => None,
    };
    let last_press = 1 + usize::from(folds.is_some());
    let is_last = at + 1 == lines.len();
    let clear = (is_last & ui::clears_in_the_last_row(view, ladder)).then(|| {
        let clear = ui::act("notices-clear", None, words::CLEAR_READ, ladder, theme)
            .text_color(theme.muted)
            .px(space::BLOCK);
        made.press(at, last_press, clear, Role::Button)
    });
    let leaves = match view.emptying {
        Emptying::From(first) => Some(emptied::leaves(at.saturating_sub(first))),
        Emptying::Still | Emptying::Emptied => None,
    };
    let row = div()
        .id(format!("notice-row-{key}"))
        .w_full()
        .when(!notice.link.is_empty(), |row| {
            row.resource(notice.link.clone())
        })
        .when(ladder.touch, Stateful::detent)
        .when(!ladder.touch, |row| {
            row.children(day_over(notice, above, ladder, theme, cx))
        })
        .child(
            div()
                .when(is_folds_end, |line| {
                    line.border_b_1().border_color(theme.border)
                })
                .child(made.press(at, 0, face, Role::Button))
                .children(folds),
        )
        .children(clear)
        .when_some(leaves, Stateful::motion);
    Some(made.row(at, said, row))
}

fn described(notice: &HeldNotice, cx: &App) -> String {
    let came = came(notice);
    let age = cx.timed(move |now| words::ago(now, came));
    let named = [Some(notice.name.clone()), words::stands_for(notice.count)];
    let body = Some(notice.body.clone());
    design::heard(
        age.into_iter()
            .chain(named.into_iter().flatten())
            .chain(body),
    )
}

/// When what a notice tells happened, in milliseconds.
fn came(notice: &HeldNotice) -> u64 {
    notice.at.saturating_mul(1_000)
}

/// The heading over the first of today's notices and the first of those before it.
fn day_over(
    notice: &HeldNotice,
    above: Option<u64>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> Option<Stateful<Div>> {
    let at = came(notice);
    let is_today = cx.timed(move |now| words::day(at) >= words::day(now))?;
    let begins = match above {
        None => true,
        Some(above) => {
            let above = above.saturating_mul(1_000);
            let above_is_today = cx.timed(move |now| words::day(above) >= words::day(now))?;
            above_is_today != is_today
        }
    };
    let (id, said) = match is_today {
        true => ("notices-today", words::TODAY),
        false => ("notices-earlier", words::EARLIER),
    };
    begins.then(|| {
        in_figures(div().id(id), ladder, theme)
            .px(space::BLOCK)
            .pt(space::LG)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .child(said)
    })
}

pub(crate) fn in_figures<E: Styled>(words: E, ladder: &Ladder, theme: &Theme) -> E {
    words
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.caption)
        .text_color(theme.muted)
}

fn dot(side: Rems, ink: Hsla) -> Div {
    div().size(side).flex_none().rounded_full().bg(ink)
}

/// The icon its program's view declares, or the first letter of the program's name.
fn glyph(notice: &HeldNotice, side: Rems, ink: Hsla) -> AnyElement {
    match notice.icon.is_empty() {
        true => design::initial(&notice.name).into_any_element(),
        false => view::svg()
            .path(notice.icon.clone())
            .size(side)
            .flex_none()
            .text_color(ink)
            .into_any_element(),
    }
}

fn on_one_line(text: &str) -> String {
    text.replace('\n', " ")
}

/// How a title reads: its weight and ink, while it is unread and after.
fn title_reads(line: Line, theme: &Theme) -> (FontWeight, Hsla) {
    match line.is_read {
        true => (FontWeight::NORMAL, theme.muted),
        false => (FontWeight::MEDIUM, theme.foreground),
    }
}

/// Where the words of a line begin.
fn words_begin(ladder: &Ladder) -> Rems {
    match (ladder.touch, ladder.narrow) {
        (false, _) => space::SM + space::SM + space::MD + GROUND + space::MD,
        (true, false) => space::BLOCK + TILE + space::LG,
        (true, true) => space::BLOCK,
    }
}

/// What a line that stands over others says of them: how many there are, or that they go again.
fn turns(
    notice: &HeldNotice,
    key: u64,
    (more, is_open): (usize, bool),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let thing = &notice.item_title;
    let (says, heard) = match is_open {
        true => (words::LESS.to_owned(), words::less_heard(thing)),
        false => (words::more(more), words::more_heard(more, thing)),
    };
    let turns = div()
        .id(format!("notice-fold-{key}"))
        .w_full()
        .flex()
        .items_center()
        .gap(space::XS)
        .min_h(ladder.hit)
        .pl(words_begin(ladder))
        .pr(space::BLOCK)
        .mb(space::XXS)
        .text_type(match ladder.touch {
            true => ladder.secondary,
            false => ladder.caption,
        })
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted)
        .when(!ladder.touch, |turns| {
            turns.hover(|turns| turns.text_color(theme.foreground))
        })
        .aria_label(heard)
        .aria_expanded(is_open)
        .child(says)
        .child(design::drop_mark(is_open, GLYPH));
    design::pressed(turns, ladder)
}

fn face(notice: &HeldNotice, line: Line, ladder: &Ladder, theme: &Theme) -> Div {
    let (weight, ink) = title_reads(line, theme);
    let count = (notice.count > 1).then(|| {
        in_figures(div(), ladder, theme)
            .flex_none()
            .px(space::XXS)
            .border_1()
            .border_color(theme.border)
            .child(notice.count.to_string())
    });
    let title = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_type(ladder.body)
                .font_weight(weight)
                .text_color(ink)
                .child(notice.title.clone()),
        )
        .children(count)
        .child(div().flex_1())
        .child(
            in_figures(div(), ladder, theme)
                .flex_none()
                .child(design::aged("age", came(notice), words::age)),
        );
    let body = (!notice.body.is_empty()).then(|| {
        div()
            .truncate()
            .text_type(ladder.secondary)
            .text_color(ink)
            .child(on_one_line(&notice.body))
    });
    div()
        .flex()
        .gap(space::MD)
        .pl(space::SM)
        .pr(space::BLOCK)
        .py(space::MD)
        .when(is_over(line), |face| face.pb(space::XXS))
        .child(unread_mark(line.is_read, theme).h(GROUND))
        .child(
            div()
                .size(GROUND)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(theme.surface)
                .text_type(ladder.caption)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child(glyph(notice, GLYPH, theme.muted)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(title)
                .children(body)
                .child(in_figures(div(), ladder, theme).child(notice.name.clone())),
        )
}

fn is_over(line: Line) -> bool {
    matches!(line.stands, Stands::Over { .. })
}

/// What a notice says that the newest of its thing, titled `over`, does not.
fn own_words(notice: &HeldNotice, over: &str) -> String {
    let title = &notice.title;
    let body = on_one_line(&notice.body);
    match (title == over, body.is_empty()) {
        (_, true) => title.clone(),
        (true, false) => body,
        (false, false) => format!("{title}: {body}"),
    }
}

/// A notice beneath the newest of its thing, on the thread that hangs from that one's icon.
fn slim_face(
    notice: &HeldNotice,
    over: &str,
    is_folds_end: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let ink = match notice.read {
        true => theme.muted,
        false => theme.foreground,
    };
    let thread = |side: Rems| {
        div()
            .w(side)
            .flex_none()
            .self_stretch()
            .flex()
            .justify_center()
            .when(is_folds_end, |thread| thread.pb(space::SM))
            .child(div().w(px(1.)).h_full().bg(theme.border))
    };
    let words = design::one_line(design::beside(div()), ladder)
        .py(space::SM)
        .text_type(ladder.secondary)
        .text_color(ink)
        .child(own_words(notice, over));
    let line = div().w_full().flex().items_center();
    let came = came(notice);
    match ladder.touch {
        false => line
            .gap(space::MD)
            .pl(space::SM)
            .pr(space::BLOCK)
            .child(unread_mark(notice.read, theme))
            .child(thread(GROUND))
            .child(words)
            .child(in_figures(div(), ladder, theme).child(design::aged("age", came, words::age))),
        true => design::wraps(line, ladder)
            .min_h(ladder.hit)
            .gap_x(space::LG)
            .px(space::BLOCK)
            .children((!ladder.narrow).then(|| thread(TILE)))
            .child(words)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(design::aged("age", came, words::ago)),
            )
            .children((!notice.read).then(|| dot(TOUCH_DOT, theme.accent))),
    }
}

/// The room a pointer's line keeps at its start for the dot of what is unread.
fn unread_mark(is_read: bool, theme: &Theme) -> Div {
    div()
        .w(space::SM)
        .flex_none()
        .flex()
        .items_center()
        .children((!is_read).then(|| dot(POINTER_DOT, theme.foreground)))
}

fn tall_face(notice: &HeldNotice, line: Line, ladder: &Ladder, theme: &Theme) -> Div {
    let (weight, ink) = title_reads(line, theme);
    let [ground, on_it] = theme.tile(notice.tint);
    let tile = div()
        .size(TILE)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(ground)
        .text_type(ladder.body)
        .text_color(on_it)
        .child(glyph(notice, ladder.icon_row, on_it));
    let source = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(
            design::one_line(design::beside(div()), ladder)
                .font_weight(FontWeight::MEDIUM)
                .child(notice.name.clone()),
        )
        .child(design::aged("age", came(notice), words::ago));
    let body = (!notice.body.is_empty()).then(|| {
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .when(!ladder.narrow, |body| body.line_clamp(2))
            .child(on_one_line(&notice.body))
    });
    div()
        .w_full()
        .min_h(ladder.row_tall)
        .flex()
        .items_center()
        .gap(space::LG)
        .px(space::BLOCK)
        .py(space::MD)
        .when(is_over(line), |face| face.pb(space::XXS))
        .children((!ladder.narrow).then_some(tile))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(design::wraps(source, ladder))
                .child(
                    design::one_line(div(), ladder)
                        .text_type(ladder.body)
                        .font_weight(weight)
                        .text_color(ink)
                        .child(notice.title.clone()),
                )
                .children(body),
        )
        .children((!line.is_read).then(|| dot(TOUCH_DOT, theme.accent)))
}
