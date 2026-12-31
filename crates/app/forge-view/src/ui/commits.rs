//! Commits: a virtualized log of the picked ref, read a page at a time as
//! it is scrolled, and one commit's own diff against its first parent. What a
//! commit says past its first line scrolls in a room of its own, so its files
//! and their lines stand however long it is.
use view::prelude::*;
use view::{Div, Stateful};

use crate::Forge;
use crate::queries::SCREEN;
use crate::select::{body_of, summary_of};
use crate::turned::Turned;
use crate::ui::branch::{self, Place};
use crate::ui::components::{
    badge, button, copied, empty_state, heading, id, quiet, rest_of, short_hex, way_to,
};
use crate::ui::to_come::Reading;
use crate::ui::{diff, fact, landed};
use crate::words;
use forge_contract::{CommitInfo, Query};
use view::design::Ladder;

pub(crate) fn query(
    forge: &Forge,
    from: forge_contract::Revision,
    exclude: Option<forge_contract::Revision>,
) -> Query {
    Query::Log {
        repo: forge.repo_name(),
        from,
        exclude,
        page: SCREEN,
    }
}

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(oid) = forge.nav().commit.clone() {
        return detail(forge, &oid, cx, theme, ladder);
    }
    if forge.tree_query(Vec::new()).is_none() {
        return crate::ui::code::unresolved(forge, (LOG, READING), cx, theme, ladder);
    }
    log(forge, &forge.log_query(), LOG, cx, theme, ladder)
}

pub(crate) fn log(
    forge: &Forge,
    query: &Query,
    element_id: &str,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let ladder = *ladder;
    let log = match landed(
        forge,
        |forge| &forge.logs,
        query,
        (element_id, READING),
        cx,
        theme,
        &ladder,
    ) {
        Ok(log) => log,
        Err(state) => return state,
    };
    let (held, count) = (log.rows().len(), log.count());
    if held == 0 {
        return empty_state(
            id(format!("{element_id}-empty")),
            "git-commit-horizontal",
            say!(no_commits),
            say!(this_ref_carries_no_history),
            &ladder,
            theme,
        )
        .into_any_element();
    }
    let theme = *theme;
    let handle = forge.log_scroll.clone();
    let list_id: &'static str = match element_id {
        "forge-change-log" => "forge-change-log-list",
        _ => "forge-log-list",
    };
    let (at, _) = crate::ui::components::cursor(forge, list_id);
    let at = at.min(held - 1);
    let walked = crate::ui::components::walked(forge, list_id);
    let (pressed, shown) = (query.clone(), query.clone());
    let (list, items) = crate::ui::components::list(
        list_id,
        say!(commits),
        held,
        Some(&handle),
        forge,
        cx,
        move |forge, index, _, cx| {
            let log = forge.logs.get(&pressed);
            let commit = log.and_then(|log| log.rows().get(index));
            let oid = commit.map(|commit| commit.oid.clone());
            forge.open_commit(oid, cx);
            forge.turns(Turned::Into, cx);
        },
    );
    let items = items.goes_on(count > held);
    let more = format!("{element_id}-more");
    let rows = crate::ui::components::window(
        element_id,
        count,
        None,
        Some(&handle),
        cx.processor(
            move |forge: &mut Forge, range: std::ops::Range<usize>, _, cx| -> Vec<AnyElement> {
                let Some(log) = forge.logs.get(&shown) else {
                    return Vec::new();
                };
                log.show(range.clone());
                let opening = &forge.opening;
                range
                    .map(|index| match log.rows().get(index) {
                        Some(commit) => {
                            let turn = opening.turn(&shown, index, cx);
                            let place = Place::of(index, count, turn);
                            let row = row(commit, place, &theme, &ladder)
                                .leads_to(forge.commit_link(&commit.oid))
                                .active((index == at).then_some(0))
                                .walked(walked)
                                .made_by(&items, index);
                            row.into_any_element()
                        }
                        None => {
                            let more = (more.as_str(), READING);
                            rest_of(Some(log), &shown, more, cx, (&ladder, &theme))
                        }
                    })
                    .collect()
            },
        ),
    );
    list.child(rows).into_any_element()
}

const LOG: &str = "forge-log";
const READING: Reading = words::READING_HISTORY;

pub(crate) fn reading_on(key: &str, reads: Reading, theme: &Theme) -> AnyElement {
    div()
        .id(id(key.to_owned()))
        .w_full()
        .flex()
        .items_center()
        .min_h(design::size::CONTROL)
        .px(design::space::SM)
        .child(design::reading("reading", reads.said, theme))
        .into_any_element()
}

fn row(
    commit: &CommitInfo,
    place: Place,
    theme: &Theme,
    ladder: &Ladder,
) -> crate::ui::components::Row {
    let oid = commit.oid.clone();
    let words = div()
        .id("words")
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .when_some(place.words_arrive(), Stateful::motion)
        .child(
            div()
                .w(OID_W)
                .whitespace_nowrap()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(short_hex(&oid)),
        )
        .child(div().flex_1().truncate().child(summary_of(commit)))
        .child(quiet(
            String::from_utf8_lossy(&commit.author.name).into_owned(),
            theme,
        ))
        .child(quiet(authored(commit), theme));
    let merge = (commit.parents.len() > 1).then(|| {
        badge(
            id(format!("forge-commit-merge-{oid}")),
            say!(parents_parents, parents = commit.parents.len()),
            ladder,
            theme.accent_foreground,
            theme.accent_soft,
        )
    });
    crate::ui::components::row(format!("forge-commit-{oid}"), theme)
        .said(commit_said(commit))
        .cell(branch::stretch_with_its_dot(place, view::Rems(0.), theme))
        .cell(words.children(merge))
}

