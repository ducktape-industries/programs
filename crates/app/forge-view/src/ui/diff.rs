//! The diff viewer: unified, drawn by this view from the program's typed
//! hunks. No patch text is parsed anywhere — a literal `++ x` is a source
//! line here, because it arrives as one.
//!
//! Every row is virtual, and a line's gutter number is its comment button.
//! A virtual list draws every row one height, so what readers write on a
//! line (its comments, a draft, the open composer) takes rows of its own
//! after the line ([`Notes`]) rather than growing the line's row.
//! The rows of a diff are laid out once per reply and kept ([`DiffCache`])
//! as indices into it: a frame paints the rows on screen, not the diff,
//! and no line is copied out of the reply. A diff whose pages are still
//! being read is drawn as far as it is read, its last row saying so.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use view::Rems;
use view::prelude::*;

use crate::Forge;
use crate::select::{path_of, reads_on};
use crate::state::Anchor;
use crate::ui::components::{PRESS_TARGET, badge, empty_state, id, path_text, quiet};
use crate::ui::staged;
use crate::words::{self, file_status, why_no_lines};
use forge_contract::{Content, FileDiff, LineKind, Query, Reply};
use view::design::Ladder;

pub(crate) type Route<E> = Rc<dyn Fn(&E, &mut Window, &mut App)>;

const GUTTER_W: Rems = design::rem(44.);
const MARKER_W: Rems = design::rem(12.);

const ROW_H: Pixels = PRESS_TARGET;
const BUTTON_LINE: Pixels = px(16.);
const NOTE_W: Pixels = px(520.);
const NOTE_CHARS: usize = 60;

struct Painted {
    kind: Kind,
    text: String,
    path: Vec<u8>,
    old: Option<u64>,
    new: Option<u64>,
    line: LineKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    File,
    Hunk,
    Line,
    Rest,
}

struct Rows {
    reply: Rc<Reply>,
    files: Vec<FileRows>,
    count: usize,
    lines: usize,
    widest: Option<usize>,
    reads_on: bool,
}

struct FileRows {
    file: usize,
    first_row: usize,
    first_line: usize,
    hunks: Vec<(usize, usize)>,
}

#[derive(Default)]
pub(crate) struct DiffCache(RefCell<Option<(Key, Rc<Rows>)>>);

type Key = (*const Reply, Option<Vec<u8>>);

impl DiffCache {
    fn rows(&self, reply: &Rc<Reply>, only: Option<Vec<u8>>) -> Rc<Rows> {
        let key = (Rc::as_ptr(reply), only);
        let mut slot = self.0.borrow_mut();
        if let Some((held, rows)) = slot.as_ref()
            && *held == key
        {
            return rows.clone();
        }
        let rows = Rc::new(Rows::layout(reply.clone(), key.1.as_deref()));
        *slot = Some((key, rows.clone()));
        rows
    }

    pub(crate) fn drop_unshared(&self) {
        let mut slot = self.0.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|(_, rows)| Rc::strong_count(&rows.reply) == 1)
        {
            *slot = None;
        }
    }
}

impl Rows {
    fn layout(reply: Rc<Reply>, only: Option<&[u8]>) -> Rows {
        let mut rows = Rows {
            reply: reply.clone(),
            files: Vec::new(),
            count: 0,
            lines: 0,
            widest: None,
            reads_on: false,
        };
        let Reply::Diff { page, .. } = &*reply else {
            return rows;
        };
        let mut widest = 0;
        for (index, file) in page.items.iter().enumerate() {
            if only.is_some_and(|only| path_of(file).as_deref() != Some(only)) {
                continue;
            }
            let mut laid = FileRows {
                file: index,
                first_row: rows.count,
                first_line: rows.lines,
                hunks: Vec::with_capacity(file.hunks.len()),
            };
            let mut row = laid.first_row + 1;
            for hunk in &file.hunks {
                laid.hunks.push((row, rows.lines));
                for (at, line) in hunk.lines.iter().enumerate() {
                    let text = String::from_utf8_lossy(line.text.bytes());
                    let cells = crate::list::cells(text.trim_end_matches('\n'));
                    if cells > widest {
                        widest = cells;
                        rows.widest = Some(row + 1 + at);
                    }
                }
                row += 1 + hunk.lines.len();
                rows.lines += hunk.lines.len();
            }
            rows.files.push(laid);
            rows.count = row + usize::from(file.hunks.is_empty());
        }
        rows.reads_on = reads_on(page, only);
        rows.count += usize::from(rows.reads_on);
        rows
    }

    fn page(&self) -> &[FileDiff] {
        match &*self.reply {
            Reply::Diff { page, .. } => &page.items,
            _ => &[],
        }
    }

    fn is_the_rest(&self, index: usize) -> bool {
        self.reads_on && index + 1 == self.count
    }

