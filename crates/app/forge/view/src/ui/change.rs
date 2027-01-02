//! One Change: its header, the three tabs a reviewer lives in, and its
//! details beside them. Conversation is chat's hidden channel; Files is
//! the reviewer's home.
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, FontWeight, Point, Stateful, UntilRead};

use crate::Forge;
use crate::select::{Stage, counted, path_of, revision_name};
use crate::state::{ChangeTab, Scope, change_key, is_narrow, verdict_label};
use crate::turned::Turned;
use crate::ui::changes::state_chip;
use crate::ui::components::{
    Count, badge, button, copied, heading, id, path_text, quiet, short_hex, uncompared, window,
};
use crate::ui::{
    PAGE_X, TAB_BAR_H, beside, branch, commits, counts, diff, dock, pending, staged, under,
};
use crate::words;
use forge_contract::{Change, ChangeState, FileDiff, Query, Reply, Verdict};
use view::design::Ladder;

const FILE_LIST_W: Pixels = px(240.);
const FINISH_W: Pixels = px(380.);

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(query) = forge.change_query() else {
        return div().into_any_element();
    };
    let reply = match staged(
        forge,
        &query,
        "forge-change",
        words::READING_CHANGE,
        cx,
        theme,
        ladder,
    ) {
        Ok(reply) => reply,
        Err(state) => return state,
    };
    let Reply::Change { change, .. } = reply else {
        return div().into_any_element();
    };
    let scope = Scope::Change(change_key(&forge.repo_name(), change.n));
    let mut column = div()
        .id(id("forge-change-detail"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(header(forge, cx, theme, ladder))
        .child(branch::branch_beside_its_target(
            forge, change, cx, ladder, theme,
        ))
        .child(tabs(forge, cx, theme, ladder))
        .children(pending(forge, &scope, cx, theme, ladder));
    if let Some(form) = forge.change_form() {
        column = column.child(crate::ui::changes::form(form, forge, cx, theme, ladder));
    }
    column
        .child(tab(forge, cx, theme, ladder))
        .into_any_element()
}

fn tab(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = beside(div().id(id("forge-change-body")));
    let (which, is_read) = (forge.tab_that_stands(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        body_beside_details(forge, cx, &theme, &ladder)
    })
}

fn body_beside_details(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let tab = forge.nav().change_tab;
    let body: AnyElement = match tab {
        ChangeTab::Conversation => crate::ui::conversation::render(forge, cx, theme, ladder),
        ChangeTab::Commits => match (forge.nav().commit.clone(), forge.shown_log()) {
            (Some(oid), _) => commits::detail(forge, &oid, cx, theme, ladder),
            (None, Some(log)) => commits::log(forge, &log, "forge-change-log", cx, theme, ladder),
            (None, None) => {
                uncompared(forge, cx, (ladder, theme)).unwrap_or_else(|| div().into_any_element())
            }
        },
        ChangeTab::Files => files(forge, cx, theme, ladder),
    };
    let is_narrow = is_narrow(cx);
    let is_details_alone = is_narrow && forge.layout.dock_open;
    let is_beside_details = !is_narrow && tab != ChangeTab::Files;
    let body = under(div())
        .min_w(px(0.))
        .when(is_details_alone, |body| body.hidden())
        .child(body);
    let row = beside(div()).child(body);
    if is_details_alone {
        return row.child(
            div()
                .id(id("forge-details-over"))
                .size_full()
                .flex()
                .child(dock::sidebar(forge, cx, theme, ladder).w_full().h_full()),
        );
    }
    match is_beside_details {
        true => row.child(dock::sidebar(forge, cx, theme, ladder)),
        false => row,
    }
}

fn header(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some((change, _, _, _)) = forge.change() else {
        return div().into_any_element();
    };
    let back = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.open_change(None, cx);
        forge.turns(Turned::Back, cx);
    });
    let author = forge.principal_name(&change.author);
    let branch = words::ref_label(&revision_name(&change.from));
    let branch = design::value_to_copy(
        "forge-change-from",
        say!(branch_in_text),
        branch,
        ladder,
        theme,
    );
    let into = format!("→ {}", words::ref_label(&change.into));
    let onto = match forge.own_head() {
        Some(head) => say!(into_at_head, into = into, head = short_hex(head)),
        None => into,
    };
    let meta = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .child(words::wants(&author, change.state))
        .child(copied(branch, forge, cx))
        .child(onto);
    let mut column = div()
        .id(id("forge-change-header"))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .px(PAGE_X)
        .pt(design::space::LG)
        .pb(design::space::MD)
        .child(
            design::back_to(
                id("forge-change-back"),
                say!(forge_changes, forge = forge.repo_name()),
                ladder,
                theme,
                back,
            )
            .self_start(),
        )
        .child(title_line(forge, change, cx, theme, ladder))
        .child(
            meta.text_type(design::text::SECONDARY)
                .text_color(theme.muted),
        );
    if closing(forge, change) {
        column = column.child(
            div()
                .id(id("forge-close-warning"))
                .text_type(design::text::SECONDARY)
                .text_color(theme.danger)
                .child(say!(closing_is_final_closed_change)),
        );
    }
    column
        .children(merge_said(forge, change, theme))
        .into_any_element()
}

