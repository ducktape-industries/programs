//! The repositories: the full list when nothing is open, the rail that
//! switches between them when something is.
use view::prelude::*;
use view::{Div, Paged, Stateful, wire};

use crate::Forge;
use crate::state::Scope;
use crate::sync::repos_query;
use crate::turned::Turned;
use crate::ui::components::{
    PRESS_TARGET, badge, button, empty_state, heading, id, ref_label, short_hex,
};
use crate::ui::{landed, pending};
use crate::words;
use forge_contract::{Checks, RepoCard};
use view::Rems;
use view::design::{Ladder, widths};
use view::faces::Wearer;

pub(crate) fn listed<'a>(forge: &Forge, cards: &'a Paged<RepoCard, Forge>) -> Vec<&'a RepoCard> {
    let needle = forge.search.text().trim().to_lowercase();
    let cards = cards.rows().iter();
    cards
        .filter(|card| card.name.to_lowercase().contains(&needle))
        .collect()
}

fn read<'a>(
    forge: &'a Forge,
    element_id: &str,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Result<&'a Paged<RepoCard, Forge>, AnyElement> {
    landed(
        forge,
        |forge| &forge.cards,
        &repos_query(),
        (element_id, words::READING_REPOSITORIES),
        cx,
        theme,
        ladder,
    )
}

fn more(
    element_id: &str,
    cards: &Paged<RepoCard, Forge>,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.read_more(&repos_query(), cx));
    let named = (element_id, "repositories");
    let more = design::show_more(cards.further(), named, ladder, theme, press);
    Some(more?.into_any_element())
}

const SEARCH_W: Pixels = px(260.);
const NAME_MIN_W: Rems = widths::LABEL;
const OWNER_W: Rems = widths::LABEL;
const BRANCHES_W: Rems = widths::NUMBER;
const CHANGES_W: Rems = widths::NUMBER;
const ACTIVITY_W: Rems = widths::LABEL;

fn table_width(rem: Pixels, ladder: &Ladder) -> Pixels {
    let columns = [NAME_MIN_W, OWNER_W, BRANCHES_W, CHANGES_W, ACTIVITY_W]
        .into_iter()
        .fold(px(0.), |sum, width| sum + width.to_pixels(rem));
    let gutters = design::space::BLOCK * 2. + design::space::MD * 4.;
    columns + gutters.to_pixels(rem) + design::bar_room(ladder.touch)
}

fn table_header(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let cell = |label: &'static str| {
        div()
            .id(id(format!("forge-repos-column-{label}")))
            .role(Role::ColumnHeader)
            .child(label)
    };
    design::table_head(ladder, theme)
        .id(id("forge-repos-columns"))
        .mx(design::space::BLOCK)
        .role(Role::Row)
        .child(cell("Name").flex_1().min_w(NAME_MIN_W))
        .child(cell("Owner").flex_none().w(OWNER_W))
        .child(
            cell("Branches")
                .flex_none()
                .w(BRANCHES_W)
                .flex()
                .justify_end(),
        )
        .child(
            cell("Changes")
                .flex_none()
                .w(CHANGES_W)
                .flex()
                .justify_end(),
        )
        .child(
            cell("Last active")
                .flex_none()
                .w(ACTIVITY_W)
                .flex()
                .justify_end(),
        )
}

const CELLS: usize = 3;
const COPIED: &str = "Copied";

