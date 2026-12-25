use super::*;
use crate::web::{KIND, Web};
use abi::BlobId;
use store::ends::{LinkEnds, WaitEnd};

fn archive(n: u8) -> BlobId {
    BlobId::Sha256([n; 32])
}

fn up(n: u8) -> Motion {
    Motion::Web {
        archive: archive(n),
    }
}

fn put(store: &MockHost, n: u8, kind: &str) {
    let blob = abi::Blob {
        kind: kind.into(),
        body: vec![n; 3],
    };
    store.borrow_mut().blobs.insert(archive(n), blob);
}

fn web(store: &MockHost) -> Option<Web> {
    match ask(store, Query::Web) {
        Reply::Web(web) => web,
        other => panic!("{other:?}"),
    }
}

fn kept(store: &MockHost) -> Vec<BlobId> {
    store.borrow().lines.values().copied().collect()
}

#[test]
fn the_vote_puts_up_a_web_app_and_goes_back_to_the_one_before_it() {
    let store = founded();
    assert_eq!(web(&store), None);
    for n in 1..=3 {
        put(&store, n, KIND);
    }
    for (put_up, before) in [(1, None), (2, Some(1)), (3, Some(2)), (2, Some(3))] {
        pass(&store, &[1, 2], up(put_up));
        let serves = Web {
            archive: archive(put_up),
            before: before.map(archive),
        };
        assert_eq!(web(&store), Some(serves));
        let mut both: Vec<BlobId> = before.into_iter().chain([put_up]).map(archive).collect();
        both.sort();
        assert_eq!(kept(&store), both, "it holds these two and no older one");
    }
}

#[test]
fn a_wait_ends_where_the_web_app_and_the_core_the_vote_takes_up_are_announced() {
    let store = founded();
    let end = |path: &[&str]| {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![path.iter().map(|part| (*part).to_owned()).collect()],
            page: PageRequest::default(),
        });
        let Reply::LinkEnds(mut page) = ask(&store, asked) else {
            panic!("what ends a wait at {path:?}");
        };
        page.items.remove(0).1.map(|end| end.read().unwrap())
    };
    for adopted in ["web", "core"] {
        assert_eq!(end(&[adopted]), Some(WaitEnd::Comes), "{adopted}");
    }
    let never: [&[&str]; 3] = [&[], &["door"], &["web", "app"]];
    for path in never {
        assert_eq!(end(path), None, "{path:?}");
    }
}

#[test]
fn the_web_app_the_vote_puts_up_is_announced_as_the_vote_passes_and_not_before() {
    let store = founded();
    put(&store, 1, KIND);
    let votes = |voter| {
        votes_heard(&store, voter, 3, up(1)).unwrap();
        announced(&store)
    };
    assert_eq!(votes(1), []);
    let serves = Web {
        archive: archive(1),
        before: None,
    };
    assert_eq!(votes(2), [("valset/web".to_owned(), Adopted::Web(serves))]);
}

#[test]
fn an_archive_unheld_of_another_kind_or_served_already_takes_no_vote() {
    let store = founded();
    assert_eq!(refused(&store, 1, Op::Vote(up(1))), code::NOT_FOUND);
    put(&store, 1, "program");
    assert_eq!(refused(&store, 1, Op::Vote(up(1))), code::INVALID_INPUT);
    put(&store, 1, KIND);
    pass(&store, &[1, 2], up(1));
    assert_eq!(refused(&store, 1, Op::Vote(up(1))), code::WRONG_STATE);
}

#[test]
fn a_waiting_web_app_is_on_the_ballots_and_not_among_the_motions_older_readers_page() {
    let store = founded();
    put(&store, 1, KIND);
    vote(&store, 1, up(1)).unwrap();
    let waiting = |query| match ask(&store, query) {
        Reply::Motions { page, .. } => page.items,
        other => panic!("{other:?}"),
    };
    let page = PageRequest::default();
    assert!(waiting(Query::Motions { page: page.clone() }).is_empty());
    let ballots = waiting(Query::Ballots { page });
    assert_eq!(ballots.len(), 1);
    assert_eq!(abi::encode(&ballots[0].motion), abi::encode(&up(1)));
    assert_eq!(web(&store), None);
}
