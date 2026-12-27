//! A collection whole, forge's node code and its blocks together: it reads what has not landed and
//! not what forge ever held, and whatever happens on the way, all that a root reaches stays held.

mod common;
use common::node::{Pass, collected, collected_while, holds, placed, sent};
use common::*;
use forge::tables::{BOUNDS, OBJECTS, SORTED, STAGED_BY, STAYING, Sorted, UNREACHED, UNSETTLED};
use forge::{ChangeState, Collecting, OpReply, Revision, Unreached, UnreachedStep};

const REPO: &str = "project";
const MAIN: &str = "refs/heads/main";
const TOPIC: &str = "refs/heads/topic";
const OTHER: &str = "refs/heads/other";

type Files<'a> = &'a [(&'a str, &'a [u8])];

struct Net {
    sandbox: MemorySandbox,
    store: MemoryObjects,
    height: u64,
}

fn zero() -> Oid {
    Hash::Sha1.zero()
}

fn moves(sandbox: &MemorySandbox, height: u64, pack: &[u8], moved: (Oid, Oid, &str)) -> bool {
    let report = with_pack(sandbox, pack, |pack| {
        let push = Op::Push {
            repo: REPO.into(),
            request: push_request(&[moved]),
            pack,
        };
        signed_op(sandbox, OWNER, height, &push)
    });
    let moved = format!("ok {}", moved.2);
    report.is_ok_and(|report| report_lines(&report).contains(&moved))
}

impl Net {
    fn founded() -> Net {
        let mut sandbox = founded();
        placed(&mut sandbox);
        create(&sandbox, REPO, HashKind::Sha1);
        Net {
            sandbox,
            store: MemoryObjects::new(Hash::Sha1),
            height: 1,
        }
    }

    fn commit(&mut self, parents: &[Oid], n: i64, files: Files<'_>) -> Oid {
        file_commit(&mut self.store, parents, n, files)
    }

    fn act(&mut self, op: &Op) -> Vec<u8> {
        self.height += 1;
        signed_op(&self.sandbox, OWNER, self.height, op).unwrap()
    }

    fn push(&mut self, old: Oid, new: Oid, name: &str) {
        self.height += 1;
        let pack = pack_of(&self.store, &self.reached_from(new));
        assert!(moves(&self.sandbox, self.height, &pack, (old, new, name)));
    }

    fn at(&self, name: &str) -> Oid {
        let refs = refs_of(&self.sandbox, REPO);
        Oid::from_hex(Hash::Sha1, refs[name].as_bytes()).unwrap()
    }

    fn delete(&mut self, name: &str) {
        let expected = self.at(name).to_hex();
        self.act(&Op::DeleteBranch {
            repo: REPO.into(),
            branch: name.as_bytes().to_vec(),
            expected,
        });
    }

    fn a_root_goes(&mut self) {
        let main = self.at(MAIN);
        self.height += 1;
        assert!(moves(
            &self.sandbox,
            self.height,
            &[],
            (zero(), main, OTHER)
        ));
        self.delete(OTHER);
    }

    fn collect(&mut self) -> Pass {
        self.collect_while(|_, _, _| Ok(()))
    }

    fn collect_while(
        &mut self,
        meanwhile: impl FnMut(&MemorySandbox, u64, &UnreachedStep) -> Result<(), program::Error>
        + 'static,
    ) -> Pass {
        let pass = collected_while(&mut self.sandbox, self.height + 1, meanwhile);
        self.height = pass.height;
        pass
    }

    fn holds_all(&self, ids: &[Oid]) -> bool {
        ids.iter().all(|id| holds(&self.sandbox, *id))
    }

