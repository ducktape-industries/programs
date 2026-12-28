//! Code and diff rows on the phone (Expo `src/forge/Lines.tsx`; a diff's
//! rows laid out as `src/forge/diff.ts` `paint` does, its cards from
//! `src/forge/DiffList.tsx`): the code in the data face at 12/20 after a
//! 40 gutter, unwrapped, the whole block scrolling sideways as one; a
//! file's head, a published comment, my staged comment and the open
//! composer as cards at the window's width between the lines. A change's
//! file ([`super::diff`]), a commit ([`super::commit`]) and a file of the
//! Code tab ([`super::code`]) draw through it.
//!
//! Reads the rows a page hands it, the review being written (its open
//! composer) and the window's width; writes the composer (Stage, Cancel)
//! and opens one at a pressed gutter number. A page's rows are laid out
//! once and kept ([`Block::laid`]) until what they show changes: a frame
//! goes through the rows on screen, not the file or the diff.
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use view::Rems;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, ListAlignment, ListOffset, ListState, Stateful};

use super::parts::{self, Tint};
use super::review;
use crate::Forge;
use crate::id;
use crate::select::{Published, path_of, reads_on};
use crate::sources::SourceText;
use crate::state::Anchor;
use crate::words::path_text;
use crate::words::{self, file_status, why_no_lines};
use forge_contract::{FileDiff, LineKind, Reply};

const GUTTER: Rems = design::rem(40.);
const MARKER: Rems = design::rem(16.);
const ADVANCE: f32 = 0.6;
const BUTTONS_GAP: Rems = design::space::XXS;
const CARD_ICON: Rems = design::rem(16.);

#[derive(Clone, Copy, Hash)]
pub(super) enum Ground {
    Plain,
    Added,
    Deleted,
    Marked,
}

pub(super) struct Line {
    pub(super) number: Option<u64>,
    pub(super) anchor: Option<Anchor>,
    pub(super) marker: Option<char>,
    pub(super) kind: Option<(LineKind, bool)>,
    pub(super) text: String,
    pub(super) code: Option<(Rc<SourceText>, u32)>,
    pub(super) ground: Ground,
}

impl Line {
    fn said(&self) -> String {
        let number = self.number.unwrap_or_default();
        match self.kind {
            Some((kind, new_side)) => words::line_said(kind, new_side, number, &self.text),
            None => words::code_line(number, &self.text),
        }
    }
}

pub(super) enum Item {
    Head,
    File {
        said: String,
        path: String,
        status: &'static str,
        additions: u64,
        deletions: u64,
    },
    Hunk(String),
    Rest,
    Line(Line),
    Comment(Published),
    Draft {
        anchor: Anchor,
        body: String,
        editable: bool,
    },
    Composer(Anchor),
}

pub(super) type Head = Rc<dyn Fn(&Forge, &mut Context<Forge>) -> AnyElement>;

#[derive(Default, Hash)]
pub(super) struct Notes {
    pub(super) commentable: bool,
    pub(super) published: Vec<Published>,
    pub(super) staged: Vec<(Anchor, String)>,
    pub(super) open: Option<Anchor>,
}

impl Notes {
    fn under(&self, anchor: &Anchor, rows: &mut Vec<Item>) {
        rows.extend(
            self.published
                .iter()
                .filter(|comment| comment.anchor == *anchor)
                .cloned()
                .map(Item::Comment),
        );
        if self.open.as_ref() == Some(anchor) {
            rows.push(Item::Composer(anchor.clone()));
            return;
        }
        if let Some((_, body)) = self.staged.iter().find(|(staged, _)| staged == anchor) {
            rows.push(Item::Draft {
                anchor: anchor.clone(),
                body: body.clone(),
                editable: self.commentable,
            });
        }
    }
}

/// A commit's page: its head, then the diff as far as it is read.
pub(super) fn commit_rows(forge: &Forge, reply: Option<&Reply>) -> Rc<Laid> {
    match reply {
        Some(reply) => diff_of(forge, reply, None, &Notes::default(), true),
        None => (forge.lines).laid("commit", || vec![Item::Head]),
    }
}

/// The rows of the diff in `reply`, or of its one file `only`, and what readers wrote on them.
pub(super) fn diff_rows(
    forge: &Forge,
    reply: &Reply,
    only: Option<&[u8]>,
    notes: &Notes,
) -> Rc<Laid> {
    diff_of(forge, reply, only, notes, false)
}

