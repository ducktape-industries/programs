//! Two writings that grew from the same words, as one: what either changed is changed once, and
//! where both wrote in one spot both stand, the account's first.
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::iter;
use std::ops::Range;

use view::wire::{TextRange, TextToken};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Passage {
    pub(super) text: String,
    pub(super) tokens: Vec<TextToken>,
}

struct Piece<'a> {
    said: &'a str,
    names: Option<&'a str>,
    at: Range<usize>,
}

struct Writing<'a> {
    passage: &'a Passage,
    pieces: Vec<Piece<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Account,
    Here,
}

struct Edit {
    by: By,
    was: Range<usize>,
    is: Range<usize>,
}

struct Spot {
    was: Range<usize>,
    edits: Vec<Edit>,
}

fn cut(text: &str, within: Range<usize>) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut goes_on = false;
    for (at, c) in text[within.clone()].char_indices() {
        let start = within.start + at;
        let end = start + c.len_utf8();
        let is_in_a_word = c.is_alphanumeric();
        match words.last_mut().filter(|_| goes_on & is_in_a_word) {
            Some(word) => word.end = end,
            None => words.push(start..end),
        }
        goes_on = is_in_a_word;
    }
    words
}

fn shifted(token: &TextToken, by: usize) -> TextToken {
    let by = by as u32;
    TextToken {
        range: TextRange {
            start: token.range.start + by,
            end: token.range.end + by,
        },
        id: token.id.clone(),
    }
}

impl Passage {
    fn pieces(&self) -> Vec<Piece<'_>> {
        let mut pieces = Vec::new();
        let mut at = 0;
        let piece = |at: Range<usize>, names| Piece {
            said: &self.text[at.clone()],
            names,
            at,
        };
        let mut tokens: Vec<&TextToken> = self.tokens.iter().collect();
        tokens.sort_by_key(|token| token.range.start);
        for token in tokens {
            let named = token.range.range();
            let before = cut(&self.text, at..named.start);
            pieces.extend(before.into_iter().map(|word| piece(word, None)));
            at = named.end;
            pieces.push(piece(named, Some(token.id.as_str())));
        }
        let rest = cut(&self.text, at..self.text.len());
        pieces.extend(rest.into_iter().map(|word| piece(word, None)));
        pieces
    }

    fn goes_on_with(&mut self, next: &Self) {
        let by = self.text.len();
        self.text.push_str(&next.text);
        let tokens = next.tokens.iter().map(|token| shifted(token, by));
        self.tokens.extend(tokens);
    }

    fn holds(&self, part: &Self) -> bool {
        let mut found = self.text.match_indices(&part.text);
        found.any(|(at, _)| {
            let mut tokens = part.tokens.iter().map(|token| shifted(token, at));
            tokens.all(|token| self.tokens.contains(&token))
        })
    }

    fn starts_a_line(&self) -> bool {
        self.text.starts_with('\n')
    }

    fn beside(self, here: Self) -> Self {
        if here.holds(&self) {
            return here;
        }
        if self.holds(&here) {
            return self;
        }
        let is_the_next_line = self.starts_a_line() & !here.starts_a_line();
        let (mut both, then) = match is_the_next_line {
            true => (here, self),
            false => (self, here),
        };
        if !then.starts_a_line() {
            both.text.push_str("\n\n");
        }
        both.goes_on_with(&then);
        both
    }
}

impl Piece<'_> {
    fn says(&self, other: &Piece<'_>) -> bool {
        (self.said == other.said) & (self.names == other.names)
    }
}

impl<'a> Writing<'a> {
    fn of(passage: &'a Passage) -> Self {
        Self {
            passage,
            pieces: passage.pieces(),
        }
    }

    fn part(&self, pieces: Range<usize>) -> Passage {
        let Some(pieces) = self.pieces.get(pieces).filter(|some| !some.is_empty()) else {
            return Passage::default();
        };
        let start = pieces[0].at.start;
        let end = pieces[pieces.len() - 1].at.end;
        let within = |token: &&TextToken| {
            let named = token.range.range();
            (named.start >= start) & (named.end <= end)
        };
        let tokens = self.passage.tokens.iter().filter(within);
        Passage {
            text: self.passage.text[start..end].to_owned(),
            tokens: tokens
                .map(|token| TextToken {
                    range: TextRange {
                        start: token.range.start - start as u32,
                        end: token.range.end - start as u32,
                    },
                    id: token.id.clone(),
                })
                .collect(),
        }
    }

    fn edits(&self, now: &Self, by: By) -> Vec<Edit> {
        let mut edits = Vec::new();
        let mut from = (0, 0);
        let ends = (self.pieces.len(), now.pieces.len());
        for (was, is) in kept(&self.pieces, &now.pieces).into_iter().chain([ends]) {
            let edit = Edit {
                by,
                was: from.0..was,
                is: from.1..is,
            };
            if !(edit.was.is_empty() & edit.is.is_empty()) {
                edits.push(edit);
            }
            from = (was + 1, is + 1);
        }
        edits
    }
}

