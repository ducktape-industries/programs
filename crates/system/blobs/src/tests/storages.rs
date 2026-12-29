// The list of storages, who speaks for one, and the pass over what was held before the first, which a
// quorum moves a page at a time and again once a program says another kind.
use super::*;
use crate::storage::{
    Label, Offered, PAGE, Page, REASON, SAID, Standing, Storage, Storages, Stowing,
};
use ::program::Principal;
use abi::open::Open;
use abi::stowed::{HeldAs, Stowed, Unstowed};

const NAS: Label = [1; 32];
const RUNS: &str = "folder";

fn storage(name: &str, label: Label) -> Storage {
    Storage {
        name: name.into(),
        label,
        program: RUNS.into(),
        node: key(7),
        lane: "folder/bodies".into(),
    }
}

fn from_program(program: &str) -> Env {
    Env {
        origin: Origin::Program(program.into()),
        ..at(9)
    }
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    host.attempt(|| Blobs::execute(&host.exec(env), op))
}

fn voted(host: &MockHost, op: Op) -> Result<(), Error> {
    run(host, from_program(valset::PROGRAM), op)
}

fn list(name: &str, label: Label) -> Op {
    Op::List {
        storage: storage(name, label),
    }
}

fn stand(label: Label, stopped: Option<&str>) -> Op {
    Op::Stand {
        label,
        stopped: stopped.map(str::to_owned),
    }
}

fn storages(host: &MockHost) -> Storages {
    let Reply::Storages(storages) = ask(host, Query::Storages) else {
        panic!("Storages answers Storages");
    };
    storages.read().unwrap()
}

fn stowed(host: &MockHost, blobs: Vec<BlobId>) -> Vec<Option<Stowed>> {
    let Reply::Stowed(stowed) = ask(host, Query::Stowed { blobs }) else {
        panic!("Stowed answers Stowed");
    };
    let known = |stowed: Open<Stowed>| stowed.read().unwrap();
    stowed.into_iter().map(|stowed| stowed.map(known)).collect()
}

fn page(after: Option<BlobId>, last: Option<BlobId>, kinds: u64, ids: &[BlobId]) -> Page {
    let chunk = |id: &BlobId| Unstowed {
        id: *id,
        kind: "chunk".into(),
        len: 1,
    };
    Page {
        after,
        last,
        kinds,
        blobs: ids.iter().map(chunk).collect(),
    }
}

fn stow(host: &MockHost, by: u8, page: &Page) -> Result<(), Error> {
    let env = at(12).signed(key(by), None);
    run(host, env, Op::Stow { page: page.clone() })
}

fn pass(host: &MockHost) -> Option<Stowing> {
    storages(host).pass()
}

fn says_unread(host: &MockHost, program: &str, kind: &str) {
    host.exec(from(program)).blob_unread(kind);
}

fn from(program: &str) -> Env {
    MockHost::env(program)
}

fn chunk(host: &MockHost, body: &[u8]) -> BlobId {
    host.exec(from("files"))
        .blob_put(HashKind::Sha256, "chunk", body.to_vec())
        .unwrap()
}

