//! What an act on a repository costs forge, counted in host work: it follows what the act brings,
//! moves or lists, never how much the repository holds. Each act runs on a small repository and on
//! ones grown one way at a time, and the counts are the same. An act's cost holds the run that gives
//! the commits it brought their places. A tree a push brings names all that stands in its folder, and
//! forge asks after each name: that is the one cost that follows a folder's width, and it has a test of
//! its own. Where a branch left main is looked up by jumps, a row or two more where main is twice as long:
//! a few rows are left to that, and to nothing else. The bytes of blobs are left out: the times and ids
//! in a commit make it a byte or two longer.
use crate::common;

use common::line::{report, require_merge, run, staged};
use common::story::*;
use common::*;
use forge::tool::{
    ChangeArgs, CommitArgs, FileArg, FindArgs, GrepArgs, LogArgs, ReadArgs, ToolOp, ToolQuery,
    TreeArgs,
};
use forge::{ChangeFilter, ChangeState, CheckState, OpReply, ReviewDraft, Verdict};
use program::Work;

const MAIN: &str = "refs/heads/main";
const TOPIC: &str = "refs/heads/topic";
const FILES_IN_A_FOLDER: usize = 8;
const A_SECOND: u64 = 1_000;
const ROWS_OF_A_LONGER_WAY_DOWN: u64 = 8;

#[derive(Clone, Copy)]
struct Size {
    history: i64,
    branches: usize,
    open: usize,
    landed: usize,
    folders: usize,
    width: usize,
}

const SMALL: Size = Size {
    history: 8,
    branches: 4,
    open: 4,
    landed: 4,
    folders: 4,
    width: 4,
};

const GROWN: [(&str, Size); 5] = [
    (
        "history",
        Size {
            history: 64,
            ..SMALL
        },
    ),
    (
        "branches",
        Size {
            branches: 48,
            ..SMALL
        },
    ),
    ("open changes", Size { open: 48, ..SMALL }),
    (
        "landed changes",
        Size {
            landed: 48,
            ..SMALL
        },
    ),
    (
        "other folders",
        Size {
            folders: 48,
            ..SMALL
        },
    ),
];

struct Repository {
    rig: Rig,
    tip: Oid,
    entries: Vec<TreeEntry>,
}

struct Topic {
    branch: String,
    base: Oid,
    head: Oid,
    change: u64,
}

fn folder(store: &mut MemoryObjects, n: usize) -> TreeEntry {
    let files: Vec<(String, Oid)> = (0..FILES_IN_A_FOLDER)
        .map(|file| {
            let id = blob(store, format!("folder {n}, file {file}\n").as_bytes());
            (format!("f{file}"), id)
        })
        .collect();
    let listed: Vec<(&str, Oid)> = files
        .iter()
        .map(|(name, id)| (name.as_str(), *id))
        .collect();
    TreeEntry {
        mode: Mode::Directory,
        name: format!("d{n:03}").into_bytes(),
        id: tree(store, &listed),
    }
}

impl Repository {
    fn of(size: Size) -> Repository {
        let mut store = MemoryObjects::new(Hash::Sha1);
        let others: Vec<TreeEntry> = (0..size.folders).map(|n| folder(&mut store, n)).collect();
        let others = Tree { entries: others }.serialize();
        let others = TreeEntry {
            mode: Mode::Directory,
            name: b"others".to_vec(),
            id: store.put(Kind::Tree, &others).unwrap(),
        };
        let on_its_way = (0..size.width).map(|n| folder(&mut store, n));
        let mut entries: Vec<TreeEntry> = on_its_way.collect();
        entries.push(others);
        let whole = Tree {
            entries: entries.clone(),
        };
        let whole = store.put(Kind::Tree, &whole.serialize()).unwrap();
        let root = commit(&mut store, whole, &[], 0, "root");
        let tip = (1..size.history).fold(root, |parent, time| {
            commit(&mut store, whole, &[parent], time, "step")
        });
        let as_founded = MemorySandbox::as_founded_networks_are(MockHost::roles());
        let mut repository = Repository {
            rig: Rig::start_on(as_founded, bounds(), HashKind::Sha1),
            tip,
            entries,
        };
        let zero = Hash::Sha1.zero();
        repository.push(&[(zero, tip, MAIN)], &store);
        let names: Vec<String> = (0..size.branches)
            .map(|n| format!("refs/heads/kept{n}"))
            .collect();
        let kept: Vec<(Oid, Oid, &str)> = names
            .iter()
            .map(|name| (zero, root, name.as_str()))
            .collect();
        repository.push(&kept, &MemoryObjects::new(Hash::Sha1));
        for n in 0..size.landed {
            let topic = repository.opened(&format!("landed{n}"));
            repository.squash(&topic);
        }
        for n in 0..size.open {
            repository.opened(&format!("open{n}"));
        }
        repository
    }

