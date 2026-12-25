//! One text out of two people's: the one that stands, and the one someone wrote over an older text
//! of it. What only one of them changed is as they left it; where both changed the same words both
//! are there, the standing ones first.
use std::ops::Range;

use gitcore::diff::{self, Hunk, Op};

const MOST_COMPARED: usize = 1_024;

pub fn both(began: &str, stands: &str, written: &str) -> String {
    if (began == written) | (stands == written) {
        return stands.to_owned();
    }
    if began == stands {
        return written.to_owned();
    }
    let ended = [began, stands, written].map(|text| match text {
        "" => String::new(),
        text => format!("{text}\n"),
    });
    let [began, stands, written] = ended
        .each_ref()
        .map(|text| text.split_inclusive('\n').collect());
    let text = Texts::of(began, stands, written).by_lines();
    text.strip_suffix('\n').unwrap_or(&text).to_owned()
}

struct Change {
    began: Range<usize>,
    now: Range<usize>,
}

struct Side<'a> {
    pieces: Vec<&'a str>,
    changes: Vec<Change>,
}

/// A stretch of the text both began from, and which changes of each side lie in it.
struct Region {
    began: Range<usize>,
    stands: Range<usize>,
    written: Range<usize>,
}

/// Three texts cut into the same kind of pieces, lines or words.
struct Texts<'a> {
    began: Vec<&'a str>,
    stands: Side<'a>,
    written: Side<'a>,
}

impl<'a> Side<'a> {
    fn over(began: &[&str], pieces: Vec<&'a str>) -> Self {
        let (from, to) = (a_line_each(began), a_line_each(&pieces));
        let changes = match diff::lines(from.as_bytes(), to.as_bytes(), MOST_COMPARED) {
            Ok(hunks) => changes(hunks),
            Err(_) => vec![one_change(began, &pieces)],
        };
        Self { pieces, changes }
    }

    fn within(&self, began: &Range<usize>, changes: &Range<usize>) -> &[&'a str] {
        let changes = &self.changes[changes.clone()];
        let (Some(first), Some(last)) = (changes.first(), changes.last()) else {
            return &[];
        };
        let from = first.now.start - (first.began.start - began.start);
        let to = last.now.end + (began.end - last.began.end);
        &self.pieces[from..to]
    }

    fn put_in(&self, changes: &Range<usize>) -> Vec<&'a str> {
        let changes = self.changes[changes.clone()].iter();
        changes
            .flat_map(|change| &self.pieces[change.now.clone()])
            .copied()
            .collect()
    }

    fn next_within(&self, region: &mut Range<usize>, taken: &mut Range<usize>) -> bool {
        let next = self.changes.get(taken.end);
        let Some(change) = next.filter(|change| touches(region, &change.began)) else {
            return false;
        };
        *region = region.start.min(change.began.start)..region.end.max(change.began.end);
        taken.end += 1;
        true
    }
}

impl<'a> Texts<'a> {
    fn of(began: Vec<&'a str>, stands: Vec<&'a str>, written: Vec<&'a str>) -> Self {
        Self {
            stands: Side::over(&began, stands),
            written: Side::over(&began, written),
            began,
        }
    }

    fn regions(&self) -> Vec<Region> {
        let mut regions = Vec::new();
        let (mut at, mut own_at) = (0, 0);
        loop {
            let next = [
                self.stands.changes.get(at),
                self.written.changes.get(own_at),
            ];
            let places = next.into_iter().flatten().map(|change| &change.began);
            let Some(first) = places.min_by_key(|began| (began.start, began.end)) else {
                return regions;
            };
            let (mut began, mut stands, mut written) = (first.clone(), at..at, own_at..own_at);
            while self.stands.next_within(&mut began, &mut stands)
                | self.written.next_within(&mut began, &mut written)
            {}
            (at, own_at) = (stands.end, written.end);
            regions.push(Region {
                began,
                stands,
                written,
            });
        }
    }

