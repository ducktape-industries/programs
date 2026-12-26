//! One text model. The host's editing engine owns a field's text; the view
//! holds a copy that follows every [`TextChange`] and asks for edits with
//! [`WidgetCommand::Replace`](crate::WidgetCommand::Replace) against the
//! `revision` it has seen, or puts in what somebody else wrote with
//! [`WidgetCommand::TakeIn`](crate::WidgetCommand::TakeIn), which the writer's
//! undo leaves alone. The host rebases a stale ask over what was typed
//! since, so no key waits on the view and nothing typed is lost.
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Bytes `start..end` of a field's text; a caret when empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

impl TextRange {
    pub fn caret(at: usize) -> Self {
        Self {
            start: at as u32,
            end: at as u32,
        }
    }

    pub fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

impl From<Range<usize>> for TextRange {
    fn from(range: Range<usize>) -> Self {
        Self {
            start: range.start as u32,
            end: range.end as u32,
        }
    }
}

/// One edit the engine made: `range` of the text before it became `len`
/// bytes. The host's edit log is these, each at the revision it made, and
/// each [`TextChange`] carries the one that made its revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub range: TextRange,
    pub len: u32,
}

impl Edit {
    fn shift(self, offset: u32) -> u32 {
        offset - self.range.end + self.range.start + self.len
    }

    /// Where an offset read before this edit stands after it, as a place
    /// before anything inserted exactly there: one at or before the edit's
    /// start stays; one at or after its end moves with the text; one inside
    /// the replaced span lands after the replacement.
    pub fn map(self, offset: u32) -> u32 {
        if offset <= self.range.start {
            offset
        } else if offset >= self.range.end {
            self.shift(offset)
        } else {
            self.range.start + self.len
        }
    }

    /// The same, as a place after anything inserted exactly there: only an
    /// offset before the edit's start stays.
    pub fn map_after(self, offset: u32) -> u32 {
        if offset < self.range.start {
            offset
        } else if offset >= self.range.end {
            self.shift(offset)
        } else {
            self.range.start + self.len
        }
    }

    /// What stands of `piece`, a span of the text before this edit, after
    /// it: the part before the replaced span as it was, the part after it
    /// moved with the text. The part the edit replaced is gone, and what it
    /// inserted was never the piece's.
    pub fn cut(self, piece: TextRange) -> impl Iterator<Item = TextRange> {
        let before = (piece.start < self.range.start).then(|| TextRange {
            start: piece.start,
            end: piece.end.min(self.range.start),
        });
        let after = (piece.end > self.range.end).then(|| TextRange {
            start: self.shift(piece.start.max(self.range.end)),
            end: self.shift(piece.end),
        });
        before.into_iter().chain(after)
    }
}

/// One place somebody else wrote: `text`, an atomic span when `token` names it, in place of `range`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakenEdit {
    pub range: TextRange,
    pub text: String,
    pub token: Option<String>,
}

impl Edit {
    fn map_ahead(self, offset: u32) -> u32 {
        if offset <= self.range.start {
            offset
        } else if offset <= self.range.end {
            self.range.start
        } else {
            self.shift(offset)
        }
    }

    /// This edit and `next`, made in the text it left, as the one edit that covers both.
    pub fn then(self, next: Edit) -> Edit {
        let made = self.range.start + self.len;
        let end = made.max(next.range.end);
        let start = self.range.start.min(next.range.start);
        Edit {
            range: TextRange {
                start,
                end: self.range.end + (end - made),
            },
            len: end - start - (next.range.end - next.range.start) + next.len,
        }
    }
}

impl TakenEdit {
    pub fn edit(&self) -> Edit {
        Edit {
            range: self.range,
            len: self.text.len() as u32,
        }
    }

    pub fn is_nothing(&self) -> bool {
        self.range.is_empty() & self.text.is_empty()
    }

    fn over(self, since: &[Edit]) -> Vec<TakenEdit> {
        let at = (since.iter()).fold(self.range.start, |at, edit| edit.map_ahead(at));
        let standing = Some(self.range).filter(|range| !range.is_empty());
        let standing = since.iter().fold(Vec::from_iter(standing), |pieces, edit| {
            let cut = pieces.into_iter().flat_map(|piece| edit.cut(piece));
            cut.collect()
        });
        let end =
            (standing.first().filter(|piece| piece.start == at)).map_or(at, |piece| piece.end);
        let rest = standing.into_iter().filter(|piece| piece.start > at);
        let words = TakenEdit {
            range: TextRange { start: at, end },
            ..self
        };
        let taken_out = rest.map(|range| TakenEdit {
            range,
            text: String::new(),
            token: None,
        });
        std::iter::once(words).chain(taken_out).collect()
    }
}

