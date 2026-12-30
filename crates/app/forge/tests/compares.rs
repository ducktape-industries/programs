//! `Query::Compares`: every branch against one head in one walk, each counted on its own bound,
//! and `Compare` walking only where the two histories part.

use crate::common;
use common::*;
use forge::{Compared, Revision, Tally};
use forge_trait::Lineage;

// main: c1 ← … ← c5; `near` one commit past c5; `far` one commit past c1, four behind main.
fn branches(bounds: Bounds) -> MemorySandbox {
    let sandbox = MemorySandbox::default();
    Forge::init(&sandbox.exec(1), &abi::encode(&bounds)).unwrap();
    create(&sandbox, "project", HashKind::Sha1);
    let mut source = MemoryObjects::new(Hash::Sha1);
    let mut main = vec![file_commit(&mut source, &[], 1, &[("f", b"1")])];
    for n in 2..=5u8 {
        let parent = *main.last().unwrap();
        let body = [b'0' + n];
        main.push(file_commit(
            &mut source,
            &[parent],
            i64::from(n),
            &[("f", &body[..])],
        ));
    }
    let near = file_commit(&mut source, &[main[4]], 6, &[("near", b"n")]);
    let far = file_commit(&mut source, &[main[0]], 7, &[("far", b"f")]);
    let zero = Hash::Sha1.zero();
    let moved = push(
        &sandbox,
        OWNER,
        "project",
        &[
            (zero, main[4], "refs/heads/main"),
            (zero, near, "refs/heads/near"),
            (zero, far, "refs/heads/far"),
        ],
        &pack_of(&source, &all_ids(&source)),
    )
    .unwrap();
    assert_eq!(moved.len(), 4, "{moved:?}");
    sandbox
}

fn branch(name: &str) -> Revision {
    Revision::Ref(format!("refs/heads/{name}").into_bytes())
}

fn compares(sandbox: &MemorySandbox, from: &[&str]) -> Vec<Compared> {
    let query = Query::Compares {
        repo: "project".into(),
        into: branch("main"),
        from: from.iter().map(|name| branch(name)).collect(),
    };
    let Reply::Compares { compared, .. } = abi::decode(&ask(sandbox, &query).unwrap()).unwrap()
    else {
        panic!("a compares answers Compares");
    };
    compared
}

fn compare(sandbox: &MemorySandbox, from: &str) -> Result<forge::Comparison, program::Error> {
    let query = Query::Compare {
        repo: "project".into(),
        from: branch(from),
        into: branch("main"),
    };
    let Reply::Compare { comparison, .. } = abi::decode(&ask(sandbox, &query)?).unwrap() else {
        panic!("a compare answers Compare");
    };
    Ok(comparison)
}

#[test]
fn compares_answers_each_branch_in_order_as_compare_does() {
    let sandbox = branches(bounds());
    let compared = compares(&sandbox, &["near", "far", "main"]);
    let names: Vec<Revision> = compared.iter().map(|item| item.from.clone()).collect();
    assert_eq!(names, [branch("near"), branch("far"), branch("main")]);
    for (item, name) in compared.iter().zip(["near", "far", "main"]) {
        assert_eq!(
            item.tally,
            Tally::Counted(compare(&sandbox, name).unwrap()),
            "{name}"
        );
    }
    let Tally::Counted(far) = &compared[1].tally else {
        panic!("far is counted");
    };
    assert_eq!((far.ahead, far.behind), (1, 4));
    assert_eq!(far.mergeability, forge::Mergeability::Diverged);
}

#[test]
fn a_commit_descends_from_precedes_or_stands_apart_from_another() {
    let sandbox = branches(bounds());
    let near = compare(&sandbox, "near").unwrap();
    let far = compare(&sandbox, "far").unwrap().from;
    let (main, near) = (near.into, near.from);
    let nowhere = "f".repeat(40);
    for (live, next, stands) in [
        (&main, &near, Lineage::Descends),
        (&main, &main, Lineage::Descends),
        (&near, &main, Lineage::Precedes),
        (&near, &far, Lineage::Apart),
        (&main, &nowhere, Lineage::Unheld),
        (&nowhere, &main, Lineage::Unknown),
        (&"main".to_owned(), &main, Lineage::Unknown),
    ] {
        let repos = ["gone", "project"].map(str::to_owned);
        let said =
            <Forge as forge_trait::Forge>::lineage(&sandbox.reads(2), &repos, live, next).unwrap();
        assert_eq!(said, stands, "{next} to {live}");
    }
    let nowhere_to_look = ["gone".to_owned()];
    let said =
        <Forge as forge_trait::Forge>::lineage(&sandbox.reads(2), &nowhere_to_look, &main, &near);
    assert_eq!(said.unwrap(), Lineage::Unknown);
}