#[allow(
    clippy::too_many_arguments,
    reason = "the ladder rides beside the theme into every sized helper; the phone rework of this view reshapes the row"
)]
fn repo_row(
    forge: &Forge,
    info: &RepoCard,
    owner: String,
    table: bool,
    (items, index, active): (&design::Items, usize, Option<usize>),
    theme: &Theme,
    ladder: &Ladder,
    cx: &App,
) -> AnyElement {
    let name = info.name.clone();
    let group = format!("forge-repo-{name}-row");
    let wearer = forge.faces().by(&info.repo.owner);
    let press = div()
        .id(id(format!("forge-repo-{name}-open")))
        .size_full()
        .aria_label(repo_said(info, &owner));
    let press = div()
        .id(id(format!("forge-repo-{name}-open-cell")))
        .absolute()
        .inset_0()
        .role(Role::GridCell)
        .child(items.cell(index, 0, press, Role::Button));
    design::table_row(id(format!("forge-repo-{name}")), ladder, theme)
        .when_some(forge.whole_link(&name), |row, address| {
            row.resource(address)
        })
        .group(group.clone())
        .relative()
        .mx(design::space::BLOCK)
        .min_h(ladder.row_tall)
        .flex_wrap()
        .hover(|style| style.bg(theme.surface))
        .when(
            active.is_some() && forge.on_page.repos_cursor.is_some(),
            |row| row.bg(theme.surface),
        )
        .role(Role::Row)
        .child(press)
        .child(repo_title(
            forge,
            info,
            &group,
            (items, index, active == Some(1)),
            theme,
            ladder,
            cx,
        ))
        .child(repo_facts(
            info,
            owner,
            wearer,
            table,
            active == Some(2),
            theme,
            ladder,
        ))
        .into_any_element()
}

pub(crate) fn repo_said(card: &RepoCard, owner: &str) -> String {
    let head = card.head.as_ref();
    let checks = head.and_then(|head| words::checks(head.checks));
    let checks = checks.map(
        |(word, _)| match word.starts_with(|first: char| first.is_numeric()) {
            true => format!("checks {word}"),
            false => word,
        },
    );
    let newest = head
        .map(|head| words::commit_line(&head.summary, &String::from_utf8_lossy(&head.author.name)));
    design::heard([
        card.name.clone(),
        head.and_then(|head| head.about.clone()).unwrap_or_default(),
        checks.unwrap_or_default(),
        newest.unwrap_or_else(|| words::NO_COMMITS_YET.to_owned()),
        format!(
            "{} {}",
            words::DEFAULT_HEAD,
            ref_label(&card.repo.settings.head)
        ),
        format!("owner {owner}"),
        design::plural(card.branches, "branch", "branches"),
        design::plural(card.open_changes, "open change", "open changes"),
    ])
}

fn repo_title(
    forge: &Forge,
    card: &RepoCard,
    group: &str,
    made: (&design::Items, usize, bool),
    theme: &Theme,
    ladder: &Ladder,
    cx: &App,
) -> Div {
    let name = card.name.as_str();
    let quiet = || {
        div()
            .min_w(px(0.))
            .truncate()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
    };
    let about = card.head.as_ref().and_then(|head| head.about.clone());
    let commit = match &card.head {
        Some(head) => div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_w(px(0.))
            .children(words::checks(head.checks).map(|(word, tone)| {
                design::status(id(format!("forge-repo-{name}-checks")), word, tone, theme)
                    .text_size(design::text::SECONDARY)
            }))
            .child(quiet().child(words::commit_line(
                &head.summary,
                &String::from_utf8_lossy(&head.author.name),
            )))
            .child(
                div()
                    .flex_none()
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::CAPTION)
                    .text_color(theme.muted)
                    .child(short_hex(&head.oid)),
            ),
        None => quiet().child(words::NO_COMMITS_YET),
    };
    div()
        .flex_1()
        .min_w(NAME_MIN_W)
        .py(design::space::XS)
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .font_weight(view::FontWeight::SEMIBOLD)
                        .child(name.to_owned()),
                )
                .child(badge(
                    id(format!("forge-repo-{name}-head")),
                    ref_label(&card.repo.settings.head),
                    ladder,
                    theme.muted,
                    theme.surface_raised,
                ))
                .child(
                    div()
                        .id(id(format!("forge-repo-{name}-copy-cell")))
                        .role(Role::GridCell)
                        .child(copy_button(forge, name, group, made, theme, cx)),
                ),
        )
        .children(about.map(|about| quiet().child(about)))
        .child(commit)
}

