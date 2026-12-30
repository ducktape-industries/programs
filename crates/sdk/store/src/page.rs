//! Bounded, resumable query pages over `program`'s `Range`: the one paging
//! vocabulary every program's queries speak.

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use program::{invalid, stale};

pub const LISTED: u64 = 20;

/// What `PageRequest::after` and `PageResponse::next` carry, opaque to clients: the
/// listing the cursor belongs to (`scope`), what the program pinned it to
/// ([`Listing::pinned`]; 0 where nothing pins it), and the raw position to
/// resume after. It names no height, so a page that lists the same rows ends
/// at the same cursor whichever block it was read at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Cursor {
    pub pin: u64,
    pub scope: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct PageRequest {
    pub after: Option<Vec<u8>>,
    pub limit: Option<u64>,
}

impl PageRequest {
    pub const fn first(limit: u64) -> PageRequest {
        PageRequest::resume(None, limit)
    }

    /// The page after the one that answered `next`
    /// ([`PageResponse::next`]; `None` asks the first page again).
    pub const fn resume(next: Option<Vec<u8>>, limit: u64) -> PageRequest {
        PageRequest {
            after: next,
            limit: Some(limit),
        }
    }

    pub const fn every() -> PageRequest {
        PageRequest::first(u64::MAX)
    }

    pub fn limit(&self) -> u64 {
        self.limit.unwrap_or(LISTED).max(1)
    }

    /// The same page, its limit capped at `max` (a program's own bound).
    pub fn bounded(&self, max: u64) -> PageRequest {
        PageRequest::resume(self.after.clone(), self.limit().min(max.max(1)))
    }

    /// The scope a listing binds its cursors to: the borsh of the query's
    /// identifying arguments (a prefix, a channel, a repo and ref).
    pub fn scope_of(args: &impl BorshSerialize) -> Vec<u8> {
        abi::encode(args)
    }

    /// The cursor `after` carries, refused when it belongs to another
    /// listing than `scope`.
    pub fn open(&self, scope: &[u8]) -> Result<Option<Cursor>, Error> {
        let Some(bytes) = &self.after else {
            return Ok(None);
        };
        let cursor: Cursor =
            abi::decode(bytes).map_err(|_| invalid("a page cursor does not decode"))?;
        if cursor.scope != scope {
            return Err(stale(
                "the cursor belongs to another listing: send it with everything else the question held when it answered this next, or leave it out to start over",
            ));
        }
        Ok(Some(cursor))
    }

    pub fn listing(&self, ctx: &QueryCtx, scope: Vec<u8>) -> Result<Listing, Error> {
        let height = ctx.env().height;
        let cursor = self.open(&scope)?;
        Ok(Listing {
            limit: self.limit(),
            cursor_pin: cursor.as_ref().map(|c| c.pin),
            after: cursor.map(|c| c.after),
            scope,
            height,
            pin: 0,
        })
    }
}

/// A `PageRequest` opened over one listing (see `PageRequest::listing`).
#[derive(Debug)]
pub struct Listing {
    limit: u64,
    after: Option<Vec<u8>>,
    scope: Vec<u8>,
    height: u64,
    pin: u64,
    /// What the cursor was pinned to, for a program whose listings are
    /// rewritten (forge refuses a cursor pinned to another write count).
    pub cursor_pin: Option<u64>,
}

/// The part a page of [`Listing::each`] goes on in, and where in it.
type GoesOn<K> = (K, Option<Vec<u8>>);

impl Listing {
    pub fn limit(&self) -> u64 {
        self.limit
    }

    pub fn pinned(mut self, pin: u64) -> Self {
        self.pin = pin;
        self
    }

    fn next(&self, after: Vec<u8>) -> Vec<u8> {
        abi::encode(&Cursor {
            pin: self.pin,
            scope: self.scope.clone(),
            after,
        })
    }

    pub fn offset(&self) -> Result<usize, Error> {
        match &self.after {
            None => Ok(0),
            Some(bytes) => <[u8; 8]>::try_from(bytes.as_slice())
                .map(|b| u64::from_be_bytes(b) as usize)
                .map_err(|_| invalid("a list cursor is an 8-byte offset")),
        }
    }

    pub fn after(&self) -> Option<&[u8]> {
        self.after.as_deref()
    }