    fn holds_none(&self, ids: &[Oid]) -> bool {
        ids.iter().all(|id| !holds(&self.sandbox, *id))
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

    fn a_page_holds(&self, objects: u64) {
        let small = Bounds {
            push_walk: objects,
            ..bounds()
        };
        BOUNDS.put(&self.sandbox.exec(self.height), &small);
    }

    fn unsettled(&self) -> usize {
        let ctx = self.sandbox.reads(self.height);
        UNSETTLED.all(&ctx).unwrap().len()
    }
}

#[test]
fn a_collection_reads_what_has_not_landed_however_much_forge_holds() {
    let read_with = |landed: i64| {
        let mut net = Net::founded();
        let mut main = Vec::new();
        for n in 1..=landed {
            main = vec![net.commit(&main, n, &[("main", &n.to_le_bytes())])];
        }
        net.push(zero(), main[0], MAIN);
        net.a_root_goes();
        net.collect();
        let late = net.commit(&main, 1_000, &[("late", b"late")]);
        net.push(zero(), late, TOPIC);
        net.delete(TOPIC);
        let pass = net.collect();
        let of_main = net.reached_from(main[0]);
        assert!(net.holds_all(&of_main) && !holds(&net.sandbox, late));
        assert_eq!(net.unsettled(), 0);
        (pass.asked.len(), pass.scanned)
    };
    let (asked, scanned) = read_with(3);
    assert_eq!(asked, 3, "the commit, its tree and its file");
    assert_eq!((asked, scanned), read_with(40));
}

#[test]
fn a_node_with_nothing_to_collect_sends_nothing() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    net.push(zero(), main, MAIN);
    assert!(net.collect().steps.is_empty());
    net.a_root_goes();
    assert!(!net.collect().steps.is_empty());
    assert!(net.collect().steps.is_empty());
}

struct Unmerged {
    net: Net,
    upper: Oid,
    lower: Oid,
    later: Oid,
    pack_of_later: Vec<u8>,
}

fn unmerged() -> Unmerged {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    net.push(zero(), main, MAIN);
    let lower = net.commit(&[main], 2, &[("lower", b"lower")]);
    let upper = net.commit(&[lower], 3, &[("upper", b"upper"), ("lower", b"lower")]);
    net.push(zero(), upper, TOPIC);
    net.delete(TOPIC);
    let before = all_ids(&net.store);
    let later = net.commit(&[main], 4, &[("again", b"lower")]);
    let mut brought = all_ids(&net.store);
    brought.retain(|id| !before.contains(id));
    let pack_of_later = pack_of(&net.store, &brought);
    net.a_page_holds(1);
    Unmerged {
        net,
        upper,
        lower,
        later,
        pack_of_later,
    }
}

type Comeback = fn(&Unmerged) -> (Oid, Vec<u8>);

const COMEBACKS: [Comeback; 3] = [
    |made| (made.upper, Vec::new()),
    |made| (made.lower, Vec::new()),
    |made| (made.later, made.pack_of_later.clone()),
];

#[test]
fn whatever_comes_back_at_any_step_of_a_collection_keeps_all_it_reaches() {
    let steps = unmerged().net.collect().steps.len();
    assert!(steps > 6, "{steps} steps");
    let mut came_back = 0;
    for moment in 0..steps {
        for of in COMEBACKS {
            let mut made = unmerged();
            let (target, pack) = of(&made);
            let mut passed = 0;
            made.net.collect_while(move |sandbox, height, _| {
                if passed == moment {
                    moves(sandbox, height, &pack, (zero(), target, TOPIC));
                }
                passed += 1;
                Ok(())
            });
            let is_back = refs_of(&made.net.sandbox, REPO).contains_key(TOPIC);
            if is_back {
                came_back += 1;
                let reached = made.net.reached_from(target);
                assert!(made.net.holds_all(&reached), "at step {moment}");
                made.net.delete(TOPIC);
                made.net.collect();
            }
            let main = made.net.reached_from(made.net.at(MAIN));
            assert!(made.net.holds_all(&main));
            let gone = [made.upper, made.lower, made.later];
            assert!(made.net.holds_none(&gone), "at step {moment}");
        }
    }
    assert!(came_back > steps, "{came_back} came back");
}