fn diff_of(
    forge: &Forge,
    reply: &Reply,
    only: Option<&[u8]>,
    notes: &Notes,
    has_head: bool,
) -> Rc<Laid> {
    let Reply::Diff {
        base, head, page, ..
    } = reply
    else {
        return forge.lines.laid(say!(no_diff), Vec::new);
    };
    let read = (page.items.len(), &page.next);
    let what = ("diff", base, head, read, only, notes, has_head);
    forge.lines.laid(what, || {
        let mut rows: Vec<Item> = has_head.then_some(Item::Head).into_iter().collect();
        let is_shown = |file: &&FileDiff| only.is_none() || path_of(file).as_deref() == only;
        for file in page.items.iter().filter(is_shown) {
            file_rows(file, notes, &mut rows);
        }
        if reads_on(page, only) {
            rows.push(Item::Rest);
        }
        rows
    })
}

fn file_rows(file: &FileDiff, notes: &Notes, rows: &mut Vec<Item>) {
    let path = path_of(file).unwrap_or_default();
    rows.push(Item::File {
        said: words::file_said(file),
        path: words::file_path(file),
        status: file_status(file.status),
        additions: file.additions,
        deletions: file.deletions,
    });
    if file.hunks.is_empty() {
        rows.push(Item::Hunk(why_no_lines(file).to_owned()));
        return;
    }
    let texts: Vec<String> = file
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .map(|line| {
            String::from_utf8_lossy(line.text.bytes())
                .trim_end_matches('\n')
                .to_owned()
        })
        .collect();
    let source = Rc::new(SourceText {
        key: format!(
            "diff:{}:{}:{}:{}",
            texts.len(),
            path_text(&path),
            file.old_oid.as_deref().unwrap_or_default(),
            file.new_oid.as_deref().unwrap_or_default(),
        ),
        language: path_text(&path),
        text: texts.join("\n"),
    });
    let mut texts = texts.into_iter();
    let mut at: u32 = 0;
    for hunk in &file.hunks {
        rows.push(Item::Hunk(words::hunk(hunk)));
        for line in &hunk.lines {
            let number = line.new_line.or(line.old_line);
            let anchor: Anchor = (
                path.clone(),
                line.new_line.is_some(),
                number.unwrap_or_default(),
            );
            rows.push(Item::Line(Line {
                number,
                anchor: notes.commentable.then(|| anchor.clone()),
                marker: Some(marker(line.kind)),
                kind: Some((line.kind, line.new_line.is_some())),
                text: texts.next().unwrap_or_default(),
                code: Some((source.clone(), at)),
                ground: match line.kind {
                    LineKind::Added => Ground::Added,
                    LineKind::Deleted => Ground::Deleted,
                    LineKind::Context => Ground::Plain,
                },
            }));
            at += 1;
            notes.under(&anchor, rows);
        }
    }
}

fn marker(kind: LineKind) -> char {
    match kind {
        LineKind::Added => '+',
        LineKind::Deleted => '-',
        LineKind::Context => ' ',
    }
}

pub(super) fn file_lines(
    texts: &[String],
    source: Rc<SourceText>,
    marked: Option<(usize, usize)>,
) -> Vec<Item> {
    texts
        .iter()
        .enumerate()
        .map(|(at, text)| {
            let marked_here =
                marked.is_some_and(|(first, last)| (first..=last).contains(&(at + 1)));
            Item::Line(Line {
                number: Some(at as u64 + 1),
                anchor: None,
                marker: None,
                kind: None,
                text: text.clone(),
                code: Some((source.clone(), at as u32)),
                ground: match marked_here {
                    true => Ground::Marked,
                    false => Ground::Plain,
                },
            })
        })
        .collect()
}

fn cells(line: &str) -> usize {
    line.chars()
        .map(|ch| match ch as u32 {
            0x1100..=0x115f
            | 0x2e80..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe30..=0xfe4f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300.. => 2,
            0x09 => 4,
            _ => 1,
        })
        .sum()
}

/// A page's rows, and what drawing them has to know of every one.
pub(super) struct Laid {
    rows: Vec<Item>,
    files: Vec<usize>,
    signature: u64,
    composer: Option<usize>,
    first_marked: Option<usize>,
    has_markers: bool,
    cells: usize,
}

