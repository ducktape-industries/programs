//! What forge keeps is counted (`src/counts.rs`), and only here is it walked: whatever is pushed, moved
//! back, merged, reviewed, staged or deleted, in any order, the counts say what the walk finds.

use crate::common;
use common::line::{MERGE, merge_ask, require_merge, settle};
use common::story::*;
use common::*;
use forge::tables::{
    CHANGES, COUNTED, LINKS, MADE_FROM, MERGE_TESTED, NAMED, NAMED_BY_CHANGES, Named, OBJECTS,
    REFS, REPOS, REVIEWS, SPINES, STAGED_IN, TO_COUNT, TO_SETTLE, UNREACHED, WAITING,
};
use forge::{Change, ChangeState, CheckState, ReviewDraft, Revision, Verdict};
use program::{Kept, QueryCtx, Range};
use std::rc::Rc;

const FORK: &str = "fork";
const REPOSITORIES: [&str; 2] = [REPO, FORK];
const MAIN: &str = "refs/heads/main";
const HISTORIES: u64 = 400;
const A_PIECE: u64 = 25;
const OPS: u64 = 90;

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % most
    }

    fn one_in(&mut self, of: usize) -> bool {
        self.below(of) == 0
    }

    fn of<T: Clone>(&mut self, some: &[T]) -> Option<T> {
        let any = !some.is_empty();
        any.then(|| some[self.below(some.len())].clone())
    }
}

type Counted = BTreeMap<Oid, u64>;

struct Upload {
    by: Vec<u8>,
    rest: Vec<Oid>,
    tip: Oid,
}

// What forge's own runs have yet to add to each count or take from it, and what is to stay for good.
#[derive(Default)]
struct Waits {
    more: BTreeMap<Oid, i128>,
    lands: BTreeSet<Oid>,
}

impl Waits {
    fn counted(&self, id: &Oid, named: &Named) -> i128 {
        i128::from(named.times) + self.more.get(id).copied().unwrap_or(0)
    }
}

// What forge kept as it was last walked, and what the walk found: the roots, each as often as it names an
// object, and how often each object is named by them and by what forge holds.
struct Walked {
    state: Kept<BTreeMap<Vec<u8>, Vec<u8>>>,
    roots: Vec<Oid>,
    counted: Counted,
}

struct Net {
    rig: Rig,
    dice: Dice,
    // Every object there ever was, and what each names.
    store: MemoryObjects,
    names: BTreeMap<Oid, BTreeSet<Oid>>,
    commits: Vec<Oid>,
    held: BTreeSet<Oid>,
    landed: BTreeSet<Oid>,
    upload: Option<Upload>,
    commits_made: i64,
    walked: Option<Rc<Walked>>,
    judged: Option<Rc<Walked>>,
}

type Act = fn(&mut Net) -> Option<bool>;

const ACTS: [(&str, usize, Act); 24] = [
    ("a branch grows", 6, Net::grows),
    ("a long branch is pushed", 1, Net::grows_long),
    ("a branch takes another in", 2, Net::takes_in),
    ("a branch moves to a commit forge holds", 4, Net::moves),
    ("a branch comes back", 2, Net::comes_back),
    ("a branch is deleted", 5, Net::deletes),
    ("a push deletes a branch", 2, Net::push_deletes),
    ("branches are pruned", 1, Net::prunes),
    ("a commit is tagged", 1, Net::tags),
    ("a change opens on a branch", 4, Net::opens),
    ("a change opens on a commit", 1, Net::opens_on_a_commit),
    ("a change is reviewed", 4, Net::reviews),
    ("a change closes", 1, Net::closes),
    ("a change is squashed", 3, Net::squashes),
    ("a change is rebased", 2, Net::rebases),
    ("a merge its maker built is taken", 3, Net::merges),
    ("a change takes another source", 2, Net::repoints),
    ("a change is asked to merge", 4, Net::asks),
    ("a tested squash is reported on", 4, Net::reports),
    ("a change leaves the line", 1, Net::leaves),
    ("an upload begins or ends", 5, Net::uploads),
    ("an upload is given up", 1, Net::gives_up),
    ("a shallow commit is pushed", 2, Net::pushes_shallow),
    (
        "a repository opens on another branch",
        1,
        Net::opens_elsewhere,
    ),
];

fn zero() -> Oid {
    Hash::Sha1.zero()
}

fn oid(bytes: &[u8]) -> Oid {
    Oid::from_bytes(Hash::Sha1, bytes).unwrap()
}

fn oid_of_hex(hex: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap()
}

fn object_of(ctx: &QueryCtx, oid: &Oid) -> Object {
    let Oid::Sha1(digest) = *oid else {
        panic!("a sha1 repository");
    };
    let blob = ctx.blob_get(BlobId::Sha1(digest)).expect("a held object");
    Object::new(Kind::parse(blob.kind.as_bytes()).unwrap(), blob.body)
}

