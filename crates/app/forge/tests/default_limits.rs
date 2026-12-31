//! What a run is charged for forge's largest questions and pushes on a network with the default
//! limits: a repository of thousands of commits and hundreds of refs is pushed for the first time,
//! listed, cloned and compared, held loose and as an earlier build left it; large files are diffed; and
//! one commit brings as many files as it may.
use std::cell::RefCell;

use crate::common;

use abi::kernel::validators::Limits;
use common::deltas::{delta_pack, placed};
use common::*;
use forge::tables::{COUNTED, LINKS, SPINES};
use forge::tool::{CommitArgs, FileArg, ToolOp};
use forge::{Compared, Revision, StoredEntry, Tally};
use program::Work;
use runtime::price;

const REPO: &str = "project";
const COMMITS: i64 = 3_000;
const TAGS: usize = 691;
const BRANCHES: usize = 116;
const ROWS_A_BLOCK: u64 = 110;
const LOOKS_A_BLOCK: u64 = 8;
const HALF_A_SECOND: u64 = 500_000_000;

const BLOB_PUT: u64 = 3 * price::ROW_WRITTEN;

// What `founding` founds forge with.
fn founded_bounds() -> Bounds {
    Bounds {
        max_objects: 1_000_000,
        max_delta_depth: 64,
        max_object_size: 256 << 20,
        push_walk: 10_000,
        fetch_walk: 1_000_000,
        merge_cost: 1024,
        page_size: 128,
        log_walk: 10_000,
        tree_walk: 1024,
        diff_bytes: 32 << 20,
        blob_bytes: 256 << 10,
        record_bytes: 64 << 10,
    }
}

struct Grown {
    store: MemoryObjects,
    main: Vec<Oid>,
    tags: Vec<Oid>,
    branches: Vec<Oid>,
}

fn grown() -> Grown {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let mut main = vec![file_commit(&mut store, &[], 0, &[("file", b"0")])];
    for step in 1..COMMITS {
        let parent = main[main.len() - 1];
        let content = step.to_string();
        let files = [("file", content.as_bytes())];
        main.push(file_commit(&mut store, &[parent], step, &files));
    }
    let tags = (0..TAGS)
        .map(|n| {
            let tag = gitcore::Tag {
                object: main[n * 4],
                kind: Kind::Commit,
                name: format!("v{n}").into_bytes(),
                tagger: Some(signature(COMMITS)),
                message: b"a release\n".to_vec(),
            };
            store.put(Kind::Tag, &tag.serialize()).unwrap()
        })
        .collect();
    let branches = (0..BRANCHES)
        .map(|n| {
            let forked = main[main.len() - 1 - n * 20];
            let content = n.to_string();
            let files = [("branch", content.as_bytes())];
            file_commit(&mut store, &[forked], COMMITS, &files)
        })
        .collect();
    Grown {
        store,
        main,
        tags,
        branches,
    }
}

impl Grown {
    fn refs(&self) -> Vec<(Oid, String)> {
        let main = (self.main[self.main.len() - 1], "refs/heads/main".to_owned());
        let branches = self.branches.iter().enumerate();
        let tags = self.tags.iter().enumerate();
        std::iter::once(main)
            .chain(branches.map(|(n, id)| (*id, format!("refs/heads/b{n:03}"))))
            .chain(tags.map(|(n, id)| (*id, format!("refs/tags/v{n:03}"))))
            .collect()
    }

    fn pushed(&self, sandbox: &MemorySandbox, pack: &[u8]) {
        pushed(sandbox, &self.refs(), pack);
    }

    fn named(&self) -> impl Iterator<Item = &Oid> {
        self.main.iter().chain(&self.tags).chain(&self.branches)
    }
}

#[track_caller]
fn pushed(sandbox: &MemorySandbox, refs: &[(Oid, String)], pack: &[u8]) {
    let zero = Hash::Sha1.zero();
    let commands: Vec<(Oid, Oid, &str)> = refs
        .iter()
        .map(|(id, name)| (zero, *id, name.as_str()))
        .collect();
    let report = with_pack(sandbox, pack, |pack| {
        let push = Op::Push {
            repo: REPO.into(),
            request: push_request(&commands),
            pack,
        };
        without_the_chain(sandbox, push)
    });
    let lines = report_lines(&report);
    let refused = lines.iter().find(|line| line.starts_with("ng "));
    assert_eq!(refused, None);
}