    fn painted(&self, index: usize) -> Painted {
        if self.is_the_rest(index) {
            let said = say!(reading_rest_of_diff).into();
            return Painted::banner(Kind::Rest, said, Vec::new());
        }
        let at = self.files.partition_point(|file| file.first_row <= index);
        let Some(laid) = at.checked_sub(1).map(|at| &self.files[at]) else {
            return Painted::banner(Kind::Hunk, String::new(), Vec::new());
        };
        let file = &self.page()[laid.file];
        let path = path_of(file).unwrap_or_default();
        if index == laid.first_row {
            return Painted::banner(Kind::File, file_header(file), path);
        }
        let hunk = laid.hunks.partition_point(|(first, _)| *first <= index);
        let Some((first, _)) = hunk.checked_sub(1).map(|hunk| laid.hunks[hunk]) else {
            if index == laid.first_row + 1 && file.hunks.is_empty() {
                return Painted::banner(Kind::Hunk, why_no_lines(file).into(), path);
            }
            return Painted::banner(Kind::Hunk, String::new(), Vec::new());
        };
        let hunk = &file.hunks[hunk - 1];
        let Some(line) = (index - first).checked_sub(1) else {
            return Painted::banner(Kind::Hunk, words::hunk(hunk), path);
        };
        let Some(line) = hunk.lines.get(line) else {
            return Painted::banner(Kind::Hunk, String::new(), Vec::new());
        };
        Painted {
            kind: Kind::Line,
            text: String::from_utf8_lossy(line.text.bytes())
                .trim_end_matches('\n')
                .to_owned(),
            path,
            old: line.old_line,
            new: line.new_line,
            line: line.kind,
        }
    }

    fn line_of_row(&self, index: usize) -> Option<usize> {
        if self.is_the_rest(index) {
            return None;
        }
        let at = self.files.partition_point(|file| file.first_row <= index);
        let laid = &self.files[at.checked_sub(1)?];
        let hunk = laid.hunks.partition_point(|(first, _)| *first <= index);
        let (first, line) = laid.hunks[hunk.checked_sub(1)?];
        Some(line + (index - first).checked_sub(1)?)
    }

    fn row_of_line(&self, line: usize) -> usize {
        let at = self.files.partition_point(|file| file.first_line <= line);
        let Some(laid) = at.checked_sub(1).map(|at| &self.files[at]) else {
            return 0;
        };
        let hunk = laid.hunks.partition_point(|(_, first)| *first <= line);
        let Some((row, first)) = hunk.checked_sub(1).map(|hunk| laid.hunks[hunk]) else {
            return laid.first_row;
        };
        row + 1 + (line - first)
    }

    fn file_opened_by(&self, line: usize) -> Option<String> {
        let at = self.files.partition_point(|file| file.first_line <= line);
        let laid = &self.files[at.checked_sub(1)?];
        let opens = laid.first_line == line;
        opens.then(|| words::file_said(&self.page()[laid.file]))
    }

    fn row_of_anchor(&self, path: &[u8], new_side: bool, number: u64) -> Option<usize> {
        let page = self.page();
        let at = self.files.iter().position(|laid| {
            let file = &page[laid.file];
            file.new_path.as_deref().or(file.old_path.as_deref()) == Some(path)
        })?;
        let laid = &self.files[at];
        let end = self
            .files
            .get(at + 1)
            .map_or(self.lines, |next| next.first_line);
        let hunks = &page[laid.file].hunks;
        laid.hunks
            .iter()
            .enumerate()
            .find_map(|(h, &(row, first))| {
                let next = laid.hunks.get(h + 1).map_or(end, |&(_, line)| line);
                hunks[h].lines[..next - first]
                    .iter()
                    .position(|line| {
                        let carried = if new_side {
                            line.new_line
                        } else {
                            line.old_line
                        };
                        carried == Some(number)
                    })
                    .map(|offset| row + 1 + offset)
            })
    }
}

#[derive(Default)]
struct Notes {
    zones: Vec<(usize, Vec<NoteRow>)>,
    before: Vec<usize>,
    starts: Vec<usize>,
    composer: Option<usize>,
}

struct NoteRow {
    key: String,
    kind: NoteKind,
    first: bool,
    last: bool,
}

/// The first row of a box. What the box is heard as is here, since its other rows break where the
/// column ends and not where a sentence does.
struct Head {
    who: String,
    outdated: bool,
    body: String,
}

impl Head {
    fn said(&self) -> Vec<String> {
        let who = match self.outdated {
            true => format!("{}, {}", self.who, say!(outdated)),
            false => self.who.clone(),
        };
        let body = self.body.lines().map(str::to_owned);
        std::iter::once(who).chain(body).collect()
    }
}

enum NoteKind {
    Head(Head),
    Text(String),
    Field,
    Error,
    Actions,
}

enum Slot<'a> {
    Row(usize),
    Note(&'a NoteRow),
}