fn what_it_names(object: &Object) -> BTreeSet<Oid> {
    match object.kind {
        Kind::Commit => {
            let commit = Commit::parse(&object.body, Hash::Sha1).unwrap();
            commit.parents.into_iter().chain([commit.tree]).collect()
        }
        Kind::Tree => (entries_of(object).into_iter())
            .filter(|entry| entry.mode != Mode::Gitlink)
            .map(|entry| entry.id)
            .collect(),
        Kind::Tag => [Tag::parse(&object.body, Hash::Sha1).unwrap().object].into(),
        Kind::Blob => BTreeSet::new(),
    }
}

fn entries_of(tree: &Object) -> Vec<TreeEntry> {
    Tree::parse(&tree.body, Hash::Sha1).unwrap().entries
}

fn named_by(review: &ReviewDraft) -> impl Iterator<Item = &String> {
    std::iter::once(&review.commit_oid).chain(&review.base_oid)
}

fn landed_as(change: &Change) -> Vec<Oid> {
    let heads = change.merged_heads.iter();
    let commits: Vec<&String> = match &change.merge_oid {
        Some(commit) => vec![commit],
        None => heads.flat_map(|at| [&at.source, &at.target]).collect(),
    };
    commits
        .into_iter()
        .map(|commit| oid_of_hex(commit))
        .collect()
}

impl Net {
    fn founded(seed: u64) -> Net {
        let mut rig = Rig::start(bounds(), HashKind::Sha1);
        rig.execute(&Op::Create {
            repo: FORK.into(),
            hash: HashKind::Sha1,
        })
        .unwrap();
        for repo in REPOSITORIES {
            rig.sandbox.open_to_anyone(TESTER, repo).unwrap();
            let settings = Settings {
                head: MAIN.as_bytes().to_vec(),
                allow_force: true,
                allow_delete: true,
            };
            let repo = repo.to_owned();
            rig.execute(&Op::Configure { repo, settings }).unwrap();
        }
        let mut net = Net {
            rig,
            dice: Dice(0x9e37_79b9_7f4a_7c15 ^ (seed + 1).wrapping_mul(0x2545_f491_4f6c_dd1d)),
            store: MemoryObjects::new(Hash::Sha1),
            names: BTreeMap::new(),
            commits: Vec::new(),
            held: BTreeSet::new(),
            landed: BTreeSet::new(),
            upload: None,
            commits_made: 0,
            walked: None,
            judged: None,
        };
        let first = net.commit_on(&[]);
        for repo in REPOSITORIES {
            assert_eq!(net.pushes(repo, MAIN, first), Some(true));
            net.looks();
        }
        let merges_in_a_line = seed.is_multiple_of(2);
        if merges_in_a_line {
            require_merge(&mut net.rig);
        }
        net
    }

    fn ctx(&self) -> QueryCtx {
        self.rig.sandbox.reads(self.rig.height)
    }

    fn did(&mut self, op: &Op) -> Option<bool> {
        let is_beside = self.dice.one_in(3);
        if !is_beside {
            self.rig.advance();
            // Before the op: a review may name a commit that just went, and none of it is lost by that.
            self.looks();
        }
        Some(self.rig.execute_beside(op).is_ok())
    }

    fn with_pack(&mut self, ids: &[Oid], op: impl FnOnce(Option<BlobId>) -> Op) -> Option<bool> {
        let pack = pack_of(&self.store, ids);
        let pack = (!ids.is_empty()).then(|| held_blob(&self.rig.sandbox, forge::PACK_KIND, &pack));
        let did = self.did(&op(pack));
        if let Some(pack) = pack {
            forget(&self.rig.sandbox, pack);
        }
        did
    }

    // What a git client packs to push `tip`: what forge lacks of all it reaches, and now and then more.
    fn lacked(&mut self, tip: Oid) -> Vec<Oid> {
        let sends_all_again = self.dice.one_in(8);
        let held = self.held_now();
        let mut wanted = reach(&self.names, [tip], |_| true);
        wanted.retain(|id| sends_all_again || !held.contains(id));
        self.in_order(&wanted)
    }

    // Each after all it names, as receive takes them.
    fn in_order(&self, wanted: &BTreeSet<Oid>) -> Vec<Oid> {
        let mut order = Vec::new();
        let mut placed = BTreeSet::new();
        let mut open: Vec<Oid> = wanted.iter().copied().collect();
        while let Some(id) = open.last().copied() {
            let comes_before = |named: &&Oid| wanted.contains(named) && !placed.contains(*named);
            let before: Vec<Oid> = (self.names[&id].iter())
                .filter(comes_before)
                .copied()
                .collect();
            if !before.is_empty() {
                open.extend(before);
                continue;
            }
            open.pop();
            if placed.insert(id) {
                order.push(id);
            }
        }
        order
    }

    fn at(&self, repo: &str, name: &str) -> Option<Oid> {
        let key = (repo.to_owned(), name.as_bytes().to_vec());
        let target = REFS.get(&self.ctx(), &key).unwrap();
        target.map(|target| oid(&target))
    }

    fn pushes(&mut self, repo: &str, name: &str, tip: Oid) -> Option<bool> {
        let missing = self.lacked(tip);
        self.pushes_with(repo, name, tip, &missing)
    }

