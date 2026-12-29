//! What Enter and an edit do at the edges of code in a field. Enter on ticks opens a block of lines, inside it goes on
//! to the next line, and on the last of two blank ones leaves it; an edit of the writer's own that broke a block's edge
//! (its first line joined to the ticks, lines pasted beside them, his own closing ticks) is finished as he meant it, and
//! the lines under any edit stay what they were, words or code. Where code stands is read off the text by `markup`, as
//! the sent message's parse reads it, so nothing here is kept.
use conversations_contract::message::{
    Markup, MarkupKind, closes_code, code_opening, fence_for, markup,
};
use std::ops::Range;
use view::wire::changed_span;

use crate::lines_of;

const TICKS: &str = "```";

/// `text` in place of `range`, the caret then at `cursor` of what the whole reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrite {
    pub(crate) range: Range<usize>,
    pub(crate) text: String,
    pub(crate) cursor: usize,
}

impl Rewrite {
    pub(crate) fn new(range: Range<usize>, text: String, cursor: usize) -> Rewrite {
        Rewrite {
            range,
            text,
            cursor,
        }
    }

    pub(crate) fn caret(cursor: usize) -> Rewrite {
        Rewrite {
            range: cursor..cursor,
            text: String::new(),
            cursor,
        }
    }

    // What turns `text` into `whole`, with the caret at `cursor` of it.
    fn between(text: &str, whole: &str, cursor: usize) -> Rewrite {
        let Some((range, text)) = changed_span(text, whole) else {
            return Rewrite::caret(cursor);
        };
        Rewrite {
            range: range.range(),
            text,
            cursor,
        }
    }

    pub(crate) fn makes(&self, text: &str) -> String {
        [
            &text[..self.range.start],
            &self.text,
            &text[self.range.end..],
        ]
        .concat()
    }
}

/// The field's text and its selection as the host told them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
}

impl Told {
    pub(crate) fn new(text: String, selection: Range<usize>) -> Told {
        Told { text, selection }
    }
}

/// An edit: `taken` of what the field read, `put` of what it reads now in its place, and the caret then `at`.
struct Edit<'a> {
    was: &'a str,
    text: String,
    taken: Range<usize>,
    put: Range<usize>,
    at: usize,
    // whether the caret stood behind what was taken, as Backspace has it
    went_back: bool,
}

impl<'a> Edit<'a> {
    fn of(was: &'a str, made: &Rewrite) -> Edit<'a> {
        Edit {
            was,
            text: made.makes(was),
            taken: made.range.clone(),
            put: made.range.start..made.range.start + made.text.len(),
            at: made.cursor,
            went_back: false,
        }
    }

    // What the writer did ends at the caret, which says which of two equal letters went; an edit that ended elsewhere,
    // such as a keyboard's correction, is what differs.
    fn between(told: &'a Told, now: &Told) -> Option<Edit<'a>> {
        let (was, text, at) = (told.text.as_str(), now.text.as_str(), now.selection.start);
        let (differs, new) = changed_span(was, text)?;
        let ends_at_the_caret = (was.len() + at).checked_sub(text.len()).and_then(|end| {
            let start = told.selection.start.min(at);
            let is_it = (told.selection.end <= end)
                & (was.get(..start)? == text.get(..start)?)
                & (was.get(end..)? == text.get(at..)?);
            is_it.then_some((start..end, start..at))
        });
        let (taken, put) = ends_at_the_caret.unwrap_or_else(|| {
            let range = differs.range();
            (range.clone(), range.start..range.start + new.len())
        });
        Some(Edit {
            went_back: told.selection == (taken.end..taken.end),
            was,
            text: text.to_owned(),
            taken,
            put,
            at,
        })
    }

    // The one edit that this and what is then `made` of its text come to.
    fn then(self, made: &Rewrite) -> Edit<'a> {
        let start = self.put.start.min(made.range.start);
        let end = self.put.end.max(made.range.end);
        Edit {
            text: made.makes(&self.text),
            taken: start..end - self.put.end + self.taken.end,
            put: start..end - made.range.len() + made.text.len(),
            at: made.cursor,
            ..self
        }
    }

    // The edit finished: a block's edge it broke is as Enter or a paste would have left it, what is under it is what it
    // was, and the caret is off the closing line.
    fn finished(self) -> Edit<'a> {
        let put_something_in = !self.put.is_empty();
        let shapes = joins(&self)
            .or_else(|| closes_by_hand(&self))
            .or_else(|| breaks_lines(&self));
        let shaped = match shapes {
            Some(shapes) => self.then(&shapes),
            None => self,
        };
        let kept = match keeps_what_is_under(&shaped) {
            Some(keeps) => shaped.then(&keeps),
            None => shaped,
        };
        let put_it_in =
            |block: &Block| put_something_in & block.closer_is(|closer| closer.end == kept.at);
        match off_the_closer(&kept.text, kept.at, put_it_in) {
            Some(moves) => kept.then(&moves),
            None => kept,
        }
    }
}

/// A line of ticks that opens a block: the ticks, and what follows them.
struct Opener {
    line: Range<usize>,
    ticks: Range<usize>,
}

