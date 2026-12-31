//! The name index: each word of every entry's own name with the entries that hold it, nearest the top
//! first, and each middle of a word with the word, so that any part of a name finds it. A word's
//! entries stand in two orders: newest created first for a search of everything, and by path for one
//! of a folder, which so passes over what lies elsewhere unread. Kept with an entry's row
//! (`extensions.rs`), and filled for older entries by a walk.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt, invalid, wrong_state};
use borsh::{BorshDeserialize, BorshSerialize};
use store::found::{FoundBy, FoundLink};
use store::{KeyCodec, LISTED, starting};

use crate::budget::Spent;
use crate::now::Tree;
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::queries::{info, opened};
use crate::sight::Sight;
use crate::state::{
    NAMED, NAMED_BY_PATH, NAMED_BY_PATH_WHOLE, NAMES_WALK, NamesWalk, WITHIN_A_WORD, newest_first,
};
use crate::tour;
use crate::{EntryInfo, PageRequest, PageResponse};

const LETTERS_OF_A_WORD_AT_MOST: usize = 40;
const TURNS_BETWEEN_LETTERS_AND_DIGITS_AT_MOST: usize = 3;

fn words_of(name: &str) -> BTreeSet<String> {
    words_in(&words::fold(name))
}

fn words_in(folded: &str) -> BTreeSet<String> {
    let pieces = words::pieces(folded).into_iter();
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

fn middles(word: &str) -> impl Iterator<Item = (String, String)> {
    let typed = match is_an_id(word) {
        true => "",
        false => word,
    };
    (typed.char_indices().skip(1)).map(move |(at, _)| (word[at..].to_owned(), word.to_owned()))
}

/// A word's middles are written and let go together, so the first says whether they are there.
fn keep_middles(ctx: &ExecCtx, word: &str) -> u64 {
    let first = middles(word).next();
    let is_kept = first.is_none_or(|first| WITHIN_A_WORD.has(ctx, &first));
    if is_kept {
        return 0;
    }
    let middles: Vec<_> = middles(word).collect();
    WITHIN_A_WORD.insert_all(ctx, &middles);
    middles.len() as u64
}

fn is_in_use(ctx: &QueryCtx, word: &str) -> bool {
    let rows = NAMED.prefix_of(&(word.to_owned(),)).limit(1);
    !ctx.scan(rows).is_empty()
}

fn by_path((word, depth, _, path): (String, u32, u64, String)) -> (String, u32, String) {
    (word, depth, path)
}

pub(crate) fn keep(ctx: &ExecCtx, path: &str, created: u64) -> Result<u64, Error> {
    let mut written = 0;
    for word in words_of(name_of(path)) {
        written += keep_middles(ctx, &word);
        let row = (word, depth(path), newest_first(created), path.to_owned());
        if !NAMED.has(ctx, &row) {
            NAMED.insert(ctx, &row);
            NAMED_BY_PATH.insert(ctx, &by_path(row));
            written += 2;
        }
    }
    Ok(written)
}

/// Lets go what an entry that `keep` just gave another date was kept under before.
pub(crate) fn forget_date(ctx: &ExecCtx, path: &str, created: u64) {
    for word in words_of(name_of(path)) {
        let row = (word, depth(path), newest_first(created), path.to_owned());
        NAMED.remove(ctx, &row);
    }
}

pub(crate) fn forget(ctx: &ExecCtx, path: &str, created: u64) {
    forget_date(ctx, path, created);
    for word in words_of(name_of(path)) {
        let row = (word, depth(path), path.to_owned());
        NAMED_BY_PATH.remove(ctx, &row);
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

pub(crate) fn by_path_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = NAMED.batch(ctx, after.as_deref(), tour::ROWS_A_RUN)?;
    for (row, ()) in batch.rows {
        NAMED_BY_PATH.insert(ctx, &by_path(row));
    }
    if batch.next.is_none() {
        NAMED_BY_PATH_WHOLE.put(ctx, &true);
    }
    Ok(batch.next)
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

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let found = find(ctx, typed, "/", page)?;
    Ok(found.filter_map(|entry| {
        let steps: Vec<&str> = entry.path.split('/').skip(1).collect();
        let (name, folder) = steps.split_last()?;
        Some(FoundLink {
            address: ducklink::path(&ctx.env().program, &steps)?,
            name: (*name).to_owned(),
            beside: format!("/{}", folder.join("/")),
            by: FoundBy::Name,
        })
    }))
}

/// The entries of a word in the order a search meets them, each named by its row past the word: all of
/// them, or by path those whose path begins with a folder's.
enum Entries {
    Everywhere,
    Beneath(Vec<u8>),
}

impl Entries {
    fn below(folder: &[String]) -> Entries {
        match folder.is_empty() {
            true => Entries::Everywhere,
            false => Entries::Beneath(format!("{}/", join(folder)).into_bytes()),
        }
    }

    fn of(&self, word: &str) -> Vec<u8> {
        let word = (word.to_owned(),);
        match self {
            Entries::Everywhere => NAMED.key(&word),
            Entries::Beneath(_) => NAMED_BY_PATH.key(&word),
        }
    }

    fn first(&self) -> Vec<u8> {
        match self {
            Entries::Everywhere => Vec::new(),
            Entries::Beneath(folder) => {
                let depth = folder.iter().filter(|byte| **byte == b'/').count() as u32;
                [&depth.key_bytes(), folder.as_slice()].concat()
            }
        }
    }

    /// The first row at or after this one that can be the folder's: this one where it is, else the
    /// folder's first at the same depth or at the next.
    fn at_or_after(&self, row: &[u8]) -> Option<Vec<u8>> {
        let Entries::Beneath(folder) = self else {
            return Some(row.to_vec());
        };
        let mut path = row;
        let depth = u32::decode_key(&mut path)?;
        if path.starts_with(folder) {
            return Some(row.to_vec());
        }
        let depth = match path < folder.as_slice() {
            true => depth,
            false => depth.checked_add(1)?,
        };
        Some([&depth.key_bytes(), folder.as_slice()].concat())
    }

    fn path(&self, row: &[u8]) -> Result<String, Error> {
        let mut rest = row;
        let path = match self {
            Entries::Everywhere => {
                <(u32, u64, String)>::decode_key(&mut rest).map(|(.., path)| path)
            }
            Entries::Beneath(_) => <(u32, String)>::decode_key(&mut rest).map(|(_, path)| path),
        };
        path.ok_or_else(|| corrupt("a word's entries", row, "a row does not decode"))
    }
}

struct Search<'a> {
    ctx: &'a QueryCtx,
    now: Tree,
    entries: Entries,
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
    let listing = page.listing(
        ctx,
        PageRequest::scope_of(&("found by name", &terms, &under)),
    )?;
    let from = match listing.after() {
        None => Goes::default(),
        Some(bytes) => abi::decode(bytes).map_err(|_| {
            invalid("a cursor of this search does not decode: search again without one")
        })?,
    };
    let sight = Sight::of(ctx);
    let folders = Folders::of(ctx);
    let folder = match under.is_empty() {
        true => Some(under),
        false => opened(&folders, &under, None, &sight)?.map(|(real, ..)| real),
    };
    let pieces = terms.iter().flat_map(|term| words::pieces(term));
    let longest = pieces
        .map(|(piece, _)| piece)
        .max_by_key(|piece| piece.len());
    let (Some(under), Some(piece)) = (folder, longest) else {
        return Ok(listing.page(Vec::new(), None));
    };
    let entries = Entries::below(&under);
    let is_filled = NAMES_WALK.get(ctx)? == Some(NamesWalk::Done)
        && match entries {
            Entries::Everywhere => true,
            Entries::Beneath(_) => NAMED_BY_PATH_WHOLE.get(ctx)? == Some(true),
        };
    if !is_filled {
        return Err(wrong_state(
            "The names of older files are still being put in order, which an upgrade does once: search again in a while",
        ));
    }
    let search = Search {
        ctx,
        now: Tree::now(ctx)?,
        piece: piece.to_owned(),
        entries,
        most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
        folders,
        sight,
        terms,
    };
    let (found, next) = search.read(from)?;
    Ok(listing.page(found, next.map(|goes| abi::encode(&goes))))
}

impl Search<'_> {
    fn read(&self, mut from: Goes) -> Result<(Vec<EntryInfo>, Option<Goes>), Error> {
        let spent = &mut Spent::nothing();
        let mut found = Vec::new();
        loop {
            let (places, next) = self.places_from(&from.place)?;
            spent.steps(LISTED);
            if let Some(row) = self.walk(&places, &from, &mut found, spent)? {
                let place = from.place;
                return Ok((found, Some(Goes { place, row })));
            }
            let next = next.map(|place| Goes {
                place,
                row: Vec::new(),
            });
            match next {
                Some(next) if !spent.is_all() => from = next,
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
        spent: &mut Spent,
    ) -> Result<Option<Vec<u8>>, Error> {
        let first = self.entries.first();
        let start = from.row.as_slice().max(first.as_slice());
        let mut fronts = BTreeSet::new();
        for place in places {
            fronts.extend(self.front(&place.word, start, spent));
        }
        let mut read = None;
        while let Some((row, word)) = fronts.pop_first() {
            let after = [row.as_slice(), &[0]].concat();
            fronts.extend(self.front(&word, &after, spent));
            if read.as_ref() == Some(&row) {
                continue;
            }
            if spent.is_all() {
                return Ok(Some(row));
            }
            let path = self.entries.path(&row)?;
            if let Some(entry) = self.shown(path, &from.place, spent)? {
                if found.len() >= self.most {
                    return Ok(Some(row));
                }
                found.push(entry);
            }
            read = Some(row);
        }
        Ok(None)
    }

    fn front(&self, word: &str, from: &[u8], spent: &mut Spent) -> Option<(Vec<u8>, String)> {
        let list = self.entries.of(word);
        let end = abi::prefix_end(&list);
        let mut at = from.to_vec();
        loop {
            spent.steps(1);
            let range = Range::new([list.as_slice(), &at].concat(), end.clone()).limit(1);
            let met = self.ctx.scan(range).into_iter().next()?;
            let row = met.key.get(list.len()..)?;
            at = self.entries.at_or_after(row)?;
            if at == row {
                return Some((at, word.to_owned()));
            }
        }
    }

    fn shown(
        &self,
        path: String,
        first: &Place,
        spent: &mut Spent,
    ) -> Result<Option<EntryInfo>, Error> {
        let name = name_of(&path);
        spent.letters(&path, name);
        let folded = words::fold(name);
        let holds_all = self.terms.iter().all(|term| folded.contains(term.as_str()));
        let was_met = || {
            let words = words_in(&folded);
            let mut places = words.iter().filter_map(|word| self.place_in(word));
            places.any(|place| place < *first)
        };
        let is_found = holds_all && !was_met();
        if !is_found {
            return Ok(None);
        }
        let at: Vec<String> = path.split('/').skip(1).map(str::to_owned).collect();
        spent.shown(&path, at.len());
        spent.steps(at.len() as u64);
        let is_hidden = self.sight.hides(&at)?;
        spent.asked(self.sight.newly_asked());
        if is_hidden {
            return Ok(None);
        }
        let node = self.now.node(&self.folders, &at)?;
        spent.pages(self.folders.newly_read());
        node.map(|node| info(self.ctx, path, node, At::Head))
            .transpose()
    }
}