    fn commit_on(&mut self, parent: Oid, name: &str) -> (MemoryObjects, Oid) {
        let mut brought = MemoryObjects::new(Hash::Sha1);
        let added = TreeEntry {
            mode: Mode::Regular,
            name: format!("f-{name}").into_bytes(),
            id: blob(&mut brought, name.as_bytes()),
        };
        let mut entries = self.entries.clone();
        entries.push(added);
        entries.sort_by(|one, other| one.name.cmp(&other.name));
        let tree = brought
            .put(Kind::Tree, &Tree { entries }.serialize())
            .unwrap();
        self.rig.time += A_SECOND;
        let time = (self.rig.time / A_SECOND) as i64;
        let made = commit(&mut brought, tree, &[parent], time, name);
        (brought, made)
    }

    fn run(&mut self, op: &Op) -> Vec<u8> {
        self.rig.time += A_SECOND;
        let output = run(&mut self.rig, op);
        come_to_rest(&self.rig.sandbox);
        output
    }

    fn push(&mut self, moves: &[(Oid, Oid, &str)], brought: &MemoryObjects) {
        let ids = all_ids(brought);
        let pack = (!ids.is_empty())
            .then(|| held_blob(&self.rig.sandbox, forge::PACK_KIND, &pack_of(brought, &ids)));
        let op = Op::Push {
            repo: REPO.into(),
            request: push_request(moves),
            pack,
        };
        let said = report_lines(&self.run(&op));
        assert!(said.iter().all(|line| !line.starts_with("ng ")), "{said:?}");
        if let Some(pack) = pack {
            forget(&self.rig.sandbox, pack);
        }
    }

    fn opened(&mut self, branch: &str) -> Topic {
        let base = self.tip;
        let (brought, head) = self.commit_on(base, branch);
        let name = format!("refs/heads/{branch}");
        self.push(&[(Hash::Sha1.zero(), head, &name)], &brought);
        let output = self.run(&open(branch));
        let OpReply::Change { n: change, .. } = abi::decode(&output).unwrap() else {
            panic!("ChangeOpen answers Change")
        };
        Topic {
            branch: branch.into(),
            base,
            head,
            change,
        }
    }

    fn grows(&mut self, topic: &mut Topic, commits: usize) {
        let name = format!("refs/heads/{}", topic.branch);
        for n in 0..commits {
            let (brought, head) = self.commit_on(topic.head, &format!("{}-{n}", topic.branch));
            self.push(&[(topic.head, head, &name)], &brought);
            topic.head = head;
        }
    }

    fn squash(&mut self, topic: &Topic) {
        let op = Op::SquashMerge {
            repo: REPO.into(),
            into: MAIN.into(),
            from: reference(&topic.branch),
            expected_into: self.tip.to_hex(),
            expected_from: topic.head.to_hex(),
            message: None,
            change: Some(topic.change),
        };
        let OpReply::Merged { oid, .. } = abi::decode(&self.run(&op)).unwrap() else {
            panic!("SquashMerge answers Merged")
        };
        self.tip = Oid::from_hex(Hash::Sha1, oid.as_bytes()).unwrap();
    }

    fn move_main(&mut self) {
        let old = self.tip;
        let (brought, new) = self.commit_on(old, "main");
        self.push(&[(old, new, MAIN)], &brought);
        self.tip = new;
    }