fn seated() -> MemorySandbox {
    let sandbox = MemorySandbox::default();
    sandbox
        .chain
        .init(forge::PROGRAM, &founded_bounds())
        .unwrap();
    create(&sandbox, REPO, HashKind::Sha1);
    sandbox
}

fn applied(ctx: program::ExecCtx, op: &Op) {
    let step = program::awaiting::start::<Forge>(ctx, &abi::encode(op));
    assert!(matches!(step, program::awaiting::Step::Done(Ok(()))));
}

fn without_the_chain(sandbox: &MemorySandbox, op: Op) -> Vec<u8> {
    let (owner, account) = HOLDERS[0];
    let env = Env {
        time: TIME,
        ..MockHost::env(forge::PROGRAM)
    };
    let ctx = sandbox.forge.exec(env.signed(owner, Some(account)));
    applied(ctx, &op);
    sandbox.forge.take_emissions();
    sandbox.forge.take_output()
}

fn loose(grown: &Grown) -> MemorySandbox {
    let sandbox = seated();
    grown.pushed(&sandbox, &pack_of(&grown.store, &all_ids(&grown.store)));
    sandbox
}

fn packed(grown: &Grown) -> MemorySandbox {
    let sandbox = seated();
    let indexed = placed(
        &sandbox,
        &delta_pack(&grown.store, &[&grown.main, &grown.tags]),
    );
    let deltas = indexed.iter().filter(|entry| entry.base.is_some()).count();
    assert!(deltas > 3_000, "{deltas} deltas");
    grown.pushed(&sandbox, b"");
    sandbox
}

// What core charges for the pieces of blobs a run reads. Each is a full one to a node whose core is
// older than `price::decoded` and to a block below `Version::BytesDecoded`.
#[derive(Clone, Copy)]
enum Pieces {
    Full,
    ByBytes,
}

impl Pieces {
    fn charged(self, work: &Work) -> u64 {
        match self {
            Pieces::Full => price::frames_read(work.blob_pieces),
            Pieces::ByBytes => price::decoded(work.blob_pieces, work.blob_piece_bytes, 1 << 20),
        }
    }
}

fn charged<T>(sandbox: &MemorySandbox, pieces: Pieces, run: impl FnOnce() -> T) -> (T, u64) {
    let puts_before = {
        let mut forge = sandbox.forge.borrow_mut();
        forge.work = Work::default();
        forge.puts.len()
    };
    let ran = run();
    let forge = sandbox.forge.borrow();
    let work = forge.work;
    let puts = (forge.puts.len() - puts_before) as u64;
    let blobs = work.blob_gets + work.blob_stats + work.blob_reads;
    let charged = (work.gets + work.scanned + blobs) * price::ROW_READ
        + pieces.charged(&work)
        + (work.sets + work.deletes) * price::ROW_WRITTEN
        + puts * BLOB_PUT;
    (ran, charged)
}

// Nine tenths of a default run hold it, and the rest is left to what forge computes.
#[track_caller]
fn within_a_default_run<T>(sandbox: &MemorySandbox, pieces: Pieces, run: impl FnOnce() -> T) -> T {
    let most = Limits::default().fuel / 10 * 9;
    within(most, sandbox, pieces, run)
}

#[track_caller]
fn within<T>(most: u64, sandbox: &MemorySandbox, pieces: Pieces, run: impl FnOnce() -> T) -> T {
    let (ran, charged) = charged(sandbox, pieces, run);
    let work = sandbox.forge.borrow().work;
    assert!(charged <= most, "{charged} fuel: {work:?}");
    ran
}

#[track_caller]
fn answered(sandbox: &MemorySandbox, query: &Query) -> Reply {
    answered_at(sandbox, Pieces::Full, query)
}

#[track_caller]
fn answered_at(sandbox: &MemorySandbox, pieces: Pieces, query: &Query) -> Reply {
    let answer = within_a_default_run(sandbox, pieces, || ask(sandbox, query));
    abi::decode(&answer.unwrap()).unwrap()
}

