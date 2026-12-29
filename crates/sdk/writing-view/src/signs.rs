//! The signs bold, italic and code stand between, and what a press does of a caret beside them: the press that begins a
//! format ends it too, as on a keyboard anywhere, and the words written in between keep it.
use std::ops::Range;

use conversations_contract::message::{Markup, MarkupKind, markup};

use crate::{Format, Rewrite, preview};

/// The signs that open and close a run of bold, italic or code.
pub(crate) fn of(run: &Markup) -> Option<(&Range<usize>, &Range<usize>)> {
    let is_between_signs = matches!(
        run.kind,
        MarkupKind::Bold | MarkupKind::Italic | MarkupKind::Code
    );
    match run.markers.as_slice() {
        [opens, closes] if is_between_signs => Some((opens, closes)),
        _ => None,
    }
}

/// The runs of bold, italic and code that what is typed at the caret goes into, the outermost first: those round a
/// letter put there, since signs with nothing between them, or behind a space, are no run until it stands there.
pub(crate) fn around(text: &str, caret: usize) -> Vec<Markup> {
    let typed = [&text[..caret], "x", &text[caret..]].concat();
    let holds_it = |run: &Markup| {
        of(run).is_some_and(|(opens, closes)| (opens.end <= caret) & (caret < closes.start))
    };
    markup(&typed).into_iter().filter(holds_it).collect()
}

/// What a press of `format` makes at a caret beside its signs; nothing where it stands beside none of them.
pub(crate) fn press(text: &str, caret: usize, format: Format) -> Option<Rewrite> {
    let around = around(text, caret);
    let is_it = |run: &Markup| preview::format_of(&run.kind) == Some(format);
    match around.iter().position(is_it) {
        Some(place) => goes_out(text, caret, &around[place..]),
        None => goes_in(text, caret, format).map(Rewrite::caret),
    }
}

// Out of the first of `runs`, which stand round the caret each within the one before. At the end of its words the caret
// goes on behind the signs that close it. The spaces before the caret go along, since a sign behind a space closes
// nothing, and signs with nothing written between them go away.
fn goes_out(text: &str, caret: usize, runs: &[Markup]) -> Option<Rewrite> {
    // their places in `text`, which has no letter at the caret
    let signs: Vec<(Range<usize>, Range<usize>)> = (runs.iter())
        .filter_map(of)
        .map(|(opens, closes)| (opens.clone(), closes.start - 1..closes.end - 1))
        .collect();
    let (mut written, mut words, mut end) = (signs.len(), caret, caret);
    for (place, (opens, closes)) in signs.iter().enumerate().rev() {
        if closes.start != end {
            return None;
        }
        end = closes.end;
        if (written == place + 1) & (opens.end == words) {
            (written, words) = (place, opens.start);
        }
    }
    if written == 0 {
        let (opens, closes) = signs.first()?;
        let within = [&text[opens.end..caret], &text[caret..closes.start]].concat();
        let cursor = caret - opens.len();
        return Some(Rewrite::new(opens.start..closes.end, within, cursor));
    }
    let behind = &text[..words];
    let words = behind.trim_end_matches(' ').len();
    if words == caret {
        return Some(Rewrite::caret(end));
    }
    let closing = signs[..written].iter().rev();
    let mut put: String = closing.map(|(_, closes)| &text[closes.clone()]).collect();
    put.push_str(&behind[words..]);
    let cursor = words + put.len();
    Some(Rewrite::new(words..end, put, cursor))
}

// Beside words of `format` the caret goes in past the sign it stands at.
fn goes_in(text: &str, caret: usize, format: Format) -> Option<usize> {
    markup(text).iter().find_map(|run| {
        let (opens, closes) = of(run).filter(|_| preview::format_of(&run.kind) == Some(format))?;
        if opens.contains(&caret) {
            return Some(opens.end);
        }
        ((closes.start < caret) & (caret <= closes.end)).then_some(closes.start)
    })
}
