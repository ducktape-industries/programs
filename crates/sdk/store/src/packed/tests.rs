//! A packed table over the mock host, beside the same table kept a row at a time.
use std::collections::BTreeMap;

use program::{ExecCtx, MockHost, Range, Work};

use super::{BROUGHT, FULL};
use crate::{Map, MoveReached, PageRequest, REACHED, Set};

type Key = (u64, u64);

const PACKED: Map<Key, String> = Map::packed("row/", "packs/").brought_by("rows in packs");
const ALONE: Map<Key, String> = Map::new("row/");
const NAMED: Set<String> = Set::packed("name/", "names/");

fn exec() -> ExecCtx {
    MockHost::default().exec(MockHost::env("test"))
}

fn place(ctx: &ExecCtx, after: &Option<Vec<u8>>) {
    let reached = match after {
        Some(place) => MoveReached::Cursor(place.clone()),
        None => MoveReached::End,
    };
    REACHED.put(ctx, &PACKED.walk().to_owned(), &reached);
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }
}

fn agrees(ctx: &ExecCtx, kept: &BTreeMap<Key, String>, numbers: &mut Numbers) {
    let all: Vec<_> = kept.clone().into_iter().collect();
    assert_eq!(PACKED.all(ctx).unwrap(), all);
    let falling = PACKED.scan(ctx, Range::prefix("row/").reverse()).unwrap();
    assert!(falling.iter().eq(all.iter().rev()));
    for _ in 0..40 {
        let (low, high) = ((numbers.below(8), numbers.below(400)), numbers.below(8));
        assert_eq!(PACKED.get(ctx, &low).unwrap().as_ref(), kept.get(&low));
        let limit = 1 + numbers.below(30);
        let range = Range::new(PACKED.key(&low), Some(PACKED.key(&high))).limit(limit);
        let within = |key: &Key| *key >= low && key.0 < high;
        let rising = all.iter().filter(|(key, _)| within(key));
        let read = PACKED.scan(ctx, range.clone()).unwrap();
        assert!(read.iter().eq(rising.clone().take(limit as usize)));
        let read = PACKED.scan(ctx, range.reverse()).unwrap();
        assert!(read.iter().eq(rising.rev().take(limit as usize)));
    }
    let mut page = PageRequest::first(7);
    let mut paged = Vec::new();
    loop {
        let read = PACKED.range(ctx, &page).unwrap();
        paged.extend(read.items);
        match read.next {
            Some(next) => page = PageRequest::resume(Some(next), 7),
            None => break,
        }
    }
    assert_eq!(paged, all);
}

#[test]
fn a_packed_table_reads_as_one_kept_a_row_at_a_time_whatever_is_written_and_removed() {
    let ctx = exec();
    let mut numbers = Numbers(9);
    let mut kept = BTreeMap::new();
    for round in 0..12 {
        for _ in 0..150 {
            let key = (numbers.below(8), numbers.below(400));
            let removes = numbers.below(3) == 0;
            match removes {
                true => {
                    PACKED.remove(&ctx, &key);
                    kept.remove(&key);
                }
                false => {
                    let value = "v".repeat(numbers.below(90) as usize);
                    PACKED.put(&ctx, &key, &value);
                    kept.insert(key, value);
                }
            }
        }
        let many: BTreeMap<Key, String> = (0..60)
            .map(|_| {
                (
                    (numbers.below(8), numbers.below(400)),
                    format!("many {round}"),
                )
            })
            .collect();
        PACKED.put_all(&ctx, &many);
        kept.extend(many);
        agrees(&ctx, &kept, &mut numbers);
    }
    for key in kept.keys() {
        PACKED.remove(&ctx, key);
    }
    assert!(ctx.scan(Range::prefix("packs/")).is_empty());
}