    fn worked(&mut self, act: impl FnOnce(&mut Repository)) -> Work {
        self.rig.sandbox.forge.borrow_mut().work = Work::default();
        act(self);
        Work {
            blob_piece_bytes: 0,
            ..self.rig.sandbox.forge.borrow().work
        }
    }
}

fn open(branch: &str) -> Op {
    Op::ChangeOpen {
        repo: REPO.into(),
        from: reference(branch),
        into: MAIN.into(),
        title: branch.into(),
        body: String::new(),
        reviewers: vec![Principal::Account(2)],
    }
}

fn ask_of(topic: &Topic) -> Op {
    common::line::merge_ask(topic.change, &topic.head.to_hex())
}

type Question = fn(&Topic) -> Query;

const OF_ONE_HISTORY: [(&str, Question); 16] = [
    ("forge_log", |_| {
        Query::Tool(ToolQuery::Log(LogArgs {
            repo: REPO.into(),
            rev: None,
            limit: Some(1),
            cursor: None,
        }))
    }),
    ("forge_read of a file", |_| {
        Query::Tool(ToolQuery::Read(ReadArgs {
            repo: REPO.into(),
            id: None,
            rev: None,
            path: Some("d001/f1".into()),
            offset: None,
            length: None,
            lines: None,
            symbol: None,
            symbols: None,
            heading: None,
            whole: None,
        }))
    }),
    ("forge_grep of a folder", |_| {
        Query::Tool(ToolQuery::Grep(GrepArgs {
            repo: REPO.into(),
            rev: None,
            pattern: Some("file 1".into()),
            patterns: None,
            ignore_case: None,
            prefix: Some("d001/".into()),
            glob: None,
            exclude: None,
            mode: None,
            limit: None,
            cursor: None,
        }))
    }),
    ("forge_find in a folder", |_| {
        Query::Tool(ToolQuery::Find(FindArgs {
            repo: REPO.into(),
            rev: None,
            prefix: Some("d001/".into()),
            limit: None,
            cursor: None,
        }))
    }),
    ("forge_tree of a folder", |_| {
        Query::Tool(ToolQuery::Tree(TreeArgs {
            repo: REPO.into(),
            rev: None,
            path: Some("d001".into()),
            cursor: None,
        }))
    }),
    ("forge_change", |topic| {
        Query::Tool(ToolQuery::Change(ChangeArgs {
            repo: REPO.into(),
            number: topic.change,
            cursor: None,
            limit: None,
            whole: None,
        }))
    }),
    ("the newest open change", |_| {
        listed(Some(ChangeState::Open))
    }),
    ("the newest merged change", |_| {
        listed(Some(ChangeState::Merged))
    }),
    ("the newest change", |_| listed(None)),
    ("a change's diff", |topic| Query::Diff {
        repo: REPO.into(),
        base: Some(topic.base.to_hex()),
        head: topic.head.to_hex(),
        path: None,
        page: PageRequest::first(8),
    }),
    ("a change's files", |topic| Query::DiffStat {
        repo: REPO.into(),
        base: Some(topic.base.to_hex()),
        head: topic.head.to_hex(),
        page: PageRequest::first(8),
    }),
    ("main's merge line", |_| Query::MergeLine {
        repo: REPO.into(),
        into: MAIN.into(),
        page: PageRequest::first(8),
    }),
    ("a commit's statuses", |topic| Query::Statuses {
        repo: REPO.into(),
        commit: topic.head.to_hex(),
        page: PageRequest::first(8),
    }),
    ("the first ref", |_| Query::Refs {
        repo: REPO.into(),
        page: PageRequest::first(1),
    }),
    ("the refs under a name", |_| Query::RefsUnder {
        repo: REPO.into(),
        prefix: TOPIC.into(),
        page: PageRequest::first(1),
    }),
    ("a repository's card", |_| Query::RepoCard {
        repo: REPO.into(),
    }),
];

const OF_TWO_HISTORIES: [(&str, Question); 2] = [
    ("a comparison with main", |_| Query::Compare {
        repo: REPO.into(),
        from: reference("topic"),
        into: reference("main"),
    }),
    ("whether a change can merge", |topic| Query::MergeStanding {
        repo: REPO.into(),
        n: topic.change,
    }),
];

