//! A folder or a file of the browsed ref (Expo
//! `app/(tabs)/forge/[repo]/code/[...path].tsx`, boards 62, 63). A folder:
//! `name/` over its parent and the ref, the crumbs and the ref over its
//! rows. A file: its name over its folder and the ref, Copy the path and
//! Copy link in the title row; `lang · N lines · size` with Wrap (and
//! Source for markdown or a `.schema` record) over its lines, or the
//! markdown or the record drawn; why a file that is not text shows nothing.
//!
//! Reads the open folder (`Nav::folder`), blob (`Nav::blob`) and the
//! path a link is landing on (`Nav::goto`); writes
//! the clipboard, the page's wrap and source toggles, and the folder a
//! crumb goes back to.
use view::Div;
use view::design::{Kind, Ladder, Nav};
use view::prelude::*;

use super::lines::{self, Shown};
use super::parts;
use super::tabs;
use crate::Forge;
use crate::id;
use crate::ui::to_come::Reading;
use crate::words::{self, path_text, ref_label};
use forge_contract::{BlobView, Content, Query, Reply};
use markdown::phone as document;

pub(super) fn render(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let (path, oid) = forge.nav().blob.clone().unwrap_or_default();
    let path = path_text(&path);
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let body = body(forge, (&oid, dir, name), cx, ladder, theme);
    file_page("forge-page-blob", &path, forge, nav, cx, (ladder, theme))
        .children(parts::under_the_title(
            ("forge-blob-whole", say!(file)),
            [body],
            ladder,
        ))
        .into_any_element()
}

pub(super) fn missing(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let gone = crate::ui::code::gone(forge, cx, theme, ladder);
    if let (Some((_, path)), Some(gone)) = (forge.nav().gone.clone(), gone) {
        let gone = parts::under_the_title(("forge-missing-whole", say!(page)), [gone], ladder);
        return file_page("forge-page-missing", &path, forge, nav, cx, (ladder, theme))
            .children(gone)
            .into_any_element();
    }
    let path = forge.nav().missing.clone().unwrap_or_default();
    let nothing = design::empty_state(
        id("forge-missing-empty"),
        "file-question-mark",
        words::no_path(&path),
        say!(code_tab_has_this_refs),
        ladder,
        theme,
    );
    file_page(
        "forge-page-missing",
        &path_text(&path),
        forge,
        nav,
        cx,
        (ladder, theme),
    )
    .children(parts::under_the_title(
        ("forge-missing-whole", say!(page)),
        [nothing.into_any_element()],
        ladder,
    ))
    .into_any_element()
}

const READING: (&str, Reading) = ("forge-landing", words::READING_TREE);

pub(super) fn landing(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if let Some((segments, _)) = forge.linked_segments() {
        return linked(forge, &segments, nav, cx, (ladder, theme));
    }
    let path = forge.nav().goto.clone().unwrap_or_default();
    let dir = forge.nav().folder.clone().unwrap_or_default();
    let reading = match forge.tree_query(dir) {
        Some(tree) => parts::stage(forge, &tree, READING.0, READING.1, cx, (ladder, theme)).err(),
        None => super::tabs::unresolved(forge, READING, cx, ladder, theme),
    };
    file_page(
        "forge-page-landing",
        &path_text(&path),
        forge,
        nav,
        cx,
        (ladder, theme),
    )
    .children(reading)
    .into_any_element()
}

fn linked(
    forge: &Forge,
    segments: &[String],
    nav: Nav,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let name = segments.last().cloned().unwrap_or_default();
    let refs = forge.linked_refs_query().into_iter();
    let head = forge.head_query();
    let mut names_its_ref = refs
        .chain([forge.repo_query()])
        .chain(head)
        .chain(forge.tree_query(Vec::new()));
    let unread = names_its_ref.find_map(|query| {
        parts::stage(forge, &query, READING.0, READING.1, cx, (ladder, theme)).err()
    });
    design::page("forge-page-landing", name, nav, ladder, theme)
        .caption(forge.repo_name())
        .children(unread)
        .into_any_element()
}

