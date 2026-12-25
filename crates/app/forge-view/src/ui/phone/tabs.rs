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
use view::{Div, Paged, Stateful};

use super::parts::{self, Chip, Row, Tone};
use crate::id;
use crate::list;
use crate::select::Writer;
use crate::state::{Filter, Menu, RepoTab, Sheet};
use crate::tree::{self, Slot};
use crate::ui::branch::Place;
use crate::words::{self, ref_label};
use crate::{Forge, Stage};
use forge_contract::{BlobView, ChangeSummary, Content, Query, RefInfo, Reply, RepoCard};
use markdown::phone as document;

pub(super) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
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
    parts::rest(div().id(id(key.to_owned())), ladder)
        .flex()
        .flex_col()
}

fn no_commits(forge: &Forge, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let address = forge.repo_link(&forge.repo_name());
    design::empty_state(
        id("forge-tree-no-commits"),
        "git-commit-horizontal",
        words::NO_COMMITS_YET,
        format!("Push code to this ref to browse it here: git push {address} main"),
        ladder,
        theme,
    )
    .into_any_element()
}

fn unresolved(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    if forge.head_oid().is_some() {
        return None;
    }
    Some(match forge.resolves() {
        true => no_commits(forge, ladder, theme),
        false => parts::quiet(
            id("forge-ref-resolving"),
            words::RESOLVING_REF,
            ladder,
            theme,
        )
        .into_any_element(),
    })
}

fn readme(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let page = body("forge-readme", ladder).overflow_y_scroll();
    if let Some(state) = unresolved(forge, ladder, theme) {
        return page.child(state).into_any_element();
    }
    let Some(root) = forge.tree_query(Vec::new()) else {
        return page.into_any_element();
    };
    let tree = parts::stage(
        forge,
        &root,
        "forge-readme-tree",
        words::READING_TREE,
        cx,
        (ladder, theme),
    );
    if let Err(state) = tree {
        return page.child(state).into_any_element();
    }
    let Some((name, oid)) = forge.readme() else {
        let ref_ = ref_label(&forge.head_name());
        return page
            .child(design::empty_state(
                id("forge-readme-none"),
                "file-text",
                words::NO_README,
                format!("Add a README.md at the root of {ref_}."),
                ladder,
                theme,
            ))
            .into_any_element();
    };
    page.children(readme_document(forge, &name, &oid, cx, ladder, theme))
        .into_any_element()
}

fn readme_document(
    forge: &Forge,
    name: &[u8],
    oid: &str,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> [AnyElement; 2] {
    let ref_ = ref_label(&forge.head_name());
    let query = Query::Blob {
        repo: forge.repo_name(),
        oid: oid.to_owned(),
        range: None,
    };
    let blob = match parts::stage(
        forge,
        &query,
        "forge-readme-blob",
        words::READING_README,
        cx,
        (ladder, theme),
    ) {
        Ok(Reply::Blob { blob, .. }) => Ok(blob),
        Ok(_) => Err(div().into_any_element()),
        Err(state) => Err(state),
    };
    let right = match &blob {
        Ok(blob) => format!("{ref_} · {}", parts::size_of(blob.size)),
        Err(_) => ref_,
    };
    let bar = parts::file_bar(
        "forge-readme-title",
        crate::words::path_text(name),
        right,
        ladder,
        theme,
    );
    let content = match blob {
        Ok(blob) => readme_body(forge, oid, blob, cx, ladder, theme),
        Err(state) => state,
    };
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
            words::README_NOT_TEXT,
            ladder,
            theme,
        )
        .p_0()
        .into_any_element();
    }
    let blocks = forge.blob_cache.doc(oid, &blob.bytes);
    let links = crate::markdown::links(Vec::new(), cx);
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
        words::FILTER_FILES,
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(words::FILTER_FILES);
    let recent = dir
        .is_empty()
        .then(|| recent(forge, cx, ladder, theme))
        .flatten();
    let page = body("forge-code", ladder)
        .child(bar)
        .child(
            div()
                .p(design::space::BLOCK)
                .pb(design::space::SM)
                .child(design::field(filter, ladder, theme).lead("search")),
        )
        .children(recent);
    if let Some(state) = unresolved(forge, ladder, theme) {
        return page.child(state).into_any_element();
    }
    let Some(tree) = forge.tree_query(dir.clone()) else {
        return page.into_any_element();
    };
    if let Err(state) = parts::stage(
        forge,
        &tree,
        "forge-tree",
        words::READING_TREE,
        cx,
        (ladder, theme),
    ) {
        return page.child(state).into_any_element();
    }
    let rows = forge.tree_rows_at(dir);
    if rows.is_empty() {
        return page
            .child(design::empty_state(
                id("forge-tree-empty"),
                "folder-open",
                words::NOTHING_HERE,
                words::NO_FILE_KEPT,
                ladder,
                theme,
            ))
            .into_any_element();
    }
    page.child(tree_list(forge, rows, cx, ladder, theme))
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
                        .aria_label(format!("Open {name}"))
                        .focusable()
                        .on_click(pick)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_type(ladder.secondary)
                        .child(design::one_line(div().min_w(px(0.)), ladder).child(name.clone())),
                )
                .child(design::icon_button(
                    id(format!("forge-recent-close-{index}")),
                    design::icon("x", design::text::BODY),
                    format!("Forget {name}"),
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
                    .text_size(design::text::CAPTION)
                    .text_color(theme.muted)
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .child("Recent files"),
            )
            .children(rows)
            .into_any_element(),
    )
}

