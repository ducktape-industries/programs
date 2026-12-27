//! The name index: each word of every entry's own name with the entries that hold it, nearest the top
//! first and then newest created, and each middle of a word with the word, so that any part of a name
//! finds it. Kept with an entry's row (`extensions.rs`), and filled for older entries by a walk.
use std::collections::BTreeSet;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, invalid, wrong_state};
use borsh::{BorshDeserialize, BorshSerialize};
use store::{KeyCodec, LISTED, starting};
use words::Budget;

use crate::objects::{At, Folders};
use crate::paths::segments;
use crate::queries::{info, opened};
use crate::sight::Sight;
use crate::state::{HEAD, NAMED, NAMES_WALK, NamesWalk, WITHIN_A_WORD, newest_first};
use crate::tour;
use crate::{EntryInfo, PageRequest, PageResponse};

const LETTERS_OF_A_WORD_AT_MOST: usize = 40;
const TURNS_BETWEEN_LETTERS_AND_DIGITS_AT_MOST: usize = 3;

fn words_of(name: &str) -> BTreeSet<String> {
    let folded = words::fold(name);
    let pieces = words::pieces(&folded).into_iter();
    pieces.map(|(word, _)| word.to_owned()).collect()
}

fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn depth(path: &str) -> u32 {
    path.matches('/').count() as u32
}

fn is_an_id(word: &str) -> bool {
    let are_digits: Vec<bool> = word.chars().map(|c| c.is_ascii_digit()).collect();
    let turns = are_digits.windows(2).filter(|two| two[0] != two[1]).count();
    (are_digits.len() > LETTERS_OF_A_WORD_AT_MOST)
        | (turns > TURNS_BETWEEN_LETTERS_AND_DIGITS_AT_MOST)
}

fn middles(word: &str) -> Vec<(String, String)> {
    if is_an_id(word) {
        return Vec::new();
    }
    (word.char_indices().skip(1))
        .map(|(at, _)| (word[at..].to_owned(), word.to_owned()))
        .collect()
}

fn is_in_use(ctx: &QueryCtx, word: &str) -> bool {
    let rows = NAMED.prefix_of(&(word.to_owned(),)).limit(1);
    !ctx.scan(rows).is_empty()
}

pub(crate) fn keep(ctx: &ExecCtx, path: &str, created: u64) -> Result<u64, Error> {
    let mut written = 0;
    for word in words_of(name_of(path)) {
        if !is_in_use(ctx, &word) {
            let middles = middles(&word);
            WITHIN_A_WORD.insert_all(ctx, &middles);
            written += middles.len() as u64;
        }
        let row = (word, depth(path), newest_first(created), path.to_owned());
        if !NAMED.has(ctx, &row) {
            NAMED.insert(ctx, &row);
            written += 1;
        }
    }
    Ok(written)
}

pub(crate) fn forget(ctx: &ExecCtx, path: &str, created: u64) {
    for word in words_of(name_of(path)) {
        let row = (word, depth(path), newest_first(created), path.to_owned());
        NAMED.remove(ctx, &row);
        let (word, ..) = row;
        if !is_in_use(ctx, &word) {
            for middle in middles(&word) {
                WITHIN_A_WORD.remove(ctx, &middle);
            }
        }
    }
}

pub(crate) fn rewind(ctx: &ExecCtx, from: &[String], to: &[String]) -> Result<(), Error> {
    let Some(NamesWalk::Past(past)) = NAMES_WALK.get(ctx)? else {
        return Ok(());
    };
    if let Some(back) = tour::taken_back(&past, from, to) {
        NAMES_WALK.put(ctx, &NamesWalk::Past(back));
    }
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx) -> Result<bool, Error> {
    let past = match NAMES_WALK.get(ctx)? {
        Some(NamesWalk::Done) => return Ok(false),
        Some(NamesWalk::Past(past)) => past,
        None => Vec::new(),
    };
    let reached = tour::index_past(ctx, past, tour::ROWS_A_RUN)?;
    let goes_on = reached.is_some();
    NAMES_WALK.put(ctx, &reached.map_or(NamesWalk::Done, NamesWalk::Past));
    Ok(goes_on)
}