#[test]
fn a_branch_that_cannot_be_counted_is_refused_alone() {
    let sandbox = branches(Bounds {
        log_walk: 3,
        ..bounds()
    });
    let compared = compares(&sandbox, &["near", "far", "gone"]);
    let Tally::Counted(near) = &compared[0].tally else {
        panic!("near is counted: {:?}", compared[0]);
    };
    assert_eq!((near.ahead, near.behind), (1, 0));
    assert_eq!(near.mergeability, forge::Mergeability::FastForward);
    assert!(
        matches!(compared[1].tally, Tally::Refused(_)),
        "far is four behind, past a walk of three: {:?}",
        compared[1]
    );
    assert!(
        matches!(compared[2].tally, Tally::Refused(_)),
        "no ref is named gone: {:?}",
        compared[2]
    );
}

#[test]
fn compare_walks_only_where_the_histories_part() {
    let narrow = branches(Bounds {
        log_walk: 3,
        ..bounds()
    });
    let near = compare(&narrow, "near").unwrap();
    assert_eq!((near.ahead, near.behind), (1, 0));
    assert!(compare(&narrow, "far").is_err());
}

// These bounds let the question read forty objects: thirty branches fit in one answer only where the
// head's commits are read once for all of them.
#[test]
fn many_branches_are_answered_by_one_walk_of_the_head() {
    let sandbox = branches(Bounds {
        log_walk: 8,
        tree_walk: 4,
        ..bounds()
    });
    let told = ["near", "far"].map(|name| compare(&sandbox, name).unwrap());
    let compared = compares(&sandbox, &["near", "far"].repeat(15));
    assert_eq!(compared.len(), 30);
    for (item, told) in compared.iter().zip(told.iter().cycle()) {
        assert_eq!(item.tally, Tally::Counted(told.clone()));
    }
}

// Five branches of four commits each past main's one, and a walk of eight.
#[test]
fn branches_past_one_walk_are_answered_by_the_next() {
    let sandbox = MemorySandbox::default();
    let narrow = Bounds {
        log_walk: 8,
        ..bounds()
    };
    Forge::init(&sandbox.exec(1), &abi::encode(&narrow)).unwrap();
    create(&sandbox, "project", HashKind::Sha1);
    let mut source = MemoryObjects::new(Hash::Sha1);
    let main = file_commit(&mut source, &[], 1, &[("f", b"1")]);
    let names = ["a", "b", "c", "d", "e"];
    let zero = Hash::Sha1.zero();
    let mut refs = vec![(zero, main, "refs/heads/main".to_owned())];
    for (branch, name) in names.iter().enumerate() {
        let mut tip = main;
        for step in 0..4 {
            let time = 2 + 4 * branch as i64 + step;
            tip = file_commit(&mut source, &[tip], time, &[("f", name.as_bytes())]);
        }
        refs.push((zero, tip, format!("refs/heads/{name}")));
    }
    let refs: Vec<(Oid, Oid, &str)> = (refs.iter())
        .map(|(old, new, name)| (*old, *new, name.as_str()))
        .collect();
    let pack = pack_of(&source, &all_ids(&source));
    push(&sandbox, OWNER, "project", &refs, &pack).unwrap();
    let mut left = &names[..];
    let mut answers = Vec::new();
    while !left.is_empty() {
        let compared = compares(&sandbox, left);
        for (item, name) in compared.iter().zip(left) {
            let told = compare(&sandbox, name).unwrap();
            assert_eq!((told.ahead, told.behind), (4, 0));
            assert_eq!(item.tally, Tally::Counted(told), "{name}");
        }
        left = &left[compared.len()..];
        answers.push(compared.len());
    }
    assert_eq!(answers, [2, 2, 1]);
}