    fn pushes_with(&mut self, repo: &str, name: &str, tip: Oid, sent: &[Oid]) -> Option<bool> {
        let old = self.at(repo, name).unwrap_or(zero());
        self.with_pack(sent, |pack| Op::Push {
            repo: repo.into(),
            request: push_request(&[(old, tip, name)]),
            pack,
        });
        let is_there = self.at(repo, name) == Some(tip);
        Some(is_there)
    }

    fn keeps(&mut self, kind: Kind, body: &[u8]) -> Oid {
        let id = self.store.put(kind, body).unwrap();
        let object = Object::new(kind, body.to_vec());
        let is_new = self.names.insert(id, what_it_names(&object)).is_none();
        if is_new && kind == Kind::Commit {
            self.commits.push(id);
        }
        id
    }

    fn entry(&mut self, name: &str) -> TreeEntry {
        let content = format!("content {}\n", self.dice.below(12));
        TreeEntry {
            mode: Mode::Regular,
            name: name.as_bytes().to_vec(),
            id: self.keeps(Kind::Blob, content.as_bytes()),
        }
    }

    fn folder(&mut self) -> TreeEntry {
        let entries = vec![self.entry("f"), self.entry("g")];
        TreeEntry {
            mode: Mode::Directory,
            name: b"folder".to_vec(),
            id: self.keeps(Kind::Tree, &Tree { entries }.serialize()),
        }
    }

    fn commit_on(&mut self, parents: &[Oid]) -> Oid {
        let mut entries: BTreeMap<Vec<u8>, TreeEntry> = BTreeMap::new();
        if let Some(parent) = parents.first() {
            let tree = Commit::parse(&self.object(parent).body, Hash::Sha1).unwrap();
            let before = entries_of(&self.object(&tree.tree)).into_iter();
            entries.extend(before.map(|entry| (entry.name.clone(), entry)));
        }
        let changed = match self.dice.below(27) {
            0..3 => self.folder(),
            3..6 => TreeEntry {
                mode: Mode::Gitlink,
                name: b"vendor".to_vec(),
                id: parents.first().copied().unwrap_or(zero()),
            },
            file => self.entry(&format!("file{file}")),
        };
        entries.insert(changed.name.clone(), changed);
        let entries = entries.into_values().collect();
        let tree = self.keeps(Kind::Tree, &Tree { entries }.serialize());
        self.commits_made += 1;
        let commit = Commit {
            tree,
            parents: parents.to_vec(),
            author: signature(self.commits_made),
            committer: signature(self.commits_made),
            extra: Vec::new(),
            message: b"step\n".to_vec(),
        };
        self.keeps(Kind::Commit, &commit.serialize())
    }

    fn object(&self, id: &Oid) -> Object {
        self.store.get(id).unwrap().unwrap()
    }

