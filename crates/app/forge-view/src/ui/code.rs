//! Code: a file tree beside one file's bytes. A directory opens its
//! children inline beneath it; a text file is drawn highlighted with a
//! numbered gutter, a markdown file rendered, a `.schema` record drawn as its
//! shapes; a binary or oversize blob is
//! the header the program returned and nothing else.
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use view::Rems;
use view::design::space;
use view::prelude::*;
use view::{Div, Stateful, UntilRead};

use crate::Forge;
use crate::state::is_narrow;
use crate::tree::{Key, Row, Slot};
use crate::turned::Turned;
use crate::ui::components::{button, copied, empty_state, id, path_text};
use crate::ui::to_come::Reading;
use crate::ui::{beside, staged};
use crate::words;
use forge_contract::{BlobView, Content, EntryKind, Query, Reply};
use view::design::Ladder;

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let mut columns = div().id(id("forge-code")).flex().flex_1().min_h(px(0.));
    let nothing_is_shown = forge.lost_ref().is_some() && forge.nav().blob.is_none();
    if nothing_is_shown {
        return columns
            .child(file(forge, cx, theme, ladder))
            .into_any_element();
    }
    if !is_narrow(cx) || forge.nav().blob.is_none() {
        columns = columns
            .child(tree(forge, cx, theme, ladder))
            .child(design::divider(
                id("forge-files-resize"),
                say!(resize_file_tree),
                |forge: &Forge, _| forge.layout.files_held(),
                theme,
                cx,
                |forge: &mut Forge, width| forge.layout.files = width,
            ));
    }
    columns
        .child(file(forge, cx, theme, ladder))
        .into_any_element()
}

fn file(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let room = beside(div().id(id("forge-file-shown")));
    let (which, is_read) = (forge.file_that_stands(), forge.is_page_read());
    cx.until_read(room, which, is_read, move |forge, _, cx| {
        beside(div()).child(body(forge, cx, &theme, &ladder))
    })
}

const INDENT_STEP: Rems = design::rem(14.);
const GLYPH: Rems = design::rem(12.);
const READING: (&str, Reading) = ("forge-tree-list", words::READING_TREE);

fn tree(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let column = tree_column(forge, theme);
    let Some(query) = forge.tree_query(Vec::new()) else {
        let state = unresolved(forge, READING, cx, theme, ladder);
        return column.child(state).into_any_element();
    };
    if let Err(state) = staged(forge, &query, READING.0, READING.1, cx, theme, ladder) {
        return column.child(state).into_any_element();
    }
    let rows = forge.tree_rows();
    if rows.is_empty() {
        return column
            .child(empty_state(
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
        let line = design::quiet(say!(no_file_here_matches), theme);
        design::announced(line.id(id("forge-tree-no-file")))
            .px(space::MD)
            .pb(space::SM)
    });
    column
        .children(no_file)
        .child(tree_rows(forge, rows, cx, theme))
        .into_any_element()
}

fn tree_column(forge: &Forge, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id("forge-tree"))
        .w(px(forge.layout.files))
        .flex_none()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .child(
            div().id(id("forge-tree-header")).p(space::SM).child(
                design::field_box(
                    Input::new(
                        id("forge-tree-search"),
                        &forge.tree_search,
                        say!(filter_file_tree),
                    ),
                    &design::POINTER,
                    theme,
                )
                .w_full()
                .placeholder(say!(filter_files)),
            ),
        )
}

struct Marks {
    open: Option<Vec<u8>>,
    cursor: Option<Vec<u8>>,
    claimed: Option<Vec<u8>>,
    expanded: BTreeSet<Vec<u8>>,
}

