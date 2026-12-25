//! The roster: every account of the network under People, Agents and
//! Programs. Expo `app/(tabs)/members/index.tsx` (board 90).
//!
//! Reads the roster (`Members::roster`, `Members::shown`), the chip, the
//! filter and the session's network and reader. Writes the chip (`only`),
//! the filter, whether the filter is open (`filtering`), the arrows'
//! `cursor`, and the page stack: a row opens its member
//! (`Members::open`).
use identity_contract::Face;
use view::design::{self, Ladder, Nav, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::parts::{face_key, name_key, waiting, you};
use crate::ui::{found_more, list_more};
use crate::{Group, Members, Roster, Told, name_or_number, standing_badge, words};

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
    let count = view.count().unwrap_or_default();
    let body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .when(count > 0, |body| body.child(chips(view, cx, ladder, theme)))
        .child(list(view, cx, ladder, theme));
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
        words::MEMBERS,
        Nav::root(reader),
        ladder,
        theme,
    );
    let page = match view.network() {
        "" => page,
        network => page.caption(format!("{network} · {}", words::accounts(count))),
    };
    page.trailing(design::icon_button(
        FILTER_OPEN,
        design::icon("search", ladder.icon),
        words::FILTER,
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
    let input =
        Input::new(FILTER_ID, &view.filter, words::FILTER_LABEL).placeholder(words::FILTER_HINT);
    let field = design::field(input, ladder, theme).lead("search");
    let row = design::TitleRow::default();
    design::title_row("members-roster-title", row, ladder, theme)
        .child(design::drawn_out(field, view.filter.is_blank(), ladder))
        .child(design::icon_button(
            "members-filter-close",
            design::icon("x", ladder.icon),
            words::CLOSE_FILTER,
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
    (group, label, count): (Option<Group>, &'static str, u64),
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
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(ladder.tiny.size)
                .text_color(number)
                .child(format!("  {count}")),
        )
        .child(
            design::hit(
                format!("members-chip-{index}"),
                ladder.hit,
                CHIP,
                px(1.),
                ladder,
            )
            .role(Role::Button)
            .aria_label(format!("{label} {count}"))
            .aria_toggled(chosen.into())
            .focusable()
            .on_click(pick),
        )
}

fn list(view: &Members, cx: &mut Context<Members>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let shown = match view.roster() {
        Roster::Rows(shown) => shown,
        Roster::Reading => return waiting("members-loading", words::READING_ROSTER, ladder, theme),
        Roster::Refused(refusal) => {
            return crate::refused(refusal, cx, ladder, theme).into_any_element();
        }
        Roster::Empty { id, title, detail } => {
            return design::empty_state(id, "users", title, detail, ladder, theme)
                .into_any_element();
        }
    };
    let numbers: Vec<u64> = shown
        .iter()
        .flat_map(|listed| &listed.faces)
        .map(|face| face.number)
        .collect();
    let cursor = view.cursor.filter(|index| *index < numbers.len());
    let active = cursor.unwrap_or(0);
    let list = design::composite("members-list", Role::ListBox, words::MEMBERS)
        .active(active, numbers.len())
        .on_move(cx.processor(|view, index: usize, _, cx| {
            view.cursor = Some(index);
            cx.notify();
        }))
        .on_press(cx.listener(move |view, press: &design::Press, _, cx| {
            view.open(numbers[press.index], cx)
        }));
    let items = list.items().goes_on(view.goes_on(&shown));
    let mut list = list
        .build()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col();
    let mut index = 0;
    for listed in shown {
        let group = listed.group;
        list = list.child(
            design::section_head(
                format!("members-group-{}", group.label().to_lowercase()),
                group.label(),
                ladder,
                theme,
            )
            .child(listed.count),
        );
        for (id, row) in view::keyed(listed.faces, |row| format!("members-row-{}", row.number)) {
            let place = Place {
                index,
                cursor: cursor == Some(index),
            };
            list = list.child(member_row(view, id, row, (&items, place), ladder, theme));
            index += 1;
        }
        list = list.children(list_more(&group, listed.goes_on, cx, ladder, theme));
    }
    list.children(found_more(view, cx, ladder, theme))
        .child(div().flex_none().h(space::BLOCK))
        .into_any_element()
}

#[derive(Clone, Copy)]
struct Place {
    index: usize,
    cursor: bool,
}

fn member_row(
    view: &Members,
    id: ElementId,
    row: &Face,
    (items, place): (&design::Items, Place),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let number = row.number;
    let me = view.me == Some(number);
    let managed_by = row.manager().map(|manager| {
        format!(
            "{} {}",
            words::MANAGED_BY,
            name_or_number(view.names(), manager)
        )
    });
    let (tail, what) = match standing_badge("members-row-standing", row, ladder, theme) {
        Some(badge) => (badge.into_any_element(), row.life()),
        None => {
            let word = row.group().word();
            let tail = design::row_caption(word, ladder, theme).flex_none();
            (tail.into_any_element(), word)
        }
    };
    let description = [me.then_some(words::YOU), managed_by.as_deref(), Some(what)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let element = design::pressed(design::row(id, ladder, theme), ladder)
        .when(managed_by.is_some(), |row| row.min_h(ladder.row_tall))
        .when(place.cursor, |row| row.bg(theme.surface_raised))
        .aria_label(row.name.clone())
        .aria_description(description)
        .aria_selected(place.cursor)
        .child(design::lead(design::goes_on(
            face_key(number),
            design::face(view.wearer(row), ladder.avatar, theme),
        )))
        .child(
            design::row_words(design::goes_on(
                name_key(number),
                name_line(row, me, ladder, theme),
            ))
            .children(managed_by.map(|words| design::row_caption(words, ladder, theme))),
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
                .child(row.name.clone()),
        )
        .when(me, |line| line.child(you(ladder, theme)))
}
