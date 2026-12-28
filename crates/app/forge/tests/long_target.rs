//! What two histories cost to read where the target gained a few commits since the branch left it, and
//! where it gained more than a walk's bound: the same, but for the few rows a longer way down takes.
//! So it is with a target of any length that has no places yet and a branch that left it a commit ago.
use crate::common;

use common::*;
use forge::tool::{CommitArgs, ToolOp};
use forge::{MergeWay, ReviewDraft, Revision, Tally, Verdict};
use program::Work;

const REPO: &str = "project";
const MAIN: &str = "refs/heads/main";
const FEATURE: &str = "refs/heads/feature";
const OTHER: &str = "refs/heads/other";
const OLD: &str = "refs/heads/old/main";
const NEAR: &str = "refs/heads/near";
const FEW: usize = 30;
const MORE_THAN_A_RUN_PLACES: usize = 100;
const PAST_THE_BOUND: usize = 2_500;
const ROWS_OF_A_LONGER_WAY_DOWN: u64 = 80;

struct Moved {
    sandbox: MemorySandbox,
    store: MemoryObjects,
    main: Vec<Oid>,
    feature: Oid,
}

fn on_a_branch(store: &mut MemoryObjects, parent: Oid, at: i64, name: &str) -> Oid {
    let files: &mut [(&str, &[u8])] = &mut [("file", b"0"), (name, b"new\n")];
    files.sort();
    file_commit(store, &[parent], at, files)
}

fn moved(behind: usize) -> Moved {
    let sandbox = founded_under_ownership();
    create(&sandbox, REPO, HashKind::Sha1);
    let mut store = MemoryObjects::new(Hash::Sha1);
    let mut main = vec![file_commit(&mut store, &[], 0, &[("file", b"0")])];
    for step in 1..=behind {
        let content = step.to_string();
        let files = [("file", content.as_bytes())];
        main.push(file_commit(
            &mut store,
            &[main[step - 1]],
            step as i64,
            &files,
        ));
    }
    let after = behind as i64 + 1;
    let feature = on_a_branch(&mut store, main[0], after, "feature");
    let other = on_a_branch(&mut store, main[0], after, "other");
    let refs = [
        (main[behind], MAIN),
        (feature, FEATURE),
        (other, OTHER),
        (main[1], OLD),
    ];
    let refs = refs.map(|(id, name)| (Hash::Sha1.zero(), id, name));
    let pack = pack_of(&store, &all_ids(&store));
    push(&sandbox, OWNER, REPO, &refs, &pack).unwrap();
    come_to_rest(&sandbox);
    Moved {
        sandbox,
        store,
        main,
        feature,
    }
}

fn reference(name: &str) -> Revision {
    Revision::Ref(name.as_bytes().to_vec())
}

impl Moved {
    fn head(&self) -> Oid {
        self.main[self.main.len() - 1]
    }

    fn at(&self, branch: &str) -> String {
        refs_of(&self.sandbox, REPO)[branch].clone()
    }

    fn act(&self, op: &Op) -> Vec<u8> {
        act(&self.sandbox, OWNER, op).unwrap()
    }

    fn ask(&self, query: &Query) -> Reply {
        abi::decode(&ask(&self.sandbox, query).unwrap()).unwrap()
    }

    fn push(&self, before: Oid, id: Oid, name: &str) {
        let every_id = all_ids(&self.store);
        let brought: Vec<Oid> = (every_id.into_iter())
            .filter(|id| !holds(&self.sandbox, *id))
            .collect();
        let pack = pack_of(&self.store, &brought);
        push(&self.sandbox, OWNER, REPO, &[(before, id, name)], &pack).unwrap();
    }

    fn land(&self, branch: &str) {
        self.act(&Op::SquashMerge {
            repo: REPO.into(),
            into: MAIN.as_bytes().to_vec(),
            from: reference(branch),
            expected_into: self.at(MAIN),
            expected_from: self.at(branch),
            message: Some(format!("Land {branch}")),
            change: None,
        });
    }

    fn open_change(&self, from: &str) {
        self.act(&Op::ChangeOpen {
            repo: REPO.into(),
            from: reference(from),
            into: MAIN.as_bytes().to_vec(),
            title: "Feature".into(),
            body: String::new(),
            reviewers: vec![person(WRITER)],
        });
    }

