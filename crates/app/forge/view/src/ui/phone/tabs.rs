//! A repository's tab bodies on the phone (Expo `src/forge/repo.tsx`):
//! README, Code, Commits, Changes, Refs and Settings, each a list in the
//! kit's rows under the strip [`super::repo`] draws.
//!
//! Reads the browsed ref's tree, README, history, the changes under the
//! picked filter, the refs and their comparisons, and the repository's
//! settings and writers; writes the settings (`configure`), revokes and
//! grants, and opens a change from a ref or from the Changes tab
//! (`start_change`).
use std::rc::Rc;

use view::design::{Kind, Ladder, TextType};
use view::prelude::*;
use view::{Div, Paged, Stateful, UntilRead};

use super::parts::{self, Chip, Holds, Row, Tone};
use crate::id;
use crate::list;
use crate::select::Writer;
use crate::state::{Filter, Menu, RepoTab, Sheet};
use crate::tree::{self, Slot};
use crate::ui::branch::Place;
use crate::ui::components::{rest_of, writers_refused};
use crate::ui::to_come::{self, Reading};
use crate::words::{self, ref_label};
use crate::{Forge, Stage};
use forge_contract::{BlobView, ChangeSummary, Content, Query, RefInfo, Reply, RepoCard};
use markdown::phone as document;