fn tree_rows(forge: &Forge, rows: Vec<Row>, cx: &mut Context<Forge>, theme: &Theme) -> AnyElement {
    let pressed = cx.listener(|forge, event: &KeyDownEvent, _, cx| {
        if event.keystroke.modifiers.modified() {
            return;
        }
        if let Some(key) = Key::parse(&event.keystroke.key) {
            forge.tree_key(key, cx);
        }
    });
    let open = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
    let claimed = forge
        .nav()
        .cursor
        .clone()
        .or_else(|| open.clone())
        .or_else(|| {
            rows.iter()
                .find(|row| matches!(row.slot, Slot::Entry { .. }))
                .map(|row| row.path.clone())
        });
    let marks = Marks {
        open,
        cursor: forge
            .on_page
            .tree_walked
            .then(|| forge.nav().cursor.clone())
            .flatten(),
        claimed,
        expanded: forge.nav().expanded.clone(),
    };
    let theme = *theme;
    let press = Rc::new(cx.listener(|forge, row: &Row, _, cx| match &row.slot {
        Slot::Entry { .. } if row.is_dir() => forge.toggle_dir(row.path.clone(), cx),
        Slot::Entry { oid, .. } => forge.open_file(row.path.clone(), oid.clone(), cx),
        Slot::Failed { dir, .. } => forge.retry_dir(dir, cx),
    }));
    let count = rows.len();
    let browsed = forge.browsed();
    let paint = move |index: usize| {
        let row = &rows[index];
        let address = kind_of(row).and_then(|kind| browsed.link(kind, &row.path));
        tree_row(row, address, &marks, press.clone(), &theme)
    };
    let list = uniform_list(
        id("forge-tree-list"),
        count,
        move |range: Range<usize>, _, _| range.map(&paint).collect::<Vec<_>>(),
    )
    .track_scroll(&forge.tree_scroll)
    .flex_1()
    .min_h(px(0.));
    div()
        .id(id("forge-tree-rows"))
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .pb(space::SM)
        .role(Role::Tree)
        .aria_label(say!(files))
        .focusable()
        .on_key_down(pressed)
        .child(list)
        .into_any_element()
}

// What a row's link says it is; none for a row that opens nothing.
fn kind_of(row: &Row) -> Option<&'static str> {
    let Slot::Entry { kind, .. } = &row.slot else {
        return None;
    };
    match kind {
        EntryKind::Directory => Some("tree"),
        EntryKind::Gitlink => None,
        EntryKind::Symlink | EntryKind::Executable | EntryKind::File => Some("blob"),
    }
}

fn tree_row(
    entry: &Row,
    address: Option<String>,
    marks: &Marks,
    press: Rc<impl Fn(&Row, &mut Window, &mut App) + 'static>,
    theme: &Theme,
) -> AnyElement {
    let indent = space::SM + INDENT_STEP * entry.depth as f32;
    let kind = match &entry.slot {
        Slot::Entry { kind, .. } => *kind,
        Slot::Failed { dir, why } => {
            let line = div()
                .min_h(design::size::ROW)
                .flex()
                .items_center()
                .gap(space::SM)
                .pl(indent + GLYPH + space::XS)
                .pr(space::SM);
            let dir = path_text(dir);
            let (key, row) = (format!("forge-tree-{dir}"), entry.clone());
            let retry = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                press(&row, window, app);
            };
            let again = id(format!("{key}-retry"));
            let again = button(again, say!(try_again), &design::POINTER, theme, retry)
                .named(words::try_again(&dir))
                .small();
            let why = div()
                .id(id(format!("{key}-refused")))
                .min_w_0()
                .truncate()
                .text_type(design::text::SECONDARY)
                .text_color(theme.danger)
                .child(why.clone());
            let why = design::announced(why);
            return line.child(why).child(again).into_any_element();
        }
    };
    let is_dir = kind == EntryKind::Directory;
    let expanded = is_dir && marks.expanded.contains(&entry.path);
    let mark = match kind {
        EntryKind::Directory => Some(design::fold_mark(expanded, GLYPH).into_any_element()),
        EntryKind::Gitlink => Some(design::icon("package", GLYPH).into_any_element()),
        EntryKind::Symlink => Some(design::icon("link", GLYPH).into_any_element()),
        EntryKind::Executable | EntryKind::File => None,
    };
    let row = entry.clone();
    let selected = marks.open.as_deref() == Some(&entry.path[..]);
    let cursor = marks.cursor.as_deref() == Some(&entry.path[..]);
    let claimed = marks.claimed.as_deref() == Some(&entry.path[..]);
    let mut line = div()
        .id(id(format!("forge-tree-{}", path_text(&entry.path))))
        .when_some(address, |line, address| line.resource(address))
        .w_full()
        .flex()
        .items_center()
        .gap(space::XXS)
        .min_h(design::size::ROW)
        .pl(indent)
        .pr(space::SM)
        .role(Role::TreeItem)
        .aria_label(match kind {
            EntryKind::Gitlink => say!(name_submodule, name = entry.name),
            EntryKind::Symlink => say!(name_link, name = entry.name),
            _ => entry.name.clone(),
        })
        .aria_level(entry.depth + 1)
        .aria_selected(selected)
        .hover(|style| style.bg(theme.hover))
        .on_click(move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            press(&row, window, app)
        })
        .child(
            div()
                .w(GLYPH)
                .flex_none()
                .text_color(theme.muted)
                .children(mark),
        )
        .child(div().flex_1().truncate().child(entry.name.clone()));
    if is_dir {
        line = line.aria_expanded(expanded);
    }
    if entry.is_reading {
        let sign = design::spinner_after(div().id("reading").flex_none(), theme);
        let sign = sign.motion(design::shows_if_it_lasts());
        line = line.aria_busy(true).child(sign);
    }
    if claimed {
        line = line.aria_active_descendant();
    }
    if selected {
        line = line.bg(theme.accent_soft);
    } else if cursor {
        line = line.bg(theme.hover);
    }
    line.into_any_element()
}

