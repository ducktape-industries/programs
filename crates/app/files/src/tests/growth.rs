//! What a commit or a question costs files, counted in host work: it follows what it changes or
//! lists, never how many commits were made before it nor how many files stand in other folders.
//! What a folder's own width costs is `wide`'s. The bytes of blobs are left out: the folder above
//! names every folder in it.
use super::*;
use ::program::Work;

const FILES_IN_A_FOLDER: usize = 8;

#[derive(Clone, Copy)]
struct Size {
    commits: usize,
    folders: usize,
}

const SMALL: Size = Size {
    commits: 8,
    folders: 4,
};

const GROWN: [(&str, Size); 2] = [
    (
        "earlier commits",
        Size {
            commits: 64,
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

fn of(size: Size) -> MockHost {
    let host = host();
    let changes = (0..size.folders)
        .flat_map(|folder| (0..FILES_IN_A_FOLDER).map(move |file| (folder, file)))
        .map(|(folder, file)| {
            let path = format!("/shared/d{folder:03}/f{file}.txt");
            put(&host, &path, &format!("folder {folder}, file {file}\n"))
        })
        .collect();
    commit(&host, ada(), None, changes).unwrap();
    for n in 0..size.commits {
        let change = put(&host, "/shared/d000/often.txt", &n.to_string());
        commit(&host, ada(), head(&host), vec![change]).unwrap();
    }
    host
}

fn worked(host: &MockHost, act: impl FnOnce()) -> Work {
    host.borrow_mut().work = Work::default();
    act();
    Work {
        blob_piece_bytes: 0,
        ..host.borrow().work
    }
}

type Made = fn(&MockHost) -> Change;

const COMMITS: [(&str, Made); 7] = [
    ("a new file", |host| {
        put(host, "/shared/d001/new.txt", "new\n")
    }),
    ("a file written over", |host| {
        put(host, "/shared/d001/f1.txt", "again\n")
    }),
    ("a file in a new folder", |host| {
        put(host, "/shared/made/new.txt", "new\n")
    }),
    ("a file moved", |_| Change::Move {
        from: "/shared/d001/f1.txt".into(),
        to: "/shared/d002/moved.txt".into(),
    }),
    ("a file removed", |_| Change::Remove {
        path: "/shared/d001/f1.txt".into(),
    }),
    ("a folder moved", |_| Change::Move {
        from: "/shared/d001".into(),
        to: "/shared/moved".into(),
    }),
    ("a folder removed", |_| Change::Remove {
        path: "/shared/d001".into(),
    }),
];

type Question = fn() -> Query;

const QUESTIONS: [(&str, Question); 12] = [
    ("reading a file", || Query::Read {
        path: "/shared/d001/f1.txt".into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    }),
    ("what stands at a path", || Query::Stat {
        path: "/shared/d001/f1.txt".into(),
        at: None,
    }),
    ("listing a folder", || Query::List {
        path: "/shared/d001".into(),
        at: None,
        page: PageRequest::first(20),
    }),
    ("a folder as the app lists it", || Query::Folder {
        path: "/shared/d001".into(),
        page: PageRequest::first(20),
    }),
    ("finding in a folder", || Query::Find {
        prefix: "/shared/d001/".into(),
        at: None,
        page: PageRequest::first(20),
    }),
    ("a grep of a folder", || Query::GrepAny {
        patterns: vec!["file 1".into()],
        fold: Fold::Exact,
        prefix: "/shared/d001/".into(),
        at: None,
        page: PageRequest::first(20),
    }),
    ("which files of a folder hold a word", || Query::GrepFiles {
        patterns: vec!["file 1".into()],
        fold: Fold::Exact,
        prefix: "/shared/d001/".into(),
        at: None,
        count: false,
        page: PageRequest::first(20),
    }),
    ("the newest file of a kind", || Query::FindByExtension {
        extension: "txt".into(),
        page: PageRequest::first(1),
    }),
    ("the newest commit", || Query::History {
        page: PageRequest::first(1),
    }),
    ("the newest commit to read", || Query::Commits {
        page: PageRequest::first(1),
    }),
    ("who changed a path last", || Query::LastChange {
        path: "/shared/d001/f1.txt".into(),
    }),
    ("a folder's guard", || Query::Guarded {
        path: "/shared/d001".into(),
    }),
];

fn committed(size: Size) -> Vec<Work> {
    COMMITS
        .iter()
        .map(|(name, made)| {
            let host = of(size);
            let change = made(&host);
            let base = head(&host);
            worked(&host, || {
                let landed = commit(&host, ada(), base, vec![change]);
                assert!(landed.is_ok(), "{name}: {landed:?}");
            })
        })
        .collect()
}

fn asked(size: Size) -> Vec<Work> {
    let host = of(size);
    QUESTIONS
        .iter()
        .map(|(name, question)| {
            worked(&host, || {
                let answer = ask(&host, question());
                assert!(answer.is_ok(), "{name}: {answer:?}");
            })
        })
        .collect()
}

#[track_caller]
fn cost_the_same_at_every_size(names: &[&str], counted: fn(Size) -> Vec<Work>) {
    let small = counted(SMALL);
    for (what, size) in GROWN {
        for ((name, small), grown) in names.iter().zip(&small).zip(counted(size)) {
            assert_eq!(*small, grown, "{name} grows with {what}");
        }
    }
}

#[test]
fn a_commit_costs_what_it_changes_however_much_stands_beside_it() {
    cost_the_same_at_every_size(&COMMITS.map(|(name, _)| name), committed);
}

#[test]
fn a_question_costs_what_it_lists_however_much_stands_beside_it() {
    cost_the_same_at_every_size(&QUESTIONS.map(|(name, _)| name), asked);
}