pub(super) fn shown(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> UntilRead {
    let (ladder, theme) = (*ladder, *theme);
    let room = body("forge-tab-shown", &ladder);
    let (which, is_read) = (forge.tab_that_stands(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        parts::under(div(), &ladder).child(render(forge, cx, &ladder, &theme))
    })
}

fn render(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    match forge.nav().tab {
        RepoTab::Readme => readme(forge, cx, ladder, theme),
        RepoTab::Code => code(forge, cx, ladder, theme),
        RepoTab::Commits => commits(forge, cx, ladder, theme),
        RepoTab::Changes => changes(forge, cx, ladder, theme),
        RepoTab::Refs => refs(forge, cx, ladder, theme),
        RepoTab::Settings => settings(forge, cx, ladder, theme),
    }
}

fn body(key: &str, ladder: &Ladder) -> Stateful<Div> {
    parts::under(div().id(id(key.to_owned())), ladder)
}

pub(super) fn unresolved(
    forge: &Forge,
    (element_id, said): (&str, Reading),
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    if forge.head_oid().is_some() {
        return None;
    }
    let read = forge
        .head_query()
        .map(|head| parts::stage(forge, &head, element_id, said, cx, (ladder, theme)));
    Some(match read {
        Some(Err(state)) => state,
        _ => crate::ui::code::without_files(forge, cx, theme, ladder),
    })
}

fn readme(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let (element_id, said) = ("forge-readme", words::READING_README);
    let page = body(element_id, ladder).overflow_y_scroll();
    if let Some(state) = unresolved(forge, (element_id, said), cx, ladder, theme) {
        return page.child(state).into_any_element();
    }
    let Some(root) = forge.tree_query(Vec::new()) else {
        return page.into_any_element();
    };
    if let Err(state) = parts::stage(forge, &root, element_id, said, cx, (ladder, theme)) {
        return page.child(state).into_any_element();
    }
    let Some((name, oid)) = forge.readme() else {
        let ref_ = ref_label(&forge.head_name());
        return page
            .child(design::empty_state(
                id("forge-readme-none"),
                "file-text",
                say!(no_readme),
                say!(add_readme_md_at_root, ref_),
                ladder,
                theme,
            ))
            .into_any_element();
    };
    let query = Query::Blob {
        repo: forge.repo_name(),
        oid: oid.clone(),
        range: None,
    };
    let blob = match parts::stage(forge, &query, element_id, said, cx, (ladder, theme)) {
        Ok(Reply::Blob { blob, .. }) => blob,
        Ok(_) => return page.into_any_element(),
        Err(state) => return page.child(state).into_any_element(),
    };
    page.children(readme_document(
        forge,
        (&name, &oid),
        blob,
        cx,
        ladder,
        theme,
    ))
    .into_any_element()
}

fn readme_document(
    forge: &Forge,
    (name, oid): (&[u8], &str),
    blob: &BlobView,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> [AnyElement; 2] {
    let ref_ = ref_label(&forge.head_name());
    let right = format!("{ref_} · {}", parts::size_of(blob.size));
    let bar = parts::file_bar(
        "forge-readme-title",
        crate::words::path_text(name),
        right,
        ladder,
        theme,
    );
    let content = readme_body(forge, oid, blob, cx, ladder, theme);
    [
        bar.into_any_element(),
        div()
            .p(design::space::BLOCK)
            .child(content)
            .into_any_element(),
    ]
}

fn readme_body(
    forge: &Forge,
    oid: &str,
    blob: &BlobView,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if blob.content != Content::Text {
        return parts::quiet(
            id("forge-readme-binary"),
            say!(this_readme_is_not_text),
            ladder,
            theme,
        )
        .p_0()
        .into_any_element();
    }
    let blocks = forge.blob_cache.doc(oid, &blob.bytes);
    let links = crate::markdown::links(Vec::new(), forge, cx);
    let mut fence = forge.fences_of_the_blob(oid, "forge-readme-body", ladder, theme, cx);
    document::markdown(
        "forge-readme-body",
        &blocks,
        &links,
        &mut fence,
        ladder,
        theme,
    )
}

fn code(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let bar = parts::file_bar(
        "forge-code-bar",
        forge.repo_name(),
        ref_label(&forge.head_name()),
        ladder,
        theme,
    );
    folder_body(forge, Vec::new(), bar, cx, ladder, theme)
}

pub(super) fn folder_body(
    forge: &Forge,
    dir: Vec<u8>,
    bar: Stateful<Div>,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let filter = Input::new(
        id("forge-tree-search"),
        &forge.tree_search,
        say!(filter_files),
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(say!(filter_files));
    let filter = div()
        .p(design::space::BLOCK)
        .pb(design::space::SM)
        .child(design::field(filter, ladder, theme).lead("search"));
    let has_files = forge.lost_ref().is_none();
    let recent = (dir.is_empty() && !forge.is_filtering_files())
        .then(|| recent(forge, cx, ladder, theme))
        .flatten();
    let page = body("forge-code", ladder)
        .child(bar)
        .children(has_files.then_some(filter))
        .children(recent);
    let (element_id, said) = ("forge-tree", words::READING_TREE);
    if let Some(state) = unresolved(forge, (element_id, said), cx, ladder, theme) {
        return page.child(state).into_any_element();
    }
    let Some(tree) = forge.tree_query(dir.clone()) else {
        return page.into_any_element();
    };
    if let Err(state) = parts::stage(forge, &tree, element_id, said, cx, (ladder, theme)) {
        return page.child(state).into_any_element();
    }
    let rows = forge.tree_rows_at(dir);
    if rows.is_empty() {
        return page
            .child(design::empty_state(
                id("forge-tree-empty"),
                "folder-open",
                say!(nothing_here),
                say!(this_tree_holds_no_file),
                ladder,
                theme,
            ))
            .into_any_element();
    }
    let no_file = forge.has_filter_found_no_file(&rows).then(|| {
        let said = say!(no_file_here_matches);
        let line = parts::quiet(id("forge-tree-no-file"), said, ladder, theme);
        design::announced(line).py(design::space::SM)
    });
    page.children(no_file)
        .child(tree_list(forge, rows, cx, ladder, theme))
        .into_any_element()
}

fn recent(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = forge.editor_tabs();
    if open.is_empty() {
        return None;
    }
    let rows: Vec<AnyElement> = open
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let name = words::path_text(&file.path);
            let pick = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.pick_tab(index, cx));
            let close = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.close_tab(index, cx));
            div()
                .id(id(format!("forge-recent-{index}")))
                .flex()
                .items_center()
                .min_h(ladder.hit)
                .pl(design::space::BLOCK)
                .child(
                    div()
                        .id(id(format!("forge-recent-open-{index}")))
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(ladder.hit)
                        .flex()
                        .items_center()
                        .role(Role::Button)
                        .aria_label(say!(open_name, name))
                        .focusable()
                        .on_click(pick)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_type(ladder.secondary)
                        .child(design::one_line(div().min_w(px(0.)), ladder).child(name.clone())),
                )
                .child(design::icon_button(
                    id(format!("forge-recent-close-{index}")),
                    design::icon("x", design::text::BODY.size),
                    say!(forget_name, name),
                    ladder,
                    theme,
                    close,
                ))
                .into_any_element()
        })
        .collect();
    Some(
        div()
            .id(id("forge-recent"))
            .flex()
            .flex_col()
            .pb(design::space::SM)
            .child(
                div()
                    .px(design::space::BLOCK)
                    .py(design::space::XS)
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .child(say!(recent_files)),
            )
            .children(rows)
            .into_any_element(),
    )
}