fn copy_button(
    forge: &Forge,
    name: &str,
    group: &str,
    (items, index, active): (&design::Items, usize, bool),
    theme: &Theme,
    cx: &App,
) -> Stateful<Div> {
    let answer = forge.on_page.answers.of(name, cx);
    let button = div()
        .id(id(format!("forge-repo-{name}-copy")))
        .aria_label(format!("Copy the address of {name}"))
        .block_mouse_except_scroll()
        .min_w(PRESS_TARGET)
        .min_h(PRESS_TARGET)
        .flex()
        .items_center()
        .px(design::space::XS)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_size(design::text::CAPTION)
        .text_color(theme.muted)
        .hover(|style| style.text_color(theme.foreground))
        .child(design::done_words("Copy", COPIED, answer, theme));
    let button = items.cell(index, 1, button, Role::Button);
    match active {
        true => button,
        false => button
            .invisible()
            .group_hover(group.to_owned(), |style| style.visible()),
    }
}

fn repo_facts(
    info: &RepoCard,
    owner: String,
    wearer: Wearer,
    table: bool,
    active: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let column = |cell: Div, width: Rems| cell.when(table, |cell| cell.flex_none().w(width));
    div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .when(!table, |facts| {
            facts.w_full().flex_wrap().pb(design::space::XS)
        })
        .child(
            column(div(), OWNER_W)
                .flex()
                .items_center()
                .gap(design::space::XS)
                .child(
                    design::face(wearer, design::size::AVATAR, theme)
                        .border_1()
                        .border_color(theme.border)
                        .font_weight(view::FontWeight::SEMIBOLD),
                )
                .child(div().min_w(px(0.)).truncate().child(owner)),
        )
        .child(
            column(div(), BRANCHES_W)
                .flex()
                .justify_end()
                .child(match table {
                    true => info.branches.to_string(),
                    false => design::plural(info.branches, "branch", "branches"),
                }),
        )
        .child(
            column(div(), CHANGES_W)
                .flex()
                .justify_end()
                .child(match table {
                    true => info.open_changes.to_string(),
                    false => words::open_changes(info.open_changes),
                }),
        )
        .child(
            column(div(), ACTIVITY_W)
                .id(id(format!("forge-repo-{}-activity-cell", info.name)))
                .flex()
                .justify_end()
                .role(Role::GridCell)
                .child(design::item(
                    crate::ui::block_link(
                        id(format!("forge-repo-{}-activity", info.name)),
                        info.repo.last_activity,
                        theme,
                        ladder,
                    ),
                    Role::Link,
                    active,
                )),
        )
}