fn merge_said(forge: &Forge, change: &Change, theme: &Theme) -> Option<AnyElement> {
    let refusal = |said: String| {
        div()
            .id(id("forge-merge-refusal"))
            .text_type(design::text::SECONDARY)
            .child(said)
    };
    if change.state != ChangeState::Open {
        let said = refusal(forge.merge_said()?).text_color(theme.muted);
        return Some(said.into_any_element());
    }
    let strip = |said: String| {
        refusal(said)
            .mt(design::space::SM)
            .px(design::space::LG)
            .py(design::space::MD)
            .bg(theme.warning_soft)
            .text_color(theme.warning)
    };
    if forge.merge_standing().is_none() {
        let said = words::COMPARING_ENDPOINTS.said;
        let asking = design::spinner_after(strip(said.to_string()), theme);
        return Some(asking.into_any_element());
    }
    let by_others = || Some(refusal(forge.merges_by_others()?.to_owned()).text_color(theme.muted));
    let said = forge.merge_said().map(strip).or_else(by_others);
    said.map(IntoElement::into_any_element)
}

fn closing(forge: &Forge, change: &Change) -> bool {
    forge.closing == Some(crate::state::change_key(&forge.repo_name(), change.n))
}

pub(super) fn close_for_good(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let cancel = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.closing = None;
        cx.notify();
        window.focus(id("forge-close-change"));
    });
    let says = design::Says {
        slide: say!(slide_to_close),
        done: say!(closing),
        glyph: "x",
    };
    let track = design::slide_to(
        "forge-close-confirm",
        says,
        (forge.slid, forge.closes()),
        ladder,
        theme,
        cx,
        |forge| &mut forge.slid,
        |forge, _, cx| forge.close_change(cx),
    );
    let cancel = button(
        id("forge-close-cancel"),
        say!(cancel),
        ladder,
        theme,
        cancel,
    )
    .kind(design::Kind::Quiet);
    design::slide_verbs(track, cancel, ladder)
}

fn title_line(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let edit = cx.listener(|forge, _: &ClickEvent, window, cx| forge.start_edit(window, cx));
    let close = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.ask_to_close(cx);
        window.focus(id("forge-close-cancel"));
    });
    let merge = cx.listener(|forge, _: &ClickEvent, _, cx| forge.merge(cx));
    let open = change.state == ChangeState::Open;
    let edits = forge.may_edit_change();
    let closing = closing(forge, change);
    let mergeable = forge.merge_op().is_some();
    let mut top = div()
        .id(id("forge-change-head"))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(heading(id("forge-change-heading"), change.title.clone(), 1, theme).min_w_0())
        .child(
            div()
                .text_type(design::text::TITLE)
                .text_color(theme.muted)
                .child(format!("#{}", change.n)),
        )
        .child(state_chip(change.state, change.n, theme, ladder))
        .child(div().flex_1());
    if open & !forge.only_reads() {
        top = top
            .child(
                design::header_action(
                    id("forge-edit-change"),
                    "pencil",
                    say!(edit),
                    ladder,
                    theme,
                    edit,
                )
                .enabled(edits),
            )
            .child(match closing {
                true => close_for_good(forge, cx, theme, ladder).into_any_element(),
                false => design::header_action(
                    id("forge-close-change"),
                    "git-pull-request-closed",
                    say!(close),
                    ladder,
                    theme,
                    close,
                )
                .keep_label()
                .danger(true)
                .enabled(forge.may_close_change())
                .into_any_element(),
            })
            .child(
                button(id("forge-merge"), say!(merge), ladder, theme, merge)
                    .kind(design::Kind::Primary)
                    .enabled(mergeable),
            );
    }
    top
}