impl Notes {
    fn of(forge: &Forge, rows: &Rows) -> Notes {
        let mut zones: BTreeMap<usize, Vec<NoteRow>> = BTreeMap::new();
        let mut place = |path: &[u8], new_side: bool, line: u64, rows_of_box: Vec<NoteRow>| {
            if let Some(row) = rows.row_of_anchor(path, new_side, line) {
                zones.entry(row).or_default().extend(rows_of_box);
            }
        };
        for (n, comment) in forge.published_comments().into_iter().enumerate() {
            let head = Head {
                who: comment.author,
                outdated: comment.outdated,
                body: comment.body,
            };
            let rows_of_box = comment_box(&format!("forge-diff-comment-{n}"), head);
            let (path, new_side, line) = comment.anchor;
            place(&path, new_side, line, rows_of_box);
        }
        let review = forge.review();
        let open = review.and_then(|review| review.open.as_ref());
        for (n, draft) in review
            .iter()
            .flat_map(|review| &review.comments)
            .enumerate()
        {
            if open.is_some_and(|open| open.anchors(draft)) {
                continue;
            }
            let head = Head {
                who: say!(your_pending_comment).into(),
                outdated: false,
                body: draft.body.text(),
            };
            let rows_of_box = comment_box(&format!("forge-diff-draft-{n}"), head);
            place(&draft.path, draft.new_side, draft.line, rows_of_box);
        }
        if let Some(open) = open {
            place(
                &open.path,
                open.new_side,
                open.line,
                boxed("forge-comment", composer_parts(open.anchor())),
            );
        }
        Notes::laid(zones)
    }

    fn laid(zones: BTreeMap<usize, Vec<NoteRow>>) -> Notes {
        let composes =
            |zone: &[NoteRow]| zone.iter().any(|note| matches!(note.kind, NoteKind::Field));
        let mut notes = Notes::default();
        let mut added = 0;
        for (row, rows_of_zone) in zones {
            notes.before.push(added);
            notes.starts.push(row + 1 + added);
            if composes(&rows_of_zone) {
                notes.composer = Some(row + added + rows_of_zone.len());
            }
            added += rows_of_zone.len();
            notes.zones.push((row, rows_of_zone));
        }
        notes.before.push(added);
        notes
    }

    fn added(&self) -> usize {
        self.before.last().copied().unwrap_or(0)
    }

    fn added_before(&self, zone: usize) -> usize {
        self.before.get(zone).copied().unwrap_or(0)
    }

    fn index_of(&self, row: usize) -> usize {
        let zones = self.zones.partition_point(|(after, _)| *after < row);
        row + self.added_before(zones)
    }

    fn said_at(&self, row: usize) -> Vec<String> {
        let zone = self.zones.binary_search_by_key(&row, |(after, _)| *after);
        let notes = zone.map_or(&[][..], |zone| &self.zones[zone].1);
        let heads = notes.iter().filter_map(|note| match &note.kind {
            NoteKind::Head(head) => Some(head),
            NoteKind::Text(_) | NoteKind::Field | NoteKind::Error | NoteKind::Actions => None,
        });
        heads.flat_map(Head::said).collect()
    }

    fn slot(&self, index: usize) -> Slot<'_> {
        let at = self.starts.partition_point(|start| *start <= index);
        if let Some(zone) = at.checked_sub(1)
            && let Some(note) = self.zones[zone].1.get(index - self.starts[zone])
        {
            return Slot::Note(note);
        }
        Slot::Row(index - self.added_before(at))
    }
}

fn comment_box(key: &str, head: Head) -> Vec<NoteRow> {
    let text = wrap(&head.body).into_iter().map(NoteKind::Text);
    let rows: Vec<NoteKind> = text.collect();
    boxed(key, std::iter::once(NoteKind::Head(head)).chain(rows))
}

fn composer_parts(anchor: String) -> [NoteKind; 5] {
    let head = Head {
        who: anchor,
        outdated: false,
        body: String::new(),
    };
    [
        NoteKind::Head(head),
        NoteKind::Field,
        NoteKind::Error,
        NoteKind::Actions,
        NoteKind::Text(String::new()),
    ]
}

fn boxed(key: &str, parts: impl IntoIterator<Item = NoteKind>) -> Vec<NoteRow> {
    let mut rows: Vec<NoteRow> = parts
        .into_iter()
        .enumerate()
        .map(|(n, kind)| NoteRow {
            key: format!("{key}-{n}"),
            kind,
            first: n == 0,
            last: false,
        })
        .collect();
    if let Some(last) = rows.last_mut() {
        last.last = true;
    }
    rows
}

fn wrap(text: &str) -> Vec<String> {
    let width = |word: &str| -> usize {
        word.chars()
            .map(|c| if c >= '\u{1100}' { 2 } else { 1 })
            .sum()
    };
    let mut lines = Vec::new();
    for paragraph in text.trim_end().split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split(' ') {
            let w = width(word);
            if used > 0 && used + 1 + w > NOTE_CHARS {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            line.push_str(word);
            used += w;
        }
        lines.push(line);
    }
    lines
}

struct Composer {
    body: TextField,
    error: String,
    stage: Route<()>,
    cancel: Route<()>,
}

pub(crate) fn reveal_composer(forge: &Forge) {
    let Some(shared) = forge.diff_query().and_then(|query| forge.shared(&query)) else {
        return;
    };
    let rows = forge
        .diff_cache
        .rows(&shared, forge.nav().diff_path.clone());
    if let Some(last) = Notes::of(forge, &rows).composer {
        forge
            .diff_scroll
            .scroll_to_item(last, ScrollStrategy::Nearest);
    }
}

