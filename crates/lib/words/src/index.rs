//! A word index a program keeps of texts of its own: each word of a text in a row with the key its
//! text is read by, kept as the write that changes the text lands; and the walk that finds the texts
//! holding every word asked for, in the order of their keys among those of one word.
use std::collections::BTreeSet;

use program::{Error, ExecCtx, QueryCtx, Range, invalid};
use store::{KeyCodec, Listing, PageResponse, Set, Starting, starting};

use crate::{Budget, Wanted, fold, pieces, starts_before};

pub struct Index<K: 'static> {
    rows: Set<(String, K)>,
    in_every_text: &'static [&'static str],
}

/// Where a search goes on: from which of the words it walks, and from which key of their lists.
type At = (String, Vec<u8>);

fn words_of(text: &str) -> BTreeSet<String> {
    let folded = fold(text);
    let cut = pieces(&folded).into_iter();
    cut.map(|(word, _)| word.to_owned()).collect()
}

impl<K: KeyCodec + Ord + Clone> Index<K> {
    /// `in_every_text`: words whose rows tell no text from another, walked only for want of others.
    pub const fn new(rows: Set<(String, K)>, in_every_text: &'static [&'static str]) -> Index<K> {
        Index {
            rows,
            in_every_text,
        }
    }

    /// Keeps the words of `text` at `key` in place of those of what it `was`, and answers how many
    /// it holds, or none where nothing changed.
    pub fn keep(&self, ctx: &ExecCtx, key: &K, was: Option<&str>, text: &str) -> usize {
        if was == Some(text) {
            return 0;
        }
        let was = was.map(words_of).unwrap_or_default();
        let is = words_of(text);
        for gone in was.difference(&is) {
            self.rows.remove(ctx, &(gone.clone(), key.clone()));
        }
        for came in is.difference(&was) {
            self.rows.insert(ctx, &(came.clone(), key.clone()));
        }
        is.len()
    }

    /// A page of what holds the words wanted, each read by its key with the text its words are kept
    /// from. It ends once the budget is spent, so it may hold few or none and still go on.
    pub fn found<T>(
        &self,
        ctx: &QueryCtx,
        wanted: &Wanted,
        listing: &Listing,
        budget: &mut Budget,
        read: impl Fn(&K) -> Result<(T, String), Error>,
    ) -> Result<PageResponse<T>, Error> {
        let from = match listing.after() {
            None => At::default(),
            Some(mut bytes) => {
                let word = String::decode_key(&mut bytes).ok_or_else(|| {
                    invalid("a search page cursor does not decode: search again without a cursor")
                })?;
                (word, bytes.to_vec())
            }
        };
        let search = Search {
            index: self,
            walks: Walks::of(wanted, self.in_every_text),
            wanted,
            most: usize::try_from(listing.limit()).unwrap_or(usize::MAX),
            read,
        };
        let mut found = Vec::new();
        let next = search.pass(ctx, from, &mut found, budget)?;
        let next = next.map(|(word, key)| [word.key_bytes(), key].concat());
        Ok(listing.page(found, next))
    }
}

/// The lists a search walks: the one of its longest word, or those of every word that begins as its
/// last one does.
enum Walks {
    Word(String),
    Starting(String),
}

impl Walks {
    fn of(wanted: &Wanted, in_every_text: &[&str]) -> Walks {
        let lists = wanted.lists();
        let tells_some_apart = |word: &String| !in_every_text.contains(&word.as_str());
        let whole = lists.whole.into_iter();
        let longest = match lists.start {
            Some(_) => whole.filter(tells_some_apart).max_by_key(String::len),
            None => whole.max_by_key(|word| (tells_some_apart(word), word.len())),
        };
        match (longest, lists.start) {
            (Some(word), Some(start)) if word.len() > start.len() => Walks::Word(word),
            (Some(word), None) => Walks::Word(word),
            (_, start) => Walks::Starting(start.unwrap_or_default()),
        }
    }

    fn lists(&self, ctx: &QueryCtx, within: &str, word: &str) -> Result<Starting, Error> {
        match self {
            Walks::Word(word) => Ok(Starting {
                words: vec![word.clone()],
                next: None,
            }),
            Walks::Starting(start) => {
                starting(|range| Ok(ctx.scan(range)), within.as_bytes(), start, word)
            }
        }
    }
}

struct Search<'w, K: 'static, R> {
    index: &'w Index<K>,
    wanted: &'w Wanted,
    walks: Walks,
    most: usize,
    read: R,
}

enum Held {
    Here,
    No,
    Unread,
}

impl<K: KeyCodec + Ord + Clone, R> Search<'_, K, R> {
    fn pass<T>(
        &self,
        ctx: &QueryCtx,
        (mut word, mut from): At,
        found: &mut Vec<T>,
        budget: &mut Budget,
    ) -> Result<Option<At>, Error>
    where
        R: Fn(&K) -> Result<(T, String), Error>,
    {
        loop {
            let some = self.walks.lists(ctx, self.index.rows.prefix(), &word)?;
            if let Some(at) = self.walk(ctx, &some.words, &word, &from, found, budget)? {
                return Ok(Some((word, at.key_bytes())));
            }
            let Some(next) = some.next else {
                return Ok(None);
            };
            (word, from) = (next, Vec::new());
        }
    }

    fn walk<T>(
        &self,
        ctx: &QueryCtx,
        words: &[String],
        first: &str,
        from: &[u8],
        found: &mut Vec<T>,
        budget: &mut Budget,
    ) -> Result<Option<K>, Error>
    where
        R: Fn(&K) -> Result<(T, String), Error>,
    {
        let mut fronts = BTreeSet::new();
        for word in words {
            fronts.extend(self.front(ctx, word, from, budget)?);
        }
        let mut read = None;
        while let Some((at, word)) = fronts.pop_first() {
            let past = [at.key_bytes(), vec![0]].concat();
            fronts.extend(self.front(ctx, &word, &past, budget)?);
            if read.as_ref() == Some(&at) {
                continue;
            }
            if budget.is_spent() {
                return Ok(Some(at));
            }
            let (row, text) = (self.read)(&at)?;
            match self.held(&text, first, budget) {
                Held::Unread => return Ok(Some(at)),
                Held::Here if found.len() >= self.most => return Ok(Some(at)),
                Held::Here => found.push(row),
                Held::No => {}
            }
            read = Some(at);
            budget.moved();
        }
        Ok(None)
    }

    fn held(&self, text: &str, first: &str, budget: &mut Budget) -> Held {
        if !budget.affords(text) {
            return Held::Unread;
        }
        budget.read(text);
        let folded = fold(text);
        if !self.wanted.held_by(&folded, budget) {
            return Held::No;
        }
        let was_told = match &self.walks {
            Walks::Starting(start) if !first.is_empty() => {
                starts_before(&folded, start, first, budget)
            }
            _ => false,
        };
        match was_told {
            true => Held::No,
            false => Held::Here,
        }
    }

    fn front(
        &self,
        ctx: &QueryCtx,
        word: &str,
        from: &[u8],
        budget: &mut Budget,
    ) -> Result<Option<(K, String)>, Error> {
        budget.steps(1);
        let rows = &self.index.rows;
        let of_the_word = rows.key(&word.to_owned());
        let end = abi::prefix_end(&of_the_word);
        let range = Range::new([&of_the_word, from].concat(), end).limit(1);
        let found = rows.scan(ctx, range)?.into_iter().next();
        Ok(found.map(|(word, at)| (at, word)))
    }
}