impl Opener {
    fn at(text: &str, at: usize) -> Option<Opener> {
        let line = line_at(text, at);
        let (ticks, _) = code_opening(&text[line.clone()])?;
        Some(Opener {
            ticks: line.start + ticks.start..line.start + ticks.end,
            line,
        })
    }

    // more than a language's name stands beside the ticks: the first line of code
    fn begins_the_code(&self, text: &str) -> bool {
        let beside = text[self.ticks.end..self.line.end].trim();
        beside.contains(char::is_whitespace)
    }
}

/// A block of lines of code. `code` is the lines under the opening one, none where they are `None`.
struct Block {
    opener: Opener,
    code: Option<Range<usize>>,
    closer: Option<Range<usize>>,
    end: usize,
}

impl Block {
    fn holds(&self, at: usize) -> bool {
        (self.opener.line.start..=self.end).contains(&at)
    }

    fn code_holds(&self, range: &Range<usize>) -> bool {
        let code = self.code.as_ref();
        code.is_some_and(|code| (code.start <= range.start) & (range.end <= code.end))
    }

    fn code_end(&self) -> usize {
        let code = self.code.as_ref();
        code.map_or(self.opener.line.end, |code| code.end)
    }

    fn closer_is(&self, stands: impl Fn(&Range<usize>) -> bool) -> bool {
        self.closer.as_ref().is_some_and(stands)
    }
}

fn blocks(text: &str) -> Vec<Block> {
    let read = |run: Markup| {
        let MarkupKind::CodeBlock { .. } = run.kind else {
            return None;
        };
        let opener = Opener::at(text, run.span.start)?;
        let closer = run.markers.get(1).cloned();
        let under = opener.line.end + 1;
        let code = match &closer {
            Some(closer) => (under < closer.start).then(|| under..closer.start - 1),
            None => (under <= run.span.end).then_some(under..run.span.end),
        };
        Some(Block {
            opener,
            code,
            closer,
            end: run.span.end,
        })
    };
    match text.contains(TICKS) {
        true => markup(text).into_iter().filter_map(read).collect(),
        false => Vec::new(),
    }
}

/// Whether what is typed at `at` is code, or the name of its language.
pub(crate) fn is_code(text: &str, at: usize) -> bool {
    if !text.contains('`') {
        return false;
    }
    let names_a_language = Opener::at(text, at).is_some_and(|opener| opener.ticks.start < at);
    names_a_language
        || markup(text).iter().any(|run| match &run.kind {
            MarkupKind::Code | MarkupKind::CodeLine => (run.span.start < at) & (at < run.span.end),
            MarkupKind::CodeBlock { .. } => (run.span.start..=run.span.end).contains(&at),
            _ => false,
        })
}

/// What Enter makes of `selection`; nothing where it is no code's Enter, but the field's.
pub(crate) fn enter(text: &str, selection: Range<usize>) -> Option<Rewrite> {
    let entered = breaks_the_line(text, selection)?;
    let edit = Edit::of(text, &entered);
    Some(match keeps_what_is_under(&edit) {
        Some(keeps) => {
            let kept = edit.then(&keeps);
            Rewrite::between(text, &kept.text, kept.at)
        }
        None => entered,
    })
}

fn breaks_the_line(text: &str, selection: Range<usize>) -> Option<Rewrite> {
    let at = selection.start;
    let Some(block) = blocks(text).into_iter().find(|block| block.holds(at)) else {
        return match Opener::at(text, at) {
            Some(opener) => opens(text, &opener, None, selection),
            None => opens_after_words(text, selection),
        };
    };
    if at <= block.opener.line.end {
        return opens(text, &block.opener, Some(&block), selection);
    }
    if block.code_holds(&selection) {
        let leaves = selection
            .is_empty()
            .then(|| leaves(text, &block, at))
            .flatten();
        return Some(leaves.unwrap_or_else(|| goes_on(text, selection)));
    }
    let closer = block.closer.filter(|_| selection.is_empty())?;
    Some(past(text, closer.end..closer.end, String::new()))
}

fn goes_on(text: &str, selection: Range<usize>) -> Rewrite {
    let line = &text[line_at(text, selection.start).start..selection.start];
    let indent = &line[..line.len() - line.trim_start().len()];
    Rewrite {
        text: format!("\n{indent}"),
        cursor: selection.start + 1 + indent.len(),
        range: selection,
    }
}

fn leaves(text: &str, block: &Block, at: usize) -> Option<Rewrite> {
    let code = block.code.clone()?;
    let last = line_at(text, code.end);
    let before = line_at(text, last.start.checked_sub(1)?);
    let both_blank = is_blank(&text[last.clone()]) & is_blank(&text[before.clone()]);
    let is_there = (at >= last.start) & (before.start >= code.start) & both_blank;
    if !is_there {
        return None;
    }
    let is_all_blank = before.start == code.start;
    let kept = match is_all_blank {
        true => before.end,
        false => before.start - 1,
    };
    let closer = match &block.closer {
        Some(closer) => &text[closer.clone()],
        None => &text[block.opener.ticks.clone()],
    };
    Some(past(text, kept..block.end, format!("\n{closer}")))
}