    pub fn page<T>(&self, items: Vec<T>, resume_after: Option<Vec<u8>>) -> PageResponse<T> {
        PageResponse {
            height: self.height,
            items,
            next: resume_after.map(|after| self.next(after)),
        }
    }

    pub fn scan(&self, prefix: &[u8]) -> program::Range {
        let mut scan = program::Range::prefix(prefix);
        if let Some(after) = &self.after {
            let start = scan.start.clone();
            scan = scan.after(after);
            scan.start = scan.start.max(start);
        }
        scan.limit = Some(self.limit);
        scan
    }

    pub fn scan_ahead(&self, prefix: &[u8]) -> program::Range {
        self.scan(prefix).limit(self.limit.saturating_add(1))
    }

    /// Consume ordered rows, retaining one lookahead to detect the final page.
    pub fn reply<T>(&self, rows: impl IntoIterator<Item = (Vec<u8>, T)>) -> PageResponse<T> {
        let rows = rows.into_iter();
        self.taken(rows.filter(|(key, _)| self.after.as_ref().is_none_or(|after| key > after)))
    }

    pub fn reply_descending<T>(
        &self,
        rows: impl IntoIterator<Item = (Vec<u8>, T)>,
    ) -> PageResponse<T> {
        let rows = rows.into_iter();
        self.taken(rows.filter(|(key, _)| self.after.as_ref().is_none_or(|after| key < after)))
    }

    fn taken<T>(&self, mut rows: impl Iterator<Item = (Vec<u8>, T)>) -> PageResponse<T> {
        let mut items = Vec::new();
        let mut last = None;
        for (key, item) in rows.by_ref().take(self.limit as usize) {
            last = Some(key);
            items.push(item);
        }
        let next = rows.next().and(last).map(|key| self.next(key));
        PageResponse {
            height: self.height,
            items,
            next,
        }
    }

    /// One page over several listings read one after another, each at a key that grows: `read`
    /// answers a page of the one it is handed, and the cursor resumes inside that one.
    pub fn each<K, S, P>(
        &self,
        parts: impl IntoIterator<Item = (K, S)>,
        mut read: impl FnMut(&K, S, &PageRequest) -> Result<P, Error>,
    ) -> Result<PageResponse<P::Row>, Error>
    where
        K: BorshSerialize + BorshDeserialize + PartialOrd,
        P: Page,
    {
        let resumed = self.resumed_in::<K>()?;
        let mut items = Vec::new();
        for (at, part) in parts {
            let after = match &resumed {
                Some((from, _)) if at < *from => continue,
                Some((from, after)) if at == *from => after.clone(),
                _ => None,
            };
            let left = self.limit.saturating_sub(items.len() as u64);
            if left == 0 {
                return Ok(self.page(items, Some(abi::encode(&(at, None::<Vec<u8>>)))));
            }
            let page = read(&at, part, &PageRequest::resume(after, left))?;
            let (rows, next) = page.into_parts();
            items.extend(rows);
            if next.is_some() {
                return Ok(self.page(items, Some(abi::encode(&(at, next)))));
            }
        }
        Ok(self.page(items, None))
    }

    /// [`Self::each`] over the rows of a table, of which there may be more than a page reads: `parts`
    /// answers the ones from a key on, that one included, and no more of them than it is told.
    pub fn each_from<S, P>(
        &self,
        parts: impl FnOnce(Option<Vec<u8>>, u64) -> Result<Vec<(Vec<u8>, S)>, Error>,
        read: impl FnMut(&Vec<u8>, S, &PageRequest) -> Result<P, Error>,
    ) -> Result<PageResponse<P::Row>, Error>
    where
        P: Page,
    {
        let from = self.resumed_in::<Vec<u8>>()?.map(|(from, _)| from);
        let mut parts = parts(from, self.limit.saturating_add(1))?;
        let a_page = parts.len().min(self.limit as usize);
        let past_it = parts.split_off(a_page).into_iter().next();
        let page = self.each(parts, read)?;
        Ok(match (&page.next, past_it) {
            (None, Some((at, _))) => {
                self.page(page.items, Some(abi::encode(&(at, None::<Vec<u8>>))))
            }
            _ => page,
        })
    }