#[track_caller]
fn lists_every_ref(sandbox: &MemorySandbox, grown: &Grown) {
    let query = Query::Upload {
        repo: REPO.into(),
        request: v2_request("ls-refs", Hash::Sha1, &["symrefs".into(), "peel".into()]),
    };
    let listing = within_a_default_run(sandbox, Pieces::Full, || ask(sandbox, &query)).unwrap();
    let lines = pkt_lines(&listing);
    assert_eq!(lines.len(), 1 + grown.refs().len() + 1);
    let peeled = lines.iter().filter(|line| line.contains(" peeled:"));
    assert_eq!(peeled.count(), TAGS);
}

#[track_caller]
fn walked(sandbox: &MemorySandbox, grown: &Grown, trees: bool) -> Vec<Oid> {
    let tips: Vec<Oid> = grown.refs().into_iter().map(|(id, _)| id).collect();
    let mut listing = Listing::of(&tips, &[]);
    while let Some(walk) = listing.pending() {
        let repo = REPO.to_owned();
        let walk = forge::Walk::of(walk);
        let query = match trees {
            true => Query::Closure { repo, walk },
            false => Query::History { repo, walk },
        };
        let Reply::Closure { listed, next, .. } = answered(sandbox, &query) else {
            panic!("a walk answers Closure");
        };
        listing.receive(Closed {
            listed: listed
                .iter()
                .map(|item| item.parse(HashKind::Sha1).unwrap())
                .collect(),
            next: next.parse(HashKind::Sha1).unwrap(),
        });
    }
    listing.into_listed().iter().map(|item| item.id).collect()
}

#[track_caller]
fn stored(sandbox: &MemorySandbox, ids: &[Oid]) {
    let oids: Vec<String> = ids.iter().map(Oid::to_hex).collect();
    let mut whole = 0;
    while whole < oids.len() {
        let query = Query::Entries {
            repo: REPO.into(),
            oids: oids[whole..].iter().take(1024).cloned().collect(),
            first_entry_from: 0,
        };
        let Reply::Entries { entries, .. } = answered(sandbox, &query) else {
            panic!("Entries answers Entries");
        };
        assert!(!entries.is_empty());
        for (entry, oid) in entries.iter().zip(&oids[whole..]) {
            assert_eq!(&entry.oid, oid);
            if let StoredEntry::Packed {
                entry_len, bytes, ..
            } = &entry.stored
            {
                assert_eq!(bytes.len() as u64, *entry_len);
            }
        }
        whole += entries.len();
    }
}

#[track_caller]
fn cloned_from_nothing(sandbox: &MemorySandbox, grown: &Grown) {
    lists_every_ref(sandbox, grown);
    let history: BTreeSet<Oid> = walked(sandbox, grown, false).into_iter().collect();
    for id in grown.named() {
        assert!(history.contains(id), "{id} is in the history");
    }
    let closure = walked(sandbox, grown, true);
    let whole: BTreeSet<Oid> = closure.iter().copied().collect();
    assert_eq!(whole, grown.store.ids().copied().collect());
    stored(sandbox, &closure);
}

fn branch(name: &str) -> Revision {
    Revision::Ref(format!("refs/heads/{name}").into_bytes())
}

#[track_caller]
fn compared(sandbox: &MemorySandbox) {
    let mut left: Vec<Revision> = (0..BRANCHES).map(|n| branch(&format!("b{n:03}"))).collect();
    let mut tallies: Vec<Compared> = Vec::new();
    while !left.is_empty() {
        let query = Query::Compares {
            repo: REPO.into(),
            into: branch("main"),
            from: left.clone(),
        };
        let Reply::Compares { compared, .. } = answered(sandbox, &query) else {
            panic!("Compares answers Compares");
        };
        assert!(!compared.is_empty());
        left.drain(..compared.len());
        tallies.extend(compared);
    }
    for (n, item) in tallies.iter().enumerate() {
        let Tally::Counted(counted) = &item.tally else {
            panic!("{n}: {:?}", item.tally);
        };
        assert_eq!((counted.ahead, counted.behind), (1, n as u64 * 20));
    }
}