    fn repository(&mut self) -> &'static str {
        match self.dice.one_in(4) {
            true => FORK,
            false => REPO,
        }
    }

    fn some_branch(&mut self) -> String {
        match self.dice.below(7) {
            0 => MAIN.to_owned(),
            n => format!("refs/heads/topic{n}"),
        }
    }

    fn a_branch(&mut self, repo: &str) -> Option<(String, Oid)> {
        let refs = REFS.all(&self.ctx()).unwrap().into_iter();
        let branches: Vec<(String, Oid)> = refs
            .filter(|((of, name), _)| of == repo && name.starts_with(b"refs/heads/"))
            .map(|((_, name), target)| (String::from_utf8(name).unwrap(), oid(&target)))
            .collect();
        self.dice.of(&branches)
    }

    fn a_held_commit(&mut self) -> Option<Oid> {
        let held = |id: &&Oid| self.held.contains(id);
        let commits: Vec<Oid> = self.commits.iter().filter(held).copied().collect();
        self.dice.of(&commits)
    }

    fn a_change(&mut self) -> Option<Change> {
        let changes = CHANGES.all(&self.ctx()).unwrap().into_iter();
        let open: Vec<Change> = changes
            .map(|(_, change)| change)
            .filter(|change| change.state == ChangeState::Open)
            .collect();
        self.dice.of(&open)
    }

    fn head_of(&self, change: &Change) -> Option<Oid> {
        match &change.from {
            Revision::Oid(commit) => Some(oid_of_hex(commit)),
            Revision::Ref(name) => self.at(REPO, std::str::from_utf8(name).unwrap()),
        }
    }

    fn grows_by(&mut self, commits: usize) -> Option<bool> {
        let (repo, name) = (self.repository(), self.some_branch());
        let mut tip = match self.at(repo, &name) {
            Some(tip) => tip,
            None => self.at(repo, MAIN).or_else(|| self.a_held_commit())?,
        };
        for _ in 0..commits {
            tip = self.commit_on(&[tip]);
        }
        self.pushes(repo, &name, tip)
    }

    fn grows(&mut self) -> Option<bool> {
        let commits = 1 + self.dice.below(3);
        self.grows_by(commits)
    }

    fn grows_long(&mut self) -> Option<bool> {
        self.grows_by(60)
    }

    fn takes_in(&mut self) -> Option<bool> {
        let repo = self.repository();
        let (name, ours) = self.a_branch(repo)?;
        let (_, theirs) = self.a_branch(repo)?;
        let tip = self.commit_on(&[ours, theirs]);
        self.pushes(repo, &name, tip)
    }

    fn moves(&mut self) -> Option<bool> {
        let (repo, name) = (self.repository(), self.some_branch());
        let to = self.a_held_commit()?;
        self.pushes_with(repo, &name, to, &[])
    }

    fn comes_back(&mut self) -> Option<bool> {
        let (repo, name) = (self.repository(), self.some_branch());
        let to = self.dice.of(&self.commits)?;
        self.pushes(repo, &name, to)
    }

    fn deletes(&mut self) -> Option<bool> {
        let repo = self.repository();
        let (name, at) = self.a_branch(repo)?;
        self.did(&Op::DeleteBranch {
            repo: repo.into(),
            branch: name.into_bytes(),
            expected: at.to_hex(),
        })
    }

    fn push_deletes(&mut self) -> Option<bool> {
        let repo = self.repository();
        let (name, at) = self.a_branch(repo)?;
        self.did(&Op::Push {
            repo: repo.into(),
            request: push_request(&[(at, zero(), &name)]),
            pack: None,
        });
        Some(self.at(repo, &name).is_none())
    }

    fn prunes(&mut self) -> Option<bool> {
        self.did(&Op::Prune {
            repo: REPO.into(),
            prefix: b"refs/heads/topic".to_vec(),
            after: None,
            limit: 3,
        })
    }

    fn tags(&mut self) -> Option<bool> {
        let object = self.a_held_commit()?;
        let tag = Tag {
            object,
            kind: Kind::Commit,
            name: b"v1".to_vec(),
            tagger: Some(signature(TIME as i64)),
            message: b"Version one\n".to_vec(),
        };
        let id = self.keeps(Kind::Tag, &tag.serialize());
        self.pushes(REPO, "refs/tags/v1", id)
    }

    fn opened(&mut self, from: Revision) -> Option<bool> {
        self.did(&Op::ChangeOpen {
            repo: REPO.into(),
            from,
            into: MAIN.as_bytes().to_vec(),
            title: "A topic".into(),
            body: String::new(),
            reviewers: Vec::new(),
        })
    }

    fn opens(&mut self) -> Option<bool> {
        let (name, _) = self.a_branch(REPO)?;
        self.opened(Revision::Ref(name.into_bytes()))
    }

    fn opens_on_a_commit(&mut self) -> Option<bool> {
        let commit = self.a_held_commit()?;
        self.opened(Revision::Oid(commit.to_hex()))
    }

    fn reviews(&mut self) -> Option<bool> {
        let change = self.a_change()?;
        let at_the_head = !self.dice.one_in(3);
        let commit = match at_the_head {
            true => self.head_of(&change)?,
            false => self.a_held_commit()?,
        };
        let base = self.a_held_commit().filter(|_| !at_the_head);
        self.did(&Op::ReviewSubmit {
            repo: REPO.into(),
            n: change.n,
            review: ReviewDraft {
                commit_oid: commit.to_hex(),
                base_oid: base.map(|base| base.to_hex()),
                verdict: Verdict::Comment,
                body: "Read".into(),
                comments: Vec::new(),
            },
        })
    }

    fn closes(&mut self) -> Option<bool> {
        let n = self.a_change()?.n;
        self.did(&Op::ChangeClose {
            repo: REPO.into(),
            n,
        })
    }

    fn squashes(&mut self) -> Option<bool> {
        let change = self.a_change_to_merge()?;
        let expected_from = self.head_of(&change)?.to_hex();
        self.did(&Op::SquashMerge {
            repo: REPO.into(),
            into: MAIN.as_bytes().to_vec(),
            from: change.from,
            expected_into: self.at(REPO, MAIN)?.to_hex(),
            expected_from,
            message: None,
            change: Some(change.n),
        })
    }

    fn merges(&mut self) -> Option<bool> {
        let repo = self.repository();
        let (into, ours) = self.a_branch(repo)?;
        let (from, theirs) = self.a_branch(repo)?;
        let built = self.commit_on(&[ours, theirs]);
        let sent = self.lacked(built);
        self.with_pack(&sent, |pack| Op::Receive {
            repo: repo.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: Vec::new(),
            refs: Vec::new(),
        });
        self.did(&Op::Merge {
            repo: repo.into(),
            into: into.into_bytes(),
            from: Revision::Ref(from.into_bytes()),
            expected_into: ours.to_hex(),
            expected_from: theirs.to_hex(),
            result: built.to_hex(),
            change: None,
        })
    }

    // Of a topic and a main that each went on alone, which acts at random seldom leave.
    fn a_change_beside_main(&mut self) -> Option<Change> {
        let base = self.at(REPO, MAIN)?;
        let name = format!("refs/heads/topic{}", 1 + self.dice.below(6));
        for branch in [name.as_str(), MAIN] {
            let tip = self.commit_on(&[base]);
            self.pushes(REPO, branch, tip);
        }
        self.opened(Revision::Ref(name.into_bytes()));
        let changes = CHANGES.all(&self.ctx()).unwrap().into_iter();
        changes
            .map(|(_, change)| change)
            .max_by_key(|change| change.n)
    }

    fn a_change_to_merge(&mut self) -> Option<Change> {
        match self.dice.one_in(2) {
            true => self.a_change_beside_main(),
            false => self.a_change(),
        }
    }

    fn rebases(&mut self) -> Option<bool> {
        let change = self.a_change_to_merge()?;
        let expected_head = self.head_of(&change)?.to_hex();
        self.did(&Op::Rebase {
            repo: REPO.into(),
            n: change.n,
            onto: Revision::Ref(MAIN.as_bytes().to_vec()),
            expected_head,
        })
    }

    fn repoints(&mut self) -> Option<bool> {
        let n = self.a_change()?.n;
        let from = match self.dice.one_in(2) {
            true => Revision::Oid(self.a_held_commit()?.to_hex()),
            false => Revision::Ref(self.a_branch(REPO)?.0.into_bytes()),
        };
        self.did(&Op::ChangeRepoint {
            repo: REPO.into(),
            n,
            from,
        })
    }

    fn asks(&mut self) -> Option<bool> {
        let change = self.a_change()?;
        let head = self.head_of(&change)?.to_hex();
        self.did(&merge_ask(change.n, &head))
    }

    fn reports(&mut self) -> Option<bool> {
        let tested = MERGE_TESTED.all(&self.ctx()).unwrap().into_iter();
        let staged: Vec<String> = tested
            .filter_map(|(_, tested)| Some(tested.staged()?.commit.clone()))
            .collect();
        let commit = self.dice.of(&staged)?;
        let state = match self.dice.one_in(4) {
            true => CheckState::Failed,
            false => CheckState::Passed,
        };
        self.rig.actor = b"talker".to_vec();
        let did = self.did(&Op::Status {
            repo: REPO.into(),
            commit,
            context: MERGE.into(),
            state,
            url: None,
        });
        self.rig.actor = TESTER.to_vec();
        did
    }

    fn leaves(&mut self) -> Option<bool> {
        let n = self.a_change()?.n;
        self.did(&Op::MergeLeave {
            repo: REPO.into(),
            n,
        })
    }

    fn uploads(&mut self) -> Option<bool> {
        let Some(upload) = self.upload.take() else {
            return self.begins_an_upload();
        };
        let name = self.some_branch();
        let old = self.at(REPO, &name).unwrap_or(zero());
        let refs = ref_moves(&[(old, upload.tip, &name)]);
        self.rig.actor = upload.by;
        self.with_pack(&upload.rest, |pack| Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: Vec::new(),
            refs,
        });
        self.rig.actor = TESTER.to_vec();
        Some(self.at(REPO, &name) == Some(upload.tip))
    }

    fn begins_an_upload(&mut self) -> Option<bool> {
        let parent = self.a_held_commit()?;
        let lower = self.commit_on(&[parent]);
        let tip = self.commit_on(&[lower]);
        let mut first = self.lacked(tip);
        let rest = first.split_off(self.dice.below(first.len() + 1));
        let by = match self.dice.one_in(2) {
            true => TESTER.to_vec(),
            false => b"reviewer".to_vec(),
        };
        self.rig.actor = by.clone();
        let is_staged_whole = self.dice.one_in(3);
        let did = self.with_pack(&first, |pack| match (is_staged_whole, pack) {
            (true, Some(pack)) => Op::Stage {
                repo: REPO.into(),
                pack,
            },
            (_, pack) => Op::Receive {
                repo: REPO.into(),
                pack: pack.map(|pack| PackFrom { pack, from: 0 }),
                shallow: Vec::new(),
                refs: Vec::new(),
            },
        });
        self.rig.actor = TESTER.to_vec();
        self.upload = Some(Upload { by, rest, tip });
        did
    }

    fn gives_up(&mut self) -> Option<bool> {
        for by in [TESTER, b"reviewer"] {
            self.rig.actor = by.to_vec();
            let repo = REPO.into();
            assert_eq!(self.did(&Op::Unstage { repo }), Some(true));
        }
        self.rig.actor = TESTER.to_vec();
        Some(true)
    }

    fn pushes_shallow(&mut self) -> Option<bool> {
        let parent = self.dice.of(&self.commits)?;
        let lower = self.commit_on(&[parent]);
        let tip = self.commit_on(&[lower]);
        let mut sent = self.lacked(tip);
        let without_the_lower = reach(&self.names, [tip], |id| *id != lower);
        sent.retain(|id| without_the_lower.contains(id));
        let name = self.some_branch();
        let old = self.at(REPO, &name).unwrap_or(zero());
        let refs = ref_moves(&[(old, tip, &name)]);
        self.with_pack(&sent, |pack| Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: vec![tip.to_hex()],
            refs,
        });
        Some(self.at(REPO, &name) == Some(tip))
    }

    fn opens_elsewhere(&mut self) -> Option<bool> {
        let repo = self.repository();
        let (name, _) = self.a_branch(repo)?;
        self.did(&Op::SettingsEdit {
            repo: repo.into(),
            head: Some(name.into_bytes()),
            allow_force: None,
            allow_delete: None,
        })
    }

    fn acts_at_random(&mut self) -> (&'static str, bool) {
        let weights: usize = ACTS.iter().map(|(_, weight, _)| weight).sum();
        let mut at = self.dice.below(weights);
        for (name, weight, act) in ACTS {
            if at < weight {
                return (name, act(self) == Some(true));
            }
            at -= weight;
        }
        unreachable!()
    }

    fn held_now(&self) -> BTreeSet<Oid> {
        let forge = self.rig.sandbox.forge.borrow();
        let objects =
            (forge.blobs.iter()).filter(|(_, blob)| Kind::parse(blob.kind.as_bytes()).is_ok());
        let ids = objects.map(|(id, _)| match id {
            BlobId::Sha1(digest) => Oid::Sha1(*digest),
            BlobId::Sha256(digest) => Oid::Sha256(*digest),
        });
        ids.collect()
    }

    // An op that is refused and a block in which nothing is due move nothing: what was walked before stands.
    fn looks(&mut self) -> Rc<Walked> {
        let held = self.held_now();
        let state = self.rig.sandbox.forge.borrow().state.clone();
        if let Some(walked) = &self.walked
            && walked.state == state
            && self.held == held
        {
            return walked.clone();
        }
        let ctx = self.ctx();
        let went: Vec<Oid> = self.held.difference(&held).copied().collect();
        let came: Vec<Oid> = held.difference(&self.held).copied().collect();
        // Anew, for a rebased commit that went and is pushed again names its parents and tree alone, and
        // so does one that landed.
        for id in &came {
            let object = object_of(&ctx, id);
            self.keeps(object.kind, &object.body);
        }
        for (id, made) in MADE_FROM.all(&ctx).unwrap() {
            let id = oid(&id);
            assert!(held.contains(&id), "a row of {id} is left");
            let object = object_of(&ctx, &id);
            self.keeps(object.kind, &object.body);
            let rebased = made.rebased.iter().map(|rebased| oid(rebased));
            self.names.get_mut(&id).unwrap().extend(rebased);
        }
        self.held = held;
        let roots = self.roots(&ctx);
        if !went.is_empty() {
            let from = roots.iter().chain(&self.landed).copied();
            let reached = reach(&self.names, from, |id| {
                self.held.contains(id) || went.contains(id)
            });
            for id in &went {
                assert!(!reached.contains(id), "{id} went, and a root reaches it");
            }
        }
        self.rows_are_of_what_is_held(&ctx);
        let names = self.held.iter().flat_map(|id| &self.names[id]);
        let mut counted = Counted::new();
        for named in names.chain(&roots) {
            *counted.entry(*named).or_default() += 1;
        }
        let walked = Rc::new(Walked {
            state,
            roots,
            counted,
        });
        self.walked = Some(walked.clone());
        walked
    }

    // Each as often as it names an object. What landed is noted beside them.
    fn roots(&mut self, ctx: &QueryCtx) -> Vec<Oid> {
        let heads: BTreeSet<(String, Vec<u8>)> = (REPOS.all(ctx).unwrap().into_iter())
            .map(|(name, repo)| (name, repo.settings.head))
            .collect();
        let mut roots = Vec::new();
        for (reference, target) in REFS.all(ctx).unwrap() {
            roots.push(oid(&target));
            if heads.contains(&reference) {
                self.landed.insert(oid(&target));
            }
        }
        for (_, tested) in MERGE_TESTED.all(ctx).unwrap() {
            roots.extend(tested.staged().map(|staged| oid_of_hex(&staged.commit)));
        }
        let staged = STAGED_IN.all(ctx).unwrap().into_iter();
        roots.extend(staged.map(|(_, _, id)| oid(&id)));
        roots.extend(self.of_changes(ctx));
        roots
    }

    fn of_changes(&mut self, ctx: &QueryCtx) -> Vec<Oid> {
        let mut open = BTreeMap::new();
        for (at, change) in CHANGES.all(ctx).unwrap() {
            match (change.state, &change.from) {
                (ChangeState::Merged, _) => self.landed.extend(landed_as(&change)),
                (ChangeState::Closed, _) => {}
                (ChangeState::Open, Revision::Oid(commit)) => {
                    open.insert(at, BTreeSet::from([oid_of_hex(commit)]));
                }
                (ChangeState::Open, Revision::Ref(_)) => {
                    open.insert(at, BTreeSet::new());
                }
            }
        }
        for ((repo, n, _), review) in REVIEWS.all(ctx).unwrap() {
            if let Some(commits) = open.get_mut(&(repo, n)) {
                commits.extend(named_by(&review.draft).map(|commit| oid_of_hex(commit)));
            }
        }
        let is_whole = COUNTED.get(ctx).unwrap().is_some();
        let mut kept = Vec::new();
        for (repo, n, commit) in NAMED_BY_CHANGES.all(ctx).unwrap() {
            let of_it = open.get_mut(&(repo, n)).expect("a change that is open");
            of_it.remove(&oid(&commit));
            kept.push(oid(&commit));
        }
        for commit in open.values().flatten().filter(|_| is_whole) {
            let is_counted = NAMED.has(ctx, &commit.as_bytes().to_vec());
            assert!(
                !is_counted,
                "{commit} is not counted for the change it is of"
            );
        }
        kept
    }

    fn rows_are_of_what_is_held(&self, ctx: &QueryCtx) {
        let linked = LINKS.entries(ctx, Range::prefix(LINKS.prefix())).unwrap();
        let placed = (SPINES.entries(ctx, Range::prefix(SPINES.prefix()))).unwrap();
        let linked = linked.iter().map(|row| LINKS.key_of(&row.key).unwrap());
        let placed = placed.iter().map(|row| SPINES.key_of(&row.key).unwrap());
        for id in linked.chain(placed).map(|id| oid(&id)) {
            assert!(self.held.contains(&id), "a row of {id} is left");
        }
    }

    fn rows(&self) -> BTreeMap<Oid, Named> {
        let rows = NAMED.all(&self.ctx()).unwrap().into_iter();
        rows.map(|(id, named)| (oid(&id), named)).collect()
    }

    fn lists_what_it_holds(&self, rows: &BTreeMap<Oid, Named>) {
        let landed = OBJECTS.all(&self.ctx()).unwrap().into_iter();
        let mut listed: BTreeSet<Oid> = landed.map(|id| oid(&id)).collect();
        for (id, named) in rows {
            let is_listed_once = !named.is_held() || listed.insert(*id);
            assert!(is_listed_once, "{id} landed, and may go");
        }
        assert_eq!(listed, self.held);
    }

    fn waits(&self) -> Waits {
        let ctx = self.ctx();
        let mut waits = Waits::default();
        for (_, row) in TO_COUNT.all(&ctx).unwrap() {
            for (name, times) in &row.names {
                *waits.more.entry(forge::oid_of(name)).or_default() += i128::from(*times);
            }
        }
        for (_, row) in TO_SETTLE.all(&ctx).unwrap() {
            for name in row.names.iter().map(forge::oid_of) {
                match row.lands {
                    true => drop(waits.lands.insert(name)),
                    false => *waits.more.entry(name).or_default() -= 1,
                }
            }
        }
        waits
    }

    fn agrees_with_the_walk(&mut self) {
        let walked = self.looks();
        let before = self.judged.replace(walked.clone());
        if before.is_some_and(|before| Rc::ptr_eq(&before, &walked)) {
            return;
        }
        let rows = self.rows();
        self.lists_what_it_holds(&rows);
        self.counts_as_walked(&walked.counted, &rows);
    }

    fn counts_as_walked(&self, walked: &Counted, rows: &BTreeMap<Oid, Named>) {
        let waits = self.waits();
        for (id, named) in rows {
            assert!(named.times > 0, "{id} is named by nothing, and has a row");
            let times = i128::from(walked.get(id).copied().unwrap_or(0));
            let counted = waits.counted(id, named);
            if self.landed.contains(id) {
                assert!(counted > times, "{id} landed, and is named for that too");
            } else if !waits.lands.contains(id) {
                assert_eq!(counted, times, "of {id}");
            }
            let Some(counts_in) = &named.names else {
                continue;
            };
            let counts_in: BTreeSet<Oid> = counts_in.iter().map(forge::oid_of).collect();
            assert!(counts_in.is_subset(&self.names[id]));
            for named in self.names[id].difference(&counts_in) {
                assert!(!rows.contains_key(named), "{id} does not count in {named}");
            }
        }
        for id in walked.keys() {
            let is_held = self.held.contains(id);
            let is_counted = rows.contains_key(id) || waits.more.contains_key(id);
            assert!(is_held || is_counted, "{id} is lacked, and not counted");
        }
    }

    fn holds_what_is_reached(&mut self) {
        settle(&mut self.rig);
        let walked = self.looks();
        let ctx = self.ctx();
        assert!(TO_COUNT.all(&ctx).unwrap().is_empty());
        assert!(TO_SETTLE.all(&ctx).unwrap().is_empty());
        let roots = walked.roots.iter().chain(&self.landed).copied();
        let reached = reach(&self.names, roots, |id| self.held.contains(id));
        assert_eq!(reached, self.held);
    }

    fn let_go(&self) -> u64 {
        let unreached = UNREACHED.get(&self.ctx()).unwrap();
        unreached.map_or(0, |unreached| unreached.released)
    }
}