fn listed(state: Option<ChangeState>) -> Query {
    Query::Changes {
        repo: REPO.into(),
        filter: ChangeFilter {
            state,
            ..ChangeFilter::default()
        },
        page: PageRequest::first(1),
    }
}

fn asked(size: Size, questions: &[(&str, Question)]) -> Vec<Work> {
    let mut repository = Repository::of(size);
    let topic = repository.opened("topic");
    questions
        .iter()
        .map(|(name, question)| {
            let query = question(&topic);
            repository.worked(|it| {
                let answer = it.rig.query(&query);
                assert!(answer.is_ok(), "{name}: {answer:?}");
            })
        })
        .collect()
}

#[track_caller]
fn costs_as_much(small: Work, grown: Work, rows_more: u64, grows: &str) {
    let but_for_rows = Work {
        gets: small.gets,
        ..grown
    };
    assert_eq!(small, but_for_rows, "{grows}");
    let (few, many) = (small.gets, grown.gets);
    assert!(many <= few + rows_more, "{grows}: {many} rows, not {few}");
}

#[track_caller]
fn costs_at_every_size(rows_more: u64, act: fn(&mut Repository) -> Work) {
    let small = act(&mut Repository::of(SMALL));
    for (what, size) in GROWN {
        let grown = act(&mut Repository::of(size));
        let grows = format!("it grows with the repository's {what}");
        costs_as_much(small, grown, rows_more, &grows);
    }
}

#[track_caller]
fn costs_the_same_at_every_size(act: fn(&mut Repository) -> Work) {
    costs_at_every_size(0, act);
}

#[track_caller]
fn answers_at_every_size(rows_more: u64, questions: &[(&str, Question)]) {
    let small = asked(SMALL, questions);
    for (what, size) in GROWN {
        let grown = asked(size, questions);
        for (((name, _), small), grown) in questions.iter().zip(&small).zip(grown) {
            let grows = format!("{name} grows with the repository's {what}");
            costs_as_much(*small, grown, rows_more, &grows);
        }
    }
}

#[test]
fn a_question_costs_what_it_lists_however_much_the_repository_holds() {
    answers_at_every_size(0, &OF_ONE_HISTORY);
}

#[test]
fn a_question_of_two_histories_costs_a_longer_way_down_and_no_more() {
    answers_at_every_size(ROWS_OF_A_LONGER_WAY_DOWN, &OF_TWO_HISTORIES);
}

#[test]
fn pushing_a_new_branch_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let (brought, head) = repository.commit_on(repository.tip, "topic");
        repository.worked(|it| it.push(&[(Hash::Sha1.zero(), head, TOPIC)], &brought))
    });
}

#[test]
fn pushing_a_branch_stacked_on_another_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let topic = repository.opened("lower");
        let (brought, head) = repository.commit_on(topic.head, "upper");
        repository.worked(|it| it.push(&[(Hash::Sha1.zero(), head, TOPIC)], &brought))
    });
}

#[test]
fn pushing_one_more_commit_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let topic = repository.opened("topic");
        let (brought, head) = repository.commit_on(topic.head, "more");
        repository.worked(|it| it.push(&[(topic.head, head, TOPIC)], &brought))
    });
}

#[test]
fn pushing_to_main_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| repository.worked(Repository::move_main));
}

#[test]
fn deleting_a_branch_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let (brought, head) = repository.commit_on(repository.tip, "topic");
        repository.push(&[(Hash::Sha1.zero(), head, TOPIC)], &brought);
        let op = Op::DeleteBranch {
            repo: REPO.into(),
            branch: TOPIC.into(),
            expected: head.to_hex(),
        };
        repository.worked(|it| drop(it.run(&op)))
    });
}