/// Where a word holds what was typed, in the order a search walks the words: those that start with it,
/// then the others by what is left of each from where it stands.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize,
)]
struct Place {
    is_within: bool,
    rest: String,
    word: String,
}

/// Where a search goes on: from which place of the words it walks, and from which row of their lists.
#[derive(Default, BorshSerialize, BorshDeserialize)]
struct Goes {
    place: Place,
    row: Vec<u8>,
}

struct Search<'a> {
    ctx: &'a QueryCtx,
    root: BlobId,
    under: Vec<String>,
    terms: Vec<String>,
    piece: String,
    most: usize,
    folders: Folders<'a>,
    sight: Sight<'a>,
}

pub(crate) fn find(
    ctx: &QueryCtx,
    text: &str,
    under: &str,
    page: &PageRequest,
) -> Result<PageResponse<EntryInfo>, Error> {
    let terms = words::search_terms(text);
    if terms.is_empty() {
        return Err(invalid("no name to look for: give any part of one"));
    }
    let under = segments(under)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("named", &terms, &under)))?;
    let from = match listing.after() {
        None => Goes::default(),
        Some(bytes) => abi::decode(bytes).map_err(|_| {
            invalid("a cursor of this search does not decode: search again without one")
        })?,
    };
    let sight = Sight::of(ctx);
    let head = HEAD.get(ctx)?;
    let folder = opened(ctx, &under, head.as_ref(), &sight)?;
    let pieces = terms.iter().flat_map(|term| words::pieces(term));
    let longest = pieces
        .map(|(piece, _)| piece)
        .max_by_key(|piece| piece.len());
    let (Some((under, ..)), Some(head), Some(piece)) = (folder, head, longest) else {
        return Ok(listing.page(Vec::new(), None));
    };
    if NAMES_WALK.get(ctx)? != Some(NamesWalk::Done) {
        return Err(wrong_state(
            "The names of older files are still being put in order, which an upgrade does once: search again in a while",
        ));
    }
    let search = Search {
        ctx,
        root: head.root,
        piece: piece.to_owned(),
        under,
        most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
        folders: Folders::of(ctx),
        sight,
        terms,
    };
    let (found, next) = search.read(from)?;
    Ok(listing.page(found, next.map(|goes| abi::encode(&goes))))
}