#[test]
fn a_node_cut_off_at_any_step_ends_what_it_began() {
    let steps = unmerged().net.collect().steps.len();
    for moment in 0..steps {
        let mut made = unmerged();
        let mut passed = 0;
        let pass = made.net.collect_while(move |_, _, _| {
            passed += 1;
            match passed == moment + 1 {
                true => Err(program::wrong_state("the node was cut off")),
                false => Ok(()),
            }
        });
        assert_eq!(pass.refused.len(), 1);
        let main = made.net.reached_from(made.net.at(MAIN));
        assert!(made.net.holds_all(&main));
        assert_eq!(OBJECTS.all(&made.net.sandbox.reads(1)).unwrap().len(), 3);
        assert_eq!(made.net.unsettled(), 0);
    }
}

#[test]
fn a_node_the_vote_did_not_choose_asks_once_and_waits_for_a_change() {
    let mut made = unmerged();
    let not_chosen = || program::unauthorized("the validators' vote placed forge elsewhere");
    let pass = (made.net).collect_while(move |_, _, _| Err(not_chosen()));
    assert!(pass.steps.is_empty() && pass.refused.is_empty());
    assert!(holds(&made.net.sandbox, made.upper));
    made.net.collect();
    assert!(!holds(&made.net.sandbox, made.upper));
}

#[test]
fn each_object_goes_before_all_it_names() {
    let mut made = unmerged();
    let steps = made.net.collect().steps;
    let let_go: Vec<Vec<u8>> = (steps.into_iter())
        .filter_map(|step| match step {
            UnreachedStep::Let { oids, .. } => Some(oids),
            _ => None,
        })
        .flatten()
        .collect();
    let at = |id: &Oid| let_go.iter().position(|gone| gone == id.as_bytes());
    for id in made.net.reached_from(made.upper) {
        for named in names(&made.net.store, &id) {
            let both = at(&id).zip(at(&named));
            assert!(both.is_none_or(|(object, named)| object < named));
        }
    }
    assert!(at(&made.upper).is_some());
}

#[test]
fn a_head_moved_back_leaves_what_it_dropped_to_the_next_collection() {
    let mut net = Net::founded();
    let first = net.commit(&[], 1, &[("main", b"1")]);
    let second = net.commit(&[first], 2, &[("main", b"2")]);
    net.push(zero(), second, MAIN);
    net.a_root_goes();
    net.collect();
    assert_eq!(net.unsettled(), 0);
    net.act(&Op::Configure {
        repo: REPO.into(),
        settings: Settings {
            head: MAIN.as_bytes().to_vec(),
            allow_force: true,
            allow_delete: true,
        },
    });
    net.push(second, first, MAIN);
    net.a_root_goes();
    net.collect();
    assert!(net.holds_all(&net.reached_from(first)));
    assert!(!holds(&net.sandbox, second));

    let third = net.commit(&[first], 3, &[("main", b"3")]);
    net.push(first, third, MAIN);
    net.a_root_goes();
    let forward = net.collect();
    let is_whole = |step: &UnreachedStep| matches!(step, UnreachedStep::Unsettle { .. });
    assert!(!forward.steps.iter().any(is_whole), "it only went forward");
    assert_eq!(forward.asked.len(), 3);
}

#[test]
fn a_repository_that_opens_on_another_branch_lets_go_of_its_old_head_once_deleted() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let topic = net.commit(&[main], 2, &[("topic", b"2")]);
    net.push(zero(), topic, MAIN);
    net.push(zero(), main, TOPIC);
    net.a_root_goes();
    net.collect();
    net.act(&Op::SettingsEdit {
        repo: REPO.into(),
        head: Some(TOPIC.as_bytes().to_vec()),
        allow_force: None,
        allow_delete: None,
    });
    net.delete(MAIN);
    net.collect();
    assert!(net.holds_all(&net.reached_from(main)));
    assert!(!holds(&net.sandbox, topic));
}