// `closes` in place of `range`, and the caret on the line after it: a blank one there, or a new one.
fn past(text: &str, range: Range<usize>, closes: String) -> Rewrite {
    let next = text[range.end..].strip_prefix('\n');
    let is_free = next.is_some_and(|next| is_blank(next.split('\n').next().unwrap_or_default()));
    Rewrite {
        cursor: range.start + closes.len() + 1,
        text: match is_free {
            true => closes,
            false => closes + "\n",
        },
        range,
    }
}

// Enter on the opening line: what stands after the caret is the first line of code, and so is what stands before it
// where it is more than a language's name.
fn opens(
    text: &str,
    opener: &Opener,
    block: Option<&Block>,
    selection: Range<usize>,
) -> Option<Rewrite> {
    let Opener { line, ticks } = opener;
    let writes_above = selection.is_empty() & (selection.start <= ticks.start);
    if writes_above {
        return block.map(|_| Rewrite {
            range: line.start..line.start,
            text: "\n".to_owned(),
            cursor: line.start,
        });
    }
    if selection.end > line.end {
        return None;
    }
    let at = selection.start.max(ticks.end);
    let before = text[ticks.end..at].trim();
    let after = text[selection.end.max(at)..line.end].trim();
    let names_a_language = !before.contains(char::is_whitespace);
    let closer = block.and_then(|block| block.closer.as_ref());
    let under = line.end + 1;
    let opens_on_a_new_line = names_a_language & after.is_empty() & closer.is_some();
    if opens_on_a_new_line {
        let first = block
            .and_then(|block| block.code.as_ref())
            .map(|_| line_at(text, under));
        let is_there = first.is_some_and(|first| is_blank(&text[first]));
        return Some(Rewrite {
            range: under..under,
            text: if is_there {
                String::new()
            } else {
                "\n".to_owned()
            },
            cursor: under,
        });
    }
    let (language, first) = match names_a_language {
        true => (before, String::new()),
        false => ("", format!("{before}\n")),
    };
    let closes = match closer {
        Some(_) => String::new(),
        None => format!("\n{}", &text[ticks.clone()]),
    };
    Some(Rewrite {
        range: ticks.end..line.end,
        text: format!("{language}\n{first}{after}{closes}"),
        cursor: ticks.end + language.len() + 1 + first.len(),
    })
}

// Enter after ticks that stand behind words, `see ```rust`: they open a block under those words.
fn opens_after_words(text: &str, selection: Range<usize>) -> Option<Rewrite> {
    let at = selection.start;
    let line = line_at(text, at);
    let said = &text[line.start..at];
    let language = said.rsplit('`').next()?;
    let ticked = &said[..said.len() - language.len()];
    let words = ticked.trim_end_matches('`');
    let ticks = &ticked[words.len()..];
    let is_closed = markup(text).iter().any(|run| {
        let is_code = matches!(run.kind, MarkupKind::Code | MarkupKind::CodeLine);
        is_code & (run.span.start < at) & (at <= run.span.end)
    });
    let is_word = (language.chars()).all(|c| c.is_alphanumeric() | "+-#._".contains(c));
    if !selection.is_empty() | (ticks.len() < TICKS.len()) | is_closed | !is_word {
        return None;
    }
    let from = line.start + words.trim_end().len();
    let rest = text[at..line.end].trim();
    let rest = match rest.is_empty() {
        true => String::new(),
        false => format!("\n{rest}"),
    };
    Some(Rewrite {
        range: from..line.end,
        text: format!("\n{ticks}{language}\n\n{ticks}{rest}"),
        cursor: from + 1 + ticks.len() + language.len() + 1,
    })
}

/// `text` put in place of `selection` of `was`, finished in the same edit.
pub(crate) fn puts_in(was: &str, selection: Range<usize>, text: &str) -> Rewrite {
    let put = Rewrite {
        text: text.to_owned(),
        cursor: selection.start + text.len(),
        range: selection,
    };
    if !(was.contains(TICKS) | text.contains(TICKS)) {
        return put;
    }
    let finished = Edit::of(was, &put).finished();
    Rewrite::between(was, &finished.text, finished.at)
}

/// What finishes the edit, or the caret's move, by which the writer turned `told` into `now`.
pub(crate) fn finishes(told: &Told, now: &Told) -> Option<Rewrite> {
    let (text, at) = (now.text.as_str(), now.selection.start);
    if !(told.text.contains(TICKS) | text.contains(TICKS)) {
        return None;
    }
    let Some(edit) = Edit::between(told, now) else {
        let from = told.selection.start;
        return off_the_closer(text, at, |block| {
            (block.opener.line.start..=block.code_end()).contains(&from)
        });
    };
    let finished = edit.finished();
    let is_as_it_was = (finished.text == text) & (finished.at == at);
    (!is_as_it_was).then(|| Rewrite::between(text, &finished.text, finished.at))
}

/// What the writer's own closing ticks come to, which no undo reads as: all that is finished where the host does not say
/// who made a change.
pub(crate) fn closes(told: &Told, now: &Told) -> Option<Rewrite> {
    closes_by_hand(&Edit::between(told, now)?)
}