fn press_entry(forge: &mut Forge, row: &tree::Row, cx: &mut Context<Forge>) {
    match &row.slot {
        Slot::Entry { .. } if row.is_dir() => forge.open_folder(Some(row.path.clone()), cx),
        Slot::Entry { oid, .. } => forge.open_file(row.path.clone(), oid.clone(), cx),
        Slot::Loading | Slot::Failed(_) => {}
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
    let opened = rows.clone();
    let (ladder, theme) = (*ladder, *theme);
    let paint = move |index: usize, active: bool, items: &design::Items| {
        tree_row(&rows[index], index, active, items, &ladder, &theme)
    };
    parts::virtual_list(
        ("forge-tree-list", "Files"),
        (count, &forge.tree_scroll),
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
    active: bool,
    items: &design::Items,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let key = id(format!("forge-tree-{}", crate::words::path_text(&row.path)));
    let line = match &row.slot {
        Slot::Loading => {
            return parts::waiting(key, words::READING, ladder, theme).into_any_element();
        }
        Slot::Failed(sentence) => {
            return parts::notice(key, sentence.clone(), Tone::Danger, ladder, theme)
                .into_any_element();
        }
        Slot::Entry { .. } if row.is_dir() => Row::titled(key, format!("{}/", row.name))
            .lead(parts::lead_icon("folder", ladder, theme))
            .chevron()
            .says(design::heard([row.name.clone(), words::FOLDER.to_owned()])),
        Slot::Entry { .. } => {
            Row::data(key, row.name.clone()).lead(parts::lead_icon("file-text", ladder, theme))
        }
    };
    let inset = design::space::BLOCK + design::space::LG * row.depth as f32;
    parts::option((items, index, active), line, ladder, theme)
        .pl(inset)
        .into_any_element()
}

fn commits(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    if let Some(state) = unresolved(forge, ladder, theme) {
        return body("forge-commits", ladder)
            .child(state)
            .into_any_element();
    }
    let ids = ("forge-log", "forge-log-list");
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
            words::NO_COMMITS,
            words::NO_HISTORY,
            ladder,
            theme,
        )
        .into_any_element();
    }
    let pressed = query.clone();
    let (list, items) = list::list(
        list_id,
        "Commits",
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
    let paint = log_rows(query.clone(), list_id, items, forge, cx, ladder, theme);
    let rows = parts::window(
        (list_id, element_id),
        count,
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
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static {
    let (at, _) = list::cursor(forge, list_id);
    let walked = list::walked(forge, list_id);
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
                        let at = (&items, index, walked & (index == at));
                        parts::option(at, row, &ladder, &theme).into_any_element()
                    }
                    None => parts::reading_on(&more, words::READING_HISTORY, &ladder, &theme),
                })
                .collect()
        },
    )
}

const FILTERS: [Filter; 6] = [
    Filter::Open,
    Filter::Merged,
    Filter::Closed,
    Filter::Judgment,
    Filter::Authored,
    Filter::Involves,
];