/// What somebody else wrote in an older text, carried over the edits made `since`, oldest first: of
/// their ranges only what stood when it was read is taken out, and where the writer typed at a place
/// of theirs their words stand ahead of his.
pub fn rebase_taken(taken: Vec<TakenEdit>, since: &[Edit]) -> Vec<TakenEdit> {
    let carried = taken.into_iter().flat_map(|taken| taken.over(since));
    carried.filter(|taken| !taken.is_nothing()).collect()
}

/// `text` with `taken` put in, each at its place in `text`, unless one of the places is off it.
pub fn put_in(text: &str, taken: &[TakenEdit]) -> Option<String> {
    let mut words = text.to_owned();
    for edit in taken.iter().rev() {
        words.get(edit.range.range())?;
        words.replace_range(edit.range.range(), &edit.text);
    }
    Some(words)
}

/// A `Replace` read at an older text, carried over the edits made since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rebased {
    /// The span of the text as it stands that the replacement covers: from
    /// the first byte the view read that still stands to the last.
    pub range: TextRange,
    /// The bytes inside `range` typed since the view read, in order: not
    /// the view's to replace, they stay, after its text.
    pub kept: Vec<TextRange>,
    /// Where the cursor the view gave, in the text after its own edit,
    /// stands once the replacement has landed.
    pub cursor: TextRange,
}

impl Rebased {
    /// What goes in place of `range`: the view's `text`, then what was
    /// typed into the span since, as it reads in `current`.
    pub fn replacement(&self, current: &str, text: &str) -> String {
        let mut replacement = text.to_owned();
        for kept in &self.kept {
            replacement.push_str(current.get(kept.range()).unwrap_or_default());
        }
        replacement
    }
}

/// A `Replace` read at an older text, carried over the `edits` made since,
/// oldest first: the ask replaces only the bytes that existed when the
/// view read, so a letter typed into the span since stays. The cursor is
/// the one the view gave in the text after the replace's own edit of
/// `len` bytes.
pub fn rebase(
    range: TextRange,
    len: usize,
    cursor: TextRange,
    edits: impl IntoIterator<Item = Edit> + Clone,
) -> Rebased {
    let len = len as u32;
    let map = |offset: u32| {
        edits
            .clone()
            .into_iter()
            .fold(offset, |at, edit| edit.map(at))
    };
    let map_after = |offset: u32| {
        edits
            .clone()
            .into_iter()
            .fold(offset, |at, edit| edit.map_after(at))
    };
    let mut pieces = if range.is_empty() {
        Vec::new()
    } else {
        vec![range]
    };
    for edit in edits.clone() {
        pieces = pieces
            .into_iter()
            .flat_map(|piece| edit.cut(piece))
            .collect();
    }
    let (covered, kept) = match (pieces.first(), pieces.last()) {
        (Some(first), Some(last)) => (
            TextRange {
                start: first.start,
                end: last.end,
            },
            pieces
                .windows(2)
                .map(|pair| TextRange {
                    start: pair[0].end,
                    end: pair[1].start,
                })
                .collect(),
        ),
        _ => {
            let at = match range.is_empty() {
                true => map(range.start),
                false => map_after(range.start),
            };
            (TextRange::caret(at as usize), Vec::new())
        }
    };
    let removed: u32 = pieces.iter().map(|piece| piece.end - piece.start).sum();
    let own_end = range.start + len;
    let place = |at: u32| {
        if at >= own_end {
            (map_after(range.end + (at - own_end)) + len).saturating_sub(removed)
        } else if at >= range.start {
            covered.start + (at - range.start)
        } else {
            map(at)
        }
    };
    Rebased {
        range: covered,
        kept,
        cursor: TextRange {
            start: place(cursor.start),
            end: place(cursor.end),
        },
    }
}

/// An atomic span of a field's text (a mention): the engine moves over,
/// selects and deletes it whole. `id` is what the span means to the view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextToken {
    pub range: TextRange,
    pub id: String,
}

// A token whose id starts with `CHIP` is a chip, a fixed prefix of its field (a folder before a
// name): a host that draws chips pads it and lays a fill under it. Any other token (a mention) is
// drawn as its text.
pub const CHIP: &str = "chip:";

/// An inline style the host draws over a span of a field's text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextMark {
    pub range: TextRange,
    pub mark: Mark,
}

