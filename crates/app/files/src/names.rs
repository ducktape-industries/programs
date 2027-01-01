//! The name index: each word of every entry's own name with the entries that hold it, nearest the top
//! first, and each middle of a word with the word. A word's entries stand in two orders: newest first
//! for a search of everything, and by path for one of a folder, which so passes over what lies elsewhere.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt, invalid, wrong_state};
use borsh::{BorshDeserialize, BorshSerialize};
use store::found::{FoundBy, FoundLink};
use store::{KeyCodec, LISTED, starting};

use crate::budget::Spent;
use crate::now::Tree;
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::places::{Places, named_at, path_in};
use crate::queries::{info, opened};
use crate::sight::Sight;
use crate::state::{
    EXTENSION_OF, NAMED, NAMED_BY_PATH, NAMED_BY_PATH_WHOLE, NAMES_WALK, NamesWalk, WITHIN_A_WORD,
    newest_first,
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

pub(crate) fn depth(path: &str) -> u32 {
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

/// The path an entry's words are kept under, and the commit that made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) at: String,
    pub(crate) created: u64,
}

impl Named {
    fn words(&self) -> BTreeSet<String> {
        words_of(name_of(&self.at))
    }

    fn row(&self, kept: &str, word: &str) -> (String, u32, u64, String) {
        let created = newest_first(self.created);
        (word.to_owned(), depth(&self.at), created, kept.to_owned())
    }
}

fn by_path(path: &str, word: &str) -> (String, u32, String) {
    (word.to_owned(), depth(path), path.to_owned())
}

pub(crate) fn keep(ctx: &ExecCtx, kept: &str, named: &Named) -> u64 {
    let mut written = 0;
    for word in named.words() {
        written += keep_middles(ctx, &word);
        let row = named.row(kept, &word);
        if !NAMED.has(ctx, &row) {
            NAMED.insert(ctx, &row);
            written += 1;
        }
        let row = by_path(&named.at, &word);
        if !NAMED_BY_PATH.has(ctx, &row) {
            NAMED_BY_PATH.insert(ctx, &row);
            written += 1;
        }
    }
    written
}

pub(crate) fn change(ctx: &ExecCtx, kept: &str, was: Option<&Named>, now: Option<&Named>) -> u64 {
    if was == now {
        return 0;
    }
    let written = now.map_or(0, |now| keep(ctx, kept, now));
    let Some(was) = was else {
        return written;
    };
    let words = now.map(Named::words).unwrap_or_default();
    for word in was.words() {
        let row = was.row(kept, &word);
        let is_still_there = now.is_some_and(|now| now.row(kept, &word) == row);
        let keeps_the_word = words.contains(&word);
        let keeps_the_row = keeps_the_word && is_still_there;
        if !keeps_the_row {
            NAMED.remove(ctx, &row);
        }
        let in_use = keeps_the_word || is_in_use(ctx, &word);
        if !in_use {
            for middle in middles(&word) {
                WITHIN_A_WORD.remove(ctx, &middle);
            }
        }
    }
    written
}

pub(crate) fn replaced(ctx: &ExecCtx, kept: &str, was: &Named) {
    for word in was.words() {
        NAMED.remove(ctx, &was.row(kept, &word));
    }
}

pub(crate) fn keep_path(ctx: &ExecCtx, path: &str) {
    for word in words_of(name_of(path)) {
        let key = by_path(path, &word);
        if !NAMED_BY_PATH.has(ctx, &key) {
            NAMED_BY_PATH.insert(ctx, &key);
        }
    }
}

pub(crate) fn forget_path(ctx: &ExecCtx, path: &str) {
    for word in words_of(name_of(path)) {
        NAMED_BY_PATH.remove(ctx, &by_path(path, &word));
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
    for ((word, _, _, kept), ()) in batch.rows {
        let path = match EXTENSION_OF.get(ctx, &kept)? {
            Some(row) => named_at(&kept, &row),
            None => path_in(&kept),
        };
        NAMED_BY_PATH.insert(ctx, &by_path(&path, &word));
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

/// Which order of the words a search began in, which it keeps to its end, and where it goes on.
#[derive(BorshSerialize, BorshDeserialize)]
struct Cursor {
    goes: Goes,
    is_by_path: abi::open::Later<Option<bool>>,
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

/// What a row names: an entry by what its rows are kept under, or the path one stands at.
enum Row {
    Entry(String),
    Path(String),
}

impl Entries {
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

    fn read(&self, row: &[u8]) -> Result<Row, Error> {
        let mut rest = row;
        let read = match self {
            Entries::Everywhere => {
                <(u32, u64, String)>::decode_key(&mut rest).map(|(.., kept)| Row::Entry(kept))
            }
            Entries::Beneath(_) => {
                <(u32, String)>::decode_key(&mut rest).map(|(_, path)| Row::Path(path))
            }
        };
        read.ok_or_else(|| corrupt("a word's entries", row, "a row does not decode"))
    }
}

struct Search<'a> {
    ctx: &'a QueryCtx,
    now: Tree,
    entries: Entries,
    within: String,
    places: Places<'a>,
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
    let from: Option<Cursor> = (listing.after())
        .map(|bytes| {
            abi::decode(bytes).map_err(|_| {
                invalid("a cursor of this search does not decode: search again without one")
            })
        })
        .transpose()?;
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
    let within = format!("{}/", join(&under).trim_end_matches('/'));
    let paths_are_whole = !under.is_empty() && !crate::following::is_beside(ctx, &within)?;
    let is_by_path = match &from {
        Some(cursor) => cursor.is_by_path.0.unwrap_or(!under.is_empty()),
        None => paths_are_whole,
    };
    let would_pass_over_some = is_by_path && !paths_are_whole;
    if would_pass_over_some {
        return Err(wrong_state(
            "a folder was moved here since this search began, and the order of the paths it goes on by is being mended: search again from the start",
        ));
    }
    let entries = match is_by_path {
        true => Entries::Beneath(within.clone().into_bytes()),
        false => Entries::Everywhere,
    };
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
        within,
        places: Places::of(ctx),
        most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
        folders,
        sight,
        terms,
    };
    let (found, next) = search.read(from.map(|cursor| cursor.goes).unwrap_or_default())?;
    let next = next.map(|goes| {
        abi::encode(&Cursor {
            goes,
            is_by_path: abi::open::Later(Some(is_by_path)),
        })
    });
    Ok(listing.page(found, next))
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
            if let Some(entry) = self.shown(&row, &from.place, spent)? {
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
        row: &[u8],
        first: &Place,
        spent: &mut Spent,
    ) -> Result<Option<EntryInfo>, Error> {
        let (path, kept) = match self.entries.read(row)? {
            Row::Entry(kept) => (self.places.path_of(&kept)?, Some(kept)),
            Row::Path(path) => (Some(path), None),
        };
        spent.steps(self.places.newly_asked());
        let Some(path) = path.filter(|path| path.starts_with(&self.within)) else {
            return Ok(None);
        };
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
        let is_another = match (&node, kept) {
            (Some(_), Some(kept)) => self.places.kept_at(&at)? != kept,
            _ => false,
        };
        spent.steps(self.places.newly_asked());
        if is_another {
            return Ok(None);
        }
        node.map(|node| info(self.ctx, path, node, At::Head))
            .transpose()
    }
}