#[test]
fn a_forge_commit_of_one_file_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let file = FileArg {
            path: "d001/f1".into(),
            content: Some("written by the tool\n".into()),
            source: None,
            executable: None,
            edits: None,
            copy: None,
            blob: None,
        };
        let op = Op::Tool(ToolOp::Commit(CommitArgs {
            repo: REPO.into(),
            branch: Some("main".into()),
            from: None,
            merge: None,
            files: vec![file],
            remove: None,
            message: "Work".into(),
            base: None,
            snapshot: None,
        }));
        repository.worked(|it| drop(it.run(&op)))
    });
}

#[test]
fn opening_a_change_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let (brought, head) = repository.commit_on(repository.tip, "topic");
        repository.push(&[(Hash::Sha1.zero(), head, TOPIC)], &brought);
        repository.worked(|it| drop(it.run(&open("topic"))))
    });
}

#[test]
fn approving_a_change_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let topic = repository.opened("topic");
        let op = Op::ReviewSubmit {
            repo: REPO.into(),
            n: topic.change,
            review: ReviewDraft {
                commit_oid: topic.head.to_hex(),
                base_oid: Some(topic.base.to_hex()),
                verdict: Verdict::Approve,
                body: "Read whole".into(),
                comments: Vec::new(),
            },
        };
        repository.rig.actor = b"reviewer".to_vec();
        repository.worked(|it| drop(it.run(&op)))
    });
}

#[test]
fn closing_a_change_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let topic = repository.opened("topic");
        let op = Op::ChangeClose {
            repo: REPO.into(),
            n: topic.change,
        };
        repository.worked(|it| drop(it.run(&op)))
    });
}

#[test]
fn a_status_on_a_change_costs_what_it_brings() {
    costs_the_same_at_every_size(|repository| {
        let head = repository.opened("topic").head.to_hex();
        repository.worked(|it| report(&mut it.rig, &head, CheckState::Passed))
    });
}

#[test]
fn a_squash_merge_costs_what_it_brings() {
    costs_at_every_size(ROWS_OF_A_LONGER_WAY_DOWN, |repository| {
        let topic = repository.opened("topic");
        repository.move_main();
        repository.worked(|it| it.squash(&topic))
    });
}

#[test]
fn a_way_through_the_merge_line_costs_what_it_brings() {
    costs_at_every_size(ROWS_OF_A_LONGER_WAY_DOWN, |repository| {
        let topic = repository.opened("topic");
        repository.move_main();
        require_merge(&mut repository.rig);
        repository.worked(|it| {
            it.run(&ask_of(&topic));
            let squash = staged(&it.rig).commit;
            report(&mut it.rig, &squash, CheckState::Passed);
            come_to_rest(&it.rig.sandbox);
        })
    });
}

#[test]
fn an_ask_behind_another_change_reads_its_branch_as_often_as_one_alone() {
    let rows = |commits: usize, stands_behind_another: bool| {
        let mut repository = Repository::of(SMALL);
        let front = repository.opened("front");
        let mut topic = repository.opened("topic");
        repository.grows(&mut topic, commits);
        repository.move_main();
        require_merge(&mut repository.rig);
        repository.run(&Op::SetMergeDepth {
            repo: REPO.into(),
            depth: 2,
        });
        if stands_behind_another {
            repository.run(&ask_of(&front));
        }
        let asked = repository.worked(|it| {
            it.run(&ask_of(&topic));
        });
        asked.gets
    };
    let of_a_longer_branch = |behind: bool| rows(48, behind) - rows(8, behind);
    let [alone, behind] = [false, true].map(of_a_longer_branch);
    assert!(
        behind <= alone + ROWS_OF_A_LONGER_WAY_DOWN,
        "a longer branch reads {behind} rows more behind another change, and {alone} alone"
    );
}

#[test]
fn a_push_reads_one_row_for_each_name_in_a_folder_it_writes() {
    let more = 44;
    let wide = Size {
        width: SMALL.width + more,
        ..SMALL
    };
    let pushed = |size| {
        let mut repository = Repository::of(size);
        repository.worked(Repository::move_main)
    };
    let (small, wide) = (pushed(SMALL), pushed(wide));
    let of_the_names = Work {
        gets: small.gets + more as u64,
        ..small
    };
    assert_eq!(wide, of_the_names);
}