// What an edit put on the line of a block's ticks: words written on the closing one, or what a line break taken out
// beside either joined to it. Backspace at the start of the code takes the ticks away; whatever else, they stay on lines
// of their own, and the caret that came from under the block goes to where its code ends.
fn joins(edit: &Edit) -> Option<Rewrite> {
    let Edit {
        was,
        text,
        taken,
        put,
        at,
        went_back,
    } = edit;
    let took = &was[taken.clone()];
    let is_one_break = (took == "\n") & put.is_empty();
    let blocks = blocks(was);
    let under_ticks = (blocks.iter()).find(|block| block.opener.line.end == taken.start);
    let under_code =
        (blocks.iter()).find(|block| block.closer_is(|closer| closer.end == taken.start));
    if let Some(block) = under_ticks {
        if block.opener.begins_the_code(was) {
            return None;
        }
        if is_one_break & went_back {
            return Some(unwraps(was, block));
        }
    }
    let over_ticks = blocks.iter().any(|block| {
        let is_over = |line: &Range<usize>| line.start == taken.end;
        is_over(&block.opener.line) | block.closer_is(is_over)
    });
    let rest = &text[put.start..line_at(text, put.start).end];
    let before = &text[line_at(text, put.end).start..put.end];
    let under_a_break = under_ticks.or(under_code).is_some() & took.starts_with('\n');
    let on_the_closer = under_code.is_some() & taken.is_empty();
    let joined_under = (under_a_break | on_the_closer) & !is_blank(rest);
    let joined_over = over_ticks & took.ends_with('\n') & !is_blank(before);
    if !(joined_under | joined_over) {
        return None;
    }
    if is_one_break {
        return Some(Rewrite {
            range: *at..*at,
            text: "\n".to_owned(),
            cursor: under_code.map_or(*at, Block::code_end),
        });
    }
    let breaks = |is_joined: bool| if is_joined { "\n" } else { "" };
    let put_in = &text[put.clone()];
    Some(Rewrite {
        range: put.clone(),
        text: [breaks(joined_under), put_in, breaks(joined_over)].concat(),
        cursor: put.end + breaks(joined_under).len(),
    })
}

// Backspace at the start of the code: a blank first line goes alone, and the ticks go from anything else.
fn unwraps(was: &str, block: &Block) -> Rewrite {
    let line = &block.opener.line;
    let code = block.code.clone().map_or("", |code| &was[code]);
    let took_a_blank_line = code.starts_with('\n') & !is_blank(code);
    if took_a_blank_line {
        return Rewrite::caret(line.end + 1);
    }
    Rewrite {
        range: line.start..block.end - 1,
        text: if is_blank(code) { "" } else { code }.to_owned(),
        cursor: line.start,
    }
}

// The writer's own closing ticks, typed at the end of the last line of code or under it: they are the closing line,
// in place of the one that stood there already.
fn closes_by_hand(edit: &Edit) -> Option<Rewrite> {
    let Edit {
        was,
        text,
        taken,
        put,
        at,
        ..
    } = edit;
    let typed_a_tick = taken.is_empty() & (&text[put.clone()] == "`") & (put.end == *at);
    if !typed_a_tick {
        return None;
    }
    let ends_here = |code: &Range<usize>| code.end == put.start;
    let block =
        (blocks(was).into_iter()).find(|block| block.code.as_ref().is_some_and(ends_here))?;
    let end = block.closer.map_or(*at, |closer| closer.end + 1);
    let line = &text[line_at(text, *at).start..*at];
    let ticks = block.opener.ticks.len();
    if closes_code(line, ticks) {
        return Some(past(text, *at..end, String::new()));
    }
    let code = line.trim_end_matches('`');
    let ends_a_line = (line.len() - code.len() == ticks) & !code.ends_with(char::is_whitespace);
    ends_a_line.then(|| past(text, at - ticks..end, format!("\n{}", "`".repeat(ticks))))
}

// Line breaks put in, typed or pasted: one alone is Enter's, whatever key or keyboard made it, and lines beside the
// ticks are code.
fn breaks_lines(edit: &Edit) -> Option<Rewrite> {
    let Edit {
        was, text, taken, ..
    } = edit;
    let put = &text[edit.put.clone()];
    if !put.contains('\n') {
        return None;
    }
    if put == "\n" {
        let entered = breaks_the_line(was, taken.clone())?;
        return Some(Rewrite::between(text, &entered.makes(was), entered.cursor));
    }
    let block = (blocks(was).into_iter()).find(|block| block.holds(taken.start));
    if block.as_ref().is_some_and(|block| block.code_holds(taken)) {
        return None;
    }
    let is_beside_it =
        |opener: &Opener| (opener.ticks.end <= taken.start) & (taken.end <= opener.line.end);
    let Some(opener) = Opener::at(was, taken.start).filter(is_beside_it) else {
        return stands_apart(edit);
    };
    let before = was[opener.ticks.end..taken.start].trim();
    let after = was[taken.end..opener.line.end].trim();
    let (language, first) = match before.contains(char::is_whitespace) {
        true => ("", format!("{before}\n")),
        false => (before, String::new()),
    };
    let closer = block.as_ref().and_then(|block| block.closer.as_ref());
    let under = (block.as_ref().filter(|_| closer.is_some()))
        .and_then(|block| block.code.clone())
        .map(|code| &was[code])
        .filter(|code| !is_blank(code));
    let lines = format!("{first}{}", put.trim_start_matches('\n'));
    let code = match under {
        Some(under) => format!("{lines}{after}\n{under}"),
        None => format!("{lines}{after}"),
    };
    let fence = fence_for(&code);
    let start = opener.ticks.start;
    let end = closer.map_or(opener.line.end, |closer| closer.end);
    let whole = [
        &was[..start],
        fence.as_str(),
        language,
        "\n",
        code.as_str(),
        "\n",
        fence.as_str(),
        &was[end..],
    ]
    .concat();
    let cursor = start + fence.len() + language.len() + 1 + lines.len();
    Some(Rewrite::between(text, &whole, cursor))
}

