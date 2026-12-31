//! One commit (Expo `app/(tabs)/forge/[repo]/commit/[oid].tsx`, board
//! 65): its title over the repository and the ref; its facts, whose
//! hashes a press copies, and its files, then every file's diff against
//! its first parent (the empty tree for a root commit), one after another;
//! a file's row scrolls to its diff.
//!
//! Reads the commit (from the log on screen, else its own row) and its
//! diff; writes the clipboard.
use std::rc::Rc;

use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful, UntilRead};

use super::lines::{self, Laid, Shown};
use super::parts::{self, Row};
use crate::Forge;
use crate::id;
use crate::select::{counted, path_of, summary_of, totals};
use crate::ui::commits;
use crate::ui::components::copied;
use crate::words::{self, path_text, ref_label};
use forge_contract::{CommitInfo, FileDiff, PageResponse, Reply};
use view::design::short_hex;

pub(super) fn render(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let oid = forge.nav().commit.clone().unwrap_or_default();
    let commit = forge.commit(&oid);
    let title = commit
        .as_ref()
        .map(summary_of)
        .filter(|summary| !summary.is_empty())
        .unwrap_or_else(|| short_hex(&oid));
    let caption = format!("{} · {}", forge.repo_name(), ref_label(&forge.head_name()));
    let mut under = parts::notices(forge, cx, ladder, theme);
    under.push(shown(oid, forge, cx, ladder, theme).into_any_element());
    design::page("forge-page-commit", title, nav, ladder, theme)
        .caption(caption)
        .children(parts::under_the_title(
            ("forge-commit-whole", say!(the_commit)),
            under,
            ladder,
        ))
        .into_any_element()
}

fn shown(
    oid: String,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> UntilRead {
    let (ladder, theme) = (*ladder, *theme);
    let room = parts::under(div().id(id("forge-commit-shown")), &ladder);
    let (which, is_read) = (oid.clone(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        parts::under(div(), &ladder).child(body(forge, &oid, cx, &ladder, &theme))
    })
}

fn body(
    forge: &Forge,
    oid: &str,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let reply = forge
        .commit_diff_query(oid)
        .and_then(|query| forge.shared(&query));
    let rows = lines::commit_rows(forge, reply.as_deref());
    let (held, drawn, sizes) = (oid.to_owned(), rows.clone(), *ladder);
    let head: lines::Head = Rc::new(move |forge, cx| head(forge, &held, &drawn, cx, &sizes));
    let shown = Shown {
        key: "forge-commit-diff",
        page: lines::page_of(oid),
        rows,
        head: Some(head),
        wrapped: ladder.narrow,
    };
    lines::block(shown, forge, cx, ladder, theme)
}

fn head(
    forge: &Forge,
    oid: &str,
    rows: &Laid,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let Some(commit) = forge.commit(oid) else {
        let query = forge.commit_query(oid);
        let refusal = forge.logs.get(&query).and_then(|log| log.failed().cloned());
        let Some(refusal) = refusal else {
            return design::coming(
                id("forge-commit-loading"),
                say!(reading_commit),
                ladder,
                &theme,
            )
            .head(design::Lead::Nothing)
            .build()
            .into_any_element();
        };
        let retry = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.retry(query.clone(), cx));
        return design::refused(
            "forge-commit",
            design::sentence(&refusal),
            ladder,
            &theme,
            retry,
        )
        .into_any_element();
    };
    let files = match forge.commit_diff_query(oid) {
        Some(query) => match parts::stage(
            forge,
            &query,
            "forge-commit-files",
            words::READING_DIFF,
            cx,
            (ladder, &theme),
        ) {
            Ok(Reply::Diff {
                page, total_files, ..
            }) => file_rows((page, *total_files), rows, cx, ladder, &theme),
            Ok(_) => Vec::new(),
            Err(state) => vec![state],
        },
        None => Vec::new(),
    };
    div()
        .id(id("forge-commit-head"))
        .w(cx.measure(|size| size.width))
        .flex()
        .flex_col()
        .child(facts(forge, &commit, cx, ladder, &theme))
        .children(files)
        .into_any_element()
}

fn facts(
    forge: &Forge,
    commit: &CommitInfo,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let parents = commits::parents(forge, commit, cx, ladder, theme);
    let hashes = commits::hashes(commit, ladder, theme);
    let [made, tree] = hashes.map(|value| copied(value, forge, cx));
    let author = format!(
        "{} · {}",
        String::from_utf8_lossy(&commit.author.name),
        parts::when(commit.author.time)
    );
    let message = String::from_utf8_lossy(&commit.message).trim().to_owned();
    let more = (message != summary_of(commit)).then(|| {
        div()
            .p(design::space::BLOCK)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(message)
    });
    div()
        .flex()
        .flex_col()
        .child(parts::key_value(say!(commit), made, ladder, theme))
        .child(parts::key_value(say!(tree), tree, ladder, theme))
        .child(parts::key_value(say!(parents), parents, ladder, theme))
        .child(parts::key_value(
            say!(author),
            div().child(author),
            ladder,
            theme,
        ))
        .children(more)
}

fn file_rows(
    (page, total): (&PageResponse<FileDiff>, u64),
    rows: &Laid,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    if page.items.is_empty() {
        let none = design::empty_state(
            id("forge-commit-empty"),
            "git-commit-horizontal",
            say!(no_changes),
            say!(these_endpoints_hold_same_tree),
            ladder,
            theme,
        );
        return vec![none.into_any_element()];
    }
    let (added, deleted) = totals(&page.items);
    let said = match page.next.is_none() {
        true => parts::delta(&format!("{total} · "), added, deleted, theme).into_any_element(),
        false => {
            let more = || format!("{}+", page.items.len());
            let said = counted(page, total).map_or_else(more, |total| total.to_string());
            div().child(said).into_any_element()
        }
    };
    let head = design::section_head(id("forge-commit-files-head"), say!(files), ladder, theme);
    let rows = (page.items.iter())
        .zip(rows.files())
        .map(|(file, at)| file_row(file, *at, cx, ladder, theme).into_any_element());
    std::iter::once(head.child(said).into_any_element())
        .chain(rows)
        .collect()
}

fn file_row(
    file: &FileDiff,
    at: usize,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let path = path_text(&path_of(file).unwrap_or_default());
    let jump = cx.listener(move |forge, _: &ClickEvent, _, _| forge.lines.scroll_to(at));
    let delta = div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .child(parts::delta("", file.additions, file.deletions, theme));
    Row::data(id(format!("forge-commit-file-{path}")), path)
        .lead(parts::lead_icon("file-text", ladder, theme))
        .tail(delta)
        .press(ladder, theme)
        .role(Role::Button)
        .focusable()
        .on_click(jump)
}