pub(crate) fn absent(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !forge.is_absent() {
        return None;
    }
    let open = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_repos(cx));
    let list = id("forge-absent-list");
    let list = button(list, say!(all_repositories), ladder, theme, open);
    let state = empty_state(
        id("forge-absent"),
        "file-question-mark",
        words::no_repository(&forge.repo_name()),
        say!(this_networks_forge_has_none),
        ladder,
        theme,
    );
    Some(
        state
            .child(div().mt(space::SM).child(list.small()))
            .into_any_element(),
    )
}

pub(crate) fn unresolved(
    forge: &Forge,
    (element_id, said): (&str, Reading),
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let read = forge
        .head_query()
        .map(|head| staged(forge, &head, element_id, said, cx, theme, ladder));
    match read {
        Some(Err(state)) => state,
        _ => without_files(forge, cx, theme, ladder),
    }
}

/// Why the browsed ref has no files: it is gone, or nothing was pushed to it yet.
pub(crate) fn without_files(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match gone(forge, cx, theme, ladder) {
        Some(gone) => gone,
        None => no_commits(forge, cx, theme, ladder),
    }
}

fn no_commits(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let command = (!forge.only_reads()).then(|| {
        let command = words::push_to(&forge.repo_link(&forge.repo_name()));
        let command =
            design::value_to_copy("forge-push-copy", say!(command), command, ladder, theme);
        div()
            .text_type(ladder.secondary)
            .child(copied(command.mono(), forge, cx))
    });
    let publisher = forge.published.publisher().filter(|_| !forge.only_reads());
    let git = publisher.map(|publisher| {
        let git = say!(first_push_from_computer);
        design::link("forge-git-guide", git, publisher.git_guide(), ladder, theme)
    });
    let said = match forge.only_reads() {
        true => say!(code_pushed_to_this_ref_shows),
        false => say!(push_code_to_this_ref),
    };
    empty_state(
        id("forge-tree-no-commits"),
        "git-commit-horizontal",
        say!(no_commits_yet),
        said,
        ladder,
        theme,
    )
    .children(command)
    .children(git)
    .into_any_element()
}

pub(crate) fn gone(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let (why, is_at_a_path) = forge.gone()?;
    let said = match is_at_a_path {
        true => say!(same_path_may_be_on),
        false => say!(default_branch_has_the_files),
    };
    let open = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_gone(cx));
    let default = words::ref_label(&forge.default_head());
    let button = button(
        id("forge-gone-open"),
        words::open_on(&default),
        ladder,
        theme,
        open,
    );
    let state = empty_state(id("forge-gone"), "git-branch", why, said, ladder, theme);
    Some(
        state
            .child(div().mt(space::SM).child(button.small()))
            .into_any_element(),
    )
}

fn body(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some((path, oid)) = forge.nav().blob.clone() else {
        if let Some(gone) = gone(forge, cx, theme, ladder) {
            return div()
                .id(id("forge-code-gone"))
                .flex_1()
                .child(gone)
                .into_any_element();
        }
        return div()
            .id(id("forge-code-blank"))
            .flex_1()
            .child(empty_state(
                id("forge-code-empty"),
                "file-text",
                say!(pick_file),
                say!(open_folder_in_tree_to),
                ladder,
                theme,
            ))
            .into_any_element();
    };
    let pane = div()
        .id(id("forge-blob"))
        .role(Role::Group)
        .aria_label(String::from_utf8_lossy(&path).into_owned())
        .map(|file| forge.hears_its_keys(file, cx))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .min_h(px(0.))
        .children(is_narrow(cx).then(|| back_to_the_files(cx, theme, ladder)))
        .children(crate::ui::editor::tabs(forge, cx, theme, ladder))
        .child(crate::ui::editor::toolbar(
            forge, &path, &oid, cx, theme, ladder,
        ));
    let query = Query::Blob {
        repo: forge.repo_name(),
        oid: oid.clone(),
        range: None,
    };
    let reply = match staged(
        forge,
        &query,
        "forge-blob",
        words::READING_FILE,
        cx,
        theme,
        ladder,
    ) {
        Ok(reply) => reply,
        Err(state) => return pane.child(state).into_any_element(),
    };
    let Reply::Blob { blob, .. } = reply else {
        return pane.into_any_element();
    };
    pane.child(blob_content(forge, &path, &oid, blob, cx, theme, ladder))
        .into_any_element()
}