// A block put in beside words stands on lines of its own.
fn stands_apart(edit: &Edit) -> Option<Rewrite> {
    let Edit { was, taken, .. } = edit;
    let put = &edit.text[edit.put.clone()];
    let blocks = blocks(put);
    let (first, last) = (blocks.first()?, blocks.last()?);
    let before = &was[line_at(was, taken.start).start..taken.start];
    let after = &was[taken.end..line_at(was, taken.end).end];
    let joined_over = (first.opener.line.start == 0) & !is_blank(before);
    let joined_under = last.closer_is(|closer| closer.end == put.len()) & !is_blank(after);
    let breaks = |is_joined: bool| if is_joined { "\n" } else { "" };
    (joined_over | joined_under).then(|| Rewrite {
        range: edit.put.clone(),
        text: [breaks(joined_over), put, breaks(joined_under)].concat(),
        cursor: edit.put.end + breaks(joined_over).len(),
    })
}

// The lines under an edit stay what they were, words or code, and a block it was made inside stays one block. Code it
// left open over words is closed where it ended, a block whose opening line it took loses the closing one too, and a
// block's ticks are more than any its code holds. Ticks put over words alone stay open, for the writer to close under
// them.
fn keeps_what_is_under(edit: &Edit) -> Option<Rewrite> {
    let Edit {
        was,
        text,
        taken,
        put,
        at,
        ..
    } = edit;
    let (were, are) = (blocks(was), blocks(text));
    let moved = |line: &Range<usize>| {
        let moved = |at: usize| at - taken.end + put.end;
        moved(line.start)..moved(line.end)
    };
    if let Some(Block {
        opener,
        closer: Some(closer),
        ..
    }) = were.iter().find(|block| block.code_holds(taken))
    {
        return outlasts_its_code(text, opener, moved(closer), *at);
    }
    let under_was = line_at(was, taken.end).end + 1;
    let under = line_at(text, put.end).end + 1;
    if text.get(under..).is_none_or(is_blank) {
        return None;
    }
    let over = |blocks: &[Block], under: usize| {
        let is_over = |block: &Block| (block.opener.line.end < under) & (under <= block.end);
        blocks.iter().position(is_over)
    };
    match (over(&were, under_was), over(&are, under)) {
        (None, None) => None,
        (None, Some(open)) => {
            let opener = &are[open].opener;
            let is_its_line = opener.line.end + 1 == under;
            let is_by_a_block = were.iter().any(|block| block.end >= taken.start);
            let was_typed_there = opener.line.start <= put.start;
            let waits_for_its_writer = is_its_line & was_typed_there & !is_by_a_block;
            let first = if is_its_line { "\n" } else { "" };
            (!waits_for_its_writer).then(|| Rewrite {
                range: under - 1..under - 1,
                text: format!("{first}\n{}", &text[opener.ticks.clone()]),
                cursor: *at,
            })
        }
        (Some(block), open) => {
            let closer = moved(were[block].closer.as_ref()?);
            if let Some(open) = open {
                return outlasts_its_code(text, &are[open].opener, closer, *at);
            }
            if are
                .iter()
                .any(|block| block.closer.as_ref() == Some(&closer))
            {
                return None;
            }
            let from = match is_blank(&text[under..closer.start]) {
                true => under,
                false => closer.start,
            };
            Some(Rewrite {
                range: from - 1..closer.end,
                text: String::new(),
                cursor: *at,
            })
        }
    }
}

// The ticks of `opener` and `closer` made as many as close the code between them there and nowhere before.
fn outlasts_its_code(
    text: &str,
    opener: &Opener,
    closer: Range<usize>,
    at: usize,
) -> Option<Rewrite> {
    let Opener { line, ticks } = opener;
    let code = text.get(line.end + 1..closer.start - 1).unwrap_or_default();
    let ends_early = code.split('\n').any(|line| closes_code(line, ticks.len()));
    let ends = closes_code(&text[closer.clone()], ticks.len());
    if ends & !ends_early {
        return None;
    }
    let fence = "`".repeat(ticks.len().max(fence_for(code).len()));
    let grew = match at < ticks.end {
        true => 0,
        false => fence.len() - ticks.len(),
    };
    Some(Rewrite {
        range: ticks.start..closer.end,
        text: format!("{fence}{}{fence}", &text[ticks.end..closer.start]),
        cursor: at + grew,
    })
}

