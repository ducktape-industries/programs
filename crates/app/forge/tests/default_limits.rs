//! What a run is charged for forge's largest questions and pushes on a network with the default
//! limits: a repository of thousands of commits and hundreds of refs is pushed for the first time,
//! listed, cloned and compared, held loose and as an earlier build left it; and large files are diffed.
mod common;

use abi::kernel::validators::Limits;
use common::deltas::{delta_pack, placed};
use common::*;
use forge::tables::LINKS;
use forge::{Compared, Revision, StoredEntry, Tally};
use program::Work;
use runtime::price;

const REPO: &str = "project";
const COMMITS: i64 = 3_000;
const TAGS: usize = 691;
const BRANCHES: usize = 116;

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
        let zero = Hash::Sha1.zero();
        let refs = self.refs();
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

    fn named(&self) -> impl Iterator<Item = &Oid> {
        self.main.iter().chain(&self.tags).chain(&self.branches)
    }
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

fn without_the_chain(sandbox: &MemorySandbox, op: Op) -> Vec<u8> {
    let (owner, account) = HOLDERS[0];
    let env = Env {
        time: TIME,
        ..MockHost::env(forge::PROGRAM)
    };
    let ctx = sandbox.forge.exec(env.signed(owner, Some(account)));
    <Forge as Program>::execute(&ctx, op).unwrap();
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

fn charged<T>(sandbox: &MemorySandbox, run: impl FnOnce() -> T) -> (T, u64) {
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
        + work.blob_pieces * price::BLOB_FRAME_READ
        + (work.sets + work.deletes) * price::ROW_WRITTEN
        + puts * BLOB_PUT;
    (ran, charged)
}

// Nine tenths of a default run hold it, and the rest is left to what forge computes.
#[track_caller]
fn within_a_default_run<T>(sandbox: &MemorySandbox, run: impl FnOnce() -> T) -> T {
    let (ran, charged) = charged(sandbox, run);
    let most = Limits::default().fuel / 10 * 9;
    let work = sandbox.forge.borrow().work;
    assert!(charged <= most, "{charged} fuel: {work:?}");
    ran
}

#[track_caller]
fn answered(sandbox: &MemorySandbox, query: &Query) -> Reply {
    let answer = within_a_default_run(sandbox, || ask(sandbox, query));
    abi::decode(&answer.unwrap()).unwrap()
}

#[track_caller]
fn lists_every_ref(sandbox: &MemorySandbox, grown: &Grown) {
    let query = Query::Upload {
        repo: REPO.into(),
        request: v2_request("ls-refs", Hash::Sha1, &["symrefs".into(), "peel".into()]),
    };
    let listing = within_a_default_run(sandbox, || ask(sandbox, &query)).unwrap();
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
            let output = within_a_default_run(sandbox, || without_the_chain(sandbox, op));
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
    let ((), in_one_run) = charged(&whole, || grown.pushed(&whole, &every_object));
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
    query: impl Fn(PageRequest) -> Query,
    page_of: impl Fn(Reply) -> store::PageResponse<T>,
) -> (Vec<T>, usize) {
    let (mut items, mut pages, mut after) = (Vec::new(), 0, None);
    loop {
        let page = page_of(answered(sandbox, &query(PageRequest::resume(after, 128))));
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
    let (files, pages) = paged(&sandbox, diff, |reply| match reply {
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
    let (files, pages) = paged(&sandbox, stat, |reply| match reply {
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

#[test]
fn a_repository_held_loose_is_cloned_and_compared() {
    let grown = grown();
    let sandbox = loose(&grown);
    cloned_from_nothing(&sandbox, &grown);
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
    within_a_default_run(&sandbox, || {
        Forge::upgraded(&sandbox.exec(2), earlier).unwrap()
    });
    for height in 3..COMMITS as u64 {
        if grown.named().all(linked) {
            break;
        }
        within_a_default_run(&sandbox, || {
            <Forge as Program>::execute(&sandbox.exec(height), Op::CarryOn).unwrap()
        });
    }
    assert!(grown.named().all(linked), "each commit and tag has its row");
    cloned_from_nothing(&sandbox, &grown);
    compared(&sandbox);
}