fn back_to_the_files(cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> Div {
    let back = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.nav_close_blob(cx);
        forge.turns(Turned::Files, cx);
    });
    let back = design::back_to(id("forge-files-back"), say!(files), ladder, theme, back);
    div()
        .flex_none()
        .flex()
        .px(space::SM)
        .py(space::XXS)
        .child(back)
}

fn blob_content(
    forge: &Forge,
    path: &[u8],
    oid: &str,
    blob: &BlobView,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let name = path_text(path);
    let dir = folder_of(path).to_vec();
    let edited = forge
        .edit_here(path)
        .filter(|_| blob.content == Content::Text);
    if let Some(edit) = edited {
        return crate::ui::editor::edit_area(&edit.text, &name, theme);
    }
    let record = (blob.content == Content::Text)
        .then(|| forge.blob_cache.record(oid, &name, &blob.bytes))
        .flatten();
    if let Some(record) = record {
        return div()
            .id(id("forge-blob-schema"))
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px(space::BLOCK)
            .py(space::LG)
            .child(crate::schemas::draw(forge, oid, &record, cx, ladder, theme))
            .into_any_element();
    }
    match blob.content {
        Content::Text if is_markdown(&name) => div()
            .id(id("forge-blob-doc"))
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .px(space::BLOCK)
            .py(space::LG)
            .child(markdown::desktop::render_blocks(
                "forge-blob-markdown",
                &forge.labelled(&forge.blob_cache.doc(oid, &blob.bytes)),
                theme,
                &crate::markdown::links(dir, forge, cx),
                &mut forge.fences_of_the_blob(oid, "forge-blob-markdown", ladder, theme, cx),
            ))
            .into_any_element(),
        Content::Text => source(forge, path, oid, &name, &blob.bytes, cx, theme, ladder),
        Content::Binary => empty_state(
            id("forge-blob-binary"),
            "file-question-mark",
            say!(binary_file),
            words::not_text(blob.size),
            ladder,
            theme,
        )
        .into_any_element(),
        Content::Oversize => empty_state(
            id("forge-blob-oversize"),
            "file-question-mark",
            say!(too_large_to_show),
            words::too_large(blob.size),
            ladder,
            theme,
        )
        .into_any_element(),
        Content::Gitlink => empty_state(
            id("forge-blob-gitlink"),
            "file-question-mark",
            say!(submodule),
            say!(this_entry_points_at_another),
            ladder,
            theme,
        )
        .into_any_element(),
    }
}

pub(crate) fn is_markdown(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

#[allow(
    clippy::too_many_arguments,
    reason = "the open file's name and bytes ride beside the theme and the ladder"
)]
fn source(
    forge: &Forge,
    path: &[u8],
    oid: &str,
    name: &str,
    bytes: &[u8],
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let lines = forge.blob_cache.lines(oid, name, bytes);
    let crate::blob::Symbols { items, names } = forge.blob_cache.symbols(oid, name, bytes);
    let find = forge.editor().and_then(|editor| {
        let field = editor.find.as_ref()?;
        let found = crate::editor::found(&lines.rows, &field.text());
        let found_lines: Vec<usize> = found.into_iter().map(|(line, _)| line).collect();
        let found_lines = Rc::new(found_lines);
        let bar = crate::ui::editor::find_bar;
        let place = (oid, editor.found_at);
        Some(bar(field, found_lines, place, cx, theme, ladder))
    });
    let said = crate::ui::editor::tells(forge, &lines.rows);
    let told = (forge.telling.code).tells(format!("forge-code-told-{oid}"), said, cx);
    let code = crate::ui::editor::code(
        forge,
        path,
        oid,
        lines.clone(),
        items.clone(),
        names,
        cx,
        theme,
    );
    let outline =
        (forge.layout.outline).then(|| crate::ui::editor::outline(forge, &items, cx, theme));
    div()
        .id(id("forge-editor"))
        .relative()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .children(find)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(code)
                .children(outline),
        )
        .children(crate::ui::editor::card(forge, theme))
        .child(told)
        .into_any_element()
}

pub(crate) fn folder_of(path: &[u8]) -> &[u8] {
    let slash = path.iter().rposition(|byte| *byte == b'/');
    &path[..slash.unwrap_or(0)]
}

pub(crate) fn join(dir: &[u8], name: &[u8]) -> Vec<u8> {
    if dir.is_empty() {
        return name.to_vec();
    }
    let mut path = dir.to_vec();
    path.push(b'/');
    path.extend_from_slice(name);
    path
}