impl Search<'_> {
    fn read(&self, mut from: Goes) -> Result<(Vec<EntryInfo>, Option<Goes>), Error> {
        let budget = &mut Budget::of_a_page();
        let mut found = Vec::new();
        loop {
            let (places, next) = self.places_from(&from.place)?;
            budget.steps(LISTED);
            if let Some(row) = self.walk(&places, &from, &mut found, budget)? {
                let place = from.place;
                return Ok((found, Some(Goes { place, row })));
            }
            let next = next.map(|place| Goes {
                place,
                row: Vec::new(),
            });
            match next {
                Some(next) if !budget.is_spent() => from = next,
                next => return Ok((found, next)),
            }
        }
    }

    fn places_from(&self, from: &Place) -> Result<(Vec<Place>, Option<Place>), Error> {
        match from.is_within {
            false => self.starts_from(&from.word),
            true => self.middles_from(from),
        }
    }

    fn starts_from(&self, word: &str) -> Result<(Vec<Place>, Option<Place>), Error> {
        let rows = |range| NAMED.entries(self.ctx, range);
        let found = starting(rows, NAMED.prefix().as_bytes(), &self.piece, word)?;
        let start = |word: String| Place {
            is_within: false,
            rest: word.clone(),
            word,
        };
        let first_middle = Place {
            is_within: true,
            rest: self.piece.clone(),
            word: String::new(),
        };
        let next = found.next.map_or(first_middle, start);
        Ok((found.words.into_iter().map(start).collect(), Some(next)))
    }

    fn middles_from(&self, from: &Place) -> Result<(Vec<Place>, Option<Place>), Error> {
        let first = WITHIN_A_WORD.key(&(from.rest.clone(), from.word.clone()));
        let end = abi::prefix_end(&WITHIN_A_WORD.starting(&self.piece));
        let rows = WITHIN_A_WORD.scan(self.ctx, Range::new(first, end).limit(LISTED + 1))?;
        let mut places: Vec<Place> = (rows.into_iter())
            .map(|(rest, word)| Place {
                is_within: true,
                rest,
                word,
            })
            .collect();
        let next = places.split_off(places.len().min(LISTED as usize)).pop();
        places.retain(|place| self.place_in(&place.word).as_ref() == Some(place));
        Ok((places, next))
    }

    fn place_in(&self, word: &str) -> Option<Place> {
        let at = word.find(&self.piece)?;
        let is_within = at > 0;
        let is_listed = !is_within | !is_an_id(word);
        is_listed.then(|| Place {
            is_within,
            rest: word[at..].to_owned(),
            word: word.to_owned(),
        })
    }

    fn walk(
        &self,
        places: &[Place],
        from: &Goes,
        found: &mut Vec<EntryInfo>,
        budget: &mut Budget,
    ) -> Result<Option<Vec<u8>>, Error> {
        let nearest = (self.under.len() as u32 + 1).key_bytes();
        let start = from.row.as_slice().max(nearest.as_slice());
        let mut fronts = BTreeSet::new();
        for place in places {
            fronts.extend(self.front(&place.word, start, budget));
        }
        let mut read = None;
        while let Some((row, word)) = fronts.pop_first() {
            let after = [row.as_slice(), &[0]].concat();
            fronts.extend(self.front(&word, &after, budget));
            if read.as_ref() == Some(&row) {
                continue;
            }
            if budget.is_spent() {
                return Ok(Some(row));
            }
            let key = [NAMED.key(&(word,)), row.clone()].concat();
            let (.., path) = NAMED.key_of(&key)?;
            if let Some(entry) = self.shown(path, &from.place, budget)? {
                if found.len() >= self.most {
                    return Ok(Some(row));
                }
                found.push(entry);
            }
            read = Some(row);
            budget.moved();
        }
        Ok(None)
    }

    fn front(&self, word: &str, from: &[u8], budget: &mut Budget) -> Option<(Vec<u8>, String)> {
        budget.steps(1);
        let list = NAMED.key(&(word.to_owned(),));
        let range = Range::new([&list, from].concat(), abi::prefix_end(&list)).limit(1);
        let row = self.ctx.scan(range).into_iter().next()?;
        Some((row.key.get(list.len()..)?.to_vec(), word.to_owned()))
    }

    fn shown(
        &self,
        path: String,
        first: &Place,
        budget: &mut Budget,
    ) -> Result<Option<EntryInfo>, Error> {
        let at = segments(&path)?;
        if !at.starts_with(&self.under) {
            return Ok(None);
        }
        let name = name_of(&path);
        budget.read(name);
        budget.cut(name);
        let folded = words::fold(name);
        let holds_all = self.terms.iter().all(|term| folded.contains(term.as_str()));
        let was_met = || {
            let words = words_of(name);
            let mut places = words.iter().filter_map(|word| self.place_in(word));
            places.any(|place| place < *first)
        };
        let is_shown = holds_all && !was_met() && !self.sight.hides(&at)?;
        if !is_shown {
            return Ok(None);
        }
        let node = self.folders.node(&self.root, &at, At::Head)?;
        node.map(|node| info(self.ctx, path, node, At::Head))
            .transpose()
    }
}