fn tabs(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let active = forge
        .on_page
        .change_tab_cursor
        .unwrap_or(forge.nav().change_tab);
    let at = |tab| {
        ChangeTab::ALL
            .iter()
            .position(|it| *it == tab)
            .unwrap_or_default()
    };
    let bar = design::composite(id("forge-change-tabs"), Role::TabList, say!(change))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at(active), ChangeTab::ALL.len())
        .on_move(cx.processor(|forge, index: usize, _, cx| {
            forge.on_page.change_tab_cursor = Some(ChangeTab::ALL[index]);
            cx.notify();
        }))
        .on_press(cx.listener(|forge, press: &design::Press, _, cx| {
            forge.open_change_tab(ChangeTab::ALL[press.index], cx)
        }));
    let items = bar.items();
    let mut bar = bar
        .build()
        .h(TAB_BAR_H)
        .flex()
        .items_center()
        .gap(design::space::XL)
        .px(PAGE_X)
        .border_b_1()
        .border_color(theme.border);
    for (index, tab) in ChangeTab::ALL.into_iter().enumerate() {
        bar = bar.child(items.placed(
            index,
            crate::ui::components::tab(
                id(format!("forge-change-tab-{}", tab.slug())),
                tab.label(),
                Some(Count::from(forge.change_tab_count(tab))),
                forge.nav().change_tab == tab,
                active == tab,
                theme,
                ladder,
                items.click(index),
            ),
            Role::Tab,
        ));
    }
    bar
}

fn files(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some(query) = forge.diff_query() else {
        let comparing = || {
            let key = id("forge-files-comparing");
            words::COMPARING_ENDPOINTS
                .drawn(key, ladder, theme)
                .into_any_element()
        };
        return uncompared(forge, cx, (ladder, theme)).unwrap_or_else(comparing);
    };
    let columns = div()
        .id(id("forge-files"))
        .flex()
        .flex_1()
        .min_h(px(0.))
        .child(file_tree(forge, &query, cx, theme, ladder));
    let pane = div()
        .id(id("forge-files-pane"))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .min_h(px(0.))
        .children((forge.offers_review()).then(|| review_bar(forge, cx, theme, ladder)))
        .child(diff::render(
            forge,
            &query,
            diff::OF_CHANGE,
            true,
            cx,
            theme,
            ladder,
        ));
    columns.child(pane).into_any_element()
}

pub(crate) const FILE_LIST_ID: &str = "forge-file-tree-list";
const FILE_ROW_H: f32 = 30.;
const RING: Pixels = px(2.);