/// What a [`TextMark`] draws.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mark {
    /// Bold.
    Strong,
    /// Italic.
    Emphasis,
    /// Inline code, on a fill.
    Code,
    /// Struck through.
    Strikethrough,
    /// A link to its target.
    Link(String),
    /// Words a comment hangs on, a light fill, stronger while chosen.
    Comment { chosen: bool },
    /// Words a find matched, or the ones a field open beside them asks about: drawn by the host,
    /// never reported back, stronger on the current one.
    Found { current: bool },
    /// Lines of code: the host draws one box round every line the range touches, its ends included, so
    /// that the lines markup stands on belong to it, and colours the range as `language` (none when
    /// empty).
    CodeBlock { language: String },
}

impl Mark {
    pub fn grows_at_end(&self) -> bool {
        matches!(self, Mark::Strong | Mark::Emphasis | Mark::Strikethrough)
    }

    pub fn reported(&self) -> bool {
        !matches!(self, Mark::Found { .. })
    }
}

impl Edit {
    pub fn carry(self, mark: &TextMark) -> Option<TextMark> {
        let start = self.map_after(mark.range.start);
        let end = match mark.mark.grows_at_end() {
            true => self.map_after(mark.range.end),
            false => self.map(mark.range.end),
        };
        (start < end).then(|| TextMark {
            range: TextRange { start, end },
            mark: mark.mark.clone(),
        })
    }
}

pub fn carry_marks(marks: &[TextMark], edits: impl IntoIterator<Item = Edit>) -> Vec<TextMark> {
    let mut marks = marks.to_vec();
    for edit in edits {
        marks = marks.iter().filter_map(|mark| edit.carry(mark)).collect();
    }
    marks
}

/// Markup over `span` of a field's text: while no end of the selection lies in `span`, its
/// ends included, the host lays out each hidden range as its `shown` text, and while one
/// does, as itself. Either way the host draws the markup faint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextConceal {
    pub span: TextRange,
    pub hidden: Vec<TextHidden>,
}

/// Markup a [`TextConceal`] hides, and what the host draws in its place: nothing when empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextHidden {
    pub range: TextRange,
    pub shown: String,
}

impl TextConceal {
    pub fn revealed_by(&self, selection: TextRange) -> bool {
        let in_span = |offset: u32| (self.span.start..=self.span.end).contains(&offset);
        in_span(selection.start) | in_span(selection.end)
    }
}

impl Edit {
    pub fn carry_conceal(self, conceal: &TextConceal) -> Option<TextConceal> {
        let edits_markup = conceal.hidden.iter().any(|hidden| {
            (self.range.start < hidden.range.end) & (self.range.end > hidden.range.start)
        });
        if edits_markup {
            return None;
        }
        let carried = |range: TextRange| TextRange {
            start: self.map_after(range.start),
            end: self.map(range.end),
        };
        let span = carried(conceal.span);
        let hidden = (conceal.hidden.iter())
            .map(|hidden| TextHidden {
                range: carried(hidden.range),
                shown: hidden.shown.clone(),
            })
            .collect();
        (span.start < span.end).then_some(TextConceal { span, hidden })
    }
}

pub fn carry_conceal(
    conceal: &[TextConceal],
    edits: impl IntoIterator<Item = Edit>,
) -> Vec<TextConceal> {
    let mut conceal = conceal.to_vec();
    for edit in edits {
        conceal = conceal
            .iter()
            .filter_map(|piece| edit.carry_conceal(piece))
            .collect();
    }
    conceal
}

/// Where the caret must stand for an [`EdgeClaim`] to take its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    /// A caret before the first byte, nothing selected.
    Start,
    /// A caret after the last byte, nothing selected.
    End,
    /// A caret on the field's first visual row.
    FirstRow,
    /// A caret on the field's last visual row.
    LastRow,
}

/// A key the view hears instead of the engine only while the caret stands at `edge`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeClaim {
    pub claim: KeyClaim,
    pub edge: Edge,
}

impl EdgeClaim {
    pub fn holds(&self, text: &str, cursor: TextRange, on_row: impl FnOnce(Edge) -> bool) -> bool {
        let caret = cursor.is_empty();
        match self.edge {
            Edge::Start => caret & (cursor.start == 0),
            Edge::End => caret & (cursor.end as usize == text.len()),
            Edge::FirstRow | Edge::LastRow => caret & on_row(self.edge),
        }
    }

    pub fn frees_an_engine_key(&self) -> bool {
        use crate::keyboard::{Key, Named};
        matches!(
            (&self.claim.key, self.edge),
            (Key::Named(Named::Backspace), Edge::Start) | (Key::Named(Named::Delete), Edge::End)
        )
    }
}

pub fn validate_marks(value: &str, marks: &[TextMark]) -> Result<(), &'static str> {
    for mark in marks {
        let range = mark.range;
        let on_text = (range.start < range.end)
            & value.is_char_boundary(range.start as usize)
            & value.is_char_boundary(range.end as usize);
        if !on_text {
            return Err("field mark is off its text");
        }
    }
    Ok(())
}