// The caret on a closing line goes to the line after it, made if there is none, where it `leaves` the block, and to where
// the code ends where it does not.
fn off_the_closer(text: &str, at: usize, leaves: impl Fn(&Block) -> bool) -> Option<Rewrite> {
    let is_on = |closer: &Range<usize>| (closer.start..=closer.end).contains(&at);
    let block = (blocks(text).into_iter()).find(|block| block.closer_is(is_on))?;
    let closer = block.closer.clone()?;
    if block.code.is_none() {
        return Some(Rewrite {
            range: closer.start..closer.start,
            text: "\n".to_owned(),
            cursor: closer.start,
        });
    }
    if !leaves(&block) {
        return Some(Rewrite::caret(block.code_end()));
    }
    let goes_on = text[closer.end..].starts_with('\n');
    Some(Rewrite {
        range: closer.end..closer.end,
        text: if goes_on { "" } else { "\n" }.to_owned(),
        cursor: closer.end + 1,
    })
}

/// The two pieces that make `selection` a block of lines of its own, each at its place, and where the first leaves
/// the caret. A caret takes the words of its line in.
pub(crate) fn wraps(text: &str, selection: Range<usize>) -> [(usize, String); 2] {
    let lines = match selection.is_empty() {
        true => line_at(text, selection.start),
        false => selection,
    };
    let held = text[lines.clone()].trim_matches('\n');
    let start = lines.end - text[lines].trim_start_matches('\n').len();
    let end = start + held.len();
    let fence = fence_for(held);
    let breaks = |is_there: bool| if is_there { "" } else { "\n" };
    let opens = format!("{}{fence}\n", breaks(line_at(text, start).start == start));
    let closes = format!("\n{fence}{}", breaks(line_at(text, end).end == end));
    [(start, opens), (end, closes)]
}

