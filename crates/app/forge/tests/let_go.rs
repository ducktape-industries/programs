//! What forge lets go of and what stays for good, by what a person does to their repository.

use crate::common;
use common::*;
use forge::tables::{CHANGES, NAMED, OBJECTS, TO_SETTLE};
use forge::{ChangeState, OpReply, Revision};

const REPO: &str = "project";
const MAIN: &str = "refs/heads/main";
const TOPIC: &str = "refs/heads/topic";
const OTHER: &str = "refs/heads/other";

type Files<'a> = &'a [(&'a str, &'a [u8])];

struct Net {
    sandbox: MemorySandbox,
    store: MemoryObjects,
}

fn zero() -> Oid {
    Hash::Sha1.zero()
}

impl Net {
    fn founded() -> Net {
        let sandbox = founded();
        create(&sandbox, REPO, HashKind::Sha1);
        let net = Net {
            sandbox,
            store: MemoryObjects::new(Hash::Sha1),
        };
        net.act(&Op::Configure {
            repo: REPO.into(),
            settings: Settings {
                head: MAIN.as_bytes().to_vec(),
                allow_force: true,
                allow_delete: true,
            },
        });
        net
    }

    fn commit(&mut self, parents: &[Oid], n: i64, files: Files<'_>) -> Oid {
        file_commit(&mut self.store, parents, n, files)
    }

    fn act(&self, op: &Op) -> Vec<u8> {
        act(&self.sandbox, OWNER, op).unwrap()
    }

    fn sets(&self, name: &str, old: Oid, new: Oid, sent: &[Oid]) {
        let pack = match sent.is_empty() {
            true => Vec::new(),
            false => pack_of(&self.store, sent),
        };
        let report = push(&self.sandbox, OWNER, REPO, &[(old, new, name)], &pack).unwrap();
        assert!(report.contains(&format!("ok {name}")), "{report:?}");
    }

    fn pushes(&self, name: &str, old: Oid, new: Oid) {
        self.sets(name, old, new, &self.reached_from(new));
        come_to_rest(&self.sandbox);
    }

    fn at(&self, name: &str) -> Oid {
        let refs = refs_of(&self.sandbox, REPO);
        Oid::from_hex(Hash::Sha1, refs[name].as_bytes()).unwrap()
    }

    fn asks_to_delete(&self, name: &str) {
        self.act(&Op::DeleteBranch {
            repo: REPO.into(),
            branch: name.as_bytes().to_vec(),
            expected: self.at(name).to_hex(),
        });
    }

    fn deletes(&self, name: &str) {
        self.asks_to_delete(name);
        come_to_rest(&self.sandbox);
    }

    fn reached_from(&self, from: Oid) -> Vec<Oid> {
        let mut found = BTreeSet::new();
        let mut pending = vec![from];
        while let Some(id) = pending.pop() {
            let is_first = found.insert(id);
            if is_first {
                pending.extend(names(&self.store, &id));
            }
        }
        found.into_iter().collect()
    }

    fn holds(&self, id: Oid) -> bool {
        holds(&self.sandbox, id)
    }

    fn holds_all_from(&self, id: Oid) -> bool {
        self.reached_from(id).into_iter().all(|id| self.holds(id))
    }

    fn may_still_go(&self) -> usize {
        NAMED.all(&self.sandbox.reads(1)).unwrap().len()
    }
}

#[test]
fn a_deleted_branch_goes_with_what_it_alone_reached_and_can_be_pushed_again() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let shared = net.commit(&[main], 2, &[("main", b"1"), ("shared", b"2")]);
    let own = net.commit(&[shared], 3, &[("own", b"3"), ("shared", b"2")]);
    net.pushes(MAIN, zero(), main);
    net.pushes(TOPIC, zero(), own);
    net.pushes(OTHER, zero(), shared);
    net.deletes(TOPIC);
    let mut gone = net.reached_from(own);
    gone.retain(|id| !net.reached_from(shared).contains(id));
    assert_eq!(gone.len(), 3, "the commit, its tree and its own file");
    assert!(gone.into_iter().all(|id| !net.holds(id)));
    assert!(net.holds_all_from(shared));
    net.pushes(TOPIC, zero(), own);
    assert!(net.holds_all_from(own));
}