#[test]
fn rows_an_older_build_stored_alone_read_in_place_until_they_are_brought_in() {
    let ctx = exec();
    let mut numbers = Numbers(3);
    let mut kept = BTreeMap::new();
    for _ in 0..500 {
        let key = (numbers.below(8), numbers.below(400));
        ALONE.put(&ctx, &key, &"older".into());
        kept.insert(key, "older".to_owned());
    }
    agrees(&ctx, &kept, &mut numbers);
    let mut after = None;
    loop {
        let key = (numbers.below(8), numbers.below(400));
        PACKED.put(&ctx, &key, &"newer".into());
        kept.insert(key, "newer".into());
        let key = (numbers.below(8), numbers.below(400));
        PACKED.remove(&ctx, &key);
        kept.remove(&key);
        agrees(&ctx, &kept, &mut numbers);
        after = PACKED.bring(&ctx, after).unwrap();
        place(&ctx, &after);
        agrees(&ctx, &kept, &mut numbers);
        if after.is_none() {
            break;
        }
    }
    assert!(ALONE.all(&ctx).unwrap().is_empty());
}

#[test]
fn a_walk_begun_over_the_rows_stored_alone_goes_on_over_the_table() {
    let ctx = exec();
    let rows = BROUGHT + 2;
    for n in 0..rows {
        ALONE.put(&ctx, &(1, n), &String::new());
    }
    let begun = ALONE.batch(&ctx, None, 4).unwrap();
    PACKED.bring(&ctx, None).unwrap();
    let rest = PACKED.batch(&ctx, begun.next.as_deref(), rows).unwrap();
    let rest: Vec<u64> = rest.rows.into_iter().map(|((_, n), _)| n).collect();
    assert_eq!(rest, Vec::from_iter(4..rows));
}

#[test]
fn a_read_never_goes_back_over_what_the_walk_has_passed() {
    let ctx = exec();
    for n in 0..BROUGHT + 3 {
        ALONE.put(&ctx, &(1, n), &"older".into());
    }
    let after = PACKED.bring(&ctx, None).unwrap();
    place(&ctx, &after);
    ALONE.put(&ctx, &(0, 0), &"behind".into());
    let numbers = |range: Range| -> Vec<u64> {
        let rows = PACKED.scan(&ctx, range).unwrap();
        rows.into_iter().map(|((_, n), _)| n).collect()
    };
    let rising = Vec::from_iter(0..BROUGHT + 3);
    let falling = Vec::from_iter(rising.iter().rev().copied());
    let every = Range::prefix("row/");
    assert_eq!(numbers(every.clone()), rising);
    assert_eq!(numbers(every.clone().reverse()), falling);
    let behind = Range::new("row/", Some(PACKED.key(&(1u64, 0u64))));
    assert!(numbers(behind).is_empty());
    let after = PACKED.bring(&ctx, after).unwrap();
    place(&ctx, &after);
    ALONE.put(&ctx, &(9, 9), &"never there".into());
    assert_eq!(numbers(every.clone()), rising);
    assert_eq!(numbers(every.reverse()), falling);
}

#[test]
fn a_page_of_the_walk_takes_a_hundred_rows_and_no_more() {
    let ctx = exec();
    for n in 0..250 {
        ALONE.put(&ctx, &(1, n), &String::new());
    }
    let mut left = Vec::new();
    let mut after = None;
    loop {
        after = PACKED.bring(&ctx, after).unwrap();
        left.push(ALONE.all(&ctx).unwrap().len());
        if after.is_none() {
            break;
        }
    }
    assert_eq!(left, [150, 50, 0]);
}

fn packs_are_full(ctx: &ExecCtx, rows: u64, value: &str) {
    let stored = abi::encode(&value.to_owned()).len();
    let row = PACKED.key(&(0u64, 0u64)).len() - "row/".len() + stored + 2;
    let packs = ctx.scan(Range::prefix("packs/")).len();
    let fewest = rows as usize / (FULL / row);
    assert!(
        packs <= fewest + 8,
        "{packs} packs where {fewest} hold the rows"
    );
}

#[test]
fn rows_that_come_in_order_fill_their_packs_whichever_way_the_order_runs() {
    let value = "x".repeat(30);
    let mut numbers = Numbers(5);
    for falls in [false, true] {
        let ctx = exec();
        let mut kept = BTreeMap::new();
        let rows = 4000;
        for n in 0..rows {
            let at = if falls { rows - n } else { n };
            PACKED.put(&ctx, &(n % 4, at), &value);
            kept.insert((n % 4, at), value.clone());
        }
        agrees(&ctx, &kept, &mut numbers);
        packs_are_full(&ctx, rows, &value);
    }
}

