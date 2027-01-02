//! Refs: branches and tags, how far each one is from the default head, and
//! the Change a comparison can become.
use std::ops::Range;
use std::rc::Rc;

use view::prelude::*;

use crate::Forge;
use crate::select::Standing;
use crate::ui::components::{
    badge, button, empty_state, id, name_cell, quiet, ref_label, rest_of, row, short_hex,
    whole_name,
};
use crate::ui::diff::Route;
use crate::ui::{landed, pending, to_come};
use crate::words;
use forge_contract::RefInfo;
use view::design::Ladder;

pub(crate) const LIST: &str = "forge-refs-list";

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let ladder = *ladder;
    let mut column = div()
        .id(id("forge-refs"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .children(pending(forge, &forge.changes_scope(), cx, theme, &ladder));
    if let Some(form) = forge.change_form() {
        column = column.child(crate::ui::changes::form(form, forge, cx, theme, &ladder));
    }
    let query = forge.refs_query();
    let listed = match landed(
        forge,
        |forge| &forge.refs,
        &query,
        (LIST, words::READING_REFS),
        cx,
        theme,
        &ladder,
    ) {
        Ok(listed) => listed,
        Err(state) => return column.child(state).into_any_element(),
    };
    if listed.rows().is_empty() {
        return column
            .child(empty_state(
                id("forge-refs-empty"),
                "git-branch",
                say!(no_refs),
                say!(nothing_has_been_pushed_to),
                &ladder,
                theme,
            ))
            .into_any_element();
    }
    let names: Vec<Vec<u8>> = listed.rows().iter().map(|info| info.name.clone()).collect();
    let rows = listed.count();
    let count = names.len();
    let (at, cell) = crate::ui::components::cursor(forge, LIST);
    let at = at.min(count.saturating_sub(1));
    let compares = |name: &[u8]| name != forge.default_head() && !name.starts_with(b"refs/tags/");
    let cells =
        1 + usize::from(forge.may_write() && names.get(at).is_some_and(|name| compares(name)));
    let marks = Marks {
        default: forge.default_head(),
        browsing: forge.head_name(),
        only_reads: forge.only_reads(),
        may_write: forge.may_write(),
        walked: crate::ui::components::walked(forge, LIST),
        active: (at, cell),
    };
    let (list, items) = crate::ui::components::grid(
        LIST,
        say!(refs),
        count,
        cells,
        Some(&forge.refs_scroll),
        forge,
        cx,
        move |forge, index, cell, window, cx| match cell {
            0 => {
                forge.pick_ref(names[index].clone(), cx);
                forge.on_page.stood = Some((LIST, index));
            }
            _ if forge.may_write() => forge.start_change(names[index].clone(), window, cx),
            _ => {}
        },
    );
    let list = list.p(design::space::SM);
    let start: Route<Vec<u8>> = Rc::new(cx.listener(|forge, name: &Vec<u8>, window, cx| {
        forge.start_change(name.clone(), window, cx)
    }));
    let forbidden = forge.forbids();
    let theme = *theme;
    let rows = crate::ui::components::window(
        "forge-refs-rows",
        rows + usize::from(forbidden.is_some()),
        None,
        Some(&forge.refs_scroll),
        cx.processor(move |forge: &mut Forge, range: Range<usize>, _, cx| {
            let Some(listed) = forge.refs.get(&query) else {
                return Vec::new();
            };
            listed.show(range.start..range.end.min(rows));
            let comparing = forge.comparing_refs();
            let row = |index: usize| match listed.rows().get(index) {
                Some(info) => {
                    let standing = match forge.awaits_standing(&info.name, comparing) {
                        true => Some(Standing::Comparing),
                        false => forge.standing(&info.name).map(Standing::Said),
                    };
                    let info = (info, forge.ref_link(info, listed.rows()));
                    let at = (index, standing);
                    ref_row(info, at, &marks, &items, &start, &theme, &ladder)
                }
                None if index < rows => {
                    let more = ("forge-refs-more", words::READING_REFS);
                    rest_of(Some(listed), &query, more, cx, (&ladder, &theme))
                }
                None => div()
                    .id(id("forge-refs-forbidden"))
                    .min_h(design::size::CONTROL)
                    .px(design::space::SM)
                    .flex()
                    .items_center()
                    .child(quiet(forbidden.clone().unwrap_or_default(), &theme))
                    .into_any_element(),
            };
            range.map(row).collect::<Vec<AnyElement>>()
        }),
    );
    column.child(list.child(rows)).into_any_element()
}

const NAME_W: view::Rems = design::widths::COLUMN;
const TARGET_W: view::Rems = design::widths::LABEL;

struct Marks {
    default: Vec<u8>,
    browsing: Vec<u8>,
    only_reads: bool,
    may_write: bool,
    walked: bool,
    active: (usize, usize),
}

fn ref_row(
    (info, address): (&RefInfo, Option<String>),
    (index, standing): (usize, Option<Standing>),
    marks: &Marks,
    items: &design::Items,
    start: &Route<Vec<u8>>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let name = info.name.clone();
    let (named, label) = (words::path_text(&name), ref_label(&name));
    let tag = name.starts_with(b"refs/tags/");
    let active = (index == marks.active.0).then_some(marks.active.1);
    let press = |route: &Route<Vec<u8>>| {
        let (route, name) = (route.clone(), name.clone());
        move |_: &ClickEvent, window: &mut Window, app: &mut App| route(&name, window, app)
    };
    let mut line = row(format!("forge-ref-row-{named}"), theme)
        .leads_to(address)
        .in_grid()
        .made_by(items, index)
        .active(active)
        .walked(marks.walked)
        .selected(name == marks.browsing)
        .cell(whole_name(
            name_cell(label.clone())
                .id(id(format!("forge-ref-name-{named}")))
                .w(NAME_W)
                .font_weight(view::FontWeight::MEDIUM),
            label.clone(),
            theme,
        ))
        .cell(badge(
            id(format!("forge-ref-kind-{named}")),
            if tag { say!(tag) } else { say!(branch) },
            ladder,
            theme.muted,
            theme.surface_raised,
        ))
        .cell(
            div()
                .w(TARGET_W)
                .whitespace_nowrap()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(short_hex(&info.target)),
        )
        .cell(match standing {
            Some(Standing::Said(standing)) => quiet(standing, theme),
            None => div().into_any_element(),
            Some(Standing::Comparing) => {
                to_come::standing(&named, ladder.secondary, theme).into_any_element()
            }
        })
        .cell(div().flex_1());
    if name != marks.default && !tag && !marks.only_reads {
        line = line.control(
            button(
                id(format!("forge-compare-{named}")),
                say!(new_change),
                ladder,
                theme,
                press(start),
            )
            .named(say!(new_change_from_label, label))
            .enabled(marks.may_write)
            .item(active == Some(1)),
        );
    }
    div()
        .id(id(format!("forge-ref-slot-{named}")))
        .pb(design::space::XXS)
        .child(line)
        .into_any_element()
}
