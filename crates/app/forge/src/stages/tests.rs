//! What an upload in more than one run keeps, and what whoever staged it gives up.
use gitcore::{Hash, Kind, Object, Oid, Tag, WriteObjects};
use program::{ExecCtx, MockHost, Work};
use runtime::price;

use super::{GIVEN_UP_A_RUN, Upload, given_up};
use crate::counts::{has_more, page};
use crate::objects::ObjectWriter;
use crate::state::{BOUNDS, COUNTED, NAMED, STAGED_IN};
use crate::{Bounds, Principal};

const WALK: u64 = 4;

fn bounds() -> Bounds {
    Bounds {
        max_objects: 64,
        max_delta_depth: 8,
        max_object_size: 1 << 20,
        push_walk: WALK,
        fetch_walk: 64,
        merge_cost: 64,
        page_size: 16,
        log_walk: 64,
        tree_walk: 64,
        diff_bytes: 1 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 1 << 16,
    }
}

fn host(bounds: Bounds) -> MockHost {
    let host = MockHost::default();
    BOUNDS.put(&at(&host), &bounds);
    COUNTED.put(&at(&host), &0);
    host
}

fn at(host: &MockHost) -> ExecCtx {
    host.exec(MockHost::env("forge"))
}

fn file(n: u64) -> Object {
    Object::new(Kind::Blob, n.to_be_bytes().to_vec())
}

fn oid_of(object: &Object) -> Oid {
    gitcore::oid_of(Hash::Sha1, object.kind, &object.body).unwrap()
}

fn uploads(ctx: &ExecCtx, by: &Principal, repo: &str, objects: &[Object], goes_on: bool) {
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1);
    for object in objects {
        writer.keep(oid_of(object), object.clone()).unwrap();
    }
    writer.flush(Some(&Upload { by, repo }), goes_on).unwrap();
}

fn comes_to_rest(ctx: &ExecCtx) {
    while has_more(ctx).unwrap() {
        page(ctx, 0).unwrap();
    }
}

fn kept(ctx: &ExecCtx, by: &Principal, repo: &str) -> Vec<Vec<u8>> {
    let theirs = STAGED_IN.prefix_of(&(by.clone(), repo.to_owned()));
    let stages = STAGED_IN.scan(ctx, theirs).unwrap();
    stages.into_iter().map(|(_, _, oid)| oid).collect()
}

fn times(ctx: &ExecCtx, object: &Object) -> u64 {
    let row = NAMED.get(ctx, &oid_of(object).as_bytes().to_vec());
    row.unwrap().unwrap().times
}

#[test]
fn an_upload_that_goes_on_keeps_what_nothing_in_it_names_until_a_later_run_names_that() {
    let host = host(bounds());
    let ctx = at(&host);
    let ada = Principal::Account(2);
    let tag = Tag {
        object: oid_of(&file(1)),
        kind: Kind::Blob,
        name: b"v1".to_vec(),
        tagger: None,
        message: b"v1\n".to_vec(),
    };
    let tag = Object::new(Kind::Tag, tag.serialize());
    uploads(&ctx, &ada, "kept", &[file(1), file(2)], true);
    assert_eq!(kept(&ctx, &ada, "kept").len(), 2);
    uploads(&ctx, &ada, "kept", std::slice::from_ref(&tag), true);
    comes_to_rest(&ctx);
    let mut left = [&file(2), &tag].map(|object| oid_of(object).as_bytes().to_vec());
    left.sort();
    assert_eq!(kept(&ctx, &ada, "kept"), left);
    let counts = [&file(1), &file(2), &tag].map(|object| times(&ctx, object));
    assert_eq!(counts, [1, 1, 1]);
}

#[test]
fn who_staged_an_upload_gives_up_their_own_in_that_repository_alone() {
    let host = host(bounds());
    let ctx = at(&host);
    let (ada, bo) = (Principal::Account(2), Principal::Account(3));
    for (by, repo) in [(&ada, "kept"), (&ada, "other"), (&bo, "kept")] {
        uploads(&ctx, by, repo, &[file(1)], true);
    }
    assert_eq!(times(&ctx, &file(1)), 3);
    assert!(!given_up(&ctx, &ada, "kept".into()).unwrap());
    let left = [(&ada, "kept"), (&ada, "other"), (&bo, "kept")]
        .map(|(by, repo)| kept(&ctx, by, repo).len());
    assert_eq!(left, [0, 1, 1]);
    comes_to_rest(&ctx);
    assert_eq!(times(&ctx, &file(1)), 2);
}

#[test]
fn an_upload_past_a_page_is_given_up_a_page_at_a_time() {
    let host = host(bounds());
    let ctx = at(&host);
    let ada = Principal::Account(2);
    let files: Vec<Object> = (0..=WALK).map(file).collect();
    uploads(&ctx, &ada, "kept", &files, true);
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap(), "one is left");
    assert!(!given_up(&ctx, &ada, "kept".into()).unwrap());
    assert!(kept(&ctx, &ada, "kept").is_empty());
}

// Every read and write of the run at its price, within nine tenths of what the default limits give it.
#[test]
fn what_a_run_gives_up_fits_the_default_limits() {
    let host = host(Bounds {
        push_walk: 10_000,
        ..bounds()
    });
    let ctx = at(&host);
    let ada = Principal::Account(2);
    let files: Vec<Object> = (0..GIVEN_UP_A_RUN).map(file).collect();
    uploads(&ctx, &ada, "kept", &files, true);
    host.borrow_mut().work = Work::default();
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap());
    let work = host.borrow().work;
    let charged = (work.gets + work.scanned) * price::ROW_READ
        + (work.sets + work.deletes) * price::ROW_WRITTEN;
    let most = abi::kernel::validators::Limits::default().fuel / 10 * 9;
    assert!(charged <= most, "{charged} fuel: {work:?}");
}