fn press_entry(forge: &mut Forge, row: &tree::Row, cx: &mut Context<Forge>) {
    match &row.slot {
        Slot::Entry { .. } if row.is_dir() => forge.open_folder(Some(row.path.clone()), cx),
        Slot::Entry { oid, .. } => forge.open_file(row.path.clone(), oid.clone(), cx),
        Slot::Failed { .. } => {}
    }
}

fn tree_list(
    forge: &Forge,
    rows: Vec<tree::Row>,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let rows = Rc::new(rows);
    let count = rows.len();
    let goes_on = rows
        .iter()
        .any(|row| !matches!(row.slot, Slot::Entry { .. }));
    let opened = rows.clone();
    let (ladder, theme) = (*ladder, *theme);
    let paint = move |index: usize, items: &design::Items| {
        tree_row(&rows[index], index, items, &ladder, &theme)
    };
    parts::virtual_list(
        ("forge-tree-list", say!(files)),
        (count, goes_on, &forge.tree_scroll),
        move |forge, index, _, cx| press_entry(forge, &opened[index], cx),
        paint,
        forge,
        &ladder,
        cx,
    )
}

fn tree_row(
    row: &tree::Row,
    index: usize,
    items: &design::Items,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let key = id(format!("forge-tree-{}", crate::words::path_text(&row.path)));
    let line = match &row.slot {
        Slot::Failed { why, .. } => {
            return parts::notice(key, why.clone(), Tone::Danger, ladder, theme).into_any_element();
        }
        Slot::Entry { .. } if row.is_dir() => Row::titled(key, format!("{}/", row.name))
            .lead(parts::lead_icon("folder", ladder, theme))
            .chevron()
            .says(design::heard([row.name.clone(), say!(folder).to_owned()])),
        Slot::Entry { .. } => {
            Row::data(key, row.name.clone()).lead(parts::lead_icon("file-text", ladder, theme))
        }
    };
    let inset = design::space::BLOCK + design::space::LG * row.depth as f32;
    parts::option((items, index), line, ladder, theme)
        .pl(inset)
        .into_any_element()
}

fn commits(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let ids = ("forge-log", "forge-log-list");
    let reading = (ids.0, words::READING_HISTORY);
    if let Some(state) = unresolved(forge, reading, cx, ladder, theme) {
        return body("forge-commits", ladder)
            .child(state)
            .into_any_element();
    }
    log(forge, &forge.log_query(), ids, cx, ladder, theme)
}