#[test]
fn what_a_change_landed_as_stays_after_the_branch_it_landed_on_is_deleted() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let topic = net.commit(&[main], 2, &[("main", b"1"), ("topic", b"2")]);
    net.push(zero(), main, MAIN);
    net.push(zero(), main, OTHER);
    net.push(zero(), topic, TOPIC);
    let opened = net.act(&Op::ChangeOpen {
        repo: REPO.into(),
        from: Revision::Ref(TOPIC.as_bytes().to_vec()),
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
        from: Revision::Ref(TOPIC.as_bytes().to_vec()),
        expected_into: main.to_hex(),
        expected_from: topic.to_hex(),
        message: None,
        change: Some(n),
    });
    let landed = net.at(OTHER);
    net.delete(OTHER);
    for _ in 0..2 {
        net.collect();
        assert!(holds(&net.sandbox, landed) && !holds(&net.sandbox, topic));
        net.a_root_goes();
    }
    let ctx = net.sandbox.reads(net.height);
    let change = forge::tables::CHANGES.get(&ctx, &(REPO.to_owned(), n));
    assert_eq!(change.unwrap().unwrap().state, ChangeState::Merged);
    assert!(STAYING.all(&ctx).unwrap().is_empty(), "it is settled");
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
        let receive = Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: vec![second.to_hex()],
            refs: ref_moves(&[(zero(), second, MAIN)]),
        };
        act(&net.sandbox, OWNER, &receive).unwrap()
    });
    net.a_root_goes();
    net.collect();
    assert_eq!(STAYING.all(&net.sandbox.reads(1)).unwrap().len(), 1);
    net.push(zero(), first, TOPIC);
    net.delete(TOPIC);
    net.collect();
    assert!(net.holds_all(&net.reached_from(second)));
}

#[test]
fn a_stage_keeps_what_it_brought_until_a_ref_reaches_it() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    net.push(zero(), main, MAIN);
    let topic = net.commit(&[main], 2, &[("topic", b"2")]);
    let pack = pack_of(&net.store, &ids_as_receive_takes_them(&net.store));
    with_pack(&net.sandbox, &pack, |pack| {
        let receive = Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: Vec::new(),
            refs: Vec::new(),
        };
        act(&net.sandbox, OWNER, &receive).unwrap()
    });
    net.a_root_goes();
    net.collect();
    let staged = |net: &Net| {
        let rows = STAGED_BY.all(&net.sandbox.reads(1)).unwrap();
        rows.into_iter().map(|(oid, _, _)| oid).collect::<Vec<_>>()
    };
    let mut waiting = net.reached_from(topic);
    waiting.retain(|id| !net.reached_from(main).contains(id));
    let waiting: Vec<_> = waiting.iter().map(|id| id.as_bytes().to_vec()).collect();
    assert_eq!(staged(&net), waiting, "what main reaches has landed");
    assert!(net.holds_all(&net.reached_from(topic)));
    net.push(zero(), topic, TOPIC);
    net.a_root_goes();
    net.collect();
    assert!(staged(&net).is_empty());
    assert!(net.holds_all(&net.reached_from(topic)));
}

// As a forge that kept no word of what stays leaves its rows to this one.
fn kept_nothing(net: &Net, unlisted: Option<Oid>) {
    let ctx = net.sandbox.exec(net.height);
    for (key, _) in UNSETTLED.all(&ctx).unwrap() {
        UNSETTLED.remove(&ctx, &key);
    }
    for key in STAYING.all(&ctx).unwrap() {
        STAYING.remove(&ctx, &key);
    }
    if let Some(unlisted) = unlisted {
        OBJECTS.remove(&ctx, &unlisted.as_bytes().to_vec());
    }
    let in_doubt = Sorted {
        doubted: net.height,
        walked: None,
    };
    SORTED.put(&ctx, &in_doubt);
}