#[test]
fn rows_that_come_in_order_fill_their_packs_beside_a_pack_another_row_fills() {
    let value = "x".repeat(30);
    let filling = "y".repeat(FULL - 60);
    let mut numbers = Numbers(11);
    for (beside, falls) in [(1, false), (1, true), (3, false), (3, true)] {
        let ctx = exec();
        let mut kept = BTreeMap::from([((beside, 0), filling.clone())]);
        PACKED.put(&ctx, &(beside, 0), &filling);
        let rows = 1000;
        for n in 0..rows {
            let at = if falls { rows - n } else { n };
            PACKED.put(&ctx, &(2, at), &value);
            kept.insert((2, at), value.clone());
        }
        agrees(&ctx, &kept, &mut numbers);
        packs_are_full(&ctx, rows, &value);
    }
}

#[test]
fn a_row_larger_than_a_pack_stands_in_one_of_its_own() {
    let ctx = exec();
    let large = "y".repeat(3 * FULL);
    PACKED.put(&ctx, &(1, 1), &"small".into());
    PACKED.put(&ctx, &(1, 2), &large);
    PACKED.put(&ctx, &(1, 3), &"small".into());
    assert_eq!(PACKED.get(&ctx, &(1, 2)).unwrap(), Some(large));
    assert_eq!(PACKED.all(&ctx).unwrap().len(), 3);
}

#[test]
fn a_set_packs_its_keys_and_many_put_at_once_write_each_pack_once() {
    let ctx = exec();
    let names: Vec<String> = (0..300).map(|n| format!("name {n:04}")).collect();
    NAMED.insert_all(&ctx, &names);
    assert_eq!(NAMED.all(&ctx).unwrap(), names);
    assert!(NAMED.has(&ctx, &names[7]));
    assert!(!NAMED.has(&ctx, &"name".into()));
}

#[test]
fn a_pack_that_does_not_read_is_refused_as_corrupt() {
    let ctx = exec();
    PACKED.put(&ctx, &(1, 1), &"one".into());
    ctx.set(b"packs/".to_vec(), b"no pack".to_vec());
    let refusal = PACKED.get(&ctx, &(1, 1)).unwrap_err();
    assert_eq!(refusal.code, program::code::CORRUPT);
}

fn put_counted(ctx: &ExecCtx, rows: &BTreeMap<Key, String>) -> (Work, u64) {
    let host = ctx.mock_host();
    host.borrow_mut().touched.clear();
    host.borrow_mut().work = Work::default();
    PACKED.put_all(ctx, rows);
    let host = host.borrow();
    let packs = host.touched.keys().filter(|key| key.starts_with(b"packs/"));
    (host.work, packs.count() as u64)
}

#[test]
fn each_pack_is_looked_up_once_and_no_row_is_looked_for_once_the_walk_has_ended() {
    let ctx = exec();
    place(&ctx, &None);
    let value = "x".repeat(30);
    let rows = (0..2000).map(|n| ((n / 100, n % 100), value.clone()));
    let (work, packs) = put_counted(&ctx, &rows.collect());
    assert!(packs > 40, "{packs} packs");
    assert!(work.scans <= 3 * packs, "{work:?} for {packs} packs");
    assert_eq!(work.gets, 1, "where the walk has come");
    let two_in_each_hundred = (0..40).map(|n| ((n / 2, 50 + n % 2), value.clone()));
    let (work, packs) = put_counted(&ctx, &two_in_each_hundred.collect());
    assert!(packs >= 20, "{packs} packs");
    assert_eq!((work.scans, work.gets), (packs, 1));
}

#[test]
fn keys_come_in_a_few_packs_at_a_time_and_the_first_one_left_is_answered() {
    let ctx = exec();
    let keys: Vec<String> = (0..2000)
        .map(|n| format!("a name of some length {n:05}"))
        .collect();
    NAMED.insert_all(&ctx, keys.iter().step_by(3));
    let mut runs = 0;
    let mut from = keys.first().cloned();
    while let Some(next) = from {
        runs += 1;
        ctx.mock_host().borrow_mut().touched.clear();
        let left = keys.iter().filter(|key| **key >= next).cloned();
        from = NAMED.insert_some(&ctx, left, 4).unwrap();
        let written = ctx.mock_host().borrow().touched.len();
        assert!(written <= 8, "{written} rows in one run");
    }
    assert!(runs > 3, "{runs} runs");
    assert_eq!(NAMED.all(&ctx).unwrap(), keys);
}