    fn laid(&self, regions: &[Region], both_changed: fn(&Self, &Region, &mut Laid)) -> String {
        let mut laid = Laid::default();
        let mut laid_to = 0;
        for region in regions {
            laid.put(&self.began[laid_to..region.began.start]);
            let began = &self.began[region.began.clone()];
            laid.is_a_line_gone |= began.contains(&"\n");
            match (region.stands.is_empty(), region.written.is_empty()) {
                (false, false) => both_changed(self, region, &mut laid),
                (true, _) => laid.put(self.written(region)),
                (false, true) => laid.put(self.standing(region)),
            }
            laid.is_a_line_gone |= began.contains(&"\n");
            laid_to = region.began.end;
        }
        laid.put(&self.began[laid_to..]);
        laid.text
    }

    fn standing(&self, region: &Region) -> &[&'a str] {
        self.stands.within(&region.began, &region.stands)
    }

    fn written(&self, region: &Region) -> &[&'a str] {
        self.written.within(&region.began, &region.written)
    }

    fn by_lines(&self) -> String {
        self.laid(&self.regions(), Self::lines_both_changed)
    }

    fn lines_both_changed(&self, region: &Region, laid: &mut Laid) {
        let stands = self.stands.put_in(&region.stands);
        let written = self.written.put_in(&region.written);
        if is_blank(&written) {
            return laid.put(&stands);
        }
        if is_blank(&stands) {
            return laid.put(&written);
        }
        if region.began.is_empty() {
            return laid.put_beside(&stands, &written, false);
        }
        let began = &self.began[region.began.clone()];
        let texts = [began, self.standing(region), self.written(region)].map(<[&str]>::concat);
        let [began, now, own] = texts.each_ref().map(|text| words(text));
        match Texts::of(began, now, own).by_words() {
            Some(text) => laid.put(&[&text]),
            None => laid.put_beside(&stands, &written, false),
        }
    }

    /// None where they changed the same words in more than one line: then their lines stand whole.
    fn by_words(&self) -> Option<String> {
        let mut lines: Vec<Vec<Region>> = Vec::new();
        for region in self.regions() {
            let began = &self.began[region.began.clone()];
            if self.differs(&region) & began.contains(&"\n") {
                return None;
            }
            let is_same_line = |line: &&mut Vec<Region>| {
                let from = line.last().map_or(0, |last| last.began.end);
                !self.began[from..region.began.end].contains(&"\n")
            };
            match lines.last_mut().filter(is_same_line) {
                Some(line) => line.push(region),
                None => lines.push(vec![region]),
            }
        }
        let mut regions = Vec::new();
        for line in lines {
            match line.iter().any(|region| self.puts_two(region)) {
                true => regions.extend(line.into_iter().reduce(Region::through)),
                false => regions.extend(line),
            }
        }
        Some(self.laid(&regions, Self::words_both_changed))
    }

    fn differs(&self, region: &Region) -> bool {
        let is_by_both = !region.stands.is_empty() & !region.written.is_empty();
        is_by_both && (self.standing(region) != self.written(region))
    }

    fn puts_two(&self, region: &Region) -> bool {
        let is_put_by_both = !is_blank(&self.stands.put_in(&region.stands))
            & !is_blank(&self.written.put_in(&region.written));
        is_put_by_both & self.differs(region)
    }

    fn words_both_changed(&self, region: &Region, laid: &mut Laid) {
        let is_put_by = |side: &Side<'_>, changes| !is_blank(&side.put_in(changes));
        let (stands, written) = (self.standing(region), self.written(region));
        match (
            is_put_by(&self.stands, &region.stands),
            is_put_by(&self.written, &region.written),
        ) {
            (true, true) => laid.put_beside(stands, written, self.is_a_line(&region.began)),
            (true, false) => laid.put(stands),
            (false, true) => laid.put(written),
            (false, false) => {}
        }
    }

    fn is_a_line(&self, began: &Range<usize>) -> bool {
        let is_end = |at: usize| self.began.get(at).is_none_or(|piece| *piece == "\n");
        let opens = began.start.checked_sub(1).is_none_or(is_end);
        opens & is_end(began.end)
    }
}