    fn way(&self) -> MergeWay {
        let standing = self.ask(&Query::MergeStanding {
            repo: REPO.into(),
            n: 1,
        });
        match standing {
            Reply::MergeStanding(standing) => standing.read().unwrap().way,
            other => panic!("{other:?}"),
        }
    }
}

fn rows_read(moved: &Moved, question: impl FnOnce(&Moved)) -> u64 {
    moved.sandbox.forge.borrow_mut().work = Work::default();
    question(moved);
    let work = moved.sandbox.forge.borrow().work;
    work.gets + work.scanned
}

#[track_caller]
fn costs_the_same_however_far_main_moved(prepare: fn(&mut Moved), question: fn(&Moved)) {
    costs_the_same([FEW, PAST_THE_BOUND], prepare, question);
}

#[track_caller]
fn costs_the_same_however_long_main_is_without_places(question: fn(&Moved)) {
    let long = [MORE_THAN_A_RUN_PLACES, PAST_THE_BOUND];
    costs_the_same(long, a_near_branch_and_no_places_yet, question);
}

#[track_caller]
fn costs_the_same(moved_by: [usize; 2], prepare: fn(&mut Moved), question: fn(&Moved)) {
    let [few, many] = moved_by.map(|behind| {
        let mut moved = moved(behind);
        prepare(&mut moved);
        rows_read(&moved, question)
    });
    let [by_few, by_many] = moved_by;
    assert!(
        many <= few + ROWS_OF_A_LONGER_WAY_DOWN,
        "{few} rows where main moved by {by_few} commits, {many} by {by_many}"
    );
}

fn a_near_branch_and_no_places_yet(moved: &mut Moved) {
    let left = moved.main.len() - 2;
    let content = left.to_string();
    let files: &[(&str, &[u8])] = &[("file", content.as_bytes()), ("near", b"new\n")];
    let after = moved.main.len() as i64 + 1;
    let near = file_commit(&mut moved.store, &[moved.main[left]], after, files);
    moved.push(Hash::Sha1.zero(), near, NEAR);
    let mut forge = moved.sandbox.forge.borrow_mut();
    forge.state.retain(|key, _| !key.starts_with(b"spine"));
}

fn nothing(_: &mut Moved) {}

fn a_change(moved: &mut Moved) {
    moved.open_change(FEATURE);
}

#[test]
fn a_squash() {
    costs_the_same_however_far_main_moved(nothing, |moved| moved.land(FEATURE));
}

#[test]
fn a_squash_on_one_that_landed_in_the_same_block() {
    costs_the_same_however_far_main_moved(|moved| moved.land(OTHER), |moved| moved.land(FEATURE));
}

#[test]
fn a_rebase() {
    costs_the_same_however_far_main_moved(a_change, |moved| {
        moved.act(&Op::Rebase {
            repo: REPO.into(),
            n: 1,
            onto: reference(MAIN),
            expected_head: moved.feature.to_hex(),
        });
    });
}

#[test]
fn a_commit_that_merges_main_into_the_branch() {
    costs_the_same_however_far_main_moved(nothing, |moved| {
        moved.act(&Op::Tool(ToolOp::Commit(CommitArgs {
            repo: REPO.into(),
            branch: Some("feature".into()),
            from: None,
            merge: Some("main".into()),
            files: Vec::new(),
            remove: None,
            message: "Take main in".into(),
            base: None,
            snapshot: None,
        })));
    });
}

#[test]
fn a_comparison_which_counts_every_commit_it_did_not_read() {
    costs_the_same_however_far_main_moved(nothing, |moved| {
        let asked = Query::Compares {
            repo: REPO.into(),
            into: reference(MAIN),
            from: [FEATURE, OLD, OTHER].map(reference).to_vec(),
        };
        let Reply::Compares { compared, .. } = moved.ask(&asked) else {
            panic!("Compares answers Compares");
        };
        let counted: Vec<(u64, u64, Option<String>)> = (compared.into_iter())
            .map(|compared| match compared.tally {
                Tally::Counted(counted) => (counted.ahead, counted.behind, counted.base),
                Tally::Refused(why) => panic!("{why}"),
            })
            .collect();
        let behind = moved.main.len() as u64 - 1;
        let [first, second] = [0, 1].map(|at| Some(moved.main[at].to_hex()));
        let told = [
            (1, behind, first.clone()),
            (0, behind - 1, second),
            (1, behind, first),
        ];
        assert_eq!(counted, told);
    });
}