#[test]
fn a_file_that_a_tree_from_before_the_counts_had_lost_comes_back_with_it_for_good() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let own = net.commit(&[main], 2, &[("own", b"2")]);
    net.pushes(MAIN, zero(), main);
    net.pushes(TOPIC, zero(), own);
    let ctx = net.sandbox.exec(1);
    let rows = NAMED.all(&ctx).unwrap().into_iter();
    let (lost, kept): (Vec<_>, Vec<_>) =
        rows.partition(|(_, named)| named.names.as_ref().is_some_and(Vec::is_empty));
    assert_eq!(
        (lost.len(), kept.len()),
        (1, 2),
        "its file, its tree and itself"
    );
    for (key, _) in lost.iter().chain(&kept) {
        NAMED.remove(&ctx, key);
    }
    for (key, _) in &kept {
        OBJECTS.insert(&ctx, key);
    }
    let lost = Oid::from_bytes(Hash::Sha1, &lost[0].0).unwrap();
    ctx.blob_release(forge::blob_id_of(&lost));
    net.deletes(TOPIC);
    assert!(net.holds(own) && !net.holds(lost));
    net.pushes(TOPIC, zero(), own);
    assert!(net.holds_all_from(own));
    net.deletes(TOPIC);
    assert!(net.holds_all_from(own));
}

#[test]
fn what_landed_stays_when_the_head_moves_back_or_another_branch_takes_its_place() {
    let mut net = Net::founded();
    let first = net.commit(&[], 1, &[("main", b"1")]);
    let second = net.commit(&[first], 2, &[("main", b"2")]);
    let topic = net.commit(&[first], 3, &[("topic", b"3")]);
    net.pushes(MAIN, zero(), second);
    assert_eq!(net.may_still_go(), 0, "all of it landed");
    net.pushes(MAIN, second, first);
    assert!(net.holds_all_from(second));

    net.pushes(TOPIC, zero(), topic);
    assert_eq!(net.may_still_go(), 3, "the commit, its tree and its file");
    net.act(&Op::SettingsEdit {
        repo: REPO.into(),
        head: Some(TOPIC.as_bytes().to_vec()),
        allow_force: None,
        allow_delete: None,
    });
    come_to_rest(&net.sandbox);
    assert_eq!(net.may_still_go(), 0);
    net.deletes(MAIN);
    assert!(net.holds_all_from(second) && net.holds_all_from(topic));
}

// A run that is out of rows puts what is left behind what came since, so either may come first.
#[test]
fn a_commit_the_head_left_before_it_landed_stays_whichever_a_run_comes_to_first() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let left = net.commit(&[main], 2, &[("main", b"2")]);
    net.pushes(MAIN, zero(), main);
    net.sets(MAIN, main, left, &net.reached_from(left));
    net.sets(MAIN, left, main, &[]);
    let ctx = net.sandbox.reads(1);
    let row = NAMED.get(&ctx, &left.as_bytes().to_vec()).unwrap();
    let waiting = TO_SETTLE.all(&ctx).unwrap().into_iter();
    let to_lose = waiting.filter(|(_, row)| !row.lands);
    let to_lose = to_lose.flat_map(|(_, row)| row.names);
    let to_lose = to_lose.filter(|name| forge::oid_of(name) == left).count();
    assert!(row.unwrap().times > to_lose as u64);
    come_to_rest(&net.sandbox);
    assert!(net.holds_all_from(left));
}

#[test]
fn what_a_change_landed_as_stays_after_the_branch_it_landed_on_is_deleted() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let topic = net.commit(&[main], 2, &[("main", b"1"), ("topic", b"2")]);
    net.pushes(MAIN, zero(), main);
    net.pushes(OTHER, zero(), main);
    net.pushes(TOPIC, zero(), topic);
    let from = Revision::Ref(TOPIC.as_bytes().to_vec());
    let opened = net.act(&Op::ChangeOpen {
        repo: REPO.into(),
        from: from.clone(),
        into: OTHER.as_bytes().to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    });
    let OpReply::Change { n, .. } = abi::decode(&opened).unwrap() else {
        panic!("it opens a change");
    };
    net.act(&Op::SquashMerge {
        repo: REPO.into(),
        into: OTHER.as_bytes().to_vec(),
        from,
        expected_into: main.to_hex(),
        expected_from: topic.to_hex(),
        message: None,
        change: Some(n),
    });
    let landed = net.at(OTHER);
    net.deletes(OTHER);
    assert!(net.holds(landed) && !net.holds(topic));
    let change = CHANGES.get(&net.sandbox.reads(1), &(REPO.to_owned(), n));
    assert_eq!(change.unwrap().unwrap().state, ChangeState::Merged);
}