fn line_at(text: &str, at: usize) -> Range<usize> {
    lines_of(text, at..at)
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A draft with its caret where the bar stands, or what stands between two selected.
    fn told(draft: &str) -> Told {
        let start = draft.find('|').expect("a caret");
        let text = draft.replacen('|', "", 1);
        let end = text.find('|').unwrap_or(start);
        Told::new(text.replacen('|', "", 1), start..end)
    }

    fn with_bar(text: &str, at: usize) -> String {
        format!("{}|{}", &text[..at], &text[at..])
    }

    fn made(text: &str, asked: &Rewrite) -> String {
        with_bar(&asked.makes(text), asked.cursor)
    }

    fn entered(draft: &str) -> Option<String> {
        let Told { text, selection } = told(draft);
        enter(&text, selection).map(|asked| made(&text, &asked))
    }

    fn finished(was: &str, now: &str) -> Option<String> {
        let now = told(now);
        finishes(&told(was), &now).map(|asked| made(&now.text, &asked))
    }

    #[test]
    fn enter_on_ticks_opens_a_block_and_closes_it_so_nothing_under_it_is_taken_in() {
        for (draft, opened) in [
            ("```|", "```\n|\n```"),
            ("```rust|", "```rust\n|\n```"),
            ("```rust|\nand words", "```rust\n|\n```\nand words"),
            ("so:\n```|", "so:\n```\n|\n```"),
            ("````md|", "````md\n|\n````"),
            ("```ls -la|", "```\nls -la\n|\n```"),
            ("```|ls -la", "```\n|ls -la\n```"),
            ("see ```rust|", "see\n```rust\n|\n```"),
            ("see ```|this", "see\n```\n|\n```\nthis"),
        ] {
            assert_eq!(entered(draft).as_deref(), Some(opened), "{draft:?}");
        }
    }

    #[test]
    fn enter_in_a_block_goes_to_the_next_line_and_on_the_second_blank_one_leaves_it() {
        for (draft, next) in [
            ("```\nls|\n```", "```\nls\n|\n```"),
            ("```\n    a|b\n```", "```\n    a\n    |b\n```"),
            ("```\na\n|\n```", "```\na\n\n|\n```"),
            ("```\na\n\n|\n```", "```\na\n```\n|"),
            ("```\na\n\n|\n```\nb", "```\na\n```\n|\nb"),
            ("```\na\n\n|\n```\n\nb", "```\na\n```\n|\nb"),
            ("```\na\n  \n  |\n```", "```\na\n```\n|"),
            ("```\n\n|\n```", "```\n\n```\n|"),
            ("```\n\n|\na\n```", "```\n\n\n|\na\n```"),
            ("```rust|\nls\n```", "```rust\n|\nls\n```"),
            ("```rust|\n\n```", "```rust\n|\n```"),
            ("```|\n```", "```\n|\n```"),
            ("|```\nls\n```", "|\n```\nls\n```"),
        ] {
            assert_eq!(entered(draft).as_deref(), Some(next), "{draft:?}");
        }
    }

    #[test]
    fn enter_is_the_drafts_own_outside_a_block_and_after_one_line_of_code() {
        for draft in [
            "words|",
            "```ls```|",
            "run ```ls```|",
            "`ls`|",
            "```\nls\n```\nwords|",
            "|```",
            "so ``|",
        ] {
            assert_eq!(entered(draft), None, "{draft:?}");
        }
    }

    #[test]
    fn a_line_break_the_keyboard_made_comes_to_what_enter_makes() {
        for (was, now, came_to) in [
            ("```rust|", "```rust\n|", "```rust\n|\n```"),
            ("```\n  a|\n```", "```\n  a\n|\n```", "```\n  a\n  |\n```"),
            ("```\na\n\n|\n```", "```\na\n\n\n|\n```", "```\na\n```\n|"),
            ("```rust|\n\n```", "```rust\n|\n\n```", "```rust\n|\n```"),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{now:?}");
        }
        assert_eq!(finished("```\nls|\n```", "```\nls\n|\n```"), None);
        assert_eq!(finished("words|", "words\n|"), None);
    }

    #[test]
    fn the_writers_own_closing_ticks_are_the_closing_line() {
        for (was, now, came_to) in [
            ("```\nls\n``|\n```", "```\nls\n```|\n```", "```\nls\n```\n|"),
            ("```\nls``|\n```", "```\nls```|\n```", "```\nls\n```\n|"),
            ("```\nls\n``|", "```\nls\n```|", "```\nls\n```\n|"),
            (
                "```\nls\n``|\n```\nb",
                "```\nls\n```|\n```\nb",
                "```\nls\n```\n|\nb",
            ),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{now:?}");
        }
        let doc_comment = finished("```\n/// ``|\n```", "```\n/// ```|\n```");
        assert_eq!(doc_comment, None, "ticks behind a space are code");
    }

    #[test]
    fn a_line_break_deleted_at_a_blocks_edge_leaves_the_block_whole_or_takes_all_its_ticks() {
        for (was, now, came_to) in [
            ("```\n|\n```", "```|\n```", "|"),
            ("a\n```rust\n|\n```\nb", "a\n```rust|\n```\nb", "a\n|\nb"),
            ("```rust\n|ls\npwd\n```", "```rust|ls\npwd\n```", "|ls\npwd"),
            ("```\n|\nls\n```", "```|\nls\n```", "```\n|ls\n```"),
            ("```rust|\nls\n```", "```rust|ls\n```", "```rust|\nls\n```"),
            ("```\nls|\n```", "```\nls|```", "```\nls|\n```"),
            ("```\nls\n```\n|b", "```\nls\n```|b", "```\nls|\n```\nb"),
            ("```\nls\n```\n|", "```\nls\n```|", "```\nls|\n```"),
            ("a\n|```\nls\n```", "a|```\nls\n```", "a|\n```\nls\n```"),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{was:?}");
        }
        assert_eq!(finished("\n|```\nls\n```", "|```\nls\n```"), None);
        assert_eq!(finished("```\na\n|b\n```", "```\na|b\n```"), None);
    }

    #[test]
    fn an_edit_across_a_blocks_edge_leaves_its_ticks_on_lines_of_their_own() {
        for (was, now, came_to) in [
            ("```\nl|s\n|```\nb", "```\nl|```\nb", "```\nl|\n```\nb"),
            ("```|\nl|s\n```", "```|s\n```", "```\n|s\n```"),
            ("```|\nls\n|```\nb", "```|```\nb", "```\n|\n```\nb"),
            ("a|b\n|```\nls\n```", "a|```\nls\n```", "a|\n```\nls\n```"),
            ("```\nls\n```|\na|b", "```\nls\n```|b", "```\nls\n```\n|b"),
            ("```\nls\n```|", "```\nls\n```b|", "```\nls\n```\nb|"),
            ("```\nl|s\n```\na|b\nc", "```\nl|b\nc", "```\nl|b\n```\nc"),
            (
                "a|b\n```\nl|s\npwd\n```\nc",
                "a|s\npwd\n```\nc",
                "a|s\npwd\nc",
            ),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{was:?}");
        }
    }

    #[test]
    fn a_blocks_ticks_outlast_those_put_in_its_code_and_go_with_its_opening_line() {
        for (was, now, came_to) in [
            (
                "```\n``|\nls\n```\nb",
                "```\n```|\nls\n```\nb",
                "````\n```|\nls\n````\nb",
            ),
            (
                "````|\nls\n````\nb",
                "`````|\nls\n````\nb",
                "`````|\nls\n`````\nb",
            ),
            ("```|\nls\n```\nb", "``|\nls\n```\nb", "``|\nls\nb"),
            ("```|\n\n```\nb", "``|\n\n```\nb", "``|\nb"),
            ("```ls|\n\n```\nb", "```ls`|\n\n```\nb", "```ls`|\nb"),
            (
                "````|\n```\nls\n````\nb",
                "```|\n```\nls\n````\nb",
                "````|\n```\nls\n````\nb",
            ),
            (
                "``|\n```\nls\n```",
                "```|\n```\nls\n```",
                "```|\n\n```\n```\nls\n```",
            ),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{was:?}");
        }
        let over_words = finished("``|\nwords", "```|\nwords");
        assert_eq!(over_words, None, "for the writer to close under them");
    }

    // Every place in a draft but its last line, and what is typed, pasted or deleted there.
    #[test]
    fn no_edit_at_a_block_turns_the_words_under_it_into_code() {
        const WORDS: &str = "\nwords";
        for draft in [
            "a\n```sh\nls\n```",
            "```\n\n```",
            "```\n```",
            "````\n```\n\nls\n````",
            "```\na\n```\n```\nb\n```",
        ] {
            let was = format!("{draft}{WORDS}");
            let is_on_a_closer = |at: usize| {
                (blocks(&was).iter()).any(|block| block.closer_is(|it| it.contains(&at)))
            };
            let places = (0..=draft.len()).filter(|at| !is_on_a_closer(*at));
            for (start, end) in
                places.flat_map(|start| (start..=draft.len()).map(move |end| (start, end)))
            {
                for put in ["", "`", "x", "\n", "```", "a\nb", "```\nx", "```\nx\n```"] {
                    let put_in = puts_in(&was, start..end, put);
                    let text = put_in.makes(&was);
                    let is_words = |text: &str| {
                        let words = text.len() - WORDS.len();
                        text.ends_with(WORDS) & blocks(text).iter().all(|block| block.end <= words)
                    };
                    let from = with_bar(&was, start);
                    assert!(
                        is_words(&text),
                        "{put:?} over {start}..{end} of {from:?}: {text:?}"
                    );
                    let rests = blocks(&text).iter().any(|block| {
                        block.closer_is(|it| (it.start..=it.end).contains(&put_in.cursor))
                    });
                    assert!(!rests, "{put:?} over {start}..{end} of {from:?}: {text:?}");
                }
            }
        }
    }

    #[test]
    fn the_caret_never_rests_on_the_closing_line() {
        for (was, now, came_to) in [
            ("```\nls|\n```", "```\nls\n|```", "```\nls\n```\n|"),
            ("```\nls|\n```\nb", "```\nls\n|```\nb", "```\nls\n```\n|b"),
            ("```\nls\n```\n|b", "```\nls\n```|\nb", "```\nls|\n```\nb"),
            ("a|\n```\nls\n```", "a\n```\nls\n```|", "a\n```\nls|\n```"),
            ("```|\n```", "```\n|```", "```\n|\n```"),
        ] {
            assert_eq!(finished(was, now).as_deref(), Some(came_to), "{was:?}");
        }
        assert_eq!(finished("```\nls|\n```", "```\n|ls\n```"), None);
    }

    #[test]
    fn lines_pasted_beside_the_ticks_are_the_code_and_ticks_among_them_do_not_end_it() {
        let pastes = |draft: &str, text: &str| {
            let Told {
                text: was,
                selection,
            } = told(draft);
            made(&was, &puts_in(&was, selection, text))
        };
        assert_eq!(pastes("```|", "a\n\tb"), "```\na\n\tb|\n```");
        assert_eq!(pastes("```sh|\nwords", "a\nb"), "```sh\na\nb|\n```\nwords");
        assert_eq!(pastes("```sh|\nold\n```", "a\nb"), "```sh\na\nb|\nold\n```");
        assert_eq!(pastes("```sh|\n\n```", "a\nb"), "```sh\na\nb|\n```");
        assert_eq!(
            pastes("```\n|\n```", "ls:\n```\nls\n```"),
            "````\nls:\n```\nls\n```|\n````"
        );
        assert_eq!(pastes("```\nx|\n```", "a\n\nb"), "```\nxa\n\nb|\n```");
        assert_eq!(pastes("```|", "rust"), "```rust|");
        assert_eq!(pastes("so |", "a\nb"), "so a\nb|");
        assert_eq!(pastes("|", "```\nls\n```"), "```\nls\n```\n|");
        assert_eq!(
            pastes("see |this", "```\nls\n```"),
            "see \n```\nls\n```\n|this"
        );
        assert_eq!(pastes("|\nwords", "```\nls"), "```\nls|\n```\nwords");
    }

    #[test]
    fn a_selection_becomes_a_block_with_lines_of_its_own() {
        let wrapped = |text: &str, selection: Range<usize>| {
            let [(start, opens), (end, closes)] = wraps(text, selection);
            [
                &text[..start],
                &opens,
                &text[start..end],
                &closes,
                &text[end..],
            ]
            .concat()
        };
        assert_eq!(wrapped("run ls now", 4..6), "run \n```\nls\n```\n now");
        assert_eq!(wrapped("a\nb\nc", 2..4), "a\n```\nb\n```\nc");
        assert_eq!(wrapped("a\nls\nc", 3..3), "a\n```\nls\n```\nc");
        assert_eq!(wrapped("", 0..0), "```\n\n```");
        assert_eq!(wrapped("a\n```\nb", 0..7), "````\na\n```\nb\n````");
    }

    #[test]
    fn code_is_known_where_it_is_written_the_name_of_its_language_too() {
        for draft in [
            "```\nl|s\n```",
            "```ru|",
            "`l|s`",
            "```l|s```",
            "a\n```\n@|",
        ] {
            let Told { text, selection } = told(draft);
            assert!(is_code(&text, selection.start), "{draft:?}");
        }
        for draft in ["wo|rds", "`ls`|", "```ls```|", "```\nls\n```\n|", "|```ls"] {
            let Told { text, selection } = told(draft);
            assert!(!is_code(&text, selection.start), "{draft:?}");
        }
    }
}