fn reach(
    names: &BTreeMap<Oid, BTreeSet<Oid>>,
    from: impl IntoIterator<Item = Oid>,
    is_there: impl Fn(&Oid) -> bool,
) -> BTreeSet<Oid> {
    let mut found = BTreeSet::new();
    let mut pending: Vec<Oid> = from.into_iter().collect();
    while let Some(id) = pending.pop() {
        let is_found_first = is_there(&id) && found.insert(id);
        if is_found_first {
            pending.extend(names.get(&id).into_iter().flatten());
        }
    }
    found
}

fn counts_say_what_a_walk_finds(from: u64) {
    let mut did: BTreeMap<&str, u64> = ACTS.map(|(act, _, _)| (act, 0)).into();
    let mut let_go = 0;
    for seed in from..from + A_PIECE {
        let mut net = Net::founded(seed);
        for _ in 0..OPS {
            let (act, applied) = net.acts_at_random();
            *did.entry(act).or_default() += u64::from(applied);
            net.agrees_with_the_walk();
            if net.dice.one_in(4) {
                net.holds_what_is_reached();
            }
        }
        net.holds_what_is_reached();
        let_go += net.let_go();
    }
    assert!(did.values().all(|times| *times > 0), "{did:?}");
    assert!(let_go > 1_000, "{let_go} let go");
}