#[test]
fn only_the_vote_lists_a_storage_and_only_the_program_it_names_speaks_for_it() {
    let host = host(&[1]);
    let by_its_program = |op| run(&host, from_program(RUNS), op);
    let refused = by_its_program(list("nas", NAS)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unlisted = by_its_program(stand(NAS, None)).unwrap_err();
    assert_eq!(unlisted.code, code::NOT_FOUND);
    assert_eq!(storages(&host).pass(), None);

    voted(&host, list("nas", NAS)).unwrap();
    let listed = storages(&host);
    assert_eq!(listed.listed(), [(storage("nas", NAS), None)]);
    let first = Stowing::Past {
        after: None,
        kinds: 0,
    };
    assert_eq!((listed.copies, listed.pass()), (0, Some(first)));
    let twice = voted(&host, list("same place", NAS)).unwrap_err();
    assert_eq!(twice.code, code::ALREADY_EXISTS);

    let another = run(&host, from_program("bucket"), stand(NAS, None)).unwrap_err();
    assert_eq!(another.code, code::UNAUTHORIZED);
    let too_long = by_its_program(stand(NAS, Some(&"x".repeat(REASON + 1)))).unwrap_err();
    assert_eq!(too_long.code, code::INVALID_INPUT);
    by_its_program(stand(NAS, Some("not mounted"))).unwrap();
    let standing = Standing {
        said: 9,
        stopped: Some("not mounted".into()),
    };
    let stopped = (storage("nas", NAS), Some(standing));
    assert_eq!(storages(&host).listed(), std::slice::from_ref(&stopped));

    voted(&host, Op::Copies { copies: 1 }).unwrap();
    voted(&host, Op::Unlist { name: "nas".into() }).unwrap();
    let after = storages(&host);
    assert_eq!((after.copies, after.listed()), (1, Vec::new()));
    voted(&host, list("nas", NAS)).unwrap();
    assert_eq!(storages(&host).listed(), [stopped]);
}

#[test]
fn a_quorum_that_says_one_page_stows_it_and_moves_the_pass_until_no_blob_is_left() {
    let host = host(&[1, 2, 3, 4]);
    let mut ids: Vec<BlobId> = [&b"a"[..], b"b", b"c"]
        .map(|body| chunk(&host, body))
        .into();
    ids.sort();
    says_unread(&host, "files", "chunk");
    let first = page(None, Some(ids[1]), 1, &ids[..2]);
    let refused = |by, page: &Page| stow(&host, by, page).unwrap_err().code;
    assert_eq!(refused(1, &first), code::WRONG_STATE);
    voted(&host, list("nas", NAS)).unwrap();
    let begins = pass(&host);

    assert_eq!(refused(9, &first), code::UNAUTHORIZED);
    let wide = page(None, None, 1, &vec![ids[0]; PAGE + 1]);
    assert_eq!(refused(1, &wide), code::INVALID_INPUT);
    let another = page(None, Some(ids[1]), 1, &ids[..1]);
    for (by, said) in [(1, &first), (1, &first), (2, &first), (3, &another)] {
        stow(&host, by, said).unwrap();
        assert_eq!(pass(&host), begins, "no quorum said one page");
    }
    assert_eq!(stowed(&host, ids.clone()), [None, None, None]);
    stow(&host, 3, &first).unwrap();
    let past = Stowing::Past {
        after: Some(ids[1]),
        kinds: 1,
    };
    assert_eq!(pass(&host), Some(past));
    let state = host.borrow().state.clone();
    assert!(!state.keys().any(|key| key.starts_with(SAID)));

    assert_eq!(refused(4, &first), code::STALE);
    let of_other_kinds = page(Some(ids[1]), None, 2, &ids[2..]);
    assert_eq!(refused(4, &of_other_kinds), code::STALE);
    let last = page(Some(ids[1]), None, 1, &ids[2..]);
    for by in [4, 2, 1] {
        stow(&host, by, &last).unwrap();
    }
    assert_eq!(pass(&host), Some(Stowing::Done { kinds: 1 }));
    let kept: Vec<_> = stowed(&host, ids).into_iter().flatten().collect();
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|kept| kept.holding == HeldAs::Unread));
}

#[test]
fn a_page_said_again_moves_the_pass_once_those_who_said_it_suffice_without_who_left() {
    let host = host(&[1, 2, 3, 4, 5]);
    voted(&host, list("nas", NAS)).unwrap();
    let whole = page(None, None, 0, &[]);
    for by in [1, 2, 3] {
        stow(&host, by, &whole).unwrap();
    }
    host.sibling::<Valset>(valset::PROGRAM, &super::seated(&[1, 2, 3]));
    let first = Stowing::Past {
        after: None,
        kinds: 0,
    };
    assert_eq!(pass(&host), Some(first));
    stow(&host, 2, &whole).unwrap();
    assert_eq!(pass(&host), Some(Stowing::Done { kinds: 0 }));
}

#[test]
fn a_kind_said_after_the_pass_has_another_and_nothing_else_does() {
    let host = host(&[1]);
    voted(&host, list("nas", NAS)).unwrap();
    stow(&host, 1, &page(None, None, 1, &[])).unwrap();
    assert_eq!(pass(&host), Some(Stowing::Done { kinds: 1 }));
    let again = stow(&host, 1, &page(None, None, 1, &[])).unwrap_err();
    assert_eq!(again.code, code::STALE);
    stow(&host, 1, &page(None, None, 2, &[])).unwrap();
    assert_eq!(pass(&host), Some(Stowing::Done { kinds: 2 }));
}