#[test]
fn a_forge_that_kept_no_word_of_what_stays_tells_it_first_and_then_lets_go() {
    let mut made = unmerged();
    let net = &mut made.net;
    let main = net.at(MAIN);
    let open = net.commit(&[main], 5, &[("open", b"open")]);
    net.push(zero(), open, TOPIC);
    kept_nothing(net, None);
    let was_open = Unreached {
        gone: 1,
        open: Some(Collecting { at: 1, gone: 1 }),
        ..Unreached::default()
    };
    UNREACHED.put(&net.sandbox.exec(net.height), &was_open);
    let steps = net.collect().steps;
    let first_let = steps
        .iter()
        .position(|step| matches!(step, UnreachedStep::Let { .. }));
    let is_close = |step: &&UnreachedStep| matches!(step, UnreachedStep::Close { .. });
    let closed_before = steps[..first_let.unwrap()].iter().filter(is_close).count();
    assert_eq!(
        closed_before, 3,
        "one left open, one that took back, one that told"
    );
    let reached = [net.reached_from(open), net.reached_from(main)].concat();
    assert!(net.holds_all(&reached));
    assert!(net.holds_none(&[made.upper, made.lower]));
    assert_eq!(net.unsettled(), 3, "the open commit, its tree and its file");
}

fn landed_in_doubt() -> Net {
    let mut net = Net::founded();
    let first = net.commit(&[], 1, &[("main", b"1")]);
    net.push(zero(), first, MAIN);
    kept_nothing(&net, None);
    let files: Files = &[("a", b"a"), ("b", b"b"), ("c", b"c"), ("d", b"d")];
    let second = net.commit(&[first], 2, files);
    net.push(first, second, MAIN);
    net.a_root_goes();
    net.a_page_holds(1);
    net
}

fn another_node_closes(sandbox: &MemorySandbox, height: u64) {
    let state = UNREACHED.get(&sandbox.reads(height)).unwrap();
    if let Some(open) = state.and_then(|state| state.open) {
        let (base, read) = (open.at, open.at);
        sent(sandbox, height, UnreachedStep::Close { base, read }).unwrap();
    }
}

#[test]
fn another_nodes_close_between_two_pages_leaves_all_that_landed() {
    let steps = landed_in_doubt().collect().steps.len();
    assert!(steps > 6, "{steps} steps");
    for moment in 0..steps {
        let mut net = landed_in_doubt();
        let mut passed = 0;
        net.collect_while(move |sandbox, height, _| {
            if passed == moment {
                another_node_closes(sandbox, height);
            }
            passed += 1;
            Ok(())
        });
        net.a_page_holds(bounds().push_walk);
        net.a_root_goes();
        net.collect();
        let landed = net.reached_from(net.at(MAIN));
        assert!(net.holds_all(&landed), "at step {moment}");
    }
}

#[test]
fn an_object_held_and_never_listed_hides_nothing_beneath_it() {
    let mut net = Net::founded();
    let main = net.commit(&[], 1, &[("main", b"1")]);
    let lower = net.commit(&[main], 2, &[("lower", b"lower")]);
    let upper = net.commit(&[lower], 3, &[("upper", b"upper")]);
    net.push(zero(), main, MAIN);
    net.push(zero(), upper, TOPIC);
    kept_nothing(&net, Some(lower));
    net.a_root_goes();
    net.collect();
    assert!(net.holds_all(&net.reached_from(upper)));
    net.delete(TOPIC);
    net.collect();
    assert!(net.holds_none(&[lower, upper]) && holds(&net.sandbox, main));
}

#[test]
fn collections_in_one_block_end_too() {
    let mut made = unmerged();
    collected(&mut made.net.sandbox, made.net.height);
    assert!(made.net.holds_none(&[made.upper, made.lower]));
}