#[track_caller]
fn every_commit_gets_its_place(sandbox: &MemorySandbox, grown: &Grown) {
    let has_its_place = |id: &Oid| SPINES.has(&sandbox.reads(1), &id.as_bytes().to_vec());
    let commits = || grown.main.iter().chain(&grown.branches);
    let mut heights = COMMITS as u64..2 * COMMITS as u64;
    while !commits().all(has_its_place) {
        let height = heights.next().expect("a run places some commits");
        within_a_default_run(sandbox, Pieces::Full, || {
            applied(sandbox.exec(height), &Op::CarryOn)
        });
        let work = sandbox.forge.borrow().work;
        assert!(work.sets + work.deletes <= ROWS_A_BLOCK, "{work:?}");
        assert!(work.scans <= LOOKS_A_BLOCK, "{work:?}");
    }
}

#[track_caller]
fn runs_to_receive(sandbox: &MemorySandbox, pack: &[u8], refs: &[(Oid, Oid, &str)]) -> usize {
    let mut left = ref_moves(refs);
    with_pack(sandbox, pack, |id| {
        let mut pack = id.map(|pack| PackFrom { pack, from: 0 });
        for runs in 1.. {
            let op = Op::Receive {
                repo: REPO.into(),
                pack,
                shallow: Vec::new(),
                refs: left.clone(),
            };
            let output = within(HALF_A_SECOND, sandbox, Pieces::Full, || {
                without_the_chain(sandbox, op)
            });
            let received: Received = abi::decode(&output).unwrap();
            let refused = received
                .refs
                .iter()
                .find(|decided| decided.refused.is_some());
            assert_eq!(refused, None);
            left.drain(..received.refs.len());
            match received.next {
                Some(from) => pack = pack.map(|pack| PackFrom { from, ..pack }),
                None if left.is_empty() => return runs,
                None => pack = None,
            }
        }
        unreachable!("each run gets on")
    })
}

#[test]
fn a_repository_past_what_one_run_holds_is_pushed_for_the_first_time() {
    let grown = grown();
    let whole = seated();
    let every_object = pack_of(&grown.store, &all_ids(&grown.store));
    let ((), in_one_run) = charged(&whole, Pieces::Full, || grown.pushed(&whole, &every_object));
    assert!(in_one_run > Limits::default().fuel, "{in_one_run} fuel");

    let sandbox = seated();
    let ids = ids_as_receive_takes_them(&grown.store);
    let (first, last) = ids.split_at(ids.len() / 2);
    let stored = runs_to_receive(&sandbox, &pack_of(&grown.store, first), &[]);
    assert!(stored > 1, "a part takes more than one run");
    let zero = Hash::Sha1.zero();
    let refs = grown.refs();
    let refs: Vec<(Oid, Oid, &str)> = refs
        .iter()
        .map(|(id, name)| (zero, *id, name.as_str()))
        .collect();
    runs_to_receive(&sandbox, &pack_of(&grown.store, last), &refs);
    cloned_from_nothing(&sandbox, &grown);
}

// The whole answer of a paged question, a page at a time, and how many pages it took.
#[track_caller]
fn paged<T>(
    sandbox: &MemorySandbox,
    pieces: Pieces,
    query: impl Fn(PageRequest) -> Query,
    page_of: impl Fn(Reply) -> store::PageResponse<T>,
) -> (Vec<T>, usize) {
    let (mut items, mut pages, mut after) = (Vec::new(), 0, None);
    loop {
        let query = query(PageRequest::resume(after, 128));
        let page = page_of(answered_at(sandbox, pieces, &query));
        assert!(!page.items.is_empty());
        items.extend(page.items);
        pages += 1;
        let Some(next) = page.next else {
            return (items, pages);
        };
        after = Some(next);
    }
}