// As a forge that kept no counts leaves its rows to this one.
fn counted_nothing(net: &Net) {
    let ctx = net.rig.sandbox.exec(net.rig.height);
    for (id, named) in NAMED.all(&ctx).unwrap() {
        if named.is_held() {
            OBJECTS.insert(&ctx, &id);
        }
    }
    let counts = [
        NAMED.prefix(),
        TO_COUNT.prefix(),
        TO_SETTLE.prefix(),
        NAMED_BY_CHANGES.prefix(),
        WAITING.table().name,
        COUNTED.table().name,
    ];
    for prefix in counts {
        for row in ctx.scan(Range::prefix(prefix)) {
            ctx.delete(row.key);
        }
    }
}

fn takes_over(net: &Net) {
    let ran_before = held_blob(&net.rig.sandbox, "program", b"a forge that kept no counts");
    let chain = &net.rig.sandbox.chain;
    chain.upgrade(forge::PROGRAM, ran_before).unwrap();
}

fn takes_over_from_one_that_counted_nothing(from: u64) {
    let mut let_go = 0;
    for seed in from..from + A_PIECE {
        let mut net = Net::founded(seed);
        for _ in 0..OPS / 3 {
            net.acts_at_random();
            net.looks();
        }
        counted_nothing(&net);
        takes_over(&net);
        let (held_before, gone_before) = (net.held.clone(), net.let_go());
        for _ in 0..OPS / 2 {
            net.acts_at_random();
            let walked = net.looks();
            let rows = net.rows();
            net.lists_what_it_holds(&rows);
            let is_whole = COUNTED.get(&net.ctx()).unwrap().is_some();
            let waits = net.waits();
            for (id, named) in rows.into_iter().filter(|_| is_whole) {
                let least = walked.counted.get(&id).copied().unwrap_or(0);
                let times = waits.counted(&id, &named);
                assert!(times >= i128::from(least), "{id}: {times} of {least}");
            }
        }
        settle(&mut net.rig);
        net.looks();
        assert!(net.held.is_superset(&held_before), "what stood there stays");
        assert!(COUNTED.get(&net.ctx()).unwrap().is_some());
        let_go += net.let_go() - gone_before;
    }
    assert!(let_go > 100, "{let_go} let go");
}