fn kept(was: &[Piece<'_>], is: &[Piece<'_>]) -> Vec<(usize, usize)> {
    let mut kept = Vec::new();
    let mut left = vec![(0..was.len(), 0..is.len())];
    while let Some((mut before, mut after)) = left.pop() {
        let (first, then) = (&was[before.clone()], &is[after.clone()]);
        let both = first.iter().zip(then);
        let leading = both.take_while(|(one, other)| one.says(other)).count();
        let (first, then) = (&first[leading..], &then[leading..]);
        let both = first.iter().rev().zip(then.iter().rev());
        let trailing = both.take_while(|(one, other)| one.says(other)).count();
        kept.extend((0..leading).map(|at| (before.start + at, after.start + at)));
        before = before.start + leading..before.end - trailing;
        after = after.start + leading..after.end - trailing;
        kept.extend((0..trailing).map(|at| (before.end + at, after.end + at)));
        let anchors = said_once_in_both(was, is, &before, &after);
        let is_split = !anchors.is_empty();
        for (one, other) in anchors {
            kept.push((one, other));
            left.push((before.start..one, after.start..other));
            before.start = one + 1;
            after.start = other + 1;
        }
        if is_split {
            left.push((before, after));
        }
    }
    kept.sort_unstable();
    kept
}

fn said_once_in_both(
    was: &[Piece<'_>],
    is: &[Piece<'_>],
    before: &Range<usize>,
    after: &Range<usize>,
) -> Vec<(usize, usize)> {
    let once = |pieces: &[Piece<'_>], within: &Range<usize>| {
        let mut seen: BTreeMap<(String, Option<String>), Option<usize>> = BTreeMap::new();
        for at in within.clone() {
            let piece = &pieces[at];
            let said = (piece.said.to_owned(), piece.names.map(str::to_owned));
            let seen = seen.entry(said);
            seen.and_modify(|at| *at = None).or_insert(Some(at));
        }
        seen
    };
    let after = once(is, after);
    let mut pairs: Vec<(usize, usize)> = once(was, before)
        .into_iter()
        .filter(|((said, _), _)| !said.trim().is_empty())
        .filter_map(|(said, at)| Some((at?, (*after.get(&said)?)?)))
        .collect();
    pairs.sort_unstable();
    rising(&pairs)
}

fn rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut tops: Vec<usize> = Vec::new();
    let mut under: Vec<Option<usize>> = Vec::new();
    for (at, (_, is)) in pairs.iter().enumerate() {
        let pile = tops.partition_point(|top| pairs[*top].1 < *is);
        under.push(pile.checked_sub(1).map(|below| tops[below]));
        match tops.get_mut(pile) {
            Some(top) => *top = at,
            None => tops.push(at),
        }
    }
    let run = iter::successors(tops.last().copied(), |at| under[*at]);
    let mut run: Vec<(usize, usize)> = run.map(|at| pairs[at]).collect();
    run.reverse();
    run
}

impl Spot {
    fn over(&self, by: By) -> Option<Range<usize>> {
        let mut edits = self.edits.iter().filter(|edit| edit.by == by);
        let first = edits.next()?;
        let last = edits.next_back().unwrap_or(first);
        let start = first.is.start - (first.was.start - self.was.start);
        Some(start..last.is.end + (self.was.end - last.was.end))
    }

    fn says(&self, account: &Writing<'_>, here: &Writing<'_>) -> Passage {
        let theirs = self.over(By::Account).map(|part| account.part(part));
        let ours = self.over(By::Here).map(|part| here.part(part));
        match (theirs, ours) {
            (Some(theirs), Some(ours)) => theirs.beside(ours),
            (theirs, ours) => theirs.or(ours).unwrap_or_default(),
        }
    }
}

pub(super) fn merged(base: &Passage, account: &Passage, here: &Passage) -> Passage {
    let [base, account, here] = [base, account, here].map(Writing::of);
    let mut edits = base.edits(&account, By::Account);
    edits.extend(base.edits(&here, By::Here));
    edits.sort_by_key(|edit| (edit.was.start, edit.was.end));
    let said = |edit: &Edit| match edit.by {
        By::Account => account.part(edit.is.clone()).text,
        By::Here => here.part(edit.is.clone()).text,
    };
    let mut spots: Vec<Spot> = Vec::new();
    for edit in edits {
        let is_added = edit.was.is_empty() & said(&edit).starts_with('\n');
        let meets = |spot: &&mut Spot| {
            let is_under_one_line = !spot.edits.iter().any(|edit| said(edit).contains('\n'));
            let is_the_next_line = is_added & is_under_one_line;
            match edit.was.start.cmp(&spot.was.end) {
                Ordering::Less => true,
                Ordering::Equal => !is_the_next_line,
                Ordering::Greater => false,
            }
        };
        match spots.last_mut().filter(meets) {
            Some(spot) => {
                spot.was.end = spot.was.end.max(edit.was.end);
                spot.edits.push(edit);
            }
            None => spots.push(Spot {
                was: edit.was.clone(),
                edits: vec![edit],
            }),
        }
    }
    let mut whole = Passage::default();
    let mut from = 0;
    for spot in spots {
        whole.goes_on_with(&base.part(from..spot.was.start));
        whole.goes_on_with(&spot.says(&account, &here));
        from = spot.was.end;
    }
    whole.goes_on_with(&base.part(from..base.pieces.len()));
    whole
}

#[cfg(test)]
mod tests;