pub(crate) fn commit_said(commit: &CommitInfo) -> String {
    let parents = commit.parents.len();
    let merges = (parents > 1).then(|| say!(parents_parents, parents));
    design::heard([
        summary_of(commit),
        String::from_utf8_lossy(&commit.author.name).into_owned(),
        authored(commit),
        short_hex(&commit.oid),
        merges.unwrap_or_default(),
    ])
}

pub(crate) fn hashes<'a>(
    commit: &CommitInfo,
    ladder: &'a Ladder,
    theme: &'a Theme,
) -> [design::ValueToCopy<'a>; 2] {
    let hash = |key: &str, what: &str, oid: &str| {
        let value = design::value_to_copy(key.to_owned(), what.to_owned(), oid, ladder, theme);
        value.mono()
    };
    [
        hash("forge-commit-copy", say!(commit_in_text), &commit.oid),
        hash("forge-commit-tree-copy", say!(tree_in_text), &commit.tree),
    ]
}

pub(crate) fn parents(
    forge: &Forge,
    commit: &CommitInfo,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let line = div().flex().flex_wrap().gap(design::space::SM);
    if commit.parents.is_empty() {
        return line.child(say!(root_commit));
    }
    let each = commit.parents.iter().map(|parent| {
        let (key, oid) = (id(format!("forge-commit-parent-{parent}")), parent.clone());
        let open = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            forge.open_commit(Some(oid.clone()), cx);
            forge.turns(Turned::Into, cx);
        });
        way_to(key, short_hex(parent), ladder, theme, open)
            .when_some(forge.commit_link(parent), |way, address| {
                way.resource(address)
            })
            .font_family(design::fonts::FAMILY_MONO)
            .aria_label(words::open_commit(&short_hex(parent)))
    });
    line.children(each)
}

fn facts(
    forge: &Forge,
    commit: &CommitInfo,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let parents = parents(forge, commit, cx, ladder, theme);
    let [made, tree] = hashes(commit, ladder, theme).map(|value| copied(value, forge, cx));
    let author = format!(
        "{} <{}> · {}",
        String::from_utf8_lossy(&commit.author.name),
        String::from_utf8_lossy(&commit.author.email),
        authored(commit)
    );
    div()
        .id(id("forge-commit-facts"))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::MD)
        .py(design::space::SM)
        .child(design::fact(say!(commit), made, ladder, theme))
        .child(design::fact(say!(tree), tree, ladder, theme))
        .child(design::fact(say!(parents), parents, ladder, theme))
        .child(fact(say!(author), author, theme))
}

const MESSAGE_SHARE: f32 = 0.2;

fn message(commit: &CommitInfo, cx: &App, theme: &Theme) -> Option<Stateful<Div>> {
    let said = quiet(body_of(commit)?, theme);
    let room = div()
        .id(id("forge-commit-message"))
        .role(Role::Group)
        .aria_label(say!(commit_message))
        .flex_none()
        .max_h(cx.measure(|size| size.height * MESSAGE_SHARE))
        .overflow_y_scroll()
        .px(design::space::MD)
        .pb(design::space::SM);
    Some(room.child(said))
}

fn authored(commit: &CommitInfo) -> String {
    design::date(
        u64::try_from(commit.author.time)
            .unwrap_or(0)
            .saturating_mul(1000),
    )
}

const OID_W: view::Rems = design::widths::LABEL;

pub(crate) fn detail(
    forge: &Forge,
    oid: &str,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let close = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.open_commit(None, cx);
        forge.turns(Turned::Back, cx);
    });
    let all = cx.listener(|forge, _: &ClickEvent, _, cx| forge.single_file(None, cx));
    let commit = forge.commit(oid);
    let mut column = div()
        .id(id("forge-commit-detail"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(
            div()
                .id(id("forge-commit-header"))
                .flex()
                .items_center()
                .gap(design::space::SM)
                .px(design::space::MD)
                .py(design::space::SM)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    heading(
                        id("forge-commit-title"),
                        commit.as_ref().map_or_else(|| short_hex(oid), summary_of),
                        2,
                        theme,
                    )
                    .min_w_0(),
                )
                .child(div().flex_1())
                .when(forge.nav().diff_path.is_some(), |header| {
                    header.child(
                        button(
                            id("forge-commit-files-all"),
                            say!(all_files),
                            ladder,
                            theme,
                            all,
                        )
                        .kind(design::Kind::Quiet),
                    )
                })
                .child(button(
                    id("forge-commit-close"),
                    say!(back),
                    ladder,
                    theme,
                    close,
                )),
        );
    if let Some(commit) = &commit {
        column = column
            .child(facts(forge, commit, cx, ladder, theme))
            .children(message(commit, cx, theme));
    }
    let diff = match forge.commit_diff_query(oid) {
        Some(query) => diff::render(forge, &query, "forge-commit-diff", false, cx, theme, ladder),
        None => {
            let own = forge.commit_query(oid);
            landed(
                forge,
                |forge| &forge.logs,
                &own,
                ("forge-commit-diff", words::READING_DIFF),
                cx,
                theme,
                ladder,
            )
            .err()
            .unwrap_or_else(|| div().into_any_element())
        }
    };
    column.child(diff).into_any_element()
}
