//! Histories drawn from a fixed sequence, read by their places and read whole: both say the same of every two or
//! three commits, and both start a merge from what its sides share, whatever was merged, rebased, squashed, let go
//! of, came back or came without its parents, and whichever of them another open change stood at.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use gitcore::walk::{Verdict, commits, is_ancestor, merge_bases, squash_bases};
use gitcore::{Hash, Oid};
use program::{ExecCtx, MockHost, Work};

use super::{Reads, Shortened};
use crate::apart::{Apart, apart};
use crate::held::oid_from;
use crate::made_from::{Landing, ThroughSquashes};
use crate::objects::{ObjectStore, blob_id_of, oid_of};
use crate::placing::{has_more, let_go, page, queue};
use crate::state::{
    BOUNDS, CHANGES, HEADED, HeldLink, LANDED_IN, LINKS, MADE_FROM, MadeFrom, OBJECTS, PLACED_TO,
    SPINES,
};
use crate::{Bounds, Change, ChangeState, Principal, ReviewCounts, Revision};

const WALK: usize = 1_000;
const REPO: &str = "project";
const OPEN_CHANGES: u64 = 3;
const ROWS_OF_A_LONGER_WAY_DOWN: u64 = 80;

struct Draw(u64);

impl Draw {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as usize % most
    }

    fn of(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// How often each kind of commit is drawn, in a hundred.
#[derive(Clone, Copy)]
struct Shape {
    commits: usize,
    merges: usize,
    squashes: usize,
    rebases: usize,
}

const MIXED: Shape = Shape {
    commits: 40,
    merges: 15,
    squashes: 15,
    rebases: 8,
};

/// One history on two hosts: on one its commits get their places, on the other they never do.
struct Drawn {
    placed: MockHost,
    whole: MockHost,
    commits: Vec<Oid>,
    links: BTreeMap<Oid, HeldLink>,
    merges: bool,
    draw: Draw,
}

fn id(at: usize) -> Oid {
    let mut bytes = [0; 20];
    let scattered = (at as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    bytes[..8].copy_from_slice(&scattered.to_be_bytes());
    bytes[12..].copy_from_slice(&(at as u64).to_be_bytes());
    Oid::from_bytes(Hash::Sha1, &bytes).unwrap()
}

fn drawn_at(id: &Oid) -> u64 {
    let mut at = [0; 8];
    at.copy_from_slice(&id.as_bytes()[12..]);
    u64::from_be_bytes(at)
}

fn ctx(host: &MockHost) -> ExecCtx {
    host.exec(MockHost::env("forge"))
}

fn key(id: &Oid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

fn bounds(log_walk: usize) -> Bounds {
    Bounds {
        max_objects: 64,
        max_delta_depth: 8,
        max_object_size: 1 << 20,
        push_walk: 64,
        fetch_walk: 64,
        merge_cost: 64,
        page_size: 16,
        log_walk: log_walk as u64,
        tree_walk: 64,
        diff_bytes: 1 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 1 << 16,
    }
}

fn open_change(n: u64) -> Change {
    Change {
        n,
        from: Revision::Ref(b"refs/heads/topic".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Topic".into(),
        body: String::new(),
        author: Principal::Account(1),
        state: ChangeState::Open,
        reviewers: Vec::new(),
        created_height: 1,
        updated_height: 1,
        created_time: 1,
        updated_time: 1,
        review_count: 0,
        comment_count: 0,
        verdicts: ReviewCounts::default(),
        merge_oid: None,
        closed_by: None,
        merged_by: None,
        merged_heads: None,
    }
}

fn brought(host: &MockHost, history: &ThroughSquashes<'_>, one: Oid, other: Oid) -> Vec<Vec<u8>> {
    let ctx = ctx(host);
    let landing = Landing::of(&ctx, REPO, &one, None).unwrap();
    history.brought(&landing, one, other, WALK).unwrap()
}

impl Drawn {
    fn of(shape: Shape, seed: usize) -> Drawn {
        let mut drawn = Drawn {
            placed: MockHost::default(),
            whole: MockHost::default(),
            commits: Vec::new(),
            links: BTreeMap::new(),
            merges: shape.merges > 0,
            draw: Draw(seed as u64),
        };
        BOUNDS.put(&ctx(&drawn.placed), &bounds(WALK));
        for host in [&drawn.placed, &drawn.whole] {
            for n in 0..OPEN_CHANGES {
                CHANGES.put(&ctx(host), &(REPO.to_owned(), n), &open_change(n));
            }
        }
        while drawn.commits.len() < shape.commits {
            drawn.commit(shape);
        }
        drawn
    }

    fn near(&mut self) -> Oid {
        let among = self.commits.len().min(12);
        self.commits[self.commits.len() - 1 - self.draw.below(among)]
    }

    fn commit(&mut self, shape: Shape) {
        let of_its_own = 1_000 + self.commits.len();
        let tree = match self.draw.of(30) {
            true => self.draw.below(6),
            false => of_its_own,
        };
        let is_a_root = self.commits.is_empty() || self.draw.of(3);
        if is_a_root {
            return self.hold(Vec::new(), id(tree), None);
        }
        let (one, other) = (self.near(), self.near());
        let kind = self.draw.below(100);
        let joins = kind < shape.merges + shape.squashes + shape.rebases;
        if !joins {
            return self.hold(vec![one], id(tree), None);
        }
        if one == other {
            return;
        }
        if kind < shape.merges {
            return self.hold(vec![other, one], id(tree), None);
        }
        let commits = {
            let ctx = ctx(&self.whole);
            brought(&self.whole, &merging(&ctx, one, other), one, other)
        };
        if commits.is_empty() {
            return;
        }
        let is_a_squash = kind < shape.merges + shape.squashes;
        let made = MadeFrom {
            rebased: (!is_a_squash).then(|| key(&one)),
            commits,
        };
        let keeps_the_tree = is_a_squash && self.draw.of(50);
        let tree = match keeps_the_tree {
            true => self.tree_of(&one),
            false => id(tree),
        };
        self.hold(vec![other], tree, Some(made));
    }

    fn tree_of(&self, commit: &Oid) -> Oid {
        let ctx = ctx(&self.whole);
        let history = Shortened::whole(ObjectStore::new(&ctx), Reads::AsGit);
        history.commit(commit).unwrap().tree
    }

    fn hold(&mut self, parents: Vec<Oid>, tree: Oid, made: Option<MadeFrom>) {
        let at = self.commits.len();
        let row = HeldLink::Commit {
            tree: blob_id_of(&tree),
            parents: parents.iter().map(blob_id_of).collect(),
            time: at as i64 / 2,
        };
        let heads_a_change = at % 5 == 2;
        let headed = (REPO.to_owned(), id(at).to_hex(), at as u64 % OPEN_CHANGES);
        for host in [&self.placed, &self.whole] {
            let ctx = ctx(host);
            OBJECTS.insert(&ctx, &key(&id(at)));
            LINKS.put(&ctx, &key(&id(at)), &row);
            if heads_a_change {
                HEADED.insert(&ctx, &headed);
            }
            if let Some(made) = &made {
                MADE_FROM.put(&ctx, &key(&id(at)), made);
            }
        }
        self.links.insert(id(at), row);
        self.commits.push(id(at));
    }

    fn missing(&self, commits: &[Oid], missing: bool) {
        for host in [&self.placed, &self.whole] {
            let ctx = ctx(host);
            for commit in commits {
                match missing {
                    true => OBJECTS.remove(&ctx, &key(commit)),
                    false => OBJECTS.insert(&ctx, &key(commit)),
                }
            }
        }
    }

    /// As builds did that kept no row in `LANDED_IN`.
    fn leaves_out(&mut self, percent: usize) {
        let landed = LANDED_IN.prefix();
        let mut placed = self.placed.borrow_mut();
        placed
            .state
            .retain(|key, _| !key.starts_with(landed.as_bytes()));
        drop(placed);
        for commit in self.commits.clone() {
            let made = MADE_FROM.get(&ctx(&self.whole), &key(&commit)).unwrap();
            let Some(mut made) = made else {
                continue;
            };
            made.commits.retain(|_| !self.draw.of(percent));
            for host in [&self.placed, &self.whole] {
                MADE_FROM.put(&ctx(host), &key(&commit), &made);
            }
        }
    }

    fn place(&self) {
        self.place_under(&self.commits);
    }

    fn place_under(&self, tips: &[Oid]) {
        let ctx = ctx(&self.placed);
        for tip in tips {
            queue(&ctx, tip).unwrap();
        }
        while has_more(&ctx).unwrap() {
            page(&ctx).unwrap();
        }
    }

    fn reached(&self, tips: &[Oid], reads: Reads) -> BTreeSet<Oid> {
        self.reached_through(&BTreeSet::new(), tips, reads)
    }

    fn reached_through(
        &self,
        squashed: &BTreeSet<Oid>,
        tips: &[Oid],
        reads: Reads,
    ) -> BTreeSet<Oid> {
        let whole = ctx(&self.whole);
        let store = ObjectStore::new(&whole);
        let history = Shortened::whole(store.clone(), reads);
        let mut left = tips.to_vec();
        let mut reached = BTreeSet::new();
        while let Some(id) = left.pop() {
            if !reached.insert(id) {
                continue;
            }
            let parents = history.parents(&id).unwrap();
            let begins_its_history = parents.is_empty();
            if begins_its_history {
                continue;
            }
            let made = store.made_of(&id).unwrap().into_iter();
            left.extend(made.filter(|made| squashed.contains(made)));
            left.extend(parents);
        }
        reached
    }

    fn held_by(&self, tips: &[Oid]) -> Vec<Oid> {
        let held = self.reached(tips, Reads::ForAMerge);
        held.into_iter().collect()
    }

    fn grows(&mut self, parents: &[Oid]) -> Oid {
        let at = self.commits.len();
        self.hold(parents.to_vec(), id(1_000 + at), None);
        id(at)
    }

    fn grows_by(&mut self, commits: usize, from: Oid) -> Oid {
        (0..commits).fold(from, |tip, _| self.grows(&[tip]))
    }

    fn squashes_from(&mut self, first: usize, onto: Oid) -> Oid {
        let at = self.commits.len();
        let made = MadeFrom {
            rebased: None,
            commits: self.commits[first..].iter().map(key).collect(),
        };
        self.hold(vec![onto], id(5_000 + at), Some(made));
        id(at)
    }

    fn names(&self) -> BTreeMap<Oid, Vec<Oid>> {
        let ctx = ctx(&self.whole);
        let held = (self.links.iter()).filter(|(id, _)| OBJECTS.has(&ctx, &key(id)));
        let named = held.map(|(id, link)| {
            let HeldLink::Commit { parents, .. } = link else {
                return (*id, Vec::new());
            };
            let made = MADE_FROM.get(&ctx, &key(id)).unwrap();
            let rebased = made.and_then(|made| oid_from(&made.rebased?));
            (*id, parents.iter().map(oid_of).chain(rebased).collect())
        });
        named.collect()
    }

    fn no_longer_reached(&self) -> Vec<Oid> {
        let names = self.names();
        let mut reached = BTreeSet::new();
        let mut left = self.commits.clone();
        while let Some(id) = left.pop() {
            if reached.insert(id) {
                left.extend(names.get(&id).into_iter().flatten());
            }
        }
        let mut gone: Vec<Oid> = names.into_keys().collect();
        gone.retain(|id| !reached.contains(id));
        gone.sort_by_key(|id| Reverse(drawn_at(id)));
        gone
    }

    fn lets_go(&mut self, percent: usize) -> Vec<Oid> {
        let tips: Vec<Oid> = (0..4).map(|_| self.any()).collect();
        self.commits = self.held_by(&tips);
        let mut gone = self.no_longer_reached();
        gone.truncate(gone.len() * percent / 100);
        for host in [&self.placed, &self.whole] {
            let ctx = ctx(host);
            for commit in &gone {
                let_go(&ctx, &key(commit)).unwrap();
                OBJECTS.remove(&ctx, &key(commit));
                LINKS.remove(&ctx, &key(commit));
                MADE_FROM.remove(&ctx, &key(commit));
            }
        }
        gone
    }

    fn comes_back(&mut self, tip: Oid) {
        let mut left = vec![tip];
        let mut came = BTreeSet::new();
        while let Some(id) = left.pop() {
            if !came.insert(id) {
                continue;
            }
            let link = &self.links[&id];
            for host in [&self.placed, &self.whole] {
                let ctx = ctx(host);
                OBJECTS.insert(&ctx, &key(&id));
                LINKS.put(&ctx, &key(&id), link);
            }
            if let HeldLink::Commit { parents, .. } = link {
                left.extend(parents.iter().map(oid_of));
            }
        }
        let tips = [&self.commits[..], &[tip]].concat();
        self.commits = self.held_by(&tips);
    }

    fn lacks_a_place(&self, commit: &Oid) -> bool {
        !SPINES.has(&ctx(&self.placed), &key(commit))
    }

    fn any(&mut self) -> Oid {
        self.commits[self.draw.below(self.commits.len())]
    }

    #[track_caller]
    fn reads_alike(&mut self) {
        for _ in 0..12 {
            let three = [self.any(), self.any(), self.any()];
            let by_places = told(&self.placed, three);
            assert_eq!(by_places, told(&self.whole, three), "{three:?}");
            self.squashes_read_alike(three[0], three[1]);
            for host in [&self.placed, &self.whole] {
                self.merges_from_what_both_hold(host, three[0], three[1]);
            }
        }
    }

    #[track_caller]
    fn merges_from_what_both_hold(&self, host: &MockHost, one: Oid, other: Oid) {
        let ctx = ctx(host);
        let history = merging(&ctx, one, other);
        let of_theirs = self.reached(&[one, other], Reads::ForAMerge);
        let bases = merge_bases(&history, &[one], &other, WALK).unwrap();
        let sides = Sides {
            of_theirs: &of_theirs,
            these: &[one],
            other: &other,
        };
        self.are_what_both_hold(&bases, &sides, &of_theirs);
        let mut seen = BTreeSet::new();
        let mut left = vec![bases];
        while let Some(mut these) = left.pop() {
            these.sort_by_key(|id| (drawn_at(id) / 2, *id));
            for (before, other) in these.iter().enumerate().skip(1) {
                let older = merge_bases(&history, &these[..before], other, WALK).unwrap();
                let sides = Sides {
                    these: &these[..before],
                    other,
                    ..sides
                };
                self.are_what_both_hold(&older, &sides, &BTreeSet::new());
                if seen.insert(older.clone()) {
                    left.push(older);
                }
            }
        }
    }

    #[track_caller]
    fn are_what_both_hold(&self, bases: &[Oid], sides: &Sides, all_through: &BTreeSet<Oid>) {
        let shared = |squashed: &BTreeSet<Oid>| {
            let these = self.reached_through(squashed, sides.these, Reads::ForAMerge);
            let other = self.reached_through(squashed, &[*sides.other], Reads::ForAMerge);
            &these & &other
        };
        let held_by_both = shared(sides.of_theirs);
        let beneath = self.reached_through(sides.of_theirs, bases, Reads::ForAMerge);
        assert!(bases.iter().all(|base| held_by_both.contains(base)));
        assert!(shared(all_through).is_subset(&beneath), "{bases:?}");
        for base in bases {
            let others: Vec<Oid> = bases.iter().copied().filter(|id| id != base).collect();
            assert!(!self.reached(&others, Reads::ForAMerge).contains(base));
        }
    }

    #[track_caller]
    fn squashes_read_alike(&self, one: Oid, other: Oid) {
        let by_places = self.landed_by_its_tree(&self.placed, one, other);
        let whole = self.landed_by_its_tree(&self.whole, one, other);
        let alike = by_places == whole;
        assert!(alike || self.merges, "{by_places:?} {whole:?}");
    }

    #[track_caller]
    fn landed_by_its_tree(&self, host: &MockHost, one: Oid, other: Oid) -> Option<Oid> {
        let ctx = ctx(host);
        let history = merging(&ctx, one, other);
        let bases = squash_bases(&history, &one, &other, WALK).unwrap();
        if bases == merge_bases(&history, &[one], &other, WALK).unwrap() {
            return None;
        }
        let [base] = bases[..] else {
            panic!("{one:?} {other:?} {bases:?}")
        };
        let theirs = commits(&history, &[one], &[other], WALK).unwrap();
        let landed = commits(&history, &[other], &[one], WALK).unwrap();
        let landed: Vec<Oid> = landed.iter().map(|id| self.tree_of(id)).collect();
        assert!(theirs.contains(&base), "{one:?} {other:?} {base:?}");
        assert!(landed.contains(&self.tree_of(&base)), "{base:?}");
        Some(base)
    }
}

/// Two sides of a merge, and the commits of theirs a squash leads back to.
#[derive(Clone, Copy)]
struct Sides<'a> {
    of_theirs: &'a BTreeSet<Oid>,
    these: &'a [Oid],
    other: &'a Oid,
}

fn merging(ctx: &ExecCtx, one: Oid, other: Oid) -> ThroughSquashes<'_> {
    ThroughSquashes::between(ObjectStore::new(ctx), &[one], &[other], WALK).unwrap()
}

/// What two or three commits are to each other.
#[derive(Debug, PartialEq)]
struct Told {
    compared: Vec<Option<Apart>>,
    only_in_the_first: BTreeSet<Oid>,
    brought: Vec<Vec<u8>>,
    all_shared_is_in_the_third: bool,
}

fn squashed_from(host: &MockHost, one: Oid, other: Oid) -> Vec<Oid> {
    let ctx = ctx(host);
    squash_bases(&merging(&ctx, one, other), &one, &other, WALK).unwrap()
}

fn told(host: &MockHost, [one, other, third]: [Oid; 3]) -> Told {
    let ctx = ctx(host);
    let store = ObjectStore::new(&ctx);
    let two = [one, third];
    let (git, sides) = Shortened::of_the_first(store.clone(), &two, other, WALK).unwrap();
    let left_out = |id: &Oid| git.left_out(id);
    let compared = apart(&git, left_out, other, sides, WALK).unwrap();
    let log = Shortened::between(store.clone(), Reads::AsGit, &[one], &[other], WALK).unwrap();
    let only = commits(&log, &[one], &[other], WALK).unwrap();
    let brought = brought(host, &merging(&ctx, one, other), one, other);
    let three = ThroughSquashes::between(store, &[one, other], &[third], WALK).unwrap();
    let shared = merge_bases(&three, &[one], &other, WALK).unwrap();
    let in_the_third = |id: &Oid| is_ancestor(&three, id, &third, WALK).unwrap() == Verdict::Yes;
    Told {
        compared,
        only_in_the_first: only.into_iter().collect(),
        brought,
        all_shared_is_in_the_third: shared.iter().all(in_the_third),
    }
}

#[test]
fn a_history_reads_by_its_places_as_it_reads_whole() {
    let shapes = [
        MIXED,
        Shape {
            commits: 90,
            ..MIXED
        },
        Shape {
            merges: 40,
            squashes: 0,
            rebases: 0,
            ..MIXED
        },
        Shape { merges: 0, ..MIXED },
        Shape {
            rebases: 25,
            ..MIXED
        },
    ];
    for shape in shapes {
        for seed in 0..30 {
            let mut drawn = Drawn::of(shape, seed);
            drawn.place();
            drawn.reads_alike();
        }
    }
}

#[test]
fn a_place_counts_each_commit_its_own_holds_once() {
    let many_merges = Shape {
        merges: 40,
        ..MIXED
    };
    for seed in 0..60 {
        for shape in [MIXED, many_merges] {
            let drawn = Drawn::of(shape, seed);
            drawn.place();
            for commit in &drawn.commits {
                let place = SPINES.get(&ctx(&drawn.placed), &key(commit)).unwrap();
                let held = drawn.reached(&[*commit], Reads::AsGit).len() as u64;
                assert_eq!(place.unwrap().holds, held, "{seed}: {commit:?}");
            }
        }
    }
}

/// A branch that took main in again and again, and main some commits after the last time.
struct LongLived {
    drawn: Drawn,
    branch: Oid,
    taken_last: Oid,
    main: Oid,
}

impl LongLived {
    fn that_took_main_in(times: usize) -> LongLived {
        let nothing = Shape {
            commits: 0,
            ..MIXED
        };
        let mut drawn = Drawn::of(nothing, 0);
        let mut taken_last = drawn.grows(&[]);
        let mut branch = drawn.grows_by(10, taken_last);
        for _ in 0..times {
            taken_last = drawn.grows_by(5, taken_last);
            branch = drawn.grows(&[branch, taken_last]);
        }
        let main = drawn.grows_by(5, taken_last);
        LongLived {
            drawn,
            branch,
            taken_last,
            main,
        }
    }
}

/// A branch that goes on from its own head each time it landed, and main with the squashes of it.
struct LandsAgain {
    drawn: Drawn,
    branch: Oid,
    main: Oid,
}

impl LandsAgain {
    fn that_landed(times: usize) -> LandsAgain {
        let nothing = Shape {
            commits: 0,
            ..MIXED
        };
        let mut drawn = Drawn::of(nothing, 0);
        let root = drawn.grows(&[]);
        let mut again = LandsAgain {
            drawn,
            branch: root,
            main: root,
        };
        for _ in 0..times {
            again.lands();
        }
        again
    }

    fn lands(&mut self) {
        let first = self.drawn.commits.len();
        self.branch = self.drawn.grows_by(3, self.branch);
        self.main = self.drawn.squashes_from(first, self.main);
    }
}

impl Drawn {
    fn rows_read_by(&self, act: impl FnOnce()) -> u64 {
        self.placed.borrow_mut().work = Work::default();
        act();
        let work = self.placed.borrow().work;
        work.gets + work.scanned
    }

    #[track_caller]
    fn rows_to_merge(&self, [ours, theirs]: [Oid; 2], base: Oid) -> u64 {
        self.rows_to_find(base, &[], &[ours, theirs])
    }

    #[track_caller]
    fn rows_to_land(&self, source: Oid, target: Oid, base: Oid) -> u64 {
        self.rows_to_find(base, &[source], &[target])
    }

    #[track_caller]
    fn rows_to_compare(&self, from: Oid, into: Oid, stands: Apart) -> u64 {
        self.place();
        self.rows_read_by(|| {
            let ctx = ctx(&self.placed);
            let store = ObjectStore::new(&ctx);
            let from = [from];
            let (git, from) = Shortened::of_the_first(store, &from, into, WALK).unwrap();
            let left_out = |id: &Oid| git.left_out(id);
            let compared = apart(&git, left_out, into, from, WALK).unwrap();
            assert_eq!(compared, [Some(stands)]);
        })
    }

    #[track_caller]
    fn rows_to_find(&self, base: Oid, sides: &[Oid], long: &[Oid]) -> u64 {
        self.place();
        let [one, other] = [sides, long].concat()[..] else {
            panic!("{sides:?} {long:?}")
        };
        self.rows_read_by(|| {
            let ctx = ctx(&self.placed);
            let store = ObjectStore::new(&ctx);
            let history = ThroughSquashes::between(store, sides, long, WALK).unwrap();
            let bases = merge_bases(&history, &[one], &other, WALK).unwrap();
            assert_eq!(bases, [base]);
        })
    }
}

#[track_caller]
fn costs_no_more([few, many]: [u64; 2]) {
    assert!(
        many <= few + ROWS_OF_A_LONGER_WAY_DOWN,
        "{few} rows after 10, {many} after 300"
    );
}

#[test]
fn a_merges_place_costs_what_it_brings_however_often_its_branch_took_main_in() {
    costs_no_more([10, 300].map(|times| {
        let mut long = LongLived::that_took_main_in(times);
        long.drawn.place();
        let merge = long.drawn.grows(&[long.branch, long.main]);
        long.drawn.rows_read_by(|| long.drawn.place_under(&[merge]))
    }));
}

#[test]
fn a_merge_of_main_costs_what_main_gained_however_often_the_branch_took_it_in() {
    costs_no_more([10, 300].map(|times| {
        let long = LongLived::that_took_main_in(times);
        let sides = [long.branch, long.main];
        long.drawn.rows_to_merge(sides, long.taken_last)
    }));
}

#[test]
fn a_compare_costs_what_the_target_gained_however_far_ahead_the_branch_is() {
    costs_no_more([10, 300].map(|times| {
        let long = LongLived::that_took_main_in(times);
        let stands = Apart {
            ahead: 10 + times as u64,
            behind: 5,
            base: Some(long.taken_last),
        };
        (long.drawn).rows_to_compare(long.branch, long.main, stands)
    }));
}

#[test]
fn a_merge_into_a_line_that_took_a_long_lived_branch_in_costs_what_it_brings() {
    costs_no_more([10, 300].map(|times| {
        let mut long = LongLived::that_took_main_in(times);
        let line = long.drawn.grows_by(3, long.taken_last);
        let line = long.drawn.grows(&[line, long.branch]);
        let short = long.drawn.grows_by(3, long.taken_last);
        long.drawn.rows_to_merge([line, short], long.taken_last)
    }));
}

#[test]
fn a_squash_costs_a_merge_no_more_where_its_branch_stood_on_a_long_one_that_is_open() {
    costs_no_more([10, 300].map(|commits| {
        let mut long = LongLived::that_took_main_in(1);
        let open = long.drawn.grows_by(commits, long.taken_last);
        let first = long.drawn.commits.len();
        long.drawn.grows_by(3, open);
        let squash = long.drawn.squashes_from(first, long.main);
        let sides = [long.branch, squash];
        long.drawn.rows_to_merge(sides, long.taken_last)
    }));
}

#[test]
fn a_branch_that_goes_on_after_it_landed_costs_what_it_has_since_however_often_it_did() {
    costs_no_more([10, 300].map(|times| {
        let mut again = LandsAgain::that_landed(times);
        let went_on = again.drawn.grows_by(3, again.branch);
        (again.drawn).rows_to_land(went_on, again.main, again.branch)
    }));
}

#[test]
fn a_squashs_place_costs_what_lands_in_it_however_often_its_branch_landed_before() {
    costs_no_more([10, 300].map(|times| {
        let mut again = LandsAgain::that_landed(times);
        again.drawn.place();
        again.lands();
        again.drawn.place_under(&[again.branch]);
        (again.drawn).rows_read_by(|| again.drawn.place_under(&[again.main]))
    }));
}

#[test]
fn a_run_of_places_ends_by_what_it_reads_too() {
    let mut long = LongLived::that_took_main_in(0);
    let mut line = long.taken_last;
    for _ in 0..40 {
        let side = long.drawn.grows_by(40, long.taken_last);
        long.drawn.place_under(&[side]);
        line = long.drawn.grows(&[line, side]);
    }
    let read = long.drawn.rows_read_by(|| {
        let ctx = ctx(&long.drawn.placed);
        queue(&ctx, &line).unwrap();
        page(&ctx).unwrap();
        assert!(has_more(&ctx).unwrap());
    });
    assert!(read < 1_500, "{read} rows");
}

#[test]
fn it_does_so_once_some_went_and_no_row_of_them_is_left() {
    for seed in 0..60 {
        let mut drawn = Drawn::of(MIXED, seed);
        let places_first = seed % 2 == 0;
        if places_first {
            drawn.place();
        }
        drawn.lets_go(100);
        drawn.place();
        drawn.reads_alike();
        let every_one = drawn.commits.clone();
        let ctx = ctx(&drawn.placed);
        assert_eq!(SPINES.all(&ctx).unwrap().len(), every_one.len());
        for commit in &every_one {
            let_go(&ctx, &key(commit)).unwrap();
        }
        drop(ctx);
        let host = drawn.placed.borrow();
        let left = host.state.keys().filter(|key| key.starts_with(b"spine"));
        assert_eq!(left.collect::<Vec<_>>(), [&PLACED_TO.key()]);
    }
}

#[test]
fn it_does_so_while_only_some_of_what_will_go_went() {
    for seed in 0..60 {
        let mut drawn = Drawn::of(MIXED, seed);
        drawn.place();
        drawn.lets_go(50);
        drawn.reads_alike();
        drawn.place();
        drawn.reads_alike();
    }
}

#[test]
fn it_does_so_where_a_row_loses_some_of_what_its_commit_was_made_from() {
    for seed in 0..60 {
        let mut drawn = Drawn::of(MIXED, seed);
        drawn.place();
        drawn.leaves_out(40);
        drawn.reads_alike();
    }
}

#[test]
fn what_went_has_its_place_again_when_it_comes_back() {
    let mut came_back = 0;
    for seed in 0..80 {
        let mut drawn = Drawn::of(MIXED, seed);
        let one = drawn.any();
        let all_had_places = seed % 2 == 0;
        match all_had_places {
            true => drawn.place(),
            false => drawn.place_under(&[one]),
        }
        let percent = 1 + drawn.draw.below(100);
        let gone = drawn.lets_go(percent);
        if gone.is_empty() {
            continue;
        }
        came_back += 1;
        let tip = gone[drawn.draw.below(gone.len())];
        drawn.comes_back(tip);
        drawn.reads_alike();
        drawn.place_under(&[tip]);
        drawn.reads_alike();
        if all_had_places {
            let commits = drawn.commits.iter();
            let left_out: Vec<&Oid> = commits.filter(|id| drawn.lacks_a_place(id)).collect();
            assert!(left_out.is_empty(), "{seed}: {left_out:?}");
        }
    }
    assert!(came_back > 30, "{came_back}");
}

#[test]
fn a_way_down_that_lacks_a_place_is_read_whole() {
    let lines = Shape {
        commits: 40,
        merges: 0,
        squashes: 0,
        rebases: 0,
    };
    for seed in 0..60 {
        let mut drawn = Drawn::of(lines, seed);
        drawn.place();
        let lost: Vec<Oid> = (0..3).map(|_| drawn.any()).collect();
        for commit in &lost {
            SPINES.remove(&ctx(&drawn.placed), &key(commit));
        }
        drawn.commits.retain(|id| !lost.contains(id));
        drawn.reads_alike();
    }
}

#[test]
fn a_squash_made_elsewhere_and_brought_in_by_a_fast_forward_is_a_base_by_places_alone() {
    let nothing = Shape {
        commits: 0,
        ..MIXED
    };
    let mut drawn = Drawn::of(nothing, 0);
    let [first, source, squash, later, feature, target] = [0, 1, 2, 3, 4, 5].map(id);
    let tree = |at: usize| id(100 + at);
    drawn.hold(Vec::new(), tree(0), None);
    drawn.hold(vec![first], tree(1), None);
    drawn.hold(vec![first], tree(1), None);
    drawn.hold(vec![squash], tree(3), None);
    drawn.hold(vec![first], tree(4), None);
    drawn.hold(vec![feature, later], tree(5), None);
    drawn.place();
    assert_eq!(squashed_from(&drawn.placed, source, target), [source]);
    assert_eq!(squashed_from(&drawn.whole, source, target), [first]);
}

#[test]
fn it_does_so_where_parents_are_missing_and_when_they_come_later() {
    for seed in 0..60 {
        let mut drawn = Drawn::of(MIXED, seed);
        let every_one = drawn.commits.clone();
        let missing: Vec<Oid> = (0..4).map(|_| drawn.any()).collect();
        drawn.missing(&missing, true);
        drawn.commits.retain(|id| !missing.contains(id));
        drawn.place();
        drawn.reads_alike();
        drawn.missing(&missing, false);
        drawn.commits = every_one;
        drawn.place();
        drawn.reads_alike();
    }
}

#[test]
fn it_does_so_where_a_commit_brought_more_than_a_walk_reads() {
    for seed in 0..60 {
        let mut drawn = Drawn::of(MIXED, seed);
        BOUNDS.put(&ctx(&drawn.placed), &bounds(4));
        drawn.place();
        drawn.reads_alike();
    }
}