pub(crate) fn render(
    forge: &Forge,
    query: &Query,
    element_id: &str,
    reviewable: bool,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let ladder = *ladder;
    let reply = match staged(
        forge,
        query,
        element_id,
        words::READING_DIFF,
        cx,
        theme,
        &ladder,
    ) {
        Ok(reply) => reply,
        Err(state) => return state,
    };
    let Reply::Diff {
        page, total_files, ..
    } = reply
    else {
        return div().into_any_element();
    };
    let Some(shared) = forge.shared(query) else {
        return div().into_any_element();
    };
    let only = forge.nav().diff_path.clone();
    let shown = |file: &FileDiff| only.is_none() || only.as_deref() == path_of(file).as_deref();
    let has_none = !page.items.iter().any(shown) && !reads_on(page, only.as_deref());
    if has_none {
        let glyph = match reviewable {
            true => "send",
            false => "git-commit-horizontal",
        };
        return empty_state(
            id(format!("{element_id}-empty")),
            glyph,
            say!(no_changes),
            if *total_files == 0 {
                say!(these_endpoints_hold_same_tree)
            } else {
                say!(no_file_here_matches_what)
            },
            &ladder,
            theme,
        )
        .into_any_element();
    }
    let commentable = reviewable & !forge.only_reads();
    let read = (page.items.len(), page.next.is_some());
    let strip = (!reviewable).then(|| file_strip(shared.clone(), read, forge, cx, theme));
    let rows = forge.diff_cache.rows(&shared, only);
    let notes = Rc::new(match reviewable {
        true => Notes::of(forge, &rows),
        false => Notes::default(),
    });
    let count = rows.count + notes.added();
    let theme = *theme;
    let composer = forge
        .review()
        .and_then(|review| Some((review.open.as_ref()?, review.refused)))
        .map(|(open, refused)| Composer {
            body: open.body.clone(),
            error: refused
                .map(words::review_refusal)
                .unwrap_or_default()
                .into(),
            stage: Rc::new(
                cx.listener(|forge, _: &(), window, cx| forge.stage_comment(window, cx)),
            ),
            cancel: Rc::new(
                cx.listener(|forge, _: &(), window, cx| forge.discard_comment(window, cx)),
            ),
        });
    let handle = forge.diff_scroll.clone();
    let lines = rows.lines;
    let walked = forge.on_page.diff_cursor.is_some();
    let (at, cell) = forge.on_page.diff_cursor.unwrap_or_default();
    let at = at.min(lines.saturating_sub(1));
    let cells = match (lines, commentable) {
        (0, _) => 0,
        (_, false) => 1,
        (_, true) => anchors(&rows.painted(rows.row_of_line(at))).len(),
    };
    let cell = cell.min(cells.saturating_sub(1));
    let active = (lines > 0).then(|| (rows.row_of_line(at), cell));
    let (reveal, stepped, walk) = (rows.clone(), rows.clone(), notes.clone());
    let pressed = rows.clone();
    let walkable = if notes.composer.is_some() { 0 } else { lines };
    let grid = design::composite(id(lines_id(element_id)), Role::Grid, say!(diff))
        .active(at, walkable)
        .cells(cell)
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.diff_cursor = Some((index, 0));
            let row = walk.index_of(reveal.row_of_line(index));
            forge
                .diff_scroll
                .scroll_to_item(row, ScrollStrategy::Nearest);
            cx.notify();
        }))
        .on_move_cell(cx.processor(move |forge, step: design::CellStep, _, cx| {
            let (line, cell) = forge.on_page.diff_cursor.unwrap_or_default();
            let row = stepped.painted(stepped.row_of_line(line));
            let last = anchors(&row).len().saturating_sub(1);
            forge.on_page.diff_cursor = Some((line, step.land(cell, last)));
            cx.notify();
        }));
    let grid = match commentable {
        true => grid.on_press(
            cx.listener(move |forge, press: &design::Press, window, cx| {
                let row = pressed.painted(pressed.row_of_line(press.index));
                let kept = forge.on_page.diff_cursor.unwrap_or_default().1;
                if let Some(at) = anchors(&row).get(press.cell.unwrap_or(kept)) {
                    forge.open_comment(at.0.clone(), at.1, at.2, window, cx);
                }
            }),
        ),
        false => grid,
    };
    let items = grid.items();
    let painted = rows.clone();
    let slots = notes.clone();
    let list = crate::ui::components::rows(
        element_id,
        count,
        rows.widest.map(|row| notes.index_of(row)),
        Some(&handle),
        move |index| match slots.slot(index) {
            Slot::Note(note) => note_row(note, composer.as_ref(), &theme, &ladder),
            Slot::Row(row) => {
                let active = active
                    .filter(|(line, _)| *line == row)
                    .map(|(_, cell)| (cell, walked));
                let line = painted.line_of_row(row);
                let made = line.map(|line| (&items, line));
                let around = Around {
                    opens: line.and_then(|line| painted.file_opened_by(line)),
                    notes: slots.said_at(row),
                    of_a_change: reviewable,
                };
                let drawn = painted.painted(row);
                paint_row(&drawn, row, commentable, active, made, around, &theme)
            }
        },
    );
    let nav = forge.nav();
    let on = nav.commit.clone().or(nav.change.map(|n| n.to_string()));
    let file = path_text(nav.diff_path.as_deref().unwrap_or_default());
    let of = format!("{}/{file}", on.unwrap_or_default());
    let list = crate::list::lines_of(&of, list, forge).into_any_element();
    let list = match lines {
        0 => list,
        _ => grid
            .build()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(list)
            .into_any_element(),
    };
    let Some(strip) = strip else {
        return list.into_any_element();
    };
    div()
        .id(id(format!("{element_id}-pane")))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(strip)
        .child(list)
        .into_any_element()
}