pub(crate) fn overview(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = read(forge, "forge-repos-list", cx, theme, ladder);
    let count = body.as_ref().ok().map(|cards| {
        let shown = listed(forge, cards).len() as u64;
        at_least(shown, cards)
    });
    let mut column = div()
        .id(id("forge-repos"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(header(
            forge,
            count,
            cx,
            theme,
            ladder,
            "forge-repos-search",
        ));
    if let Some(form) = forge.repo_form() {
        column = column.child(dialog(form, forge.sending(form.sent), cx, theme, ladder));
    }
    column = column.child(pending(forge, &Scope::Repos, cx, theme, ladder));
    let cards = match body {
        Ok(cards) => cards,
        Err(state) => return column.child(state).into_any_element(),
    };
    let rows = listed(forge, cards);
    let none_yet = rows.is_empty() && cards.goes_on();
    if none_yet {
        let more = more("forge-repos-more", cards, cx, theme, ladder);
        return column.children(more).into_any_element();
    }
    if rows.is_empty() {
        let (glyph, title, detail) = match forge.search.is_blank() {
            true => ("hammer", words::NO_REPOSITORIES_YET, words::CREATE_ONE),
            false => (
                "search",
                words::NOTHING_MATCHES,
                words::NO_REPOSITORY_MATCHES,
            ),
        };
        return column
            .child(empty_state(
                id("forge-repos-empty"),
                glyph,
                title,
                detail,
                ladder,
                theme,
            ))
            .into_any_element();
    }
    column = column.child(summary(&rows, cards, theme, ladder));
    let names: Vec<String> = rows.iter().map(|info| info.name.clone()).collect();
    let heights: Vec<u64> = rows.iter().map(|info| info.repo.last_activity).collect();
    let (at, cell) = forge
        .on_page
        .repos_cursor
        .as_ref()
        .and_then(|(name, cell)| Some((names.iter().position(|it| it == name)?, *cell)))
        .unwrap_or((0, 0));
    let moved = names.clone();
    let stepped = names.clone();
    let pressed = names.clone();
    let list = design::composite(id("forge-repos-list"), Role::Grid, "Repositories")
        .active(at, names.len())
        .cells(cell)
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.repos_cursor = Some((moved[index].clone(), 0));
            cx.notify();
        }))
        .on_move_cell(cx.processor(move |forge, step: design::CellStep, _, cx| {
            let kept = forge
                .on_page
                .repos_cursor
                .clone()
                .filter(|(name, _)| stepped.contains(name));
            let (name, cell) = kept.unwrap_or_else(|| (stepped[0].clone(), 0));
            forge.on_page.repos_cursor = Some((name, step.land(cell, CELLS - 1)));
            cx.notify();
        }))
        .on_press(cx.listener(move |forge, press: &design::Press, _, cx| {
            let name = pressed[press.index].clone();
            let kept = forge
                .on_page
                .repos_cursor
                .as_ref()
                .map_or(0, |(_, cell)| *cell);
            match press.cell.unwrap_or(kept) {
                0 => {
                    forge.open_repo(name, cx);
                    forge.turns(Turned::Into, cx);
                }
                1 => {
                    let url = forge.repo_link(&name);
                    forge.copy(url, name, cx);
                }
                _ => {
                    cx.host()
                        .open_link(&crate::ui::block_href(heights[press.index]));
                }
            }
        }));
    let items = list.items();
    let mut list = list
        .build()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    let fits = table_width(cx.rem_size(), ladder);
    let table = cx.measure(move |size| size.width >= fits);
    if table {
        list = list.child(table_header(theme, ladder));
    }
    for (index, info) in rows.into_iter().enumerate() {
        let owner = forge.principal_name(&info.repo.owner);
        let made = (&items, index, (index == at).then_some(cell));
        list = list.child(repo_row(forge, info, owner, table, made, theme, ladder, cx));
    }
    let more = more("forge-repos-more", cards, cx, theme, ladder);
    column.child(list.children(more)).into_any_element()
}

fn at_least(count: u64, cards: &Paged<RepoCard, Forge>) -> String {
    let count = design::grouped(count);
    match cards.goes_on() {
        true => format!("{count}+"),
        false => count,
    }
}

fn summary(
    rows: &[&RepoCard],
    cards: &Paged<RepoCard, Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let open: u64 = rows.iter().map(|card| card.open_changes).sum();
    let branches: u64 = rows.iter().map(|card| card.branches).sum();
    let tags: u64 = rows.iter().map(|card| card.tags).sum();
    let checked: Vec<(&str, Checks)> = rows
        .iter()
        .filter_map(|card| Some((card.name.as_str(), card.head.as_ref()?.checks)))
        .filter(|(_, checks)| *checks != Checks::default())
        .collect();
    let failing: Vec<&str> = checked
        .iter()
        .filter(|(_, checks)| checks.failed > 0)
        .map(|(name, _)| *name)
        .collect();
    let passing = checked
        .iter()
        .filter(|(_, checks)| checks.failed == 0 && checks.pending == 0)
        .count();
    let figure = |key: &str, label: &'static str, value: String| {
        design::figure(
            id(format!("forge-repos-{key}")),
            label,
            value,
            ladder,
            theme,
        )
    };
    let mut cells = vec![figure("open", "Open changes", at_least(open, cards)).into_any_element()];
    if !checked.is_empty() {
        let mut checks = figure(
            "checks",
            "Checks on default branches",
            words::passing(passing, checked.len()),
        );
        if !failing.is_empty() {
            checks = checks.note(words::failing(&failing));
        }
        cells.push(checks.into_any_element());
    }
    cells.push(
        figure("branches", "Branches", at_least(branches, cards))
            .note(design::plural(tags, "tag", "tags"))
            .into_any_element(),
    );
    if let Some(newest) = rows.iter().max_by_key(|info| info.repo.last_activity) {
        let at = format!("block {}", design::grouped(newest.repo.last_activity));
        cells.push(
            figure("newest", "Last active", newest.name.clone())
                .note(at)
                .into_any_element(),
        );
    }
    design::section(theme).child(design::figures(cells, ladder))
}