// The rows a forge between them did not know are taken away as this one comes back, and what they alone
// listed stands by its blob.
fn goes_back_and_comes_again(from: u64) {
    for seed in from..from + A_PIECE {
        let mut net = Net::founded(seed);
        for _ in 0..OPS / 3 {
            net.acts_at_random();
            net.looks();
        }
        takes_over(&net);
        for _ in 0..OPS / 2 {
            net.acts_at_random();
            net.looks();
        }
        settle(&mut net.rig);
        net.looks();
        assert!(COUNTED.get(&net.ctx()).unwrap().is_some());
    }
}

// Each piece is a test of its own, for the merge line runs tests beside one another.
macro_rules! pieces {
    ($($name:ident: $from:literal),+ $(,)?) => {
        const _: () = assert!([$($from),+].len() as u64 * A_PIECE == HISTORIES);
        $(mod $name {
            #[test]
            fn whatever_happens_in_any_order_the_counts_say_what_a_walk_finds() {
                super::counts_say_what_a_walk_finds($from);
            }

            #[test]
            fn a_forge_that_counted_nothing_loses_nothing_and_lets_go_of_what_comes_after() {
                super::takes_over_from_one_that_counted_nothing($from);
            }

            #[test]
            fn a_network_that_went_back_to_a_forge_that_counted_nothing_and_came_again_loses_nothing() {
                super::goes_back_and_comes_again($from);
            }
        })+
    };
}

pieces! {
    from_0: 0,
    from_25: 25,
    from_50: 50,
    from_75: 75,
    from_100: 100,
    from_125: 125,
    from_150: 150,
    from_175: 175,
    from_200: 200,
    from_225: 225,
    from_250: 250,
    from_275: 275,
    from_300: 300,
    from_325: 325,
    from_350: 350,
    from_375: 375,
}