fn lines_id(element_id: &str) -> String {
    format!("{element_id}-lines")
}

pub(crate) const OF_CHANGE: &str = "forge-diff";
pub(crate) const LINES_OF_CHANGE: &str = "forge-diff-lines";

const STRIP_ROW_H: f32 = 21.;
const STRIP_ROWS: usize = 8;
const STRIP_PAD: f32 = 4.;
pub(crate) const STRIP_ID: &str = "forge-commit-diff-files";

fn file_strip(
    shared: Rc<Reply>,
    (count, goes_on): (usize, bool),
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let (at, _) = crate::ui::components::cursor(forge, STRIP_ID);
    let active = at.min(count.saturating_sub(1));
    let walked = crate::ui::components::walked(forge, STRIP_ID);
    let selected = forge.nav().diff_path.clone();
    let pressed = shared.clone();
    let (list, items) = crate::ui::components::list(
        STRIP_ID,
        say!(files),
        count,
        Some(&forge.strip_scroll),
        forge,
        cx,
        move |forge, index, _, cx| {
            if let Some(path) = file_at(&pressed, index).and_then(path_of) {
                forge.single_file(Some(path), cx)
            }
        },
    );
    let items = items.goes_on(goes_on);
    let list = list
        .flex_none()
        .h(px(
            count.min(STRIP_ROWS) as f32 * STRIP_ROW_H + 2. * STRIP_PAD
        ))
        .px(design::space::SM)
        .py(px(STRIP_PAD))
        .border_b_1()
        .border_color(theme.border);
    let theme = *theme;
    let rows = crate::ui::components::rows(
        "forge-commit-diff-strip",
        count,
        None,
        Some(&forge.strip_scroll),
        move |index| {
            let file = file_at(&shared, index);
            let Some((file, path)) = file.and_then(|file| Some((file, path_of(file)?))) else {
                return div().h(px(STRIP_ROW_H)).into_any_element();
            };
            let label = path_text(&path);
            let shown = selected.as_deref() == Some(path.as_slice());
            let row = div()
                .id(id(format!("forge-commit-diff-file-{label}")))
                .w_full()
                .h(px(STRIP_ROW_H))
                .flex()
                .items_center()
                .gap(design::space::SM)
                .text_size(design::text::SECONDARY)
                .when(shown, |row| row.bg(theme.surface_raised))
                .when(walked && index == active && !shown, |row| {
                    row.bg(theme.hover)
                })
                .aria_selected(shown)
                .aria_label(words::file_said(file))
                .child(crate::ui::bold(label))
                .child(quiet(file_status(file.status), &theme))
                .children(counts(file).map(|counts| quiet(counts, &theme)));
            items
                .item(index, row, Role::ListBoxOption)
                .into_any_element()
        },
    );
    list.child(rows).into_any_element()
}

pub(crate) fn file_at(reply: &Reply, index: usize) -> Option<&FileDiff> {
    match reply {
        Reply::Diff { page, .. } => page.items.get(index),
        _ => None,
    }
}

fn anchors(row: &Painted) -> Vec<Anchor> {
    [(false, row.old), (true, row.new)]
        .into_iter()
        .filter_map(|(new_side, number)| Some((row.path.clone(), new_side, number?)))
        .collect()
}

impl Painted {
    fn banner(kind: Kind, text: String, path: Vec<u8>) -> Painted {
        Painted {
            kind,
            text,
            path,
            old: None,
            new: None,
            line: LineKind::Context,
        }
    }
}

fn file_header(file: &FileDiff) -> String {
    let header = words::file_path(file);
    let status = file_status(file.status);
    match counts(file) {
        Some(counts) => format!("{header} · {status} · {counts}"),
        None => format!("{header} · {status}"),
    }
}

fn counts(file: &FileDiff) -> Option<String> {
    (file.content == Content::Text).then(|| format!("+{} −{}", file.additions, file.deletions))
}

/// What stands about a line that one who walks from line to line is told with it: the file it opens,
/// in its name, and the comments on it, in its description.
struct Around {
    opens: Option<String>,
    notes: Vec<String>,
    /// A line of a change is as tall as each row of the comments that stand among them.
    of_a_change: bool,
}

fn paint_row(
    row: &Painted,
    index: usize,
    commentable: bool,
    active: Option<(usize, bool)>,
    made: Option<(&design::Items, usize)>,
    around: Around,
    theme: &Theme,
) -> AnyElement {
    match row.kind {
        Kind::File => div()
            .id(id(format!("forge-diff-file-{}", path_text(&row.path))))
            .w_full()
            .px(design::space::BLOCK)
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::CAPTION)
            .font_weight(view::FontWeight::MEDIUM)
            .role(Role::Heading)
            .aria_level(3)
            .child(row.text.clone())
            .into_any_element(),
        Kind::Hunk => div()
            .id(id(format!("forge-diff-hunk-{index}")))
            .w_full()
            .px(design::space::BLOCK)
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
            .child(row.text.clone())
            .into_any_element(),
        Kind::Rest => design::reading("forge-diff-rest", row.text.clone(), theme)
            .px(design::space::BLOCK)
            .into_any_element(),
        Kind::Line => line_row(row, index, commentable, active, made, around, theme),
    }
}

