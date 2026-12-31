//! The list as it stands: its head, which says how many wait to be read; the rows, or what is said
//! while there is none; and, where a pointer is, a foot. Under the bell it is as tall as what it
//! holds, up to the room there is, and what stands between the head and the foot scrolls; anywhere else
//! it fills its place.
use view::design::{self, Ladder, Stand, TitleRow, space};
use view::methods::FrameLayout;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, fitted};

use crate::{Emptying, Notices, emptied, row, words};

const HEAD: Rems = design::rem(46.);
const FOOT: Rems = design::rem(38.);
const GLYPH: Rems = design::rem(13.);
const QUIET_ROOM: Rems = design::rem(44.);
const POINTER_DUCK: f64 = 72.;
const TOUCH_DUCK: f64 = 96.;
const ROWS: &str = "notices-rows";

pub(crate) fn screen(
    view: &Notices,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> AnyElement {
    let root = div().id("notices").text_color(theme.foreground);
    let Some(layout) = view.layout else {
        return root.into_any_element();
    };
    let fits = layout == FrameLayout::Fit;
    let root = root.flex().flex_col();
    let root = match (view.is_elsewhere, view.held.is_heard()) {
        (true, _) => root.child(design::empty_state(
            "notices-elsewhere",
            "bell",
            words::ELSEWHERE,
            words::where_the_list_is_on(ladder.touch),
            ladder,
            theme,
        )),
        (false, false) => root,
        (false, true) => root
            .child(match ladder.touch {
                true => title(view, ladder, theme, cx),
                false => head(view, ladder, theme, cx),
            })
            .child(match view.held.rows().is_empty() {
                true => quiet(view, fits, ladder, theme),
                false => rows(view, fits, ladder, theme, cx),
            })
            .when(!ladder.touch, |root| {
                root.child(foot(view, ladder, theme, cx))
            }),
    };
    let root = root.child(view.results.told(cx));
    match fits {
        true => fitted(root.w_full(), |size, style| style.max_h(size.height)).into_any_element(),
        false => root.size_full().bg(theme.background).into_any_element(),
    }
}

/// Words a person presses.
pub(crate) fn act(
    id: &'static str,
    glyph: Option<&str>,
    says: Words,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let act = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .min_h(ladder.hit)
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .when(ladder.touch, |act| act.font_weight(FontWeight::MEDIUM))
        .when(!ladder.touch, |act| {
            act.hover(|act| act.text_color(theme.foreground))
        })
        .role(Role::Button)
        .aria_label(says)
        .focusable()
        .children(glyph.map(|glyph| design::icon(glyph, GLYPH)))
        .child(says);
    design::pressed(act, ladder)
}

fn read_all(
    view: &Notices,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Option<Stateful<Div>> {
    let read = cx.listener(|view: &mut Notices, _: &ClickEvent, _, cx| view.read_all(cx));
    (view.held.unread() > 0).then(|| {
        act("notices-read-all", None, words::READ_ALL, ladder, theme)
            .text_color(theme.foreground)
            .on_click(read)
    })
}

/// The row that tops a phone's screen.
fn title(
    view: &Notices,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Stateful<Div> {
    let row = TitleRow {
        back: false,
        rises: false,
    };
    let name = design::heading("notices-title", words::NAME, 1, theme);
    let name = design::one_line(name, ladder)
        .text_type(ladder.heading)
        .font_weight(FontWeight::MEDIUM);
    let caption = design::one_line(div().id("notices-caption"), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::caption(&view.session, view.held.unread()));
    design::title_row("notices-head", row, ladder, theme)
        .px(space::BLOCK)
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .justify_center()
                .child(name)
                .child(caption),
        )
        .children(read_all(view, ladder, theme, cx))
}

fn head(
    view: &Notices,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Stateful<Div> {
    let unread = view.held.unread();
    let unread = (unread > 0).then(|| words::unread(unread));
    let name = design::heading("notices-title", words::NAME, 2, theme)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM);
    let read_all = read_all(view, ladder, theme, cx).map(Styled::underline);
    div()
        .id("notices-head")
        .flex()
        .flex_none()
        .items_center()
        .gap(space::MD)
        .min_h(HEAD)
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(name)
        .child(
            row::in_figures(div().id("notices-unread"), ladder, theme)
                .flex_1()
                .children(unread),
        )
        .children(read_all)
}

fn foot(
    view: &Notices,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Stateful<Div> {
    let clear = cx.listener(|view: &mut Notices, _: &ClickEvent, _, cx| view.clear_read(cx));
    let clear = (view.held.has_done())
        .then(|| act("notices-clear", None, words::CLEAR_READ, ladder, theme).on_click(clear));
    let opens = cx.listener(|view: &mut Notices, _: &ClickEvent, _, cx| view.open_settings(cx));
    let settings = view.has_settings.then(|| {
        let gear = Some("settings");
        act("notices-settings", gear, words::SETTINGS, ladder, theme).on_click(opens)
    });
    div()
        .id("notices-foot")
        .flex()
        .flex_none()
        .items_center()
        .min_h(FOOT)
        .px(space::BLOCK)
        .border_t_1()
        .border_color(theme.border)
        .children(clear)
        .child(div().flex_1())
        .children(settings)
}

/// Under a finger there is no foot, so what lets go of the read notices is the last of the rows.
pub(crate) fn clears_in_the_last_row(view: &Notices, ladder: &Ladder) -> bool {
    ladder.touch & view.held.has_done()
}

fn rows(
    view: &Notices,
    fits: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Notices>,
) -> Stateful<Div> {
    let held = row::presses(view, ladder, cx);
    let moved = cx.processor(|view: &mut Notices, stand: Stand, _, cx| {
        if stand.is_by_keys() {
            view.held.list.scroll_to_reveal_item(stand.at());
        }
        view.stand = stand;
        cx.notify();
    });
    let (rows, made) = design::rows(ROWS, words::NAME, &view.stand, held, moved);
    let rows = rows.consumes_keys(arrows(made.stands_at(), view.held.lines().len()));
    let (its_ladder, its_theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Notices, at: usize, _, cx| {
        let row = row::row(view, at, &made, &its_ladder, &its_theme, cx);
        row.map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
    });
    let lines = list("notices-lines", view.held.list.clone(), paint).min_h(px(0.));
    let lines = match fits {
        true => lines
            .with_sizing_behavior(ListSizingBehavior::Infer)
            .flex_initial(),
        false => lines.flex_1(),
    };
    let measured = cx.listener(|view: &mut Notices, bounds: &Bounds<Pixels>, _, _| {
        view.height = bounds.size.height;
    });
    let measures = sensor("notices-height", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(measured);
    in_its_place(rows, fits).child(measures).child(lines)
}

/// The arrows the rows take: past the first and the last, one goes on to what is around the list.
fn arrows(at: usize, count: usize) -> impl Iterator<Item = &'static str> {
    let up = (at > 0).then_some("up");
    let down = (at + 1 < count).then_some("down");
    up.into_iter().chain(down)
}

/// The rows' own box, which stands while they come and go, so that what leaves it is drawn leaving.
fn in_its_place(rows: Stateful<Div>, fits: bool) -> Stateful<Div> {
    let rows = rows.relative().min_h_0().flex().flex_col();
    match fits {
        true => rows.flex_initial(),
        false => rows.flex_1(),
    }
}

fn quiet(view: &Notices, fits: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let comes = view.emptying == Emptying::Emptied;
    let side = match ladder.touch {
        true => TOUCH_DUCK,
        false => POINTER_DUCK,
    };
    let lines = [
        div()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child(words::NONE),
        div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words::HERE),
    ];
    let quiet = design::announced(div().id("notices-none"))
        .child(emptied::quiet(side, comes, lines, theme));
    let room = div()
        .id("notices-quiet")
        .flex()
        .flex_none()
        .flex_col()
        .justify_center()
        .when(fits, |room| room.py(QUIET_ROOM))
        .when(!fits, |room| room.min_h_full())
        .when(fits & comes, |room| room.min_h(view.height))
        .child(quiet);
    in_its_place(div().id(ROWS), fits)
        .overflow_y_scroll()
        .role(Role::Group)
        .aria_label(words::NAME)
        .child(room)
}
