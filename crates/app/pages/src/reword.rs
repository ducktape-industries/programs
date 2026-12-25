//! Words of a block found by what they say, and others put in their place: a splice that writes no
//! more than differs, so what stands beside it stays, and the styles that then stand over them.
use ::program::{Error, invalid};

use crate::{Marked, PageBlock, Splice, Style};

/// New words in a block: the splice that puts them there, then the marks to set over them.
pub(crate) struct Put {
    pub(crate) splice: Splice,
    pub(crate) marks: Vec<Marked>,
}

impl Put {
    pub(crate) fn over(
        row: &PageBlock,
        find: &str,
        (with, styled): (String, Vec<Marked>),
    ) -> Result<Self, Error> {
        let at = only_place(row, find)?;
        let whole = Splice {
            at,
            delete: find.len() as u32,
            insert: with,
        };
        let splice = keeping_mentions(row, find, &whole)?;
        let mut marks = kept(row, &whole, &splice, &styled);
        marks.extend(styled.into_iter().map(|mark| Marked {
            start: at + mark.start,
            end: at + mark.end,
            style: mark.style,
        }));
        marks.retain(|mark| mark.start < mark.end);
        Ok(Put { splice, marks })
    }

    pub(crate) fn changes_words(&self) -> bool {
        (self.splice.delete > 0) | !self.splice.insert.is_empty()
    }
}

pub(crate) fn settings(marks: &[Marked], mark: &Marked) -> Vec<(Style, bool)> {
    let is_there = marks.iter().any(|there| there.covers(mark));
    let mut settings: Vec<(Style, bool)> = (marks.iter())
        .filter(|there| (there.start < mark.end) & (mark.start < there.end))
        .filter(|there| is_another_link(&there.style, &mark.style))
        .map(|there| (there.style.clone(), false))
        .collect();
    if !is_there {
        settings.push((mark.style.clone(), true));
    }
    settings
}

fn is_another_link(there: &Style, style: &Style) -> bool {
    match (there, style) {
        (Style::Link(there), Style::Link(to)) => there != to,
        _ => false,
    }
}

fn only_place(row: &PageBlock, find: &str) -> Result<u32, Error> {
    let block = row.id;
    match (row.text.find(find), row.text.rfind(find)) {
        (Some(first), Some(last)) if first == last => Ok(first as u32),
        (Some(_), Some(_)) => Err(invalid(format!(
            "block {block} holds {find:?} more than once: find more of the words around the ones \
             you mean, so they stand there once"
        ))),
        _ => Err(invalid(format!(
            "block {block} holds no {find:?}: find is matched letter for letter against the \
             block's text as blocks gives it now, with no markdown in it"
        ))),
    }
}

fn keeping_mentions(row: &PageBlock, find: &str, whole: &Splice) -> Result<Splice, Error> {
    let least = differing(find, whole);
    match (cut_mention(row, &least), cut_mention(row, whole)) {
        (None, _) => Ok(least),
        (Some(_), None) => Ok(whole.clone()),
        (Some(_), Some(mention)) => Err(invalid(format!(
            "{find:?} in block {} takes in a part of the mention {mention:?}, which stays whole: \
             find all of it, and put it back as <@N>",
            row.id
        ))),
    }
}

fn differing(find: &str, whole: &Splice) -> Splice {
    let with = &whole.insert;
    let before = shared(find.chars(), with.chars());
    let after = shared(find[before..].chars().rev(), with[before..].chars().rev());
    Splice {
        at: whole.at + before as u32,
        delete: (find.len() - before - after) as u32,
        insert: with[before..with.len() - after].to_owned(),
    }
}

fn shared(a: impl Iterator<Item = char>, b: impl Iterator<Item = char>) -> usize {
    a.zip(b)
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum()
}

fn cut_mention<'a>(row: &'a PageBlock, splice: &Splice) -> Option<&'a str> {
    let (from, to) = (splice.at, splice.at + splice.delete);
    let inside = |at: u32, mark: &Marked| (mark.start < at) & (at < mark.end);
    let mention = (row.marks.iter())
        .find(|mark| mark.style.is_whole() & (inside(from, mark) | inside(to, mark)))?;
    row.text.get(mention.start as usize..mention.end as usize)
}

fn kept(row: &PageBlock, whole: &Splice, splice: &Splice, styled: &[Marked]) -> Vec<Marked> {
    let replaced = match splice.delete {
        0 => whole,
        _ => splice,
    };
    let (from, to) = (replaced.at, replaced.at + replaced.delete);
    let links_anew = (styled.iter()).any(|mark| matches!(mark.style, Style::Link(_)));
    (row.marks.iter())
        .filter(|mark| (mark.start <= from) & (to <= mark.end))
        .filter(|mark| match mark.style {
            Style::Mention(_) => false,
            Style::Link(_) => !links_anew,
            _ => true,
        })
        .map(|mark| Marked {
            start: from,
            end: from + replaced.insert.len() as u32,
            style: mark.style.clone(),
        })
        .collect()
}