// A client that merged on its own machine sends the commit first and then asks for it.
#[test]
fn a_merge_someone_built_goes_with_the_branch_it_was_merged_into() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let ours = net.commit(&[main], 2, &[("ours", b"2")]);
    let theirs = net.commit(&[main], 3, &[("theirs", b"3")]);
    let built = net.commit(&[ours, theirs], 4, &[("ours", b"2"), ("theirs", b"3")]);
    net.pushes(MAIN, zero(), main);
    net.pushes(TOPIC, zero(), ours);
    net.pushes(OTHER, zero(), theirs);
    let pack = pack_of(&net.store, &net.reached_from(built));
    let pack = held_blob(&net.sandbox, forge::PACK_KIND, &pack);
    net.act(&Op::Stage {
        repo: REPO.into(),
        pack,
    });
    net.act(&Op::Merge {
        repo: REPO.into(),
        into: TOPIC.as_bytes().to_vec(),
        from: Revision::Ref(OTHER.as_bytes().to_vec()),
        expected_into: ours.to_hex(),
        expected_from: theirs.to_hex(),
        result: built.to_hex(),
        change: None,
    });
    come_to_rest(&net.sandbox);
    assert!(net.at(TOPIC) == built && net.holds_all_from(built));
    net.deletes(TOPIC);
    assert!(!net.holds(built) && !net.holds(ours));
    assert!(net.holds_all_from(theirs));
}

#[test]
fn a_parent_that_comes_after_a_shallow_commit_landed_stays() {
    let mut net = Net::founded();
    let first = net.commit(&[], 1, &[("one", b"1")]);
    let second = net.commit(&[first], 2, &[("two", b"2")]);
    let mut brought = ids_as_receive_takes_them(&net.store);
    brought.retain(|id| *id != first);
    let pack = pack_of(&net.store, &brought);
    with_pack(&net.sandbox, &pack, |pack| {
        net.act(&Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: vec![second.to_hex()],
            refs: ref_moves(&[(zero(), second, MAIN)]),
        });
    });
    come_to_rest(&net.sandbox);
    net.pushes(TOPIC, zero(), first);
    net.deletes(TOPIC);
    assert!(net.holds_all_from(second));
}

#[test]
fn a_long_branch_goes_a_block_at_a_time_and_what_is_named_again_on_the_way_stays() {
    const COMMITS: i64 = 120;
    let mut net = Net::founded();
    let main = net.commit(&[], 0, &[("main", b"0")]);
    net.pushes(MAIN, zero(), main);
    let mut branch = vec![main];
    for n in 1..=COMMITS {
        let parent = branch[branch.len() - 1];
        branch.push(net.commit(&[parent], n, &[("topic", &n.to_le_bytes())]));
    }
    let tip = branch[branch.len() - 1];
    net.pushes(TOPIC, zero(), tip);
    net.asks_to_delete(TOPIC);
    assert!(net.holds_all_from(tip), "the op itself lets go of nothing");
    for _ in 0..2 {
        signed_op(&net.sandbox, STRANGER, 1, &Op::CarryOn).unwrap();
    }
    let held = |net: &Net| branch.iter().take_while(|id| net.holds(**id)).count();
    let left = held(&net);
    assert!((2..branch.len()).contains(&left), "{left} commits left");
    let again = branch[left / 2];
    net.sets(OTHER, zero(), again, &[]);
    come_to_rest(&net.sandbox);
    assert_eq!(held(&net), left / 2 + 1);
    assert!(net.holds_all_from(again));
    assert_eq!(net.may_still_go(), 3 * (left / 2));
}