fn changes(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let search = Input::new(
        id("forge-changes-search"),
        &forge.change_search,
        words::SEARCH_TITLES,
    )
    .virtual_keyboard(VirtualKeyboard::Search)
    .placeholder(words::SEARCH_TITLES);
    let start =
        cx.listener(|forge, _: &ClickEvent, window, cx| forge.start_change(Vec::new(), window, cx));
    let new_change = parts::small_button(
        id("forge-new-change"),
        words::NEW_CHANGE,
        "git-pull-request",
        ladder,
        theme,
        start,
    )
    .enabled(forge.me_principal().is_some());
    let page = body("forge-changes", ladder)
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
                .child(new_change),
        )
        .children(parts::pending(
            forge,
            &forge.changes_scope(),
            cx,
            ladder,
            theme,
        ));
    let repo = forge.repo_name();
    let Some(query) = forge.changes_query(&repo) else {
        return page
            .child(design::empty_state(
                id("forge-changes-no-account"),
                "user-round",
                words::NO_ACCOUNT,
                words::CREATE_AN_ACCOUNT,
                ladder,
                theme,
            ))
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
        return page.child(state).into_any_element();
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
        return page
            .child(no_changes(forge.filter, ladder, theme))
            .into_any_element();
    }
    let more = goes_on.then(|| {
        let press = cx.listener(move |forge, _: &ClickEvent, _, _| forge.read_on(&query));
        parts::more(
            "forge-changes-more",
            words::MORE_CHANGES,
            ladder,
            theme,
            press,
        )
    });
    page.child(change_list(&shown, asked, more, forge, cx, (ladder, theme)))
        .into_any_element()
}

fn filter_chips(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let open = forge.open_changes().map(|count| count as usize);
    let chips = FILTERS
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
    let named = ("forge-filters", words::FILTER_CHANGES);
    parts::chips(named, chips, chosen, ladder, theme, pick)
}