fn line_row(
    row: &Painted,
    index: usize,
    commentable: bool,
    active: Option<(usize, bool)>,
    made: Option<(&design::Items, usize)>,
    around: Around,
    theme: &Theme,
) -> AnyElement {
    let said = |new_side: bool| {
        let number = match new_side {
            true => row.new,
            false => row.old,
        };
        let line = number.map(|number| words::line_said(row.line, new_side, number, &row.text));
        design::heard(around.opens.clone().into_iter().chain(line))
    };
    let notes = design::heard(around.notes);
    let (background, colour) = match row.line {
        LineKind::Added => (theme.success_soft, theme.foreground),
        LineKind::Deleted => (theme.danger_soft, theme.foreground),
        LineKind::Context => (theme.background, theme.foreground),
    };
    let marker = match row.line {
        LineKind::Added => "+",
        LineKind::Deleted => "−",
        LineKind::Context => " ",
    };
    let sign = match row.line {
        LineKind::Context => None,
        LineKind::Added | LineKind::Deleted => Some(words::line_kind(row.line)),
    };
    let text = view::design::mono(row.text.clone())
        .flex_1()
        .min_w(px(0.))
        .text_color(colour);
    let text = match commentable {
        true => text.into_any_element(),
        false => {
            let cell = text
                .id(id(format!("forge-diff-text-{index}")))
                .aria_label(said(row.new.is_some()))
                .when(!notes.is_empty(), |cell| {
                    cell.aria_description(notes.clone())
                });
            design::item(cell, Role::GridCell, active.is_some()).into_any_element()
        }
    };
    let cells = usize::from(row.old.is_some());
    let (claimed, walked) = match active {
        Some((cell, walked)) => (Some(cell), walked),
        None => (None, false),
    };
    div()
        .id(id(format!("forge-diff-line-{index}")))
        .w_full()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .px(design::space::BLOCK)
        .bg(background)
        .role(Role::Row)
        .when(around.of_a_change, |body| body.h(ROW_H))
        .child(gutter(
            row,
            false,
            commentable,
            (claimed == Some(0), walked),
            made.map(|(items, line)| (items, line, 0)),
            (said(false), &notes),
            theme,
        ))
        .child(gutter(
            row,
            true,
            commentable,
            (claimed == Some(cells), walked),
            made.map(|(items, line)| (items, line, cells)),
            (said(true), &notes),
            theme,
        ))
        .child(
            div()
                .id(id(format!("forge-diff-sign-{index}")))
                .w(MARKER_W)
                .role(Role::ListMarker)
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .when_some(sign, |marker, sign| marker.aria_label(sign))
                .child(marker),
        )
        .child(text)
        .into_any_element()
}

fn note_row(
    note: &NoteRow,
    composer: Option<&Composer>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let slice = div()
        .flex_1()
        .min_w(px(0.))
        .max_w(NOTE_W)
        .h(ROW_H)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::MD)
        .border_l_1()
        .border_r_1()
        .border_color(theme.border_strong)
        .when(note.first, |slice| slice.border_t_1())
        .when(note.last, |slice| slice.border_b_1());
    let slice = match (&note.kind, composer) {
        (NoteKind::Head(head), _) => slice
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(head.who.clone())
            .when(head.outdated, |slice| {
                slice.child(badge(
                    id(format!("{}-outdated", note.key)),
                    say!(outdated),
                    ladder,
                    theme.warning,
                    theme.warning_soft,
                ))
            }),
        (NoteKind::Text(text), _) => {
            slice.child(div().flex_1().min_w(px(0.)).truncate().child(text.clone()))
        }
        (NoteKind::Field, Some(composer)) => {
            let stage = composer.stage.clone();
            slice.child(
                design::field_box(
                    Input::new(id("forge-comment-body"), &composer.body, say!(line_comment)),
                    &design::POINTER,
                    theme,
                )
                .min_h(ROW_H - px(4.))
                .flex_1()
                .placeholder(say!(what_should_change_here))
                .on_submit(move |_: &(), window: &mut Window, app: &mut App| {
                    stage(&(), window, app)
                }),
            )
        }
        (NoteKind::Error, Some(composer)) => slice.child(
            div()
                .id(id("forge-comment-error"))
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(design::text::SECONDARY)
                .text_color(theme.danger)
                .child(composer.error.clone()),
        ),
        (NoteKind::Actions, Some(composer)) => {
            let (stage, cancel) = (composer.stage.clone(), composer.cancel.clone());
            slice
                .justify_end()
                .line_height(BUTTON_LINE)
                .child(crate::ui::components::button(
                    id("forge-comment-cancel"),
                    say!(cancel),
                    ladder,
                    theme,
                    move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                        cancel(&(), window, app)
                    },
                ))
                .child(
                    crate::ui::components::button(
                        id("forge-comment-save"),
                        say!(stage),
                        ladder,
                        theme,
                        move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                            stage(&(), window, app)
                        },
                    )
                    .kind(design::Kind::Primary),
                )
        }
        (NoteKind::Field | NoteKind::Error | NoteKind::Actions, None) => slice,
    };
    div()
        .id(id(note.key.clone()))
        .w_full()
        .h(ROW_H)
        .flex()
        .pl(GUTTER_W * 2. + MARKER_W + design::space::BLOCK + design::space::SM)
        .pr(design::space::BLOCK)
        .child(slice)
        .into_any_element()
}