fn file_tree(
    forge: &Forge,
    query: &Query,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let ladder = *ladder;
    let column = div()
        .id(id("forge-file-tree"))
        .w(FILE_LIST_W)
        .flex_none()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .border_r_1()
        .border_color(theme.border);
    let Some(shared) = forge.shared(query) else {
        let is_reading = matches!(forge.stage(query), Stage::Loading);
        return column
            .children(is_reading.then(|| {
                let files = design::coming(
                    id("forge-files-loading"),
                    words::READING_DIFF.said,
                    &ladder,
                    theme,
                );
                files
                    .names(design::Lead::Icon, design::placeholder::PAGE)
                    .build()
            }))
            .into_any_element();
    };
    let Reply::Diff {
        page, total_files, ..
    } = &*shared
    else {
        return column.into_any_element();
    };
    let is_whole = page.next.is_none();
    let (added, deleted) = crate::select::totals(&page.items);
    let all = cx.listener(|forge, _: &ClickEvent, _, cx| forge.single_file(None, cx));
    let header = div()
        .id(id("forge-file-tree-header"))
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .h(px(36.))
        .child(
            div()
                .child(words::files(counted(page, *total_files), page.items.len()))
                .id(id("forge-files-title"))
                .min_w(px(0.))
                .truncate()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted),
        )
        .when(is_whole, |header| {
            let changed = (added, deleted);
            header
                .child(counts::delta(
                    "forge-files",
                    changed,
                    ladder.secondary,
                    Some(0),
                    theme,
                ))
                .child(counts::share("forge-files-share", changed, theme))
        })
        .when(forge.nav().diff_path.is_some(), |header| {
            header.child(
                div().id(id("forge-files-all-box")).flex_none().child(
                    button(id("forge-files-all"), say!(all_files), &ladder, theme, all)
                        .kind(design::Kind::Quiet),
                ),
            )
        });
    let count = page.items.len();
    let (at, cell) = crate::ui::components::cursor(forge, FILE_LIST_ID);
    let marks = Rc::new(FileMarks {
        viewed: viewed_paths(forge),
        comments: file_comments(forge),
        selected: forge.nav().diff_path.clone(),
        scrolled: forge.counting.drawn(cx),
        active: (at.min(count.saturating_sub(1)), cell),
        walked: crate::ui::components::walked(forge, FILE_LIST_ID),
    });
    let pressed = shared.clone();
    let (list, items) = crate::ui::components::grid(
        FILE_LIST_ID,
        say!(files),
        count,
        2,
        Some(&forge.files_scroll),
        forge,
        cx,
        move |forge, index, cell, _, cx| {
            let Some(path) = diff::file_at(&pressed, index).and_then(path_of) else {
                return;
            };
            match cell {
                0 => forge.single_file(Some(path), cx),
                _ => forge.toggle_viewed(&path, cx),
            }
        },
    );
    let list = list
        .flex_none()
        .flex_shrink_1()
        .h(px(count as f32 * FILE_ROW_H));
    let theme = *theme;
    let rows = window(
        "forge-file-tree-rows",
        count,
        None,
        Some(&forge.files_scroll),
        move |range, _, _| {
            if range.start > 0 {
                marks.scrolled.set(true);
            }
            let row = |index| match diff::file_at(&shared, index) {
                Some(file) => file_row(file, index, &marks, &items, &theme, &ladder),
                None => div().into_any_element(),
            };
            range.map(row).collect()
        },
    );
    column
        .child(header)
        .child(list.child(rows))
        .child(
            div()
                .flex_none()
                .px(design::space::BLOCK)
                .py(design::space::LG)
                .child(quiet(say!(tick_file_once_you_have), &theme)),
        )
        .into_any_element()
}

struct FileMarks {
    viewed: BTreeSet<String>,
    comments: BTreeMap<Vec<u8>, usize>,
    selected: Option<Vec<u8>>,
    scrolled: Rc<Cell<bool>>,
    active: (usize, usize),
    walked: bool,
}

fn viewed_paths(forge: &Forge) -> BTreeSet<String> {
    let Some(prefix) = forge.file_key(b"") else {
        return BTreeSet::new();
    };
    forge
        .viewed
        .range(prefix.clone()..)
        .take_while(|key| key.starts_with(&prefix))
        .map(|key| key[prefix.len()..].to_owned())
        .collect()
}

