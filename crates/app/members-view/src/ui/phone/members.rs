//! The roster: every account of the network under People, Agents and
//! Programs. Expo `app/(tabs)/members/index.tsx` (board 90).
//!
//! Reads the lines laid (`Members::instead`, `Laid`), the chip, the
//! filter and the session's network and reader. Writes the chip (`only`),
//! the filter, whether the filter is open (`filtering`), the arrows'
//! `cursor`, and the page stack: a row opens its member
//! (`Members::open`).
use identity_contract::Face;
use view::design::{self, Ladder, Nav, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::parts::{face_key, name_key, you};
use crate::roster::{Instead, Line};
use crate::ui::{found_more, led_nowhere, list_more, roster};
use crate::{Group, Members, Told, name_or_number, standing_badge, words};

const FILTER_OPEN: &str = "members-filter-open";
const FILTER_ID: &str = "members-filter";
const CHIP: Rems = design::rem(32.);
const COUNT_ON_INK: f32 = 0.7;

pub(super) fn page(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let count = view.count();
    let (its_ladder, its_theme) = (*ladder, *theme);
    let listed = roster(view, cx, move |view, cx| {
        list(view, cx, &its_ladder, &its_theme)
    });
    let body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .when(count > Some(0), |body| {
            body.child(chips(view, cx, ladder, theme))
        })
        .children(led_nowhere(view, ladder, theme, cx))
        .child(listed);
    if view.filtering {
        return div()
            .id("members-roster")
            .flex()
            .flex_col()
            .size_full()
            .child(filter_row(view, cx, ladder, theme))
            .child(body)
            .into_any_element();
    }
    let open_filter = cx.listener(|view, _: &ClickEvent, window, cx| {
        view.filtering = true;
        window.focus(FILTER_ID);
        cx.notify();
    });
    let faces = view.accounts.faces();
    let reader = view.me.map_or_else(Wearer::unknown, |me| faces.of(me));
    let page = design::page(
        "members-roster",
        say!(members),
        Nav::root(reader),
        ladder,
        theme,
    );
    let page = match (view.network(), count) {
        ("", _) => page,
        (network, None) => page.caption(network.to_owned()),
        (network, Some(count)) => page.caption(format!("{network} · {}", words::accounts(count))),
    };
    page.trailing(design::icon_button(
        FILTER_OPEN,
        design::icon("search", ladder.icon),
        say!(filter),
        ladder,
        theme,
        open_filter,
    ))
    .child(body)
    .into_any_element()
}

fn filter_row(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let close = cx.listener(|view, _: &ClickEvent, window, cx| {
        view.filtering = false;
        view.filter.reset("");
        view.cursor = None;
        window.focus(FILTER_OPEN);
        cx.notify();
    });
    let input = Input::new(FILTER_ID, &view.filter, say!(filter_members))
        .placeholder(say!(filter_by_name_or_number));
    let field = design::field(input, ladder, theme).lead("search");
    let row = design::TitleRow::default();
    design::title_row("members-roster-title", row, ladder, theme)
        .child(design::drawn_out(field, view.filter.is_blank(), ladder))
        .child(design::icon_button(
            "members-filter-close",
            design::icon("x", ladder.icon),
            say!(close_filter),
            ladder,
            theme,
            close,
        ))
}

fn chips(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let chips: Vec<Div> = view
        .choices()
        .into_iter()
        .enumerate()
        .map(|(index, choice)| chip(view, index, choice, cx, ladder, theme))
        .collect();
    div()
        .id("members-chips")
        .flex_none()
        .flex()
        .gap(space::SM)
        .py(space::SM)
        .px(space::BLOCK)
        .overflow_x_scroll()
        .children(chips)
}

fn chip(
    view: &Members,
    index: usize,
    (group, label, count): (Option<Group>, &'static str, Option<u64>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let chosen = view.only == group;
    let (edge, words, number) = match chosen {
        true => (
            theme.primary,
            theme.primary_foreground,
            theme.primary_foreground.opacity(COUNT_ON_INK),
        ),
        false => (theme.border_strong, theme.foreground, theme.muted),
    };
    let pick = cx.listener(move |view, _: &ClickEvent, _, cx| {
        view.only = group;
        view.cursor = None;
        cx.notify();
    });
    div()
        .relative()
        .flex_none()
        .h(CHIP)
        .flex()
        .items_center()
        .px(space::MD)
        .border_1()
        .border_color(edge)
        .when(chosen, |chip| chip.bg(theme.primary))
        .text_type(ladder.secondary)
        .text_color(words)
        .whitespace_nowrap()
        .child(label)
        .children(count.map(|count| {
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(ladder.tiny.size)
                .text_color(number)
                .child(format!("  {count}"))
        }))
        .child(
            design::hit(
                format!("members-chip-{index}"),
                ladder.hit,
                CHIP,
                px(1.),
                ladder,
            )
            .role(Role::Button)
            .aria_label(words::counted(label, count))
            .aria_toggled(chosen.into())
            .focusable()
            .on_click(pick),
        )
}

fn list(view: &Members, cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    match view.instead() {
        Some(Instead::Reading) => {
            return crate::ui::roster_to_come(ladder, theme);
        }
        Some(Instead::Refused(refusal)) => {
            return crate::refused(refusal, cx, ladder, theme).into_any_element();
        }
        Some(Instead::Nobody { id, title, detail }) => {
            return design::empty_state(id, "users", title, detail, ladder, theme)
                .into_any_element();
        }
        None => {}
    }
    let shown = view.laid.members().count();
    let cursor = view.cursor.filter(|place| *place < shown);
    let list = design::composite("members-list", Role::ListBox, say!(members))
        .active(cursor.unwrap_or(0), shown)
        .on_move(cx.processor(|view: &mut Members, place: usize, _, cx| {
            view.laid.reveal(place);
            view.cursor = Some(place);
            cx.notify();
        }))
        .on_press(cx.listener(|view, press: &design::Press, _, cx| {
            if let Some(number) = view.laid.number(press.index) {
                view.open(number, cx);
            }
        }));
    let items = list.items().goes_on(view.laid.goes_on());
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Members, at: usize, _, cx| {
        line(view, at, (&items, cursor), cx, &ladder, &theme)
    });
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    let lines = view::list("members-lines", view.laid.drawn.clone(), paint)
        .flex_1()
        .min_h_0();
    list.build()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(lines)
        .into_any_element()
}

fn line(
    view: &Members,
    at: usize,
    (items, cursor): (&design::Items, Option<usize>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match view.laid.line(at) {
        Some(Line::Head { group, count }) => group_head(*group, count, ladder, theme),
        Some(Line::Member(index, face)) => {
            let place = Place {
                index: *index,
                cursor: cursor == Some(*index),
            };
            member_row(view, face, (items, place), ladder, theme).into_any_element()
        }
        Some(Line::More(group)) => list_more(view, *group, cx, ladder, theme),
        Some(Line::FoundMore) => found_more(view, cx, ladder, theme),
        Some(Line::Foot) => div().h(space::BLOCK).into_any_element(),
        None => div().into_any_element(),
    }
}

fn group_head(group: Group, count: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let id = format!("members-group-{}", group.slug());
    design::section_head(id, group.label(), ladder, theme)
        .child(count.to_owned())
        .into_any_element()
}

#[derive(Clone, Copy)]
struct Place {
    index: usize,
    cursor: bool,
}

fn member_row(
    view: &Members,
    row: &Face,
    (items, place): (&design::Items, Place),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let number = row.number;
    let me = view.me == Some(number);
    let manager = (row.manager()).map(|manager| name_or_number(view.names(), manager));
    let managed_by = (manager.as_ref()).map(|name| say!(managed_by_name, name));
    let (tail, what) = match standing_badge("members-row-standing", row, ladder, theme) {
        Some(badge) => (badge.into_any_element(), row.life()),
        None => {
            let word = row.group().word();
            let tail = design::row_caption(word, ladder, theme).flex_none();
            (tail.into_any_element(), word)
        }
    };
    let description = [me.then_some(say!(you)), managed_by.as_deref(), Some(what)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let id = format!("members-row-{number}");
    let element = design::pressed(design::row(id, ladder, theme), ladder)
        .when(managed_by.is_some(), |row| row.min_h(ladder.row_tall))
        .when(place.cursor, |row| row.bg(theme.surface_raised))
        .aria_label(row.called())
        .aria_description(description)
        .aria_selected(place.cursor)
        .child(design::lead(design::face_goes_on(
            face_key(number),
            design::face(view.wearer(row), ladder.avatar, theme),
        )))
        .child(
            design::row_words(design::goes_on(
                name_key(number),
                name_line(row, me, ladder, theme),
            ))
            .children(managed_by.map(|words| {
                let caption = design::row_caption(words, ladder, theme);
                view.accounts.once_named(caption, manager.as_deref())
            })),
        )
        .child(tail)
        .child(design::chevron(ladder, theme));
    items.item(place.index, element, Role::ListBoxOption)
}

fn name_line(row: &Face, me: bool, ladder: &Ladder, theme: &Theme) -> Div {
    design::wraps(div().flex().gap(space::SM), ladder)
        .items_baseline()
        .min_w_0()
        .text_type(ladder.body)
        .when(design::note(&row.kind).is_some(), |line| {
            line.text_color(theme.muted)
        })
        .child(
            design::one_line(div(), ladder)
                .min_w_0()
                .child(row.called()),
        )
        .when(me, |line| line.child(you(ladder, theme)))
}