// Comparing the files is more work than reading them, and it is counted too.
#[test]
fn a_diff_of_large_files_ends_its_page_before_their_work_fills_a_run() {
    const FILES: usize = 60;
    let sandbox = seated();
    let mut store = MemoryObjects::new(Hash::Sha1);
    let mut side = |changed: usize| {
        let text: String = (0..6_000)
            .map(|at| match at == changed {
                true => "changed\n".to_owned(),
                false => format!("line {at} of a file that is long enough\n"),
            })
            .collect();
        let file = blob(&mut store, text.as_bytes());
        let names: Vec<String> = (0..FILES).map(|n| format!("f{n:03}")).collect();
        let named: Vec<(&str, Oid)> = names.iter().map(|name| (name.as_str(), file)).collect();
        tree(&mut store, &named)
    };
    let (old, new) = (side(0), side(3_000));
    let base = commit(&mut store, old, &[], 1, "old");
    let head = commit(&mut store, new, &[base], 2, "new");
    let pack = pack_of(&store, &all_ids(&store));
    let main = (Hash::Sha1.zero(), head, "refs/heads/main");
    push(&sandbox, OWNER, REPO, &[main], &pack).unwrap();
    let (repo, base, head) = (REPO.to_owned(), Some(base.to_hex()), head.to_hex());
    let every: Vec<String> = (0..FILES).map(|n| format!("f{n:03}")).collect();

    let diff = |page| Query::Diff {
        repo: repo.clone(),
        base: base.clone(),
        head: head.clone(),
        path: None,
        page,
    };
    let (files, pages) = paged(&sandbox, Pieces::Full, diff, |reply| match reply {
        Reply::Diff { page, .. } => page,
        other => panic!("{other:?}"),
    });
    let paths: Vec<String> = files
        .into_iter()
        .map(|file| String::from_utf8(file.new_path.unwrap()).unwrap())
        .collect();
    assert_eq!(paths, every);
    assert!(pages > 1);

    let stat = |page| Query::DiffStat {
        repo: repo.clone(),
        base: base.clone(),
        head: head.clone(),
        page,
    };
    let (files, pages) = paged(&sandbox, Pieces::Full, stat, |reply| match reply {
        Reply::DiffStat { page, .. } => page,
        other => panic!("{other:?}"),
    });
    let counted: Vec<(String, u64, u64)> = files
        .into_iter()
        .map(|file| (file.path, file.additions, file.deletions))
        .collect();
    let expected: Vec<(String, u64, u64)> = every.into_iter().map(|path| (path, 2, 2)).collect();
    assert_eq!(counted, expected);
    assert!(pages > 1);
}

fn folders(store: &mut MemoryObjects, below: &[(String, Oid)]) -> Oid {
    let entries = below
        .iter()
        .map(|(name, id)| TreeEntry {
            mode: Mode::Directory,
            name: name.clone().into_bytes(),
            id: *id,
        })
        .collect();
    let tree = Tree { entries };
    store.put(Kind::Tree, &tree.serialize()).unwrap()
}