    fn resumed_in<K: BorshDeserialize>(&self) -> Result<Option<GoesOn<K>>, Error> {
        let resumed = self
            .after
            .as_ref()
            .map(|after| abi::decode(after).map_err(|_| invalid("a page cursor does not decode")));
        resumed.transpose()
    }

    /// A page of an in-memory list: the cursor's position is the big-endian
    /// offset of the next item.
    pub fn slice<T: Clone>(&self, values: &[T]) -> Result<PageResponse<T>, Error> {
        let start = self.offset()?;
        if start > values.len() {
            return Err(invalid("cursor past the end of this listing"));
        }
        let end = start.saturating_add(self.limit as usize).min(values.len());
        Ok(PageResponse {
            height: self.height,
            items: values[start..end].to_vec(),
            next: (end < values.len()).then(|| self.next((end as u64).to_be_bytes().to_vec())),
        })
    }
}

/// A bounded query result. Resume with `next` as `PageRequest::after` on the same query.
/// Height identifies the answering state; pagination does not pin a snapshot.
/// Two pages are equal when they list the same and end at the same cursor,
/// whichever blocks they were read at: a reader that compares what it read
/// with what it shows is moved by the listing, not by the chain's height.
#[derive(
    Clone, Debug, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Serialize, Deserialize,
)]
pub struct PageResponse<T> {
    pub height: u64,
    pub items: Vec<T>,
    pub next: Option<Vec<u8>>,
}

impl<T: PartialEq> PartialEq for PageResponse<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items && self.next == other.next
    }
}

impl<T> PageResponse<T> {
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> PageResponse<U> {
        PageResponse {
            height: self.height,
            items: self.items.into_iter().map(f).collect(),
            next: self.next,
        }
    }

    pub fn filter_map<U>(self, f: impl FnMut(T) -> Option<U>) -> PageResponse<U> {
        PageResponse {
            height: self.height,
            items: self.items.into_iter().filter_map(f).collect(),
            next: self.next,
        }
    }

    pub fn try_map<U>(
        self,
        f: impl FnMut(T) -> Result<U, Error>,
    ) -> Result<PageResponse<U>, Error> {
        Ok(PageResponse {
            height: self.height,
            items: self.items.into_iter().map(f).collect::<Result<_, _>>()?,
            next: self.next,
        })
    }
}

/// A page of a listing readers follow. It says no height: a node sends a followed answer again when
/// its bytes differ, so one that did would come whole with every write to a row it was read from.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct PageRows<T> {
    pub items: Vec<T>,
    pub next: Option<Vec<u8>>,
}

impl<T> From<PageResponse<T>> for PageRows<T> {
    fn from(page: PageResponse<T>) -> Self {
        PageRows {
            items: page.items,
            next: page.next,
        }
    }
}

/// What a listing is walked by: its rows, and the cursor of the page after them.
pub trait Page {
    type Row;
    fn into_parts(self) -> (Vec<Self::Row>, Option<Vec<u8>>);
}

impl<T> Page for PageResponse<T> {
    type Row = T;
    fn into_parts(self) -> (Vec<T>, Option<Vec<u8>>) {
        (self.items, self.next)
    }
}

impl<T> Page for PageRows<T> {
    type Row = T;
    fn into_parts(self) -> (Vec<T>, Option<Vec<u8>>) {
        (self.items, self.next)
    }
}