pub fn validate_conceal(
    value: &str,
    tokens: &[TextToken],
    conceal: &[TextConceal],
) -> Result<(), &'static str> {
    let on_text = |range: TextRange| {
        (range.start < range.end)
            & value.is_char_boundary(range.start as usize)
            & value.is_char_boundary(range.end as usize)
    };
    let mut hidden: Vec<TextRange> = Vec::new();
    for piece in conceal {
        if !on_text(piece.span) {
            return Err("concealed span is off its text");
        }
        for markup in &piece.hidden {
            let within =
                (markup.range.start >= piece.span.start) & (markup.range.end <= piece.span.end);
            if !(on_text(markup.range) & within) {
                return Err("concealed markup is off its span");
            }
            hidden.push(markup.range);
        }
    }
    let over_a_token = hidden.iter().any(|markup| {
        (tokens.iter())
            .any(|token| (markup.start < token.range.end) & (markup.end > token.range.start))
    });
    if over_a_token {
        return Err("concealed markup is over a token");
    }
    hidden.sort_by_key(|range| range.start);
    match hidden.windows(2).any(|pair| pair[1].start < pair[0].end) {
        true => Err("concealed markup overlaps"),
        false => Ok(()),
    }
}

pub fn validate_edge_claims(claims: &[EdgeClaim]) -> Result<(), &'static str> {
    let refused = |claim: &EdgeClaim| claim.claim.engine_owned() & !claim.frees_an_engine_key();
    match claims.iter().any(refused) {
        true => Err("field claims a key the engine owns at that edge"),
        false => Ok(()),
    }
}

/// A key the view hears (`on_key`) instead of the engine, matched after
/// IME processing against the key's state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyClaim {
    pub key: crate::keyboard::Key,
    pub modifiers: gpui::Modifiers,
    /// Add the host platform's command modifier (platform on macOS, control elsewhere).
    pub command: bool,
}

impl KeyClaim {
    pub fn matches(&self, key: &crate::keyboard::KeyState, macos: bool) -> bool {
        let mut modifiers = self.modifiers;
        if self.command {
            if macos {
                modifiers.platform = true;
            } else {
                modifiers.control = true;
            }
        }
        self.key == key.key && modifiers == key.modifiers
    }

    /// The engine's own keys, which no view claims: Backspace, Delete and
    /// the undo and redo chords, under the command key or either modifier it
    /// stands for. Editing and history are the engine's. Tab writes an
    /// indent unless a field claims it, which a host reads from
    /// [`crate::TAB_CLAIM_LEVEL`]; after Escape it leaves the field all the
    /// same.
    pub fn engine_owned(&self) -> bool {
        use crate::keyboard::{Key, Named};
        match &self.key {
            Key::Named(Named::Backspace | Named::Delete) => true,
            Key::Character(character) => {
                (self.command || self.modifiers.control || self.modifiers.platform)
                    && matches!(character.to_ascii_lowercase().as_str(), "z" | "y")
            }
            _ => false,
        }
    }
}

/// The host's word on a field's text: the whole text as the engine holds it
/// at `revision`, the view's `generation` that text is a document of, the
/// edit that made that revision from the text before it, its cursor, the
/// span an IME is still composing in, and the atomic spans where they now
/// lie. The edit is told, not left for the view to diff out: two texts
/// cannot say which of two equal bytes went. What others wrote in several
/// places lands as one edit that covers them. It is `None` when only the
/// cursor or the preedit moved, and when the change is the adopt of
/// `generation`: a new document in the field, not an edit of the old one,
/// so nothing the view holds in the new document's bytes moves with it.
///
/// `by` is who made it, which two texts cannot say either: an undo of a
/// deletion reads as the typing of what was deleted. It is `None` from a
/// host below [`crate::CODE_BLOCK_LEVEL`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextChange {
    pub generation: u64,
    pub revision: u64,
    pub edit: Option<Edit>,
    pub text: String,
    pub cursor: TextRange,
    pub preedit: Option<TextRange>,
    pub tokens: Vec<TextToken>,
    #[serde(default)]
    pub marks: Option<Vec<TextMark>>,
    #[serde(default)]
    pub by: Option<ChangedBy>,
}

/// Who changed a field: the writer's `Hand` (what they typed, composed,
/// pasted, cut or dropped, and where they put the caret), the `History` an
/// undo or a redo replays, or the `View`, by a [`crate::WidgetCommand`] or
/// a new document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangedBy {
    Hand,
    History,
    View,
}