#[test]
fn a_changes_standing() {
    costs_the_same_however_far_main_moved(a_change, |moved| {
        let way = moved.way();
        assert!(matches!(way, MergeWay::SquashMerge { .. }), "{way:?}");
    });
}

#[test]
fn a_log_of_what_the_branch_alone_holds() {
    costs_the_same_however_far_main_moved(nothing, |moved| {
        let Reply::Log { page, .. } = moved.ask(&Query::Log {
            repo: REPO.into(),
            from: reference(FEATURE),
            exclude: Some(reference(MAIN)),
            page: PageRequest::first(10),
        }) else {
            panic!("a log answers Log");
        };
        let listed: Vec<String> = page.items.into_iter().map(|commit| commit.oid).collect();
        assert_eq!(listed, [moved.feature.to_hex()]);
    });
}

#[test]
fn a_folder_as_the_merge_would_leave_it() {
    costs_the_same_however_far_main_moved(nothing, |moved| {
        let Reply::Folder { page, .. } = moved.ask(&Query::Folder {
            repo: REPO.into(),
            at: moved.feature.to_hex(),
            into: Some(moved.head().to_hex()),
            path: Vec::new(),
            page: PageRequest::default(),
        }) else {
            panic!("Folder answers Folder");
        };
        assert_eq!(page.items.len(), 2);
    });
}

#[test]
fn a_prune_of_a_branch_main_holds() {
    costs_the_same_however_far_main_moved(nothing, |moved| {
        moved.act(&Op::Prune {
            repo: REPO.into(),
            prefix: b"refs/heads/old/".to_vec(),
            after: None,
            limit: 10,
        });
        assert!(!refs_of(&moved.sandbox, REPO).contains_key(OLD));
    });
}

#[test]
fn a_review_that_covers_a_merge_of_main() {
    let taken_in = |moved: &mut Moved| {
        moved.open_change(FEATURE);
        moved.act(&Op::RequireReview {
            repo: REPO.into(),
            required: true,
        });
        let approval = Op::ReviewSubmit {
            repo: REPO.into(),
            n: 1,
            review: ReviewDraft {
                commit_oid: moved.feature.to_hex(),
                base_oid: Some(moved.main[0].to_hex()),
                verdict: Verdict::Approve,
                body: "Good".into(),
                comments: vec![],
            },
        };
        act(&moved.sandbox, WRITER, &approval).unwrap();
        let after = moved.main.len() as i64 + 1;
        let files: &[(&str, &[u8])] = &[("feature", b"new\n"), ("file", b"5")];
        let parents = [moved.feature, moved.main[5]];
        let merged = file_commit(&mut moved.store, &parents, after, files);
        moved.push(moved.feature, merged, FEATURE);
    };
    costs_the_same_however_far_main_moved(taken_in, |moved| {
        let way = moved.way();
        assert!(matches!(way, MergeWay::SquashMerge { .. }), "{way:?}");
    });
}

#[test]
fn a_squash_where_no_commit_has_its_place_yet() {
    costs_the_same_however_long_main_is_without_places(|moved| moved.land(NEAR));
}

#[test]
fn a_comparison_where_no_commit_has_its_place_yet() {
    costs_the_same_however_long_main_is_without_places(|moved| {
        let asked = Query::Compare {
            repo: REPO.into(),
            from: reference(NEAR),
            into: reference(MAIN),
        };
        let Reply::Compare { comparison, .. } = moved.ask(&asked) else {
            panic!("Compare answers Compare");
        };
        let base = moved.main[moved.main.len() - 2].to_hex();
        let counted = (comparison.ahead, comparison.behind, comparison.base);
        assert_eq!(counted, (1, 1, Some(base)));
    });
}

#[test]
fn a_changes_standing_where_no_commit_has_its_place_yet() {
    costs_the_same_however_long_main_is_without_places(|moved| {
        moved.open_change(NEAR);
        let way = moved.way();
        assert!(matches!(way, MergeWay::SquashMerge { .. }), "{way:?}");
    });
}