fn file_page(
    key: &'static str,
    path: &str,
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> design::Page {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let repo = forge.repo_name();
    let folder = if dir.is_empty() { repo.as_str() } else { dir };
    let caption = format!("{folder} · {}", ref_label(&forge.head_name()));
    let route = forge.blob_route(path);
    let segments: Vec<&str> = forge_contract::repo_segments(&repo)
        .into_iter()
        .chain(route.iter().map(String::as_str))
        .collect();
    let link = forge.link(forge.program(), &segments);
    design::page(key, name.to_owned(), nav, ladder, theme)
        .caption(caption)
        .trailing(parts::copy_button(
            "forge-blob-copy-path",
            ["copy", say!(copy_path), say!(path_copied)],
            Some(path.to_owned()),
            forge,
            cx,
            (ladder, theme),
        ))
        .trailing(parts::copy_button(
            "forge-blob-copy-link",
            ["link", say!(copy_link), say!(link_copied)],
            link,
            forge,
            cx,
            (ladder, theme),
        ))
        .children(parts::notices(forge, cx, ladder, theme))
}

pub(super) fn folder(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let path = forge.nav().folder.clone().unwrap_or_default();
    let shown = path_text(&path);
    let (dir, name) = shown.rsplit_once('/').unwrap_or(("", &shown));
    let repo = forge.repo_name();
    let rev = ref_label(&forge.head_name());
    let above = if dir.is_empty() { repo.as_str() } else { dir };
    let caption = format!("{above} · {rev}");
    let bar = parts::bar(
        "forge-folder-bar",
        crumbs(&repo, &shown, cx, ladder, theme),
        parts::caption(rev, ladder, theme),
        ladder,
        theme,
    );
    let bar = match ladder.narrow {
        true => bar,
        false => bar.py(px(0.)).h(ladder.control),
    };
    let mut under = parts::notices(forge, cx, ladder, theme);
    under.push(tabs::folder_body(forge, path, bar, cx, ladder, theme));
    design::page("forge-page-folder", format!("{name}/"), nav, ladder, theme)
        .caption(caption)
        .children(parts::under_the_title(
            ("forge-folder-whole", say!(the_folder)),
            under,
            ladder,
        ))
        .into_any_element()
}

fn crumbs(repo: &str, path: &str, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let parts: Vec<&str> = path.split('/').collect();
    let depth = parts.len();
    let crumb = || {
        design::tall(div(), ladder.hit, ladder)
            .flex()
            .items_center()
    };
    let mut line = div()
        .flex()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .map(|line| match ladder.narrow {
            true => line.flex_wrap(),
            false => line.whitespace_nowrap(),
        });
    for (at, part) in std::iter::once(repo)
        .chain(parts.iter().copied())
        .enumerate()
    {
        let said = format!("{}{part}", if at == 0 { "" } else { " / " });
        if at == depth {
            line = line.child(crumb().text_color(theme.foreground).child(said));
            continue;
        }
        let up = (at > 0).then(|| parts[..at].join("/").into_bytes());
        let press =
            cx.listener(move |forge, _: &ClickEvent, _, cx| forge.open_folder(up.clone(), cx));
        line = line.child(
            crumb()
                .id(id(format!("forge-crumb-{at}")))
                .text_color(theme.muted)
                .role(Role::Button)
                .focusable()
                .on_click(press)
                .child(said),
        );
    }
    line
}

fn body(
    forge: &Forge,
    (oid, dir, name): (&str, &str, &str),
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let query = Query::Blob {
        repo: forge.repo_name(),
        oid: oid.to_owned(),
        range: None,
    };
    let blob = match parts::stage(
        forge,
        &query,
        "forge-blob",
        words::READING_FILE,
        cx,
        (ladder, theme),
    ) {
        Ok(Reply::Blob { blob, .. }) => blob,
        Ok(_) => return div().into_any_element(),
        Err(state) => return state,
    };
    if let Some(none) = unreadable(blob, ladder, theme) {
        return none;
    }
    let lower = name.to_ascii_lowercase();
    let markdown = lower.ends_with(".md") || lower.ends_with(".markdown");
    let record = forge.blob_cache.record(oid, name, &blob.bytes);
    let drawn = markdown || record.is_some();
    let shown = forge.blob_cache.lines(oid, name, &blob.bytes);
    let facts = [
        name.rsplit_once('.')
            .map(|(_, extension)| extension.to_owned()),
        Some(say!(lines, rows = shown.rows.len())),
        Some(parts::size_of(blob.size)),
    ];
    let facts = facts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let bar = parts::bar(
        "forge-blob-bar",
        parts::caption(facts, ladder, theme).text_type(ladder.secondary),
        toggles(forge, drawn, cx, ladder, theme),
        ladder,
        theme,
    );
    let schema = record.filter(|_| !forge.source);
    let content = match (schema, markdown && !forge.source) {
        (Some(record), _) => div()
            .id(id("forge-blob-schema"))
            .map(|part| parts::rest(part, ladder))
            .overflow_y_scroll()
            .p(design::space::BLOCK)
            .child(crate::schemas::draw(forge, oid, &record, cx, ladder, theme))
            .into_any_element(),
        (None, true) => {
            let blocks = forge.labelled(&forge.blob_cache.doc(oid, &blob.bytes));
            let links = crate::markdown::links(dir.as_bytes().to_vec(), forge, cx);
            div()
                .id(id("forge-blob-document"))
                .map(|part| parts::rest(part, ladder))
                .overflow_y_scroll()
                .p(design::space::BLOCK)
                .child(document::markdown(
                    "forge-blob-doc",
                    &blocks,
                    &links,
                    &mut forge.fences_of_the_blob(oid, "forge-blob-doc", ladder, theme, cx),
                    ladder,
                    theme,
                ))
                .into_any_element()
        }
        (None, false) => {
            let marked = forge
                .nav()
                .blob
                .as_ref()
                .and_then(|(path, _)| forge.marked_lines(path));
            let shown = Shown {
                key: "forge-blob-lines",
                page: lines::page_of((oid, marked)),
                rows: forge.lines.laid(("blob", oid, name, marked), || {
                    let source = forge.blob_cache.source(oid, name, &blob.bytes);
                    lines::file_lines(&shown.rows, source, marked)
                }),
                head: None,
                wrapped: forge.wrap,
            };
            lines::block(shown, forge, cx, ladder, theme)
        }
    };
    parts::rest(div(), ladder)
        .flex()
        .flex_col()
        .child(bar)
        .child(content)
        .into_any_element()
}

fn unreadable(blob: &BlobView, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let (title, body) = match blob.content {
        Content::Text => return None,
        Content::Binary => (say!(binary_file), words::not_text(blob.size)),
        Content::Oversize => (say!(too_large_to_show), words::too_large(blob.size)),
        Content::Gitlink => (
            say!(submodule),
            say!(this_entry_points_at_another).to_owned(),
        ),
    };
    Some(
        design::empty_state(
            id("forge-blob-unreadable"),
            "file-question-mark",
            title,
            body,
            ladder,
            theme,
        )
        .into_any_element(),
    )
}

fn toggles(
    forge: &Forge,
    drawn: bool,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let ink = |on: bool| if on { Kind::Primary } else { Kind::Outline };
    let source = drawn.then(|| {
        let flip = cx.listener(|forge, _: &ClickEvent, _, cx| {
            forge.source = !forge.source;
            cx.notify();
        });
        design::button(id("forge-source"), say!(source), ladder, theme, flip)
            .small()
            .kind(ink(forge.source))
    });
    let wrap = (!drawn || forge.source).then(|| {
        let flip = cx.listener(|forge, _: &ClickEvent, _, cx| {
            forge.wrap = !forge.wrap;
            cx.notify();
        });
        design::button(id("forge-wrap"), say!(wrap), ladder, theme, flip)
            .small()
            .kind(ink(forge.wrap))
    });
    design::wraps(div().flex().gap(design::space::SM), ladder)
        .children(source)
        .children(wrap)
}