fn gutter(
    row: &Painted,
    new_side: bool,
    commentable: bool,
    (active, walked): (bool, bool),
    made: Option<(&design::Items, usize, usize)>,
    (said, notes): (String, &str),
    theme: &Theme,
) -> AnyElement {
    let number = if new_side { row.new } else { row.old };
    let cell = || {
        div()
            .w(GUTTER_W)
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
    };
    let Some(number) = number else {
        return cell().into_any_element();
    };
    let side = if new_side { "new" } else { "old" };
    if !commentable {
        return cell()
            .id(id(format!(
                "forge-gutter-{}-{side}-{number}-cell",
                path_text(&row.path)
            )))
            .role(Role::ListMarker)
            .child(number.to_string())
            .into_any_element();
    }
    let button = div()
        .id(id(format!(
            "forge-gutter-{}-{side}-{number}",
            path_text(&row.path)
        )))
        .w_full()
        .min_h(PRESS_TARGET)
        .flex()
        .items_center()
        .hover(|style| style.bg(theme.accent_soft))
        .when(active && walked, |button| button.bg(theme.accent_soft))
        .aria_label(said)
        .aria_description(design::heard([
            say!(comment_on_this_line).to_owned(),
            notes.to_owned(),
        ]))
        .child(number.to_string());
    let button = match made {
        Some((items, line, at)) => items.cell(line, at, button, Role::Button),
        None => design::item(button, Role::Button, active),
    };
    cell()
        .id(id(format!(
            "forge-gutter-{}-{side}-{number}-cell",
            path_text(&row.path)
        )))
        .role(Role::GridCell)
        .child(button)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, lines: &[&str]) -> FileDiff {
        FileDiff {
            old_path: None,
            new_path: Some(path.as_bytes().to_vec()),
            status: forge::FileStatus::Added,
            old_oid: None,
            new_oid: Some("new".into()),
            old_kind: None,
            new_kind: Some(forge::EntryKind::File),
            old_size: 0,
            new_size: 1,
            content: Content::Text,
            additions: lines.len() as u64,
            deletions: 0,
            hunks: vec![forge::DiffHunk {
                old: forge::LineRange { start: 0, count: 0 },
                new: forge::LineRange {
                    start: 1,
                    count: lines.len() as u64,
                },
                lines: lines
                    .iter()
                    .enumerate()
                    .map(|(i, text)| forge::DiffLine {
                        kind: LineKind::Added,
                        old_line: None,
                        new_line: Some(i as u64 + 1),
                        text: forge::LineText::Utf8(format!("{text}\n")),
                    })
                    .collect(),
            }],
        }
    }

    fn reply(files: Vec<FileDiff>) -> Rc<Reply> {
        Rc::new(Reply::Diff {
            height: 1,
            base: Some("base".into()),
            head: "head".into(),
            total_files: files.len() as u64,
            page: forge::PageResponse {
                height: 1,
                items: files,
                next: None,
            },
        })
    }

    #[test]
    fn rows_are_kept_per_reply() {
        let cache = DiffCache::default();
        let a = reply(vec![file("a.rs", &["one", "a longer line", "three"])]);
        let first = cache.rows(&a, None);
        assert_eq!((first.count, first.lines, first.widest), (5, 3, Some(3)));
        assert!(Rc::ptr_eq(&first, &cache.rows(&a, None)));
        assert!(!Rc::ptr_eq(&first, &cache.rows(&a, Some(b"a.rs".to_vec()))));
        let again = reply(vec![file("a.rs", &["one"])]);
        assert!(!Rc::ptr_eq(&first, &cache.rows(&again, None)));
        cache.drop_unshared();
        assert!(cache.0.borrow().is_some());
        drop(again);
        cache.drop_unshared();
        assert!(cache.0.borrow().is_none());
    }

    #[test]
    fn rows_are_found_by_index() {
        let mut empty = file("b.bin", &[]);
        empty.hunks.clear();
        empty.content = Content::Binary;
        let rows = Rows::layout(
            reply(vec![
                file("a.rs", &["one", "two"]),
                empty,
                file("c.rs", &["three"]),
            ]),
            None,
        );
        assert_eq!((rows.count, rows.lines), (9, 3));
        let texts: Vec<(Kind, String)> = (0..rows.count)
            .map(|index| rows.painted(index))
            .map(|row| (row.kind, row.text))
            .collect();
        assert_eq!(
            texts,
            [
                (Kind::File, "a.rs · added · +2 −0".into()),
                (Kind::Hunk, "@@ -0,0 +1,2 @@".into()),
                (Kind::Line, "one".into()),
                (Kind::Line, "two".into()),
                (Kind::File, "b.bin · added".into()),
                (Kind::Hunk, "Binary file — no lines to show".into()),
                (Kind::File, "c.rs · added · +1 −0".into()),
                (Kind::Hunk, "@@ -0,0 +1,1 @@".into()),
                (Kind::Line, "three".into()),
            ]
        );
        assert_eq!(
            (0..3)
                .map(|line| rows.row_of_line(line))
                .collect::<Vec<_>>(),
            [2, 3, 8]
        );
        assert_eq!(rows.painted(8).path, b"c.rs");
    }

    #[test]
    fn a_note_finds_its_line() {
        let line = |kind, old, new| forge::DiffLine {
            kind,
            old_line: old,
            new_line: new,
            text: forge::LineText::Utf8("x\n".into()),
        };
        let mut edited = file("a.rs", &[]);
        edited.hunks[0].lines = vec![
            line(LineKind::Context, Some(1), Some(1)),
            line(LineKind::Deleted, Some(2), None),
            line(LineKind::Added, None, Some(2)),
        ];
        let rows = Rows::layout(reply(vec![edited, file("b.rs", &["one"])]), None);
        let of = |path: &[u8], new_side, number| rows.row_of_anchor(path, new_side, number);
        assert_eq!(of(b"a.rs", false, 1), Some(2));
        assert_eq!(of(b"a.rs", true, 1), Some(2));
        assert_eq!(of(b"a.rs", false, 2), Some(3));
        assert_eq!(of(b"a.rs", true, 2), Some(4));
        assert_eq!(of(b"a.rs", true, 3), None);
        assert_eq!(of(b"b.rs", true, 1), Some(7));
        assert_eq!(of(b"c.rs", true, 1), None);
        assert_eq!(anchors(&rows.painted(2)).len(), 2, "both gutters");
    }

    fn commented(body: &str) -> Head {
        Head {
            who: "Rae".into(),
            outdated: true,
            body: body.into(),
        }
    }

    #[test]
    fn a_comment_is_heard_in_its_own_lines_and_not_in_the_rows_it_is_drawn_in() {
        let long = format!("{}end", "word ".repeat(30));
        let rows = comment_box("a", commented(&format!("{long}\n\nnext")));
        assert!(rows.len() > 4, "the first line is drawn in several rows");
        let notes = Notes::laid(BTreeMap::from([(2, rows)]));
        let heard = format!("Rae, {}. {long}. next", say!(outdated));
        assert_eq!(design::heard(notes.said_at(2)), heard);
        assert!(notes.said_at(3).is_empty());
    }

    #[test]
    fn note_rows_follow_their_line() {
        let zone = |rows: usize| boxed("n", (0..rows).map(|_| NoteKind::Text(String::new())));
        let notes = Notes::laid(BTreeMap::from([(2, zone(3)), (5, zone(2))]));
        assert_eq!(notes.added(), 5);
        let drawn: Vec<String> = (0..12)
            .map(|index| match notes.slot(index) {
                Slot::Row(row) => format!("r{row}"),
                Slot::Note(note) => note.key.clone(),
            })
            .collect();
        assert_eq!(
            drawn,
            [
                "r0", "r1", "r2", "n-0", "n-1", "n-2", "r3", "r4", "r5", "n-0", "n-1", "r6"
            ]
        );
        for (row, index) in [(0, 0), (2, 2), (3, 6), (5, 8), (6, 11)] {
            assert_eq!(notes.index_of(row), index, "row {row}");
        }
    }

    #[test]
    fn every_note_is_laid_after_its_line() {
        let comment = |key: &str| comment_box(key, commented("one row"));
        let composer = boxed("c", composer_parts(String::new()));
        let mut two = comment("a");
        two.extend(comment("b"));
        let zones = BTreeMap::from([
            (2, two),
            (5, comment("d")),
            (7, composer),
            (8, comment("e")),
        ]);
        let notes = Notes::laid(zones);
        let drawn: Vec<String> = (0..23)
            .map(|index| match notes.slot(index) {
                Slot::Row(row) => format!("r{row}"),
                Slot::Note(note) => note.key.clone(),
            })
            .collect();
        assert_eq!(
            drawn,
            [
                "r0", "r1", "r2", "a-0", "a-1", "b-0", "b-1", "r3", "r4", "r5", "d-0", "d-1", "r6",
                "r7", "c-0", "c-1", "c-2", "c-3", "c-4", "r8", "e-0", "e-1", "r9"
            ]
        );
        assert_eq!(notes.composer, Some(18));
    }

    #[test]
    fn a_note_breaks_between_words() {
        let words = "word ".repeat(30);
        let lines = wrap(&format!("{words}\nnext"));
        assert!(lines.iter().all(|line| line.chars().count() <= NOTE_CHARS));
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(lines.last().map(String::as_str), Some("next"));
        let wide = "\u{d55c}".repeat(NOTE_CHARS / 2 + 1);
        assert_eq!(wrap(&format!("{wide} a")), [wide.clone(), "a".to_owned()]);
    }
}