impl Region {
    fn through(self, last: Self) -> Self {
        Self {
            began: self.began.start..last.began.end,
            stands: self.stands.start..last.stands.end,
            written: self.written.start..last.written.end,
        }
    }
}

/// The text as it is put together. Two words are never run together where what stood between them
/// went: a space comes there, or the end of a line that went with it.
#[derive(Default)]
struct Laid {
    text: String,
    is_a_line_gone: bool,
}

impl Laid {
    fn put(&mut self, pieces: &[&str]) {
        let is_space = |edge: char| edge.is_whitespace() & (edge != '\n');
        for piece in pieces {
            let Some(start) = piece.chars().next() else {
                continue;
            };
            let end = self.text.chars().next_back().unwrap_or('\n');
            if is_space(end) & is_space(start) {
                continue;
            }
            if !end.is_whitespace() & !start.is_whitespace() {
                self.text.push(if self.is_a_line_gone { '\n' } else { ' ' });
            }
            self.text.push_str(piece);
            self.is_a_line_gone = false;
        }
    }

    fn put_beside(&mut self, stands: &[&str], written: &[&str], is_a_line: bool) {
        let (head, tail) = match is_a_line {
            true => (0, 0),
            false => alike(stands, written),
        };
        self.put(&stands[..stands.len() - tail]);
        let own = &written[head..written.len() - tail];
        let is_open = !self.text.is_empty() & !self.text.ends_with('\n');
        if is_a_line & is_open & !own.is_empty() {
            self.text.push('\n');
        }
        self.put(own);
        self.put(&stands[stands.len() - tail..]);
    }
}

fn a_line_each(pieces: &[&str]) -> String {
    let lines = pieces
        .iter()
        .flat_map(|piece| [piece.trim_end_matches('\n'), "\n"]);
    lines.collect()
}

fn changes(hunks: Vec<Hunk>) -> Vec<Change> {
    let mut changes: Vec<Change> = Vec::new();
    for hunk in hunks.into_iter().filter(|hunk| hunk.op != Op::Equal) {
        let goes_on = |last: &&mut Change| {
            (last.began.end == hunk.old.start) & (last.now.end == hunk.new.start)
        };
        match changes.last_mut().filter(goes_on) {
            Some(last) => {
                last.began.end = hunk.old.end;
                last.now.end = hunk.new.end;
            }
            None => changes.push(Change {
                began: hunk.old,
                now: hunk.new,
            }),
        }
    }
    changes
}

fn one_change(began: &[&str], now: &[&str]) -> Change {
    let (head, tail) = alike(began, now);
    Change {
        began: head..began.len() - tail,
        now: head..now.len() - tail,
    }
}

fn touches(region: &Range<usize>, began: &Range<usize>) -> bool {
    match (region.is_empty(), began.is_empty()) {
        (true, true) => region.start == began.start,
        (true, false) => (began.start < region.start) & (region.start < began.end),
        (false, true) => (region.start < began.start) & (began.start < region.end),
        (false, false) => (region.start < began.end) & (began.start < region.end),
    }
}

fn alike(one: &[&str], other: &[&str]) -> (usize, usize) {
    let is_alike = |pair: &(&&str, &&str)| pair.0 == pair.1;
    let head = one.iter().zip(other).take_while(is_alike).count();
    let ends = one[head..].iter().rev().zip(other[head..].iter().rev());
    (head, ends.take_while(is_alike).count())
}

fn is_blank(pieces: &[&str]) -> bool {
    pieces.iter().all(|piece| piece.trim().is_empty())
}

fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_another =
            |next: char| (next == '\n') | (next.is_whitespace() != first.is_whitespace());
        let end = match first {
            '\n' => 1,
            _ => rest.find(is_another).unwrap_or(rest.len()),
        };
        let (word, after) = rest.split_at(end);
        words.push(word);
        rest = after;
    }
    words
}

#[cfg(test)]
mod tests;