impl Laid {
    fn of(rows: Vec<Item>) -> Laid {
        let is_file = |row: &Item| matches!(row, Item::File { .. });
        let is_composer = |row: &Item| matches!(row, Item::Composer(_));
        let is_marked =
            |row: &Item| line_of(row).is_some_and(|line| matches!(line.ground, Ground::Marked));
        let has_marker = |row: &Item| line_of(row).is_some_and(|line| line.marker.is_some());
        let files = (rows.iter().enumerate())
            .filter(|(_, row)| is_file(row))
            .map(|(at, _)| at)
            .collect();
        Laid {
            files,
            signature: signature(&rows),
            composer: rows.iter().position(is_composer),
            first_marked: rows.iter().position(is_marked),
            has_markers: rows.iter().any(has_marker),
            cells: widest(&rows),
            rows,
        }
    }

    /// Where each file's row stands.
    pub(super) fn files(&self) -> &[usize] {
        &self.files
    }
}

fn line_of(row: &Item) -> Option<&Line> {
    match row {
        Item::Line(line) => Some(line),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct Block {
    held: RefCell<Option<Held>>,
    laid: RefCell<Option<(u64, Rc<Laid>)>>,
}

struct Held {
    page: u64,
    signature: u64,
    state: ListState,
}

impl Block {
    fn state(&self, page: u64, signature: u64, count: usize, reveal: Option<usize>) -> ListState {
        let mut held = self.held.borrow_mut();
        if let Some(held) = held.as_ref()
            && held.page == page
            && held.signature == signature
        {
            return held.state.clone();
        }
        let kept = held
            .as_ref()
            .filter(|held| held.page == page)
            .map(|held| held.state.logical_scroll_top());
        let state = ListState::new(count, ListAlignment::Top, px(0.));
        let revealed = reveal.map(|at| ListOffset {
            item_ix: at,
            offset_in_item: px(0.),
        });
        if let Some(at) = revealed.or(kept) {
            state.scroll_to(at);
        }
        *held = Some(Held {
            page,
            signature,
            state: state.clone(),
        });
        state
    }

    pub(super) fn scroll_to(&self, at: usize) {
        if let Some(held) = self.held.borrow().as_ref() {
            held.state.scroll_to(ListOffset {
                item_ix: at,
                offset_in_item: px(0.),
            });
        }
    }

    /// The rows of `what`, laid out when it is not what was drawn last.
    pub(super) fn laid(&self, what: impl Hash, rows: impl FnOnce() -> Vec<Item>) -> Rc<Laid> {
        let what = page_of(what);
        let kept = self.laid.borrow().as_ref().and_then(|(held, laid)| {
            let is_shown = *held == what;
            is_shown.then(|| laid.clone())
        });
        kept.unwrap_or_else(|| {
            let laid = Rc::new(Laid::of(rows()));
            *self.laid.borrow_mut() = Some((what, laid.clone()));
            laid
        })
    }

    pub(crate) fn drop_unshown(&self) {
        let mut laid = self.laid.borrow_mut();
        let is_unshown = (laid.as_ref()).is_some_and(|(_, laid)| Rc::strong_count(laid) == 1);
        if is_unshown {
            *laid = None;
        }
    }
}

pub(super) fn page_of(what: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

fn signature(rows: &[Item]) -> u64 {
    let mut hasher = DefaultHasher::new();
    rows.len().hash(&mut hasher);
    for row in rows {
        match row {
            Item::Head => 0.hash(&mut hasher),
            Item::File { path, .. } => path.hash(&mut hasher),
            Item::Hunk(text) => text.hash(&mut hasher),
            Item::Rest => 1.hash(&mut hasher),
            Item::Line(line) => line.number.hash(&mut hasher),
            Item::Comment(comment) => {
                (&comment.anchor, &comment.body, comment.outdated).hash(&mut hasher)
            }
            Item::Draft {
                anchor,
                body,
                editable,
            } => (anchor, body, editable).hash(&mut hasher),
            Item::Composer(anchor) => (1, anchor).hash(&mut hasher),
        }
    }
    hasher.finish()
}

pub(super) struct Shown {
    pub(super) key: &'static str,
    pub(super) page: u64,
    pub(super) rows: Rc<Laid>,
    pub(super) head: Option<Head>,
    pub(super) wrapped: bool,
}

#[derive(Clone, Copy)]
struct Look {
    key: &'static str,
    lead: Pixels,
    window: Pixels,
    wrapped: bool,
    ladder: Ladder,
    theme: Theme,
}

pub(super) fn block(
    shown: Shown,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let Shown {
        key,
        page,
        rows: laid,
        head,
        wrapped,
    } = shown;
    let reveals_mark = (forge.nav().marked.as_ref()).is_some_and(|mark| mark.reveals);
    let composer = laid.composer.map(|at| at.saturating_sub(1));
    let reveal = composer.or(laid.first_marked.filter(|_| reveals_mark));
    let state = (forge.lines).state(page, laid.signature, laid.rows.len(), reveal);
    let marker = match laid.has_markers {
        true => MARKER,
        false => design::space::SM,
    };
    let rem = cx.rem_size();
    let look = Look {
        key,
        lead: (GUTTER + marker).to_pixels(rem),
        window: cx.measure(|size| size.width),
        wrapped,
        ladder: *ladder,
        theme: *theme,
    };
    let width = match wrapped {
        true => look.window,
        false => look.window.max(
            look.lead + advance(laid.cells, ladder, rem) + design::space::BLOCK.to_pixels(rem),
        ),
    };
    let paint =
        cx.processor(
            move |forge: &mut Forge, index: usize, _, cx| match &laid.rows[index] {
                Item::Head => head
                    .as_ref()
                    .map_or_else(|| div().into_any_element(), |head| head(forge, cx)),
                row => draw(row, index, &look, forge, cx),
            },
        );
    let list = view::list(id(format!("{key}-rows")), state, paint).size_full();
    parts::long(div().id(id(key)), ladder, cx)
        .overflow_x_scroll()
        .child(div().w(width).h_full().child(list))
        .into_any_element()
}

fn widest(rows: &[Item]) -> usize {
    rows.iter()
        .filter_map(|row| match row {
            Item::Line(line) => Some(cells(&line.text)),
            Item::Hunk(text) => Some(cells(text)),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

fn advance(cells: usize, ladder: &Ladder, rem: Pixels) -> Pixels {
    ladder.code.size.to_pixels(rem) * (cells as f32 * ADVANCE)
}

fn draw(
    row: &Item,
    index: usize,
    look: &Look,
    forge: &Forge,
    cx: &mut Context<Forge>,
) -> AnyElement {
    match row {
        Item::Head => div().into_any_element(),
        Item::File {
            said,
            path,
            status,
            additions,
            deletions,
        } => file_head(index, (said, path, status), (*additions, *deletions), look)
            .into_any_element(),
        Item::Hunk(text) => hunk_row(index, text, look).into_any_element(),
        Item::Rest => design::reading("forge-diff-rest", say!(reading_rest_of_diff), &look.theme)
            .min_h(look.ladder.row)
            .pl(look.lead)
            .into_any_element(),
        Item::Line(line) => line_row(index, line, look, forge, cx).into_any_element(),
        Item::Comment(comment) => comment_card(index, comment, look).into_any_element(),
        Item::Draft {
            anchor,
            body,
            editable,
        } => draft_card(index, (anchor, *editable), body, look, cx).into_any_element(),
        Item::Composer(_) => composer_card(forge, look, cx).into_any_element(),
    }
}

fn line_row(
    index: usize,
    line: &Line,
    look: &Look,
    forge: &Forge,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let theme = &look.theme;
    let ground = match line.ground {
        Ground::Plain => theme.background,
        Ground::Added => theme.success_soft,
        Ground::Deleted => theme.danger_soft,
        Ground::Marked => theme.accent_soft,
    };
    let handle = line.code.as_ref().and_then(|(source, at)| {
        forge
            .code_sources
            .source(&source.key, &source.language, || source.text.clone())
            .map(|handle| (handle, *at))
    });
    let text = view::StyledText::new(line.text.clone());
    let text = match handle {
        Some((handle, at)) => text.code_line(handle, at),
        None => text,
    };
    let code = div()
        .id(id(format!("{}-code-{index}", look.key)))
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(look.ladder.code)
        .text_color(theme.foreground)
        .whitespace_nowrap()
        .child(text)
        .when(look.wrapped, |code| code.whitespace_normal());
    let (presses, number) = match line.anchor.is_some() {
        true => (Some(gutter(index, line, look, cx)), None),
        false => (None, Some(gutter(index, line, look, cx))),
    };
    let marker = line
        .marker
        .map(|marker| code_cell(marker.to_string(), theme.foreground, look).w(MARKER));
    let words = div()
        .id(id(format!("{}-words-{index}", look.key)))
        .role(Role::Label)
        .aria_label(line.said())
        .flex_1()
        .min_w(px(0.))
        .flex()
        .items_center()
        .children(number)
        .children(marker)
        .when(line.marker.is_none(), |row| row.pl(design::space::SM))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .pr(design::space::BLOCK)
                .child(code),
        );
    div()
        .id(id(format!("{}-line-{index}", look.key)))
        .w_full()
        .min_h(look.ladder.code.line.unwrap_or(look.ladder.code.size))
        .flex()
        .items_center()
        .bg(ground)
        .children(presses)
        .child(words)
}

fn gutter(index: usize, line: &Line, look: &Look, cx: &mut Context<Forge>) -> AnyElement {
    let number = line
        .number
        .map(|number| number.to_string())
        .unwrap_or_default();
    let cell = div()
        .w(GUTTER)
        .flex_none()
        .flex()
        .justify_end()
        .pr(design::space::SM)
        .child(code_cell(number, look.theme.muted, look));
    let Some((path, new_side, at)) = line.anchor.clone() else {
        return cell.into_any_element();
    };
    let open = cx.listener(move |forge, _: &ClickEvent, window, cx| {
        forge.open_comment(path.clone(), new_side, at, window, cx)
    });
    design::dense(cell.id(id(format!("{}-gutter-{index}", look.key))))
        .role(Role::Button)
        .aria_label(words::comment_on(new_side, at))
        .focusable()
        .on_click(open)
        .into_any_element()
}

fn code_cell(text: String, tone: Hsla, look: &Look) -> Div {
    div()
        .flex_none()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(look.ladder.code)
        .text_color(tone)
        .whitespace_nowrap()
        .child(text)
}

fn hunk_row(index: usize, text: &str, look: &Look) -> Stateful<Div> {
    let line = look.ladder.code.line.unwrap_or(look.ladder.code.size);
    div()
        .id(id(format!("{}-hunk-{index}", look.key)))
        .w_full()
        .min_h(line)
        .flex()
        .items_center()
        .pl(look.lead)
        .bg(look.theme.surface)
        .child(
            code_cell(text.to_owned(), look.theme.muted, look).when(look.wrapped, |cell| {
                cell.flex_1().min_w(px(0.)).whitespace_normal()
            }),
        )
}

fn file_head(
    index: usize,
    (said, path, status): (&str, &str, &str),
    (additions, deletions): (u64, u64),
    look: &Look,
) -> Stateful<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    div()
        .id(id(format!("{}-file-{index}", look.key)))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(said.to_owned())
        .w(look.window)
        .min_h(ladder.control)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .map(|head| design::wraps(head, ladder))
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .bg(theme.surface)
        .border_t_1()
        .border_b_1()
        .border_color(theme.border)
        .child(
            design::beside(div())
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.secondary)
                .when(!ladder.narrow, |path| path.line_clamp(2))
                .child(path.to_owned()),
        )
        .child(
            parts::caption(
                parts::delta(&format!("{status} · "), additions, deletions, theme),
                ladder,
                theme,
            )
            .when(!ladder.narrow, Styled::flex_none),
        )
}

fn card(key: String, warn: bool, look: &Look) -> (Stateful<Div>, Div) {
    let theme = &look.theme;
    let under_the_code = match look.ladder.narrow {
        true => design::space::BLOCK,
        false => GUTTER + design::space::SM,
    };
    let outer = div()
        .id(id(key))
        .w(look.window)
        .pl(under_the_code)
        .pr(design::space::BLOCK)
        .py(design::space::SM);
    let inner = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .px(design::space::LG)
        .py(design::space::MD)
        .border_1()
        .border_color(if warn {
            theme.warning
        } else {
            theme.border_strong
        })
        .bg(theme.background);
    (outer, inner)
}

fn comment_card(index: usize, comment: &Published, look: &Look) -> Stateful<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    let (_, new_side, line) = &comment.anchor;
    let side = if *new_side { "new" } else { "old" };
    let head = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .child(comment.author.clone()),
        )
        .child(design::beside(parts::caption(
            say!(
                line_line_side_block_height,
                line,
                side,
                height = comment.height
            ),
            ladder,
            theme,
        )))
        .children(comment.outdated.then(|| {
            parts::badge(
                id(format!("{}-outdated-{index}", look.key)),
                say!(outdated),
                Tint::Warn,
                ladder,
                theme,
            )
        }));
    let (outer, inner) = card(format!("{}-comment-{index}", look.key), false, look);
    let said = words::comment_by(&comment.author, *new_side, *line);
    outer.role(Role::Group).aria_label(said).child(
        inner.child(head).child(
            div()
                .text_type(ladder.secondary)
                .child(comment.body.clone()),
        ),
    )
}

fn draft_card(
    index: usize,
    (anchor, editable): (&Anchor, bool),
    body: &str,
    look: &Look,
    cx: &mut Context<Forge>,
) -> Stateful<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    let (path, new_side, line) = anchor.clone();
    let said = words::comment_by(say!(your_pending_comment), new_side, line);
    let edit = editable.then(|| {
        let open = cx.listener(move |forge, _: &ClickEvent, window, cx| {
            forge.open_comment(path.clone(), new_side, line, window, cx)
        });
        design::icon_button(
            id(format!("{}-draft-edit-{index}", look.key)),
            design::icon("pencil", ladder.icon),
            words::edit_the_comment(new_side, line),
            ladder,
            theme,
            open,
        )
    });
    let head = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .child(design::icon("pencil", CARD_ICON).text_color(theme.muted))
        .child(
            design::beside(div())
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .child(say!(your_pending_comment)),
        )
        .children(edit);
    let (outer, inner) = card(format!("{}-draft-{index}", look.key), true, look);
    outer.role(Role::Group).aria_label(said).child(
        inner
            .child(head)
            .child(div().text_type(ladder.secondary).child(body.to_owned())),
    )
}