fn file_row(
    file: &FileDiff,
    index: usize,
    marks: &FileMarks,
    items: &design::Items,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(path) = path_of(file) else {
        return div().h(px(FILE_ROW_H)).into_any_element();
    };
    let label = path_text(&path);
    let viewed = marks.viewed.contains(&label);
    let comments = marks.comments.get(&path).copied().unwrap_or(0);
    let selected = marks.selected.as_deref() == Some(path.as_slice());
    let active = (index == marks.active.0).then_some(marks.active.1);
    let walked = marks.walked;
    let theme = *theme;
    let check = div()
        .id(id(format!("forge-viewed-{label}")))
        .flex_none()
        .m(-RING)
        .border(RING)
        .border_color(match walked && active == Some(1) {
            true => theme.accent,
            false => view::Hsla::transparent_black(),
        })
        .aria_label(say!(viewed_label, label))
        .aria_toggled(viewed.into())
        .block_mouse_except_scroll()
        .child(design::tick(viewed, &theme));
    let mut press = div()
        .id(id(format!("forge-file-{label}-open")))
        .flex_1()
        .min_w(px(0.))
        .self_stretch()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .when(selected, |press| {
            press.aria_current(view::accesskit::AriaCurrent::True)
        })
        .aria_label(design::heard([
            words::file_said(file),
            match comments {
                0 => String::new(),
                comments => words::comments(comments as u64),
            },
        ]))
        .child(
            design::mono(label.clone())
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(design::text::SECONDARY)
                .text_color(if viewed {
                    theme.muted
                } else {
                    theme.foreground
                }),
        );
    if comments > 0 {
        press = press.child(badge(
            id(format!("forge-file-comments-{label}")),
            comments.to_string(),
            ladder,
            theme.muted,
            theme.surface_raised,
        ));
    }
    press = press.child(counts::delta(
        &format!("forge-file-{label}"),
        (file.additions, file.deletions),
        ladder.secondary,
        counts::turn(index, marks.scrolled.get()),
        &theme,
    ));
    let row = div()
        .id(id(format!("forge-file-{label}")))
        .w_full()
        .h(px(FILE_ROW_H))
        .px(design::space::BLOCK)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .when(selected, |row| row.bg(theme.surface_raised))
        .when(walked && active.is_some() && !selected, |row| {
            row.bg(theme.surface)
        })
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Row)
        .child(
            div()
                .id(id(format!("forge-file-{label}-tick")))
                .flex_none()
                .role(Role::GridCell)
                .child(items.cell(index, 1, check, Role::CheckBox)),
        )
        .child(
            div()
                .id(id(format!("forge-file-{label}-open-cell")))
                .flex_1()
                .min_w(px(0.))
                .self_stretch()
                .flex()
                .role(Role::GridCell)
                .child(items.cell(index, 0, press, Role::Button)),
        );
    row.into_any_element()
}

fn file_comments(forge: &Forge) -> BTreeMap<Vec<u8>, usize> {
    let drafts = forge
        .review()
        .into_iter()
        .flat_map(|review| review.comments.iter().map(|comment| &comment.path));
    let landed = forge
        .change()
        .into_iter()
        .flat_map(|(_, _, _, reviews)| reviews.items.iter())
        .flat_map(|review| review.draft.comments.iter().map(|comment| &comment.path));
    let mut counts = BTreeMap::new();
    for path in drafts.chain(landed) {
        *counts.entry(path.clone()).or_default() += 1;
    }
    counts
}

fn strip(says: impl IntoElement, theme: &Theme, cx: &App) -> Stateful<Div> {
    let is_tight = is_narrow(cx);
    let bar = div().id(id("forge-review-bar")).flex();
    let bar = match is_tight {
        true => bar
            .flex_wrap()
            .min_h(px(36.))
            .py(design::space::HAIR)
            .child(design::beside(div()).child(says)),
        false => bar.h(px(36.)).child(says).child(div().flex_1()),
    };
    bar.items_center()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .flex_none()
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
}

fn idle_review_bar(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let start = cx.listener(|forge, _: &ClickEvent, _, cx| forge.start_review(cx));
    let says = quiet(say!(comment_on_any_line_by), theme);
    strip(says, theme, cx)
        .child(
            button(
                id("forge-start-review"),
                say!(start_review),
                ladder,
                theme,
                start,
            )
            .kind(design::Kind::Primary)
            .enabled(forge.may_write()),
        )
        .into_any_element()
}

fn review_bar(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(review) = forge.review() else {
        return idle_review_bar(forge, cx, theme, ladder);
    };
    let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_review(cx));
    let finishing = cx.listener(|forge, _: &ClickEvent, _, cx| forge.finishing(true, cx));
    let pending = match review.comments.len() {
        1 => say!(n1_line_comment_pending).to_owned(),
        n => say!(n_line_comments_pending, n),
    };
    let opener = button(
        id("forge-finish-review"),
        say!(finish_review),
        ladder,
        theme,
        finishing,
    )
    .kind(design::Kind::Primary)
    .enabled(forge.may_write())
    .drops(review.finishing);
    let panel = review
        .finishing
        .then(|| finish_panel(forge, review, cx, theme, ladder));
    let fold = cx.listener(|forge, _: &(), _, cx| forge.finishing(false, cx));
    let finish = div().relative().flex_none().child(
        modal_overlay(id("forge-finish"), say!(finish_your_review), opener, panel)
            .flex_col()
            .items_end()
            .on_dismiss(fold),
    );
    let says = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .child(badge(
            id("forge-review-state"),
            say!(reviewing),
            ladder,
            theme.muted,
            theme.surface_raised,
        ))
        .child(quiet(
            say!(
                pinned_at_commit_pending,
                commit = short_hex(&review.commit),
                pending
            ),
            theme,
        ));
    let bar = strip(says, theme, cx)
        .child(
            button(
                id("forge-cancel-review"),
                say!(discard),
                ladder,
                theme,
                cancel,
            )
            .kind(design::Kind::Quiet),
        )
        .child(finish);
    let mut column = div().flex().flex_col().child(bar);
    if let Some(refused) = review.refused {
        column = column.child(
            div()
                .id(id("forge-review-error"))
                .px(design::space::BLOCK)
                .py(design::space::XS)
                .text_type(design::text::SECONDARY)
                .text_color(theme.danger)
                .child(words::review_refusal(refused)),
        );
    }
    column.into_any_element()
}