pub(crate) fn rail(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let column = div()
        .id(id("forge-rail"))
        .w(px(forge.layout.tree))
        .flex_none()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .bg(theme.background)
        .child(rail_home(cx, theme))
        .child(rail_search(forge, theme));
    let cards = match read(forge, "forge-rail-list", cx, theme, ladder) {
        Ok(cards) => cards,
        Err(state) => return column.child(state).into_any_element(),
    };
    let names: Vec<String> = listed(forge, cards)
        .iter()
        .map(|info| info.name.clone())
        .collect();
    let at = forge
        .on_page
        .rail_cursor
        .as_ref()
        .or(forge.nav().repo.as_ref())
        .and_then(|name| names.iter().position(|it| it == name))
        .unwrap_or(0);
    let moved = names.clone();
    let pressed = names.clone();
    let list = design::composite(id("forge-rail-list"), Role::ListBox, "Repositories")
        .active(at, names.len())
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.rail_cursor = Some(moved[index].clone());
            cx.notify();
        }))
        .on_press(cx.listener(move |forge, press: &design::Press, _, cx| {
            forge.open_repo(pressed[press.index].clone(), cx)
        }));
    let items = list.items().goes_on(cards.goes_on());
    let mut list = list
        .build()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    for (index, name) in names.into_iter().enumerate() {
        let selected = forge.nav().repo.as_deref() == Some(name.as_str());
        let row = div()
            .id(id(format!("forge-rail-repo-{name}")))
            .when_some(forge.whole_link(&name), |row, address| {
                row.resource(address)
            })
            .h(design::size::CONTROL)
            .px(design::space::LG)
            .flex()
            .items_center()
            .when(selected, |item| {
                item.bg(theme.surface_raised)
                    .font_weight(view::FontWeight::MEDIUM)
            })
            .when(
                forge.on_page.rail_cursor.is_some() && index == at && !selected,
                |item| item.bg(theme.surface),
            )
            .hover(|style| style.bg(theme.surface))
            .aria_selected(selected)
            .aria_label(name.clone())
            .child(div().flex_1().truncate().child(name));
        list = list.child(items.item(index, row, Role::ListBoxOption));
    }
    let more = more("forge-rail-more", cards, cx, theme, ladder);
    column.child(list.children(more)).into_any_element()
}

fn rail_home(cx: &mut Context<Forge>, theme: &Theme) -> Stateful<Div> {
    let home = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.open_repos(cx);
        forge.turns(Turned::Back, cx);
    });
    div()
        .id(id("forge-rail-header"))
        .flex()
        .items_center()
        .px(design::space::LG)
        .pt(design::space::LG)
        .pb(design::space::SM)
        .child(
            design::back_to(
                id("forge-rail-home"),
                words::ALL_REPOSITORIES,
                &design::POINTER,
                theme,
                home,
            )
            .flex_1(),
        )
}

fn rail_search(forge: &Forge, theme: &Theme) -> Div {
    div().px(design::space::LG).pb(design::space::SM).child(
        design::field_box(
            Input::new(
                id("forge-rail-search"),
                &forge.search,
                "Filter repositories",
            ),
            &design::POINTER,
            theme,
        )
        .placeholder("Search repositories"),
    )
}