/// A page beside what holds of the whole list, which whoever gathers its rows does without.
impl<B, P: Page> Page for (B, P) {
    type Row = P::Row;
    fn into_parts(self) -> (Vec<P::Row>, Option<Vec<u8>>) {
        self.1.into_parts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(height: u64) -> QueryCtx {
        program::MockHost::default().query(program::Env {
            height,
            ..program::MockHost::env("test")
        })
    }

    fn listing(page: &PageRequest) -> Listing {
        page.listing(&at(7), b"p/".to_vec()).unwrap()
    }

    #[test]
    fn a_page_that_lists_the_same_is_the_same_whichever_block_it_was_read_at() {
        let read_at = |height, last| {
            let rows = [
                (b"p/3".to_vec(), 3u8),
                (b"p/4".to_vec(), last),
                (b"p/5".to_vec(), 5),
            ];
            let page = PageRequest::first(2);
            page.listing(&at(height), b"p/".to_vec())
                .unwrap()
                .reply(rows)
        };
        let read = read_at(7, 4);
        assert!(read.next.is_some());
        assert_eq!((read.height, read_at(9, 4).height), (7, 9));
        assert_eq!(read, read_at(9, 4));
        assert_ne!(read, read_at(9, 6));
    }

    #[test]
    fn a_page_scans_after_its_cursor_and_a_cursor_stays_in_its_listing() {
        let first = listing(&PageRequest::first(2)).reply([
            (b"p/3".to_vec(), 3u8),
            (b"p/4".to_vec(), 4),
            (b"p/5".to_vec(), 5),
        ]);
        let page = PageRequest::resume(first.next, 2);
        let scan = listing(&page).scan(b"p/");
        assert!(!scan.admits(b"p/4"));
        assert!(scan.admits(b"p/5"));
        assert_eq!(scan.limit, Some(2));
        assert_eq!(
            listing(&PageRequest::default()).scan(b"p/").limit,
            Some(LISTED)
        );
        assert_eq!(
            listing(&PageRequest::every()).scan(b"p/").limit,
            Some(u64::MAX)
        );
        assert_eq!(PageRequest::first(500).bounded(10).limit(), 10);
        let other = page.listing(&at(7), b"q/".to_vec()).unwrap_err();
        assert_eq!(other.code, program::code::STALE);
        assert_eq!(listing(&page).cursor_pin, Some(0));
        let pinned = listing(&PageRequest::first(2)).pinned(3).reply([
            (b"p/3".to_vec(), 3u8),
            (b"p/4".to_vec(), 4),
            (b"p/5".to_vec(), 5),
        ]);
        let page = PageRequest::resume(pinned.next, 2);
        assert_eq!(listing(&page).cursor_pin, Some(3));
        assert_eq!(pinned.height, 7);
        let garbage = PageRequest {
            after: Some(vec![1]),
            limit: None,
        };
        assert_eq!(
            garbage.open(b"p/").unwrap_err().code,
            program::code::INVALID_INPUT
        );
    }

    #[test]
    fn a_followed_page_is_the_same_bytes_at_any_block_until_a_row_moves() {
        let read = |height: u64, rows: &[u8]| {
            let listing = PageRequest::first(2).listing(&at(height), Vec::new());
            let rows = rows.iter().map(|row| (vec![*row], *row));
            abi::encode(&PageRows::from(listing.unwrap().reply(rows)))
        };
        assert_eq!(read(7, &[1, 2, 3]), read(9, &[1, 2, 3]));
        assert_ne!(read(7, &[1, 2, 3]), read(7, &[1, 3]));
    }

    #[test]
    fn pages_are_bounded_round_trip_and_resume_without_duplicates() {
        let rows: Vec<_> = (0..=255u8)
            .map(|n| (vec![n], n))
            .chain([(vec![255, 0], 0u8)])
            .collect();
        let total = rows.len();
        for limit in [None, Some(u64::MAX), Some(100), Some(0), Some(1)] {
            let page = PageRequest { after: None, limit };
            let encoded = abi::encode(&page);
            let page: PageRequest = abi::decode(&encoded).unwrap();
            let first = listing(&page).reply(rows.clone());
            assert_eq!(first.items.len(), (page.limit() as usize).min(total));
            assert_eq!(first.height, 7);
            let decoded: PageResponse<u8> = abi::decode(&abi::encode(&first)).unwrap();
            assert_eq!(decoded, first);
            let mut all = first.items;
            let mut next = first.next;
            while let Some(after) = next {
                let reply = listing(&PageRequest {
                    after: Some(after),
                    limit,
                })
                .reply(rows.clone());
                assert!(!reply.items.is_empty());
                all.extend(reply.items);
                next = reply.next;
            }
            assert_eq!(all.len(), total);
        }
        assert_eq!(listing(&PageRequest::default()).reply::<u8>([]).next, None);
    }

    #[test]
    fn pages_from_the_newest_back_reach_the_oldest_each_row_once() {
        let mut after = None;
        let mut read = Vec::new();
        loop {
            let page = PageRequest::resume(after, 2);
            let rows = [5u8, 4, 3, 2, 1].map(|n| (vec![n], n));
            let reply = listing(&page).reply_descending(rows);
            read.push(reply.items);
            after = reply.next;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(read, [vec![5, 4], vec![3, 2], vec![1]]);
    }

    #[test]
    fn a_page_with_no_limit_answers_listed_rows_and_a_cursor_to_the_rest() {
        let rows: Vec<_> = (0..=LISTED as u8).map(|n| (vec![n], n)).collect();
        let first = listing(&PageRequest::default()).reply(rows.clone());
        assert_eq!(first.items.len() as u64, LISTED);
        let rest = listing(&PageRequest {
            after: first.next,
            limit: None,
        })
        .reply(rows.clone());
        assert_eq!(rest.items, vec![LISTED as u8]);
        assert_eq!(rest.next, None);
        let every = listing(&PageRequest::every()).reply(rows);
        assert_eq!(every.items.len() as u64, LISTED + 1);
        assert_eq!(every.next, None);
    }

    #[test]
    fn a_cursor_cannot_escape_its_prefix() {
        let past = PageRequest::default()
            .listing(&at(1), b"c/1/".to_vec())
            .unwrap();
        let page = PageRequest {
            after: Some(past.next(b"a/".to_vec())),
            limit: None,
        };
        let scan = page
            .listing(&at(1), b"c/1/".to_vec())
            .unwrap()
            .scan(b"c/1/");
        assert!(!scan.admits(b"b/2"));
        assert!(scan.admits(b"c/1/2"));
        assert!(!scan.admits(b"c/2/2"));
    }

    #[test]
    fn several_listings_page_as_one_and_resume_inside_the_one_a_page_ended_in() {
        let kept: [(u8, Vec<u32>); 4] = [
            (1, vec![10, 11, 12]),
            (2, vec![]),
            (4, vec![40]),
            (7, vec![70, 71]),
        ];
        for limit in 1..=7 {
            let mut read = Vec::new();
            let mut after = None;
            loop {
                let page = listing(&PageRequest::resume(after, limit))
                    .each(kept.clone(), |_, rows, page| listing(page).slice(&rows))
                    .unwrap();
                assert!(page.items.len() as u64 <= limit);
                read.extend(page.items);
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(read, [10, 11, 12, 40, 70, 71], "{limit} a page");
        }
        let bad = listing(&PageRequest::default()).next(vec![1]);
        let read = listing(&PageRequest::resume(Some(bad), 2))
            .each(kept, |_, rows, page| listing(page).slice(&rows));
        assert!(read.is_err());
    }

    #[test]
    fn the_rows_of_a_table_page_as_one_and_no_more_of_them_are_read_than_a_page_holds() {
        let kept: [(u8, Vec<u32>); 6] = [
            (1, vec![10]),
            (2, vec![20, 21, 22]),
            (3, vec![]),
            (4, vec![]),
            (5, vec![50]),
            (6, vec![60]),
        ];
        for limit in 1..=7 {
            let mut read = Vec::new();
            let mut after = None;
            loop {
                let parts = |from: Option<Vec<u8>>, most: u64| {
                    let rows = kept.iter().map(|(at, rows)| (vec![*at], rows.clone()));
                    let from_there = rows.filter(|(at, _)| Some(at) >= from.as_ref());
                    Ok(from_there.take(most as usize).collect())
                };
                let page = listing(&PageRequest::resume(after, limit))
                    .each_from(parts, |_, rows, page| listing(page).slice(&rows))
                    .unwrap();
                assert!(page.items.len() as u64 <= limit);
                read.extend(page.items);
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(read, [10, 20, 21, 22, 50, 60], "{limit} a page");
        }
    }

    #[test]
    fn a_list_pages_by_offset() {
        let values: Vec<u32> = (0..5).collect();
        let at = |after| {
            listing(&PageRequest {
                after,
                limit: Some(2),
            })
        };
        let first = at(None).slice(&values).unwrap();
        assert_eq!(first.items, [0, 1]);
        let second = at(first.next).slice(&values).unwrap();
        assert_eq!(second.items, [2, 3]);
        let last = at(second.next).slice(&values).unwrap();
        assert_eq!((last.items, last.next), (vec![4], None));
        let bad = listing(&PageRequest::default()).next(vec![1]);
        assert!(at(Some(bad)).slice(&values).is_err());
    }
}
