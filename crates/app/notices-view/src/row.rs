//! One notice in the list: under a pointer its dot, its program's icon and three short lines; under a
//! finger its program's tile, and the words with more room. The heading of its day stands over the
//! first row of that day, where a pointer is, so a row and what heads it come and go as one.
use view::design::{self, Ladder, Presses, Rows, space};
use view::methods::HeldNotice;
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Rems, Stateful};

use crate::{Emptying, Notices, emptied, ui, words};

/// The round ground a pointer's row draws its program's icon on, and the icon's side.
const GROUND: Rems = design::rem(28.);
const GLYPH: Rems = design::rem(14.);
const POINTER_DOT: Rems = design::rem(5.);
const TILE: Rems = design::rem(32.);
const TOUCH_DOT: Rems = design::rem(8.);

/// What the presses of each row do, the last row's last one letting go of what was read, where the
/// list has no foot to say it at.
pub(crate) fn presses(view: &Notices, ladder: &Ladder, cx: &mut Context<Notices>) -> Vec<Presses> {
    let rows = view.held.rows();
    let clears = ui::clears_in_the_last_row(view, ladder);
    let rows = rows.iter().enumerate().map(|(at, notice)| {
        let id = notice.id;
        let open = cx.listener(move |view: &mut Notices, click: &ClickEvent, window, cx| {
            view.open(id, click, window, cx);
        });
        let presses = Presses::of(id.to_string()).press(open);
        if !clears | (at + 1 < rows.len()) {
            return presses;
        }
        let clear = cx.listener(|view: &mut Notices, _: &ClickEvent, _, cx| view.clear_read(cx));
        presses.press(clear)
    });
    rows.collect()
}

pub(crate) fn row(
    view: &Notices,
    at: usize,
    made: &Rows,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Option<Stateful<Div>> {
    let rows = view.held.rows();
    let notice = rows.get(at)?;
    let id = notice.id;
    let above = at.checked_sub(1).map(|above| rows[above].at);
    let said = words::heard(notice);
    let face = match ladder.touch {
        true => tall_face(notice, ladder, theme),
        false => face(notice, ladder, theme),
    };
    let face = design::pressed(face.id(format!("notice-{id}")), ladder)
        .when(!ladder.touch, |face| {
            face.hover(|face| face.bg(theme.hover))
        })
        .when(made.is_lit(at), |face| face.bg(theme.hover))
        .aria_label(said.clone())
        .aria_description(described(notice, cx));
    let is_last = at + 1 == rows.len();
    let clear = (is_last & ui::clears_in_the_last_row(view, ladder)).then(|| {
        let clear = ui::act("notices-clear", None, words::CLEAR_READ, ladder, theme)
            .text_color(theme.muted)
            .px(space::BLOCK);
        made.press(at, 1, clear, Role::Button)
    });
    let leaves = match view.emptying {
        Emptying::From(first) => Some(emptied::leaves(at.saturating_sub(first))),
        Emptying::Still | Emptying::Emptied => None,
    };
    let row = div()
        .id(format!("notice-row-{id}"))
        .w_full()
        .when(!notice.link.is_empty(), |row| {
            row.resource(notice.link.clone())
        })
        .when(ladder.touch, Stateful::detent)
        .when(!ladder.touch, |row| {
            row.children(day_over(notice, above, ladder, theme, cx))
        })
        .child(made.press(at, 0, face, Role::Button))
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

/// When a notice came, in milliseconds.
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
fn title_reads(notice: &HeldNotice, theme: &Theme) -> (FontWeight, Hsla) {
    match notice.read {
        true => (FontWeight::NORMAL, theme.muted),
        false => (FontWeight::MEDIUM, theme.foreground),
    }
}

fn face(notice: &HeldNotice, ladder: &Ladder, theme: &Theme) -> Div {
    let (weight, ink) = title_reads(notice, theme);
    let unread = (!notice.read).then(|| dot(POINTER_DOT, theme.foreground));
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
            .text_color(match notice.read {
                true => theme.muted,
                false => theme.foreground,
            })
            .child(on_one_line(&notice.body))
    });
    div()
        .flex()
        .gap(space::MD)
        .pl(space::SM)
        .pr(space::BLOCK)
        .py(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .w(space::SM)
                .h(GROUND)
                .flex_none()
                .flex()
                .items_center()
                .children(unread),
        )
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

fn tall_face(notice: &HeldNotice, ladder: &Ladder, theme: &Theme) -> Div {
    let (weight, ink) = title_reads(notice, theme);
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
        .border_b_1()
        .border_color(theme.border)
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
        .children((!notice.read).then(|| dot(TOUCH_DOT, theme.accent)))
}