#[test]
fn the_first_storage_waits_for_each_program_whose_blocks_read_what_it_would_take() {
    let host = host(&[1]);
    host.borrow_mut().readers = vec!["harness".into(), "forge".into()];
    let Reply::Readers(readers) = ask(&host, Query::Readers) else {
        panic!("Readers answers Readers");
    };
    assert_eq!(readers.read().unwrap().programs, ["harness", "forge"]);
    let refused = voted(&host, list("nas", NAS)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("harness, forge"), "{refused:?}");
    host.borrow_mut().readers.clear();
    voted(&host, list("nas", NAS)).unwrap();

    host.borrow_mut().readers = vec!["another".into()];
    voted(&host, list("second", [2; 32])).unwrap();
    assert_eq!(storages(&host).listed().len(), 2);
}

#[test]
fn a_program_offers_storages_under_a_title_and_takes_it_back() {
    let host = host(&[1]);
    let offer = |title: Option<&str>| Op::Offer {
        title: title.map(str::to_owned),
    };
    let by_a_key = run(&host, at(9).signed(key(1), None), offer(Some("Folder")));
    assert_eq!(by_a_key.unwrap_err().code, code::UNAUTHORIZED);
    run(&host, from_program(RUNS), offer(Some("Folder"))).unwrap();
    let offers = |host: &MockHost| match ask(host, Query::Offers) {
        Reply::Offers(offers) => offers.iter().filter_map(Open::read).collect::<Vec<_>>(),
        other => panic!("Offers answers Offers, not {other:?}"),
    };
    let folder = Offered {
        program: RUNS.to_owned(),
        title: "Folder".to_owned(),
    };
    assert_eq!(offers(&host), [folder]);
    run(&host, from_program(RUNS), offer(None)).unwrap();
    assert_eq!(offers(&host), []);
}

#[test]
fn an_upload_s_claim_on_a_body_no_program_holds_stays_until_it_is_released() {
    let host = host(&[1]);
    let body = entry("chunk", b"a");
    let id = body.id;
    let by = |height| Env {
        sender: Some(Principal::Account(1)),
        ..at(height)
    };
    run(&host, by(5), Op::Put { blobs: vec![body] }).unwrap();
    let left = Stowed {
        kind: "chunk".into(),
        len: 1,
        since: 5,
        holding: HeldAs::Uploaded,
    };
    host.borrow_mut().stowed.insert(id, left);
    assert_eq!(taken(&host, by(6), vec![id]), 0, "no program holds it");
    assert!(bundle(&host, 0).is_some());
    assert_eq!(release(&host, by(7), 0, 1, "chunk"), 1);
    assert_eq!(bundle(&host, 0), None);
}

#[test]
fn a_change_of_the_list_says_what_it_does_to_the_files() {
    let says = |op: Op| crate::describe(&op).title;
    let copies = |copies| says(Op::Copies { copies });
    assert_eq!(copies(0), "Validators keep every file");
    assert_eq!(copies(1), "Validators delete a file once 1 storage has it");
    assert_eq!(
        copies(2),
        "Validators delete a file once 2 storages have it"
    );
    let listed = says(Op::List {
        storage: storage("nas", NAS),
    });
    assert_eq!(listed, "List storage · nas");
    let name = "nas".to_owned();
    assert_eq!(says(Op::Unlist { name }), "Take storage off the list · nas");
}

#[test]
fn an_op_says_how_much_it_is_over_in_words() {
    let says = |op: Op| crate::describe(&op).title;
    let limit = |limit| says(Op::Index { limit });
    assert_eq!(limit(1), "Index · 1 bundle");
    assert_eq!(limit(2), "Index · 2 bundles");
    let release = |from, to| {
        let kind = "output".to_owned();
        says(Op::Release { from, to, kind })
    };
    assert_eq!(release(0, u64::MAX), "Release · output · every bundle");
    assert_eq!(release(3, u64::MAX), "Release · output · bundles from 3 on");
    assert_eq!(release(12, 13), "Release · output · bundle 12");
    assert_eq!(release(12, 15), "Release · output · bundles 12 up to 15");
}