fn finish_panel(
    forge: &Forge,
    review: &crate::state::ReviewSession,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let fold = cx.listener(|forge, _: &MouseDownEvent, _, cx| forge.finishing(false, cx));
    let verdict = review.picked();
    let submit = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.finish_review(verdict, cx));
    let panel = div()
        .id(id("forge-finish-panel"))
        .w(FINISH_W)
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .shadow_lg()
        .occlude()
        .on_mouse_down_out(fold)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(say!(finish_your_review)),
        )
        .child(review_body(review, theme))
        .child(verdicts(forge, verdict, cx, theme))
        .child(
            div().flex().justify_end().child(
                button(
                    id("forge-submit-review"),
                    say!(submit_review),
                    ladder,
                    theme,
                    submit,
                )
                .kind(submit_kind(review))
                .enabled(forge.may_write()),
            ),
        );
    deferred(
        anchored()
            .anchor(Anchor::TopRight)
            .position_mode(AnchoredPositionMode::Local)
            .position(Point {
                x: px(0.),
                y: px(0.),
            })
            .offset(Point {
                x: view::Rems(0.),
                y: design::size::CONTROL + design::space::XXS,
            })
            .snap_to_window_with_margin(view::Edges::all(design::space::SM))
            .child(panel),
    )
    .into_any_element()
}

pub(crate) fn submit_kind(review: &crate::state::ReviewSession) -> design::Kind {
    match review.says_nothing() {
        true => design::Kind::Outline,
        false => design::Kind::Primary,
    }
}

fn review_body(review: &crate::state::ReviewSession, theme: &Theme) -> impl IntoElement + use<> {
    design::field_box(
        Textarea::new(id("forge-review-body"), &review.body, say!(review_body))
            .required(review.needs_words()),
        &design::POINTER,
        theme,
    )
    .min_h(design::size::CONTROL * 2.5)
    .w_full()
    .placeholder(say!(what_this_review_says_overall))
}

fn verdicts(
    forge: &Forge,
    picked: Verdict,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> Stateful<Div> {
    use words::VERDICTS;
    let theme = *theme;
    let active = VERDICTS
        .iter()
        .position(|(verdict, _, _)| *verdict == picked)
        .unwrap_or_default();
    let column = design::composite(id("forge-verdicts"), Role::RadioGroup, say!(verdict))
        .active(active, VERDICTS.len())
        .wrap()
        .on_move(cx.processor(|forge, index: usize, _, cx| {
            if forge.may_write() {
                forge.pick_verdict(VERDICTS[index].0, cx);
            }
        }));
    let items = column.items();
    let mut column = column.build().flex().flex_col().gap(design::space::SM);
    for (index, (verdict, slug, about)) in VERDICTS.into_iter().enumerate() {
        let on = verdict == picked;
        let pick = items.click(index);
        let row = div()
            .id(id(format!("forge-verdict-{slug}")))
            .flex()
            .items_start()
            .gap(design::space::SM)
            .aria_toggled(on.into())
            .map(|row| match forge.may_write() {
                true => row.on_click(pick),
                false => row.aria_disabled(true),
            })
            .child(design::radio(on, &theme).mt(design::space::HAIR))
            .child(
                div().flex().flex_col().child(verdict_label(verdict)).child(
                    div()
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted)
                        .child(about),
                ),
            );
        column = column.child(items.placed(index, row, Role::RadioButton));
    }
    column
}