fn composer_card(forge: &Forge, look: &Look, cx: &mut Context<Forge>) -> Stateful<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    let (outer, inner) = card(format!("{}-composer", look.key), true, look);
    let Some((open, error)) = forge
        .review()
        .and_then(|review| Some((review.open.as_ref()?, review::refusal(review).to_owned())))
    else {
        return outer;
    };
    let head = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .child(design::icon("pencil", CARD_ICON).text_color(theme.foreground))
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .child(say!(your_pending_comment)),
        )
        .child(parts::badge(
            id("forge-comment-reviewing"),
            say!(reviewing),
            Tint::Warn,
            ladder,
            theme,
        ));
    let field = Textarea::new(id("forge-comment-body"), &open.body, say!(comment))
        .placeholder(say!(what_should_change_here));
    let field = design::field(field, ladder, theme)
        .when(!error.is_empty(), |field| field.problem(error.clone()));
    let cancel = cx.listener(|forge, _: &ClickEvent, window, cx| forge.discard_comment(window, cx));
    let stage = cx.listener(|forge, _: &ClickEvent, window, cx| forge.stage_comment(window, cx));
    let buttons = design::wraps(div().flex().gap(BUTTONS_GAP), ladder)
        .justify_end()
        .child(
            design::button(
                id("forge-comment-cancel"),
                say!(cancel),
                ladder,
                theme,
                cancel,
            )
            .small()
            .kind(Kind::Quiet),
        )
        .child(
            design::button(id("forge-comment-stage"), say!(stage), ladder, theme, stage).small(),
        );
    outer.child(inner.child(head).child(field).child(buttons))
}

#[cfg(test)]
mod tests {
    use super::{Block, Item, cells};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn rows_are_laid_out_once_until_what_they_show_changes() {
        let (block, made) = (Block::default(), Cell::new(0));
        let lay = |what: u8| {
            block.laid(what, || {
                made.set(made.get() + 1);
                vec![Item::Head]
            })
        };
        let first = lay(1);
        assert!(Rc::ptr_eq(&first, &lay(1)));
        assert_eq!(made.get(), 1);
        block.drop_unshown();
        assert!(Rc::ptr_eq(&first, &lay(1)), "a frame still shows it");
        drop(lay(2));
        block.drop_unshown();
        drop(lay(2));
        assert_eq!(made.get(), 3, "one nothing shows is not kept");
    }

    #[test]
    fn a_wide_character_takes_two_cells_and_a_tab_four() {
        assert_eq!(cells("abc"), 3);
        assert_eq!(cells("한글"), 4);
        assert_eq!(cells("\tx"), 5);
    }
}