fn no_changes(filter: Filter, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let (title, said) = match filter {
        Filter::Judgment => (words::NOTHING_WAITS, words::NOTHING_ASKED),
        _ => (words::NO_CHANGES_HERE, words::COMPARE_TO_OPEN),
    };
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
        "forge-change-list",
        "Changes",
        rows,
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
            label: "Branches",
            count: count(|card| card.branches),
        },
        Chip {
            id: id("forge-refs-tags"),
            label: "Tags",
            count: count(|card| card.tags),
        },
    ];
    let pick = cx.processor(|forge, index: usize, _, cx| {
        forge.list_refs(index == 1, cx);
    });
    let page = body("forge-refs", ladder)
        .child(parts::chips(
            ("forge-refs-kind", words::BRANCHES_OR_TAGS),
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
        }));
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
        Err(state) => return page.child(state).into_any_element(),
    };
    if listed.count() == 0 {
        let (title, said) = match forge.refs_tags {
            true => (words::NO_TAGS, words::PUSH_A_TAG),
            false => (words::NO_REFS, words::UNBORN),
        };
        return page
            .child(design::empty_state(
                id("forge-refs-empty"),
                "git-branch",
                title,
                said,
                ladder,
                theme,
            ))
            .into_any_element();
    }
    page.when(!forge.refs_tags && forge.comparing_refs(), |page| {
        page.child(parts::waiting(
            id("forge-refs-comparing"),
            words::COMPARING_BRANCHES,
            ladder,
            theme,
        ))
    })
    .child(ref_list(forge, listed, query, cx, ladder, theme))
    .into_any_element()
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
        may_compare: forge.writes_repo(),
    };
    let at = list::cursor(forge, LIST).0.min(rows.saturating_sub(1));
    let walked = list::walked(forge, LIST);
    let (ladder, theme) = (*ladder, *theme);
    let pressed = query.clone();
    let (list, items) = list::list(
        LIST,
        "Refs",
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
    let paint = cx.processor(
        move |forge: &mut Forge, range: std::ops::Range<usize>, _, _| {
            let listed = forge.refs.get(&query);
            if let Some(listed) = listed {
                listed.show(range.clone());
            }
            let rows = listed.map_or(&[][..], Paged::rows);
            let row = |index: usize| match rows.get(index) {
                Some(info) => {
                    let line = RefLine::of(forge, info);
                    let active = walked && index == at;
                    ref_row(&line, &routes, (&items, index, active), &ladder, &theme)
                }
                None => parts::reading_on("forge-refs-more", words::READING_REFS, &ladder, &theme),
            };
            range.map(row).collect::<Vec<AnyElement>>()
        },
    );
    let rows = parts::window(
        (LIST, "forge-refs-list-rows"),
        listed.count(),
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
    browsing: bool,
    default: bool,
    branch: bool,
}

impl RefLine {
    fn of(forge: &Forge, info: &RefInfo) -> RefLine {
        let name = info.name.as_slice();
        let facts = std::iter::once(design::short_hex(&info.target))
            .chain(forge.standing(name))
            .collect::<Vec<_>>()
            .join(" · ");
        RefLine {
            name: name.to_vec(),
            label: ref_label(name),
            facts,
            browsing: name == forge.head_name(),
            default: name == forge.default_head(),
            branch: name.starts_with(b"refs/heads/"),
        }
    }

    fn said(&self) -> String {
        let browsing = self.browsing.then(|| words::BROWSING.to_owned());
        design::heard([
            words::ref_said(&self.label, self.default),
            browsing.unwrap_or_default(),
            self.facts.clone(),
        ])
    }
}

struct RefRoutes {
    compare: parts::Route<Vec<u8>>,
    may_compare: bool,
}

fn ref_row(
    line: &RefLine,
    routes: &RefRoutes,
    (items, index, active): (&design::Items, usize, bool),
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let label = &line.label;
    let mut row = Row::titled(id(format!("forge-ref-row-{label}")), label.clone())
        .lead(parts::lead_icon("git-branch", ladder, theme))
        .caption(parts::caption(line.facts.clone(), ladder, theme))
        .chosen(line.browsing)
        .says(line.said());
    if line.default {
        row = row.tail(design::badge(
            id(format!("forge-ref-default-{label}")),
            "Default",
            ladder,
            theme.muted,
            theme.surface_raised,
        ));
    } else if line.branch {
        let (compare, from) = (routes.compare.clone(), line.name.clone());
        let start = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            compare(from.clone(), window, app)
        };
        row = row.tail(
            design::button(
                id(format!("forge-compare-{label}")),
                "Compare",
                ladder,
                theme,
                start,
            )
            .named(format!("Compare {label}"))
            .small()
            .enabled(routes.may_compare),
        );
    }
    parts::option((items, index, active), row, ladder, theme).into_any_element()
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
    page.child(section("forge-settings-refs", "Refs"))
        .child(default_head(
            forge,
            &repo.repo.settings.head,
            configures,
            cx,
            ladder,
            theme,
        ))
        .child(section("forge-settings-access", "Access"))
        .children(crate::policies::repo_row(forge, ladder, theme))
        .children(crate::policies::settings_row(forge, ladder, theme))
        .child(
            Row::titled(id("forge-writer-owner"), "Owner")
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
        .child(section("forge-settings-writers", words::CAN_WRITE))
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
    let mut row = Row::titled(id(Menu::Head.key()), words::DEFAULT_HEAD)
        .caption(parts::caption(words::DEFAULT_HEAD_RULE, ladder, theme))
        .tail(parts::data(ref_label(head)).text_type(ladder.secondary));
    if owner {
        row = row.chevron();
    }
    let said = format!("{}: {}", words::DEFAULT_HEAD, ref_label(head));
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
            words::ALLOW_FORCE_PUSHES,
            words::ALLOW_FORCE_PUSHES_RULE,
            settings.allow_force,
            Box::new(force),
        ),
        flag(
            "forge-settings-delete",
            words::ALLOW_REF_DELETION,
            words::ALLOW_REF_DELETION_RULE,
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
            parts::waiting(
                id("forge-settings-writers-loading"),
                words::READING_WRITERS,
                ladder,
                theme,
            )
            .into_any_element(),
        ],
        Stage::Failed(refusal) => {
            let retry = cx.listener(|forge, _: &ClickEvent, _, cx| forge.retry_writers(cx));
            vec![
                design::refused(
                    "forge-settings-writers",
                    design::sentence(refusal),
                    ladder,
                    theme,
                    retry,
                )
                .into_any_element(),
            ]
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
                        "Revoke",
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
                words::ONLY_THE_OWNER,
                ladder,
                theme,
            )
            .into_any_element(),
        );
    }
    if owner {
        let grant = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_sheet(Sheet::Grant, cx));
        let row = Row::titled(id("forge-grant"), "Grant write access…")
            .caption(parts::caption(words::PICK_A_WRITER, ladder, theme))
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
        title: words::GRANT_WRITE_ACCESS,
        caption: Some(words::PICK_A_WRITER),
        skip: &skip,
    };
    parts::people_sheet(ask, Forge::grant_to, forge, cx, ladder, theme)
}