pub(super) fn log(
    forge: &Forge,
    query: &Query,
    (element_id, list_id): (&str, &'static str),
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let log = match parts::landed(
        forge,
        |forge| &forge.logs,
        query,
        (element_id, words::READING_HISTORY),
        cx,
        (ladder, theme),
    ) {
        Ok(log) => log,
        Err(state) => return state,
    };
    let (held, count) = (log.rows().len(), log.count());
    if held == 0 {
        return design::empty_state(
            id(format!("{element_id}-empty")),
            "git-commit-horizontal",
            say!(no_commits),
            say!(this_ref_carries_no_history),
            ladder,
            theme,
        )
        .into_any_element();
    }
    let pressed = query.clone();
    let (list, items) = list::list(
        list_id,
        say!(commits),
        held,
        Some(&forge.log_scroll),
        forge,
        cx,
        move |forge, index, _, cx| {
            let log = forge.logs.get(&pressed);
            let commit = log.and_then(|log| log.rows().get(index));
            let oid = commit.map(|commit| commit.oid.clone());
            forge.open_commit(oid, cx)
        },
    );
    let items = items.goes_on(log.goes_on());
    let paint = log_rows(query.clone(), list_id, items, cx, ladder, theme);
    let rows = parts::window(
        (list_id, element_id),
        (count, Holds::Captions),
        &forge.log_scroll,
        paint,
        forge,
        ladder,
    );
    parts::long(list, ladder, cx).child(rows).into_any_element()
}

fn log_rows(
    query: Query,
    list_id: &'static str,
    items: design::Items,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static {
    let (ladder, theme) = (*ladder, *theme);
    let more = format!("{list_id}-more");
    cx.processor(
        move |forge: &mut Forge, range: std::ops::Range<usize>, _, cx| -> Vec<AnyElement> {
            let Some(log) = forge.logs.get(&query) else {
                return Vec::new();
            };
            log.show(range.clone());
            let (opening, count) = (&forge.opening, log.count());
            range
                .map(|index| match log.rows().get(index) {
                    Some(commit) => {
                        let turn = opening.turn(&query, index, cx);
                        let place = Place::of(index, count, turn);
                        let row = parts::commit_row(commit, place, &ladder, &theme);
                        parts::option((&items, index), row, &ladder, &theme).into_any_element()
                    }
                    None => {
                        let more = (more.as_str(), words::READING_HISTORY);
                        rest_of(Some(log), &query, more, cx, (&ladder, &theme))
                    }
                })
                .collect()
        },
    )
}

/// Which changes a list may show: by their state, then those that are the reader's, where the reader
/// is ever somebody.
const FILTERS: [Filter; 6] = [
    Filter::Open,
    Filter::Merged,
    Filter::Closed,
    Filter::Judgment,
    Filter::Authored,
    Filter::Involves,
];
const FILTERS_BY_STATE: usize = 3;

fn changes(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let search = Input::new(
        id("forge-changes-search"),
        &forge.change_search,
        say!(search_titles),
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(say!(search_titles));
    let start =
        cx.listener(|forge, _: &ClickEvent, window, cx| forge.start_change(Vec::new(), window, cx));
    let new_change = (!forge.only_reads()).then(|| {
        parts::small_button(
            id("forge-new-change"),
            say!(new_change),
            "git-pull-request",
            ladder,
            theme,
            start,
        )
        .enabled(forge.me_principal().is_some())
    });
    body("forge-changes", ladder)
        .child(filter_chips(forge, cx, ladder, theme))
        .child(
            design::wraps(div().flex().gap(design::space::SM), ladder)
                .items_center()
                .px(design::space::BLOCK)
                .pb(design::space::SM)
                .child(
                    design::beside(div())
                        .child(design::field(search, ladder, theme).lead("search")),
                )
                .children(new_change),
        )
        .children(parts::pending(
            forge,
            &forge.changes_scope(),
            cx,
            ladder,
            theme,
        ))
        .child(filtered(forge, cx, ladder, theme))
        .into_any_element()
}

fn filtered(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> UntilRead {
    let (ladder, theme) = (*ladder, *theme);
    let room = body("forge-changes-shown", &ladder);
    let (which, is_read) = (forge.filter.slug(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        parts::under(div(), &ladder).child(changes_listed(forge, cx, &ladder, &theme))
    })
}

fn changes_listed(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let repo = forge.repo_name();
    let Some(query) = forge.changes_query(&repo) else {
        let [nobody, why] = words::nobodys_changes(forge.session_unread.is_some());
        return design::empty_state(
            id("forge-changes-no-account"),
            "user-round",
            nobody,
            why,
            ladder,
            theme,
        )
        .into_any_element();
    };
    let words = ("forge-changes-list", words::READING_CHANGES);
    let asked = matches!(query, Query::ReviewRequests { .. });
    let state = match asked {
        true => parts::stage(forge, &query, words.0, words.1, cx, (ladder, theme)).map(drop),
        false => parts::landed(
            forge,
            |forge| &forge.changes,
            &query,
            words,
            cx,
            (ladder, theme),
        )
        .map(drop),
    };
    if let Err(state) = state {
        return state;
    }
    let needle = forge.change_search.text().trim().to_lowercase();
    let listed = forge.listed_changes(&query).iter();
    let shown: Vec<&ChangeSummary> = listed
        .filter(|summary| !asked || summary.repo == repo)
        .filter(|summary| summary.title.to_lowercase().contains(&needle))
        .collect();
    let goes_on = forge.changes_go_on(&query);
    let none = shown.is_empty() && !goes_on;
    if none {
        return no_changes(forge, ladder, theme);
    }
    let more = forge.changes.get(&query).and_then(|listed| {
        let query = query.clone();
        let press = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.read_more(&query, cx));
        let named = ("forge-changes-more", say!(changes_in_text));
        design::show_more(listed.further(), named, ladder, theme, press)
    });
    let more = more.map(IntoElement::into_any_element);
    change_list(&shown, asked, more, forge, cx, (ladder, theme)).into_any_element()
}

fn filter_chips(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let open = forge.open_changes().map(|count| count as usize);
    let shown = match forge.only_reads() {
        true => FILTERS_BY_STATE,
        false => FILTERS.len(),
    };
    let chips = FILTERS[..shown]
        .iter()
        .map(|filter| Chip {
            id: id(format!("forge-filter-{}", filter.slug())),
            label: filter.label(),
            count: (*filter == Filter::Open).then_some(open).flatten(),
        })
        .collect();
    let chosen = FILTERS
        .iter()
        .position(|filter| *filter == forge.filter)
        .unwrap_or(0);
    let pick = cx.processor(|forge, index: usize, _, cx| forge.set_filter(FILTERS[index], cx));
    let named = ("forge-filters", say!(which_changes));
    parts::chips(named, chips, chosen, ladder, theme, pick)
}

fn no_changes(forge: &Forge, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let is_searched = !forge.change_search.text().trim().is_empty();
    let (title, said) = words::no_changes(forge.filter, is_searched);
    design::empty_state(
        id("forge-changes-empty"),
        "git-pull-request",
        title,
        said,
        ladder,
        theme,
    )
    .into_any_element()
}

fn change_list(
    shown: &[&ChangeSummary],
    asked: bool,
    more: Option<AnyElement>,
    forge: &Forge,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> Stateful<Div> {
    let numbers: Vec<u64> = shown.iter().map(|summary| summary.n).collect();
    let rows = shown
        .iter()
        .map(|summary| parts::change_row(summary, asked, parts::Listed::Repo, forge, ladder, theme))
        .collect();
    let list = parts::rows_list(
        ("forge-change-list", say!(changes)),
        (rows, more.is_some()),
        move |forge, index, _, cx| forge.open_change(Some(numbers[index]), cx),
        forge,
        cx,
        (ladder, theme),
    );
    parts::rest(div().id(id("forge-change-rows")), ladder)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(list)
        .children(more)
}

fn refs(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let card = forge.card();
    let count = |refs: fn(&RepoCard) -> u64| card.map(|card| refs(card) as usize);
    let chips = vec![
        Chip {
            id: id("forge-refs-branches"),
            label: say!(branches),
            count: count(|card| card.branches),
        },
        Chip {
            id: id("forge-refs-tags"),
            label: say!(tags),
            count: count(|card| card.tags),
        },
    ];
    let pick = cx.processor(|forge, index: usize, _, cx| {
        forge.list_refs(index == 1, cx);
    });
    body("forge-refs", ladder)
        .child(parts::chips(
            ("forge-refs-kind", say!(branches_or_tags)),
            chips,
            usize::from(forge.refs_tags),
            ladder,
            theme,
            pick,
        ))
        .children(parts::pending(
            forge,
            &forge.changes_scope(),
            cx,
            ladder,
            theme,
        ))
        .children(forge.forbids().map(|said| {
            parts::quiet(id("forge-refs-forbidden"), said, ladder, theme).into_any_element()
        }))
        .child(refs_shown(forge, cx, ladder, theme))
        .into_any_element()
}

fn refs_shown(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> UntilRead {
    let (ladder, theme) = (*ladder, *theme);
    let room = body("forge-refs-shown", &ladder);
    let which = match forge.refs_tags {
        true => "tags",
        false => "branches",
    };
    cx.until_read(room, which, forge.is_page_read(), move |forge, _, cx| {
        parts::under(div(), &ladder).child(refs_listed(forge, cx, &ladder, &theme))
    })
}

fn refs_listed(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let query = forge.refs_query();
    let listed = match parts::landed(
        forge,
        |forge| &forge.refs,
        &query,
        ("forge-refs-list", words::READING_REFS),
        cx,
        (ladder, theme),
    ) {
        Ok(listed) => listed,
        Err(state) => return state,
    };
    if listed.count() == 0 {
        let (title, said) = match forge.refs_tags {
            true => (say!(no_tags), say!(tag_names_commit_that_stays)),
            false => (say!(no_refs), say!(nothing_has_been_pushed_to)),
        };
        return design::empty_state(
            id("forge-refs-empty"),
            "git-branch",
            title,
            said,
            ladder,
            theme,
        )
        .into_any_element();
    }
    ref_list(forge, listed, query, cx, ladder, theme).into_any_element()
}

fn ref_list(
    forge: &Forge,
    listed: &Paged<RefInfo, Forge>,
    query: Query,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    const LIST: &str = "forge-refs-list";
    let rows = listed.rows().len();
    let routes = RefRoutes {
        compare: Rc::new(
            cx.processor(|forge, name: Vec<u8>, window, cx| forge.start_change(name, window, cx)),
        ),
        only_reads: forge.only_reads(),
        may_compare: forge.may_write(),
    };
    let (ladder, theme) = (*ladder, *theme);
    let pressed = query.clone();
    let (list, items) = list::list(
        LIST,
        say!(refs),
        rows,
        Some(&forge.refs_scroll),
        forge,
        cx,
        move |forge, index, _, cx| {
            let listed = forge.refs.get(&pressed);
            let picked = listed.and_then(|listed| listed.rows().get(index));
            if let Some(name) = picked.map(|info| info.name.clone()) {
                forge.pick_ref(name, cx);
            }
        },
    );
    let items = items.goes_on(listed.goes_on());
    let paint = cx.processor(
        move |forge: &mut Forge, range: std::ops::Range<usize>, _, cx| {
            let listed = forge.refs.get(&query);
            if let Some(listed) = listed {
                listed.show(range.clone());
            }
            let rows = listed.map_or(&[][..], Paged::rows);
            let comparing = forge.comparing_refs();
            let row = |index: usize| match rows.get(index) {
                Some(info) => {
                    let line = RefLine::of(forge, info, comparing);
                    ref_row(&line, &routes, (&items, index), &ladder, &theme)
                }
                None => {
                    let more = ("forge-refs-more", words::READING_REFS);
                    rest_of(listed, &query, more, cx, (&ladder, &theme))
                }
            };
            range.map(row).collect::<Vec<AnyElement>>()
        },
    );
    let rows = parts::window(
        (LIST, "forge-refs-list-rows"),
        (listed.count(), Holds::Captions),
        &forge.refs_scroll,
        paint,
        forge,
        &ladder,
    );
    parts::long(list, &ladder, cx).child(rows)
}

struct RefLine {
    name: Vec<u8>,
    label: String,
    facts: String,
    is_compared: bool,
    browsing: bool,
    default: bool,
    branch: bool,
}

impl RefLine {
    fn of(forge: &Forge, info: &RefInfo, comparing: bool) -> RefLine {
        let name = info.name.as_slice();
        let facts = std::iter::once(design::short_hex(&info.target))
            .chain(forge.standing(name))
            .collect::<Vec<_>>()
            .join(" · ");
        RefLine {
            name: name.to_vec(),
            label: ref_label(name),
            facts,
            is_compared: !forge.awaits_standing(name, comparing),
            browsing: name == forge.head_name(),
            default: name == forge.default_head(),
            branch: name.starts_with(b"refs/heads/"),
        }
    }

    fn said(&self) -> String {
        let browsing = self.browsing.then(|| say!(browsing).to_owned());
        let comparing = (!self.is_compared).then(|| say!(comparing).to_owned());
        design::heard([
            words::ref_said(&self.label, self.default),
            browsing.unwrap_or_default(),
            self.facts.clone(),
            comparing.unwrap_or_default(),
        ])
    }
}

struct RefRoutes {
    compare: parts::Route<Vec<u8>>,
    only_reads: bool,
    may_compare: bool,
}

fn ref_row(
    line: &RefLine,
    routes: &RefRoutes,
    at: (&design::Items, usize),
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let (named, label) = (words::path_text(&line.name), &line.label);
    let facts = line.facts.clone();
    let facts = match line.is_compared {
        true => facts.into_any_element(),
        false => {
            let standing = to_come::standing(&named, ladder.secondary, theme);
            let beside = div().flex().gap(design::space::SM).child(facts);
            beside.child(standing).into_any_element()
        }
    };
    let mut row = Row::titled(id(format!("forge-ref-row-{named}")), label.clone())
        .lead(parts::lead_icon("git-branch", ladder, theme))
        .caption(parts::caption(facts, ladder, theme))
        .chosen(line.browsing)
        .says(line.said());
    if line.default {
        row = row.tail(design::badge(
            id(format!("forge-ref-default-{named}")),
            say!(default),
            ladder,
            theme.muted,
            theme.surface_raised,
        ));
    } else if line.branch & !routes.only_reads {
        let (compare, from) = (routes.compare.clone(), line.name.clone());
        let start = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            compare(from.clone(), window, app)
        };
        row = row.tail(
            design::button(
                id(format!("forge-compare-{named}")),
                say!(new_change),
                ladder,
                theme,
                start,
            )
            .named(say!(new_change_from_label, label))
            .small()
            .enabled(routes.may_compare),
        );
    }
    parts::option(at, row, ladder, theme).into_any_element()
}

fn settings(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let page = body("forge-settings", ladder)
        .overflow_y_scroll()
        .children(parts::pending(
            forge,
            &forge.settings_scope(),
            cx,
            ladder,
            theme,
        ));
    let reply = parts::stage(
        forge,
        &forge.repo_query(),
        "forge-settings-repo",
        words::READING_REPOSITORY,
        cx,
        (ladder, theme),
    );
    let repo = match reply {
        Ok(Reply::Repo { repo, .. }) => repo,
        Ok(_) => return page.into_any_element(),
        Err(state) => return page.child(state).into_any_element(),
    };
    let owner = forge.may_grant();
    let configures = forge.may_configure();
    let section = |key: &str, label: &str| {
        design::section_head(id(key.to_owned()), label.to_owned(), ladder, theme)
    };
    page.child(section("forge-settings-refs", say!(refs)))
        .child(default_head(
            forge,
            &repo.repo.settings.head,
            configures,
            cx,
            ladder,
            theme,
        ))
        .child(section("forge-settings-access", say!(access)))
        .children(crate::policies::repo_row(forge, ladder, theme))
        .children(crate::policies::settings_row(forge, ladder, theme))
        .child(
            Row::titled(id("forge-writer-owner"), say!(owner))
                .tail(
                    div()
                        .text_type(ladder.secondary)
                        .child(forge.principal_name(&repo.repo.owner)),
                )
                .draw(ladder, theme),
        )
        .children(switches(
            forge,
            &repo.repo.settings,
            configures,
            cx,
            ladder,
            theme,
        ))
        .child(section("forge-settings-writers", say!(can_write)))
        .children(writers(forge, owner, cx, ladder, theme))
        .into_any_element()
}

fn default_head(
    forge: &Forge,
    head: &[u8],
    owner: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let mut row = Row::titled(id(Menu::Head.key()), say!(default_head))
        .caption(parts::caption(
            say!(what_clone_checks_out_and),
            ladder,
            theme,
        ))
        .tail(parts::data(ref_label(head)).text_type(ladder.secondary));
    if owner {
        row = row.chevron();
    }
    let said = format!("{}: {}", say!(default_head), ref_label(head));
    let row = row.draw(ladder, theme).when(owner, |row| {
        row.role(Role::Button)
            .aria_label(said)
            .aria_has_popup(view::accesskit::HasPopup::Menu)
    });
    match (owner, forge.busy(&forge.settings_scope())) {
        (true, false) => design::pressed(row, ladder)
            .focusable()
            .on_click(cx.listener(|forge, event: &ClickEvent, window, cx| {
                forge.open_dropdown(Menu::Head, event, window, cx)
            }))
            .into_any_element(),
        (true, true) => row.aria_disabled(true).into_any_element(),
        (false, _) => row.into_any_element(),
    }
}

fn switches(
    forge: &Forge,
    settings: &forge_contract::Settings,
    owner: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> [AnyElement; 2] {
    let may = owner && !forge.busy(&forge.settings_scope());
    let (force, delete) = (!settings.allow_force, !settings.allow_delete);
    let force = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        forge.configure_with(|settings| settings.allow_force = force, cx)
    });
    let delete = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        forge.configure_with(|settings| settings.allow_delete = delete, cx)
    });
    let flag =
        |key: &str, title: &'static str, said: &'static str, on: bool, flip: parts::Press| {
            Row::titled(id(format!("{key}-row")), title)
                .caption(parts::caption(said, ladder, theme))
                .tail(design::switch(
                    id(key.to_owned()),
                    title,
                    on,
                    may,
                    ladder,
                    theme,
                    flip,
                ))
                .draw(ladder, theme)
                .into_any_element()
        };
    [
        flag(
            "forge-settings-force",
            say!(allow_force_pushes),
            say!(let_writers_rewrite_branchs_history),
            settings.allow_force,
            Box::new(force),
        ),
        flag(
            "forge-settings-delete",
            say!(allow_ref_deletion),
            say!(let_writers_delete_branches_and),
            settings.allow_delete,
            Box::new(delete),
        ),
    ]
}

fn writers(
    forge: &Forge,
    owner: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    match forge.writers_stage() {
        Stage::Ready(list) => writer_rows(forge, &Writer::rows(list), owner, cx, ladder, theme),
        Stage::Loading => vec![
            words::READING_WRITERS
                .drawn(id("forge-settings-writers-loading"), ladder, theme)
                .into_any_element(),
        ],
        Stage::Failed(refusal) => {
            let refused = writers_refused("forge-settings-writers", refusal, cx, (ladder, theme));
            vec![refused.into_any_element()]
        }
    }
}

fn writer_rows(
    forge: &Forge,
    writers: &[Writer],
    owner: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let busy = forge.busy(&forge.settings_scope());
    let mut rows: Vec<AnyElement> = writers
        .iter()
        .map(|writer| {
            let name = forge.writer_name(writer);
            let mut row = Row::titled(id(format!("forge-writer-{name}")), name.clone());
            if owner {
                let who = writer.clone();
                let revoke =
                    cx.listener(move |forge, _: &ClickEvent, _, cx| forge.revoke(who.clone(), cx));
                row = row.tail(
                    design::button(
                        id(format!("forge-revoke-{name}")),
                        say!(revoke),
                        ladder,
                        theme,
                        revoke,
                    )
                    .named(words::revoke(&name))
                    .small()
                    .kind(Kind::Quiet)
                    .enabled(!busy),
                );
            }
            row.draw(ladder, theme).into_any_element()
        })
        .collect();
    if writers.is_empty() {
        rows.push(
            parts::quiet(
                id("forge-writers-none"),
                say!(only_owner_writes_here),
                ladder,
                theme,
            )
            .into_any_element(),
        );
    }
    if owner {
        let grant = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_sheet(Sheet::Grant, cx));
        let row = Row::titled(id("forge-grant"), say!(grant_write_access_ellipsis))
            .caption(parts::caption(
                say!(pick_member_they_can_push),
                ladder,
                theme,
            ))
            .chevron()
            .draw(ladder, theme)
            .role(Role::Button);
        let row = match busy {
            true => row.aria_disabled(true),
            false => design::pressed(row, ladder).focusable().on_click(grant),
        };
        rows.push(row.into_any_element());
    }
    rows
}

pub(super) fn grant_sheet(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let listed = forge
        .writers()
        .into_iter()
        .flat_map(Writer::rows)
        .filter_map(|writer| writer.account())
        .map(forge_contract::Principal::Account);
    let skip: Vec<forge_contract::Principal> = forge
        .repo()
        .map(|(info, _)| info.repo.owner.clone())
        .into_iter()
        .chain(listed)
        .collect();
    let ask = parts::PeopleAsk {
        key: "forge-grant-sheet",
        title: say!(grant_write_access),
        caption: Some(say!(pick_member_they_can_push)),
        skip: &skip,
    };
    parts::people_sheet(ask, Forge::grant_to, forge, cx, ladder, theme)
}