fn header(
    forge: &Forge,
    count: Option<String>,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
    search_id: &str,
) -> AnyElement {
    let new = cx.listener(|forge, _: &ClickEvent, window, cx| forge.start_repo(window, cx));
    div()
        .id(id("forge-repos-header"))
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(crate::ui::PAGE_X)
        .py(design::space::BLOCK)
        .child(heading(id("forge-repos-title"), "Repositories", 1, theme))
        .children(count.map(|count| {
            div()
                .child(count)
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
        }))
        .child(
            design::field_box(
                Input::new(
                    id(search_id.to_owned()),
                    &forge.search,
                    "Filter repositories",
                ),
                &design::POINTER,
                theme,
            )
            .ml(design::space::LG)
            .w(SEARCH_W)
            .placeholder(words::FILTER_BY_NAME),
        )
        .child(div().flex_1())
        .child(
            button(
                id("forge-new-repo"),
                words::NEW_REPOSITORY,
                ladder,
                theme,
                new,
            )
            .kind(design::Kind::Primary)
            .enabled(forge.may_write()),
        )
        .into_any_element()
}

fn dialog(
    form: &crate::state::NewRepo,
    sending: bool,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let typed = cx.listener(|forge, _: &wire::TextChange, _, cx| {
        if let Some(form) = forge.repo_form_mut() {
            form.error.clear();
        }
        cx.notify();
    });
    let formats = design::segmented(
        id("forge-new-repo-format"),
        words::OBJECT_FORMAT,
        ladder,
        theme,
        Some(usize::from(form.sha1)),
        [
            (id("forge-new-repo-sha256"), "SHA-256".into()),
            (id("forge-new-repo-sha1"), "SHA-1".into()),
        ],
        cx.processor(|forge, picked: usize, _, cx| {
            if let Some(form) = forge.repo_form_mut() {
                form.sha1 = picked == 1;
            }
            cx.notify();
        }),
    );
    let create = cx.listener(|forge, _: &ClickEvent, _, cx| forge.create_repo(cx));
    let cancel = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.cancel_repo(cx);
        window.focus(id("forge-new-repo"));
    });
    let caption = |text: &'static str| {
        div()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(text)
    };
    let mut card = div()
        .id(id("forge-new-repo-card"))
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .mx(crate::ui::PAGE_X)
        .mb(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::BLOCK)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(heading(
            id("forge-new-repo-title"),
            words::NEW_REPOSITORY,
            2,
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(design::space::XL)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.))
                        .flex()
                        .flex_col()
                        .gap(design::space::XS)
                        .child(caption("Name"))
                        .child(
                            design::field_box(
                                Input::new(
                                    id("forge-new-repo-name"),
                                    &form.name,
                                    words::REPOSITORY_NAME,
                                ),
                                &design::POINTER,
                                theme,
                            )
                            .w_full()
                            .placeholder(words::NAME_RULE)
                            .disabled(sending)
                            .on_change(typed)
                            .on_submit(cx.listener(|forge, _: &(), _, cx| forge.create_repo(cx))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(design::space::XS)
                        .child(caption(words::OBJECT_FORMAT))
                        .child(formats),
                ),
        )
        .child(caption(words::FORMAT_RULE));
    if !form.error.is_empty() {
        card = card.child(
            div()
                .id(id("forge-new-repo-error"))
                .text_size(design::text::SECONDARY)
                .text_color(theme.danger)
                .child(form.error.clone()),
        );
    }
    card.child(
        div()
            .flex()
            .justify_end()
            .gap(design::space::SM)
            .child(
                button(id("forge-new-repo-cancel"), "Cancel", ladder, theme, cancel)
                    .kind(design::Kind::Quiet),
            )
            .child(
                button(id("forge-new-repo-submit"), "Create", ladder, theme, create)
                    .kind(design::Kind::Primary)
                    .busy(sending),
            ),
    )
    .into_any_element()
}