pub fn validate_field(
    value: &str,
    cursor: TextRange,
    tokens: &[TextToken],
    claims: &[KeyClaim],
) -> Result<(), &'static str> {
    if u32::try_from(value.len()).is_err() {
        return Err("field text is longer than a u32 offset reaches");
    }
    let on_text = |range: TextRange| {
        range.start <= range.end
            && value.is_char_boundary(range.start as usize)
            && value.is_char_boundary(range.end as usize)
    };
    if !on_text(cursor) {
        return Err("field cursor is off its text");
    }
    let mut last = 0;
    for token in tokens {
        let range = token.range;
        if range.start < last || range.is_empty() || !on_text(range) {
            return Err("field token is off its text");
        }
        if token.id.is_empty() {
            return Err("field token id is empty");
        }
        last = range.end;
    }
    if claims.iter().any(KeyClaim::engine_owned) {
        return Err("field claims a key the engine owns");
    }
    Ok(())
}

/// The one span of `before` that `after` rewrote, and what it reads now:
/// the host's edit log is built from it. Equal blocks are compared first,
/// so a letter typed into a long text costs its neighbourhood, not the text.
pub fn changed_span(before: &str, after: &str) -> Option<(TextRange, String)> {
    if before == after {
        return None;
    }
    let (b, a) = (before.as_bytes(), after.as_bytes());
    let limit = b.len().min(a.len());
    let mut start = 0;
    while start + 64 <= limit && b[start..start + 64] == a[start..start + 64] {
        start += 64;
    }
    while start < limit && b[start] == a[start] {
        start += 1;
    }
    while !(before.is_char_boundary(start) && after.is_char_boundary(start)) {
        start -= 1;
    }
    let limit = limit - start;
    let mut suffix = 0;
    while suffix + 64 <= limit
        && b[b.len() - suffix - 64..b.len() - suffix] == a[a.len() - suffix - 64..a.len() - suffix]
    {
        suffix += 64;
    }
    while suffix < limit && b[b.len() - suffix - 1] == a[a.len() - suffix - 1] {
        suffix += 1;
    }
    while !(before.is_char_boundary(b.len() - suffix) && after.is_char_boundary(a.len() - suffix)) {
        suffix -= 1;
    }
    Some((
        TextRange::from(start..b.len() - suffix),
        after[start..a.len() - suffix].to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(before: &str, after: &str) -> Option<(Range<usize>, String)> {
        changed_span(before, after).map(|(range, text)| (range.range(), text))
    }

    #[test]
    fn the_changed_span_is_the_smallest_on_character_boundaries() {
        assert_eq!(span("say word now", "say x now"), Some((4..8, "x".into())));
        assert_eq!(span("abc", "abc"), None);
        assert_eq!(span("", "abc"), Some((0..0, "abc".into())));
        assert_eq!(span("abc", ""), Some((0..3, String::new())));
        assert_eq!(span("aé", "aè"), Some((1..3, "è".into())));
        assert_eq!(span("é", "e"), Some((0..2, "e".into())));
        let long = "x".repeat(10_000);
        assert_eq!(
            span(&long, &format!("{long}y")),
            Some((10_000..10_000, "y".into()))
        );
        assert_eq!(span("aaa", "aaaa"), Some((3..3, "a".into())));
    }

    #[test]
    fn a_stale_replace_is_carried_over_the_edits_made_since() {
        let edit = |range: Range<usize>, len| Edit {
            range: range.into(),
            len,
        };
        let at = |range: Range<usize>, len, cursor, edits: &[Edit]| {
            let rebased = rebase(range.into(), len, TextRange::caret(cursor), edits.to_vec());
            (
                rebased.range.range(),
                rebased
                    .kept
                    .iter()
                    .map(|kept| (kept.start as usize, kept.end as usize))
                    .collect::<Vec<_>>(),
                rebased.cursor.range(),
            )
        };
        assert_eq!(at(0..5, 0, 0, &[edit(5..5, 1)]), (0..5, vec![], 1..1));
        assert_eq!(at(0..5, 0, 0, &[edit(0..0, 1)]), (1..6, vec![], 1..1));
        assert_eq!(at(0..5, 0, 0, &[edit(3..3, 1)]), (0..6, vec![(3, 4)], 1..1));
        assert_eq!(
            rebase(
                TextRange::from(0..5),
                0,
                TextRange::caret(0),
                [edit(3..3, 1)]
            )
            .replacement("helxlo", ""),
            "x"
        );
        assert_eq!(at(0..5, 0, 0, &[edit(2..4, 1)]), (0..4, vec![(2, 3)], 1..1));
        assert_eq!(at(7..7, 1, 8, &[edit(4..7, 6)]), (10..10, vec![], 11..11));
        assert_eq!(at(4..7, 6, 10, &[edit(7..7, 1)]), (4..7, vec![], 11..11));
        assert_eq!(
            at(7..7, 1, 8, &[edit(7..7, 1), edit(4..7, 6)]),
            (10..10, vec![], 12..12)
        );
        assert_eq!(at(5..5, 2, 7, &[edit(2..2, 2)]), (7..7, vec![], 9..9));
        assert_eq!(at(2..4, 1, 3, &[edit(1..6, 2)]), (3..3, vec![], 4..4));
        assert_eq!(at(2..4, 1, 3, &[edit(9..9, 3)]), (2..4, vec![], 3..3));
    }

    fn taken(range: Range<usize>, text: &str) -> TakenEdit {
        TakenEdit {
            range: range.into(),
            text: text.into(),
            token: None,
        }
    }

    fn made(text: &str, range: Range<usize>, words: &str) -> (Edit, String) {
        let edit = taken(range, words);
        (edit.edit(), put_in(text, &[edit]).expect("on the text"))
    }

    #[test]
    fn what_others_wrote_leaves_what_was_typed_since() {
        let warm = [taken(4..8, "warm"), taken(12..12, " here")];
        let (typed, now) = made("the cold day", 6..6, "xx");
        assert_eq!(now, "the coxxld day");
        let carried = rebase_taken(warm.to_vec(), &[typed]);
        assert_eq!(
            carried,
            [
                taken(4..6, "warm"),
                taken(8..10, ""),
                taken(14..14, " here")
            ]
        );
        assert_eq!(put_in(&now, &carried).unwrap(), "the warmxx day here");
        let (typed, now) = made("the cold day", 4..4, "x");
        let carried = rebase_taken(warm.to_vec(), &[typed]);
        assert_eq!(put_in(&now, &carried).unwrap(), "the warmx day here");
        let (typed, now) = made("the cold day", 0..12, "x");
        let carried = rebase_taken(warm.to_vec(), &[typed]);
        assert_eq!(carried, [taken(0..0, "warm"), taken(0..0, " here")]);
        assert_eq!(put_in(&now, &carried).unwrap(), "warm herex");
        let (typed, _) = made("the cold day", 4..8, "");
        assert_eq!(rebase_taken(vec![taken(5..7, "")], &[typed]), []);
        assert!(rebase_taken(vec![taken(5..5, "")], &[]).is_empty());
        assert_eq!(put_in("é", &[taken(1..2, "x")]), None);
        assert_eq!(put_in("ab", &[taken(1..3, "x")]), None);
    }

    fn every_edit(text: &str, words: &'static str) -> Vec<(Edit, String)> {
        let ends = move |start| (start..=text.len()).map(move |end| start..end);
        (0..=text.len())
            .flat_map(ends)
            .flat_map(|range| ["", words].map(|words| made(text, range.clone(), words)))
            .collect()
    }

    #[test]
    fn every_place_others_wrote_keeps_its_order_and_every_typed_letter_stays() {
        let text = "abcd";
        let places = [(0..1, 2..2), (0..2, 3..4), (1..1, 2..3), (1..3, 4..4)];
        for (first, second) in places {
            let others = vec![taken(first, "1"), taken(second, "2")];
            for (typed, now) in every_edit(text, "x") {
                for (again, last) in every_edit(&now, "y") {
                    let carried = rebase_taken(others.clone(), &[typed, again]);
                    let is_in_order = carried.is_sorted_by_key(|edit| edit.range.start);
                    let apart =
                        (carried.windows(2)).all(|pair| pair[0].range.end <= pair[1].range.start);
                    assert!(is_in_order & apart, "{carried:?}");
                    let landed = put_in(&last, &carried).unwrap();
                    let keeps = |of: &str, letters: &[char]| -> String {
                        of.chars()
                            .filter(|letter| letters.contains(letter))
                            .collect()
                    };
                    assert_eq!(keeps(&landed, &['1', '2']), "12", "{last} {landed}");
                    assert_eq!(
                        keeps(&landed, &['x', 'y']),
                        keeps(&last, &['x', 'y']),
                        "{last} {landed}"
                    );
                }
            }
        }
    }

    #[test]
    fn two_edits_in_a_row_are_covered_by_one() {
        let text = "abcd";
        for (first, now) in every_edit(text, "xyz") {
            for (next, last) in every_edit(&now, "12") {
                let both = first.then(next);
                let (start, len) = (both.range.start as usize, both.len as usize);
                let words = &last[start..start + len];
                let covered = taken(both.range.range(), words);
                assert_eq!(
                    put_in(text, &[covered]).unwrap(),
                    last,
                    "{first:?} {next:?}"
                );
            }
        }
    }

    #[test]
    fn a_field_is_valid_on_its_own_text_and_claims_no_engine_key() {
        use crate::keyboard::{Key, Named};
        let claim = |key| KeyClaim {
            key,
            modifiers: Default::default(),
            command: false,
        };
        let token = |start, end| TextToken {
            range: TextRange::from(start..end),
            id: "<@1>".into(),
        };
        assert_eq!(
            validate_field("hi @al", TextRange::caret(6), &[token(3, 6)], &[]),
            Ok(())
        );
        assert_eq!(
            validate_field("é", TextRange::caret(1), &[], &[]),
            Err("field cursor is off its text")
        );
        assert_eq!(
            validate_field(
                "abcd",
                TextRange::caret(0),
                &[token(2, 4), token(0, 2)],
                &[]
            ),
            Err("field token is off its text")
        );
        assert_eq!(
            validate_field(
                "abcd",
                TextRange::caret(0),
                &[token(0, 3), token(2, 4)],
                &[]
            ),
            Err("field token is off its text")
        );
        for owned in [Named::Backspace, Named::Delete] {
            assert_eq!(
                validate_field("", TextRange::default(), &[], &[claim(Key::Named(owned))]),
                Err("field claims a key the engine owns"),
                "{owned:?}"
            );
        }
        let undo = KeyClaim {
            command: true,
            ..claim(Key::Character("z".into()))
        };
        assert!(undo.engine_owned());
        for (control, platform, shift) in [
            (true, false, false),
            (false, true, false),
            (true, false, true),
        ] {
            let modifiers = gpui::Modifiers {
                control,
                platform,
                shift,
                ..Default::default()
            };
            let chord = KeyClaim {
                modifiers,
                ..claim(Key::Character("z".into()))
            };
            assert!(chord.engine_owned(), "{modifiers:?}");
        }
        assert!(!claim(Key::Character("z".into())).engine_owned());
        for given_up in [Named::Enter, Named::Tab] {
            let claims = [claim(Key::Named(given_up))];
            let taken = validate_field("", TextRange::default(), &[], &claims);
            assert_eq!(taken, Ok(()), "{given_up:?}");
        }
    }

    fn mark(start: u32, end: u32, mark: Mark) -> TextMark {
        TextMark {
            range: TextRange { start, end },
            mark,
        }
    }

    fn typed(at: u32, len: u32) -> Edit {
        Edit {
            range: TextRange::caret(at as usize),
            len,
        }
    }

    #[test]
    fn a_mark_takes_what_is_typed_inside_it_and_at_its_end_only_when_it_grows_there() {
        let bold = mark(2, 6, Mark::Strong);
        assert_eq!(typed(4, 1).carry(&bold), Some(mark(2, 7, Mark::Strong)));
        assert_eq!(typed(6, 1).carry(&bold), Some(mark(2, 7, Mark::Strong)));
        assert_eq!(typed(2, 1).carry(&bold), Some(mark(3, 7, Mark::Strong)));
        assert_eq!(typed(0, 2).carry(&bold), Some(mark(4, 8, Mark::Strong)));
        let code = mark(2, 6, Mark::Code);
        assert_eq!(typed(6, 1).carry(&code), Some(code.clone()));
        let link = mark(2, 6, Mark::Link("duck://x".into()));
        assert_eq!(typed(6, 3).carry(&link), Some(link.clone()));
    }

    #[test]
    fn a_mark_whose_words_are_deleted_is_gone_and_one_cut_into_shrinks() {
        let bold = mark(2, 6, Mark::Strong);
        let deleted = |start: u32, end: u32| Edit {
            range: TextRange { start, end },
            len: 0,
        };
        assert_eq!(deleted(2, 6).carry(&bold), None);
        assert_eq!(deleted(1, 7).carry(&bold), None);
        assert_eq!(deleted(4, 8).carry(&bold), Some(mark(2, 4, Mark::Strong)));
        assert_eq!(deleted(0, 3).carry(&bold), Some(mark(0, 3, Mark::Strong)));
        assert_eq!(
            carry_marks(
                &[bold, mark(7, 9, Mark::Emphasis)],
                [deleted(2, 6), typed(0, 1)]
            ),
            vec![mark(4, 6, Mark::Emphasis)]
        );
    }

    #[test]
    fn an_edge_claim_holds_only_on_a_caret_at_its_edge_and_frees_only_the_key_the_edge_idles() {
        use crate::keyboard::{Key, Named};
        let at = |key: Named, edge| EdgeClaim {
            claim: KeyClaim {
                key: Key::Named(key),
                modifiers: Default::default(),
                command: false,
            },
            edge,
        };
        let backspace = at(Named::Backspace, Edge::Start);
        assert!(backspace.holds("abc", TextRange::caret(0), |_| false));
        assert!(!backspace.holds("abc", TextRange::caret(1), |_| false));
        assert!(!backspace.holds("abc", TextRange { start: 0, end: 2 }, |_| false));
        let delete = at(Named::Delete, Edge::End);
        assert!(delete.holds("abc", TextRange::caret(3), |_| false));
        assert!(!delete.holds("abc", TextRange::caret(2), |_| false));
        let up = at(Named::ArrowUp, Edge::FirstRow);
        assert!(up.holds("abc", TextRange::caret(2), |edge| edge == Edge::FirstRow));
        assert!(!up.holds("abc", TextRange::caret(2), |_| false));
        assert_eq!(validate_edge_claims(&[backspace, delete, up]), Ok(()));
        for refused in [
            at(Named::Backspace, Edge::End),
            at(Named::Delete, Edge::Start),
        ] {
            assert_eq!(
                validate_edge_claims(std::slice::from_ref(&refused)),
                Err("field claims a key the engine owns at that edge"),
                "{refused:?}"
            );
        }
    }

    #[test]
    fn a_mark_must_cover_whole_characters_of_its_text() {
        assert_eq!(validate_marks("aé", &[mark(0, 3, Mark::Strong)]), Ok(()));
        assert_eq!(
            validate_marks("aé", &[mark(0, 2, Mark::Strong)]),
            Err("field mark is off its text")
        );
        assert_eq!(
            validate_marks("ab", &[mark(1, 1, Mark::Code)]),
            Err("field mark is off its text")
        );
        assert_eq!(
            validate_marks("ab", &[mark(1, 5, Mark::Code)]),
            Err("field mark is off its text")
        );
    }

    fn bold(start: u32, end: u32) -> TextConceal {
        TextConceal {
            span: TextRange { start, end },
            hidden: vec![
                TextHidden {
                    range: TextRange {
                        start,
                        end: start + 2,
                    },
                    shown: String::new(),
                },
                TextHidden {
                    range: TextRange {
                        start: end - 2,
                        end,
                    },
                    shown: String::new(),
                },
            ],
        }
    }

    #[test]
    fn a_concealed_span_is_revealed_by_a_selection_end_in_it_or_at_its_ends() {
        let span = bold(2, 10);
        assert!(span.revealed_by(TextRange::caret(2)));
        assert!(span.revealed_by(TextRange::caret(10)));
        assert!(span.revealed_by(TextRange { start: 0, end: 5 }));
        assert!(!span.revealed_by(TextRange::caret(1)));
        assert!(!span.revealed_by(TextRange::caret(11)));
        assert!(!span.revealed_by(TextRange { start: 0, end: 1 }));
    }

    #[test]
    fn concealed_markup_moves_with_the_text_and_goes_when_its_markup_is_edited() {
        let span = bold(2, 10);
        assert_eq!(typed(5, 1).carry_conceal(&span), Some(bold(2, 11)));
        assert_eq!(typed(2, 1).carry_conceal(&span), Some(bold(3, 11)));
        assert_eq!(typed(10, 1).carry_conceal(&span), Some(bold(2, 10)));
        assert_eq!(typed(3, 1).carry_conceal(&span), None);
        let deleted = Edit {
            range: TextRange { start: 8, end: 10 },
            len: 0,
        };
        assert_eq!(deleted.carry_conceal(&span), None);
        assert_eq!(
            carry_conceal(&[span], [typed(0, 2), typed(6, 1)]),
            vec![bold(4, 13)]
        );
    }

    #[test]
    fn concealed_markup_lies_inside_its_span_off_every_token_and_over_no_other() {
        let token = |start: u32, end: u32| TextToken {
            range: TextRange { start, end },
            id: "<@1>".into(),
        };
        let text = "a **bc** d";
        assert_eq!(
            validate_conceal(text, &[token(9, 10)], &[bold(2, 8)]),
            Ok(())
        );
        assert_eq!(
            validate_conceal(text, &[token(2, 3)], &[bold(2, 8)]),
            Err("concealed markup is over a token")
        );
        assert_eq!(
            validate_conceal(text, &[], &[bold(2, 8), bold(3, 6)]),
            Err("concealed markup overlaps")
        );
        let outside = TextConceal {
            span: TextRange { start: 4, end: 6 },
            hidden: bold(2, 8).hidden,
        };
        assert_eq!(
            validate_conceal(text, &[], &[outside]),
            Err("concealed markup is off its span")
        );
        assert_eq!(
            validate_conceal(text, &[], &[bold(2, 12)]),
            Err("concealed span is off its text")
        );
    }
}