// `count` folders of the files `each` gives by the folder's number.
fn commit_of_folders(
    store: &mut MemoryObjects,
    parents: &[Oid],
    count: usize,
    each: impl Fn(usize) -> Vec<(&'static str, String)>,
) -> Oid {
    let below: Vec<(String, Oid)> = (0..count)
        .map(|n| {
            let files: Vec<(&str, Oid)> = each(n)
                .iter()
                .map(|(name, content)| (*name, blob(store, content.as_bytes())))
                .collect();
            (format!("d{n:04}"), tree(store, &files))
        })
        .collect();
    let root = folders(store, &below);
    commit(store, root, parents, 1, "folders")
}

fn holding(store: &MemoryObjects, heads: &[(Oid, &str)]) -> MemorySandbox {
    let sandbox = seated();
    let refs: Vec<(Oid, String)> = heads
        .iter()
        .map(|(id, branch)| (*id, format!("refs/heads/{branch}")))
        .collect();
    pushed(&sandbox, &refs, &pack_of(store, &all_ids(store)));
    sandbox
}

// Every file `head` changes against `base` is listed, once each, whatever the pages. Answers how many
// files each page of the diff says there are.
#[track_caller]
fn opens_on_its_files(
    sandbox: &MemorySandbox,
    pieces: Pieces,
    (base, head): (Option<Oid>, Oid),
    folders: usize,
) -> Vec<u64> {
    let (in_a_diff, in_a_stat) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let every: Vec<String> = (0..folders).map(|n| format!("d{n:04}/file")).collect();
    let base = base.map(|base| base.to_hex());
    let diff = |page| Query::Diff {
        repo: REPO.into(),
        base: base.clone(),
        head: head.to_hex(),
        path: None,
        page,
    };
    let (files, _) = paged(sandbox, pieces, diff, |reply| match reply {
        Reply::Diff {
            page, total_files, ..
        } => {
            in_a_diff.borrow_mut().push(total_files);
            page
        }
        other => panic!("{other:?}"),
    });
    let paths: Vec<String> = files
        .into_iter()
        .map(|file| String::from_utf8(file.new_path.unwrap()).unwrap())
        .collect();
    assert_eq!(paths, every);
    let stat = |page| Query::DiffStat {
        repo: REPO.into(),
        base: base.clone(),
        head: head.to_hex(),
        page,
    };
    let (files, _) = paged(sandbox, pieces, stat, |reply| match reply {
        Reply::DiffStat {
            page, total_files, ..
        } => {
            in_a_stat.borrow_mut().push(total_files);
            page
        }
        other => panic!("{other:?}"),
    });
    let paths: Vec<String> = files.into_iter().map(|file| file.path).collect();
    assert_eq!(paths, every);
    let totals = in_a_diff.into_inner();
    assert_eq!(in_a_stat.into_inner(), totals);
    totals
}

#[track_caller]
fn every_page_counts(totals: &[u64], files: usize) {
    assert!(totals.len() > 1);
    assert!(
        totals.iter().all(|total| *total == files as u64),
        "{totals:?}"
    );
}

// Counted as full pieces, the trees read to count the files are past what a question holds at the
// larger number.
#[test]
fn a_first_commit_of_many_folders_opens_on_every_file_it_brought() {
    for folders in [726, 900] {
        let mut store = MemoryObjects::new(Hash::Sha1);
        let file = |n: usize| vec![("file", n.to_string())];
        let head = commit_of_folders(&mut store, &[], folders, file);
        let sandbox = holding(&store, &[(head, "main")]);
        let totals = opens_on_its_files(&sandbox, Pieces::ByBytes, (None, head), folders);
        every_page_counts(&totals, folders);
    }
}

// Each folder is two reads, a side each: past `tree_walk` together.
#[test]
fn a_change_to_more_folders_than_one_page_reads_is_listed_to_its_last_file() {
    const FOLDERS: usize = 1_200;
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = commit_of_folders(&mut store, &[], FOLDERS, |n| vec![("file", n.to_string())]);
    let head = commit_of_folders(&mut store, &[base], FOLDERS, |n| {
        vec![("file", format!("changed {n}"))]
    });
    let sandbox = holding(&store, &[(head, "main")]);
    let totals = opens_on_its_files(&sandbox, Pieces::ByBytes, (Some(base), head), FOLDERS);
    every_page_counts(&totals, FOLDERS);
}

// Each folder holds names enough that reading them all is more than one question does.
#[test]
fn a_change_too_large_to_count_is_listed_to_its_last_file_and_counted_there() {
    const FOLDERS: usize = 700;
    let mut store = MemoryObjects::new(Hash::Sha1);
    let same = blob(&mut store, b"the same\n");
    let names: Vec<String> = (0..40)
        .map(|n| format!("kept as it was, under a name that takes its time to read {n:02}"))
        .collect();
    let mut side = |parents: &[Oid], said: &str| {
        let below: Vec<(String, Oid)> = (0..FOLDERS)
            .map(|n| {
                let changed = blob(&mut store, format!("{said} {n}").as_bytes());
                let kept = names.iter().map(|name| (name.as_str(), same));
                let files: Vec<(&str, Oid)> = kept.chain([("file", changed)]).collect();
                (format!("d{n:04}"), tree(&mut store, &files))
            })
            .collect();
        let root = folders(&mut store, &below);
        commit(&mut store, root, parents, 1, said)
    };
    let base = side(&[], "before");
    let head = side(&[base], "after");
    let sandbox = holding(&store, &[(head, "main")]);
    let totals = opens_on_its_files(&sandbox, Pieces::ByBytes, (Some(base), head), FOLDERS);
    let (last, before) = totals.split_last().unwrap();
    assert_eq!(*last, FOLDERS as u64);
    assert!(before.iter().all(|total| *total == 0), "{totals:?}");
}

// A node that charges full pieces has charged them for the count by the time the page is answered.
#[test]
fn a_page_with_a_long_count_ends_within_a_run_where_each_piece_is_charged_as_a_full_one() {
    const FOLDERS: usize = 345;
    let mut store = MemoryObjects::new(Hash::Sha1);
    let base = commit_of_folders(&mut store, &[], FOLDERS, |n| vec![("file", n.to_string())]);
    let head = commit_of_folders(&mut store, &[base], FOLDERS, |n| {
        vec![("file", format!("changed {n}"))]
    });
    let sandbox = holding(&store, &[(head, "main")]);
    let totals = opens_on_its_files(&sandbox, Pieces::Full, (Some(base), head), FOLDERS);
    every_page_counts(&totals, FOLDERS);
}

#[test]
fn a_folder_both_sides_changed_all_over_is_read_as_their_merge() {
    const FOLDERS: usize = 300;
    let mut store = MemoryObjects::new(Hash::Sha1);
    let with = |ours: &'static str, theirs: &'static str| {
        move |n: usize| {
            vec![
                ("ours", format!("{ours} {n}")),
                ("theirs", format!("{theirs} {n}")),
            ]
        }
    };
    let base = commit_of_folders(&mut store, &[], FOLDERS, with("old", "old"));
    let at = commit_of_folders(&mut store, &[base], FOLDERS, with("new", "old"));
    let into = commit_of_folders(&mut store, &[base], FOLDERS, with("old", "new"));
    let sandbox = holding(&store, &[(at, "change"), (into, "main")]);
    let query = Query::Folder {
        repo: REPO.into(),
        at: at.to_hex(),
        into: Some(into.to_hex()),
        path: Vec::new(),
        page: PageRequest::default(),
    };
    let Reply::Folder { page, .. } = answered_at(&sandbox, Pieces::ByBytes, &query) else {
        panic!("Folder answers Folder");
    };
    assert!(page.items.is_empty(), "the root holds folders alone");
    assert_eq!(page.next, None);
}

#[test]
fn a_repository_held_loose_is_cloned_and_compared() {
    let grown = grown();
    let sandbox = loose(&grown);
    cloned_from_nothing(&sandbox, &grown);
    compared(&sandbox);
    every_commit_gets_its_place(&sandbox, &grown);
    compared(&sandbox);
}

#[test]
fn a_repository_held_as_deltas_is_cloned_and_compared_once_an_upgrade_linked_it() {
    let grown = grown();
    let sandbox = packed(&grown);
    let linked = |id: &Oid| LINKS.has(&sandbox.reads(1), &id.as_bytes().to_vec());
    let (_, unlinked): (Vec<&Oid>, Vec<&Oid>) = grown.named().partition(|id| linked(id));
    assert_eq!(unlinked.len(), COMMITS as usize + TAGS + BRANCHES);
    let mut forge = sandbox.forge.borrow_mut();
    forge.state.retain(|key, _| !key.starts_with(b"moves/"));
    drop(forge);
    let earlier = held_blob(&sandbox, "program", b"an earlier build");
    within_a_default_run(&sandbox, Pieces::Full, || {
        Forge::upgraded(::program::Upgrade::new(sandbox.exec(2), earlier)).unwrap()
    });
    for height in 3..COMMITS as u64 {
        let has_moved = COUNTED.get(&sandbox.reads(1)).unwrap().is_some();
        if has_moved {
            break;
        }
        within_a_default_run(&sandbox, Pieces::Full, || {
            applied(sandbox.exec(height), &Op::CarryOn)
        });
    }
    assert!(grown.named().all(linked), "each commit and tag has its row");
    cloned_from_nothing(&sandbox, &grown);
    compared(&sandbox);
    every_commit_gets_its_place(&sandbox, &grown);
    compared(&sandbox);
}

// What `one_run` admits is judged by what a file and a folder cost: where forge comes to do more for
// each, the last files it admits no longer fit.
#[test]
fn as_many_files_as_one_commit_takes_in_are_stored_within_a_default_run() {
    const FOLDERS: usize = 800;
    let sandbox = seated();
    let files = (0..FOLDERS).map(|n| FileArg {
        path: format!("d{n:04}/file"),
        content: Some(n.to_string()),
        source: None,
        executable: None,
        edits: None,
        copy: None,
        blob: None,
    });
    let commit = Op::Tool(ToolOp::Commit(CommitArgs {
        repo: REPO.into(),
        branch: None,
        from: None,
        merge: None,
        files: files.collect(),
        remove: None,
        message: "folders".into(),
        base: None,
        snapshot: None,
    }));
    within_a_default_run(&sandbox, Pieces::Full, || {
        without_the_chain(&sandbox, commit)
    });
    let main = &refs_of(&sandbox, REPO)["refs/heads/main"];
    let main = Oid::from_hex(Hash::Sha1, main).unwrap();
    opens_on_its_files(&sandbox, Pieces::ByBytes, (None, main), FOLDERS);
}
