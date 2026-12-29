//! The counts over the mock host: what a name adds and takes away, and how what nothing names goes, a run at
//! a time.
use gitcore::{Hash, Kind, Mode, Object, Oid, Tag, Tree, TreeEntry};
use program::{ExecCtx, MockHost, Work};

use super::{Queues, ROWS_A_RUN, has_more, key_of, landed, named, page, unnamed};
use crate::Principal;
use crate::held::oid_from;
use crate::objects::{ObjectWriter, blob_id_of, stored};
use crate::stages::Upload;
use crate::state::{COUNTED, LINKS, NAMED, Named, OBJECTS, STAGED_IN, TO_SETTLE, UNREACHED};
use ::program::BlobId;

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env("forge");
    env.height = height;
    host.exec(env)
}

fn host() -> MockHost {
    let host = MockHost::default();
    COUNTED.put(&at(&host, 0), &0);
    host
}

fn oid_of(object: &Object) -> Oid {
    gitcore::oid_of(Hash::Sha1, object.kind, &object.body).unwrap()
}

fn file(body: &[u8]) -> Object {
    Object::new(Kind::Blob, body.to_vec())
}

fn tag(object: &Object, name: usize) -> Object {
    let tag = Tag {
        object: oid_of(object),
        kind: object.kind,
        name: format!("t{name}").into_bytes(),
        tagger: None,
        message: b"a tag\n".to_vec(),
    };
    Object::new(Kind::Tag, tag.serialize())
}

fn folder_of(files: &[Object]) -> Object {
    let entries = (files.iter().enumerate()).map(|(n, file)| TreeEntry {
        mode: Mode::Regular,
        name: format!("f{n:05}").into_bytes(),
        id: oid_of(file),
    });
    let entries = entries.collect();
    Object::new(Kind::Tree, Tree { entries }.serialize())
}

fn identified(objects: &[&Object]) -> impl Iterator<Item = (Oid, Object)> {
    (objects.iter()).map(|object| (oid_of(object), (*object).clone()))
}

fn stores(ctx: &ExecCtx, objects: &[&Object]) {
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1);
    writer.make(identified(objects)).unwrap();
    writer.flush(None, false).unwrap();
}

fn comes_to_rest(ctx: &ExecCtx) -> usize {
    let mut runs = 0;
    while has_more(ctx).unwrap() {
        page(ctx, 0).unwrap();
        runs += 1;
    }
    runs
}

fn holds(ctx: &ExecCtx, object: &Object) -> bool {
    let oid = oid_of(object);
    let is_stored = stored(ctx, &oid).unwrap();
    assert_eq!(ctx.blob_stat(blob_id_of(&oid)).is_some(), is_stored);
    is_stored
}

fn times(ctx: &ExecCtx, object: &Object) -> Option<(bool, u64)> {
    let row = NAMED.get(ctx, &oid_of(object).as_bytes().to_vec()).unwrap();
    row.map(|named| (named.is_held(), named.times))
}

#[test]
fn what_nothing_names_any_more_goes_with_all_it_alone_named() {
    let host = host();
    let ctx = at(&host, 1);
    let (own, shared) = (file(b"own\n"), file(b"shared\n"));
    let (over_own, over_shared) = (tag(&own, 1), tag(&shared, 2));
    let top = tag(&over_shared, 3);
    stores(&ctx, &[&own, &shared, &over_own, &over_shared, &top]);
    for named_by_a_ref in [&over_own, &top, &shared] {
        named(&ctx, &oid_of(named_by_a_ref)).unwrap();
    }
    comes_to_rest(&ctx);
    assert_eq!(times(&ctx, &shared), Some((true, 2)));
    for no_ref_names in [&over_own, &top] {
        unnamed(&ctx, [oid_of(no_ref_names)]).unwrap();
    }
    comes_to_rest(&ctx);
    for gone in [&own, &over_own, &over_shared, &top] {
        assert!(!holds(&ctx, gone));
    }
    assert!(holds(&ctx, &shared));
    assert_eq!(times(&ctx, &shared), Some((true, 1)));
    assert!(LINKS.all(&ctx).unwrap().is_empty());
    let sizes = [&own, &over_own, &over_shared, &top].map(|gone| gone.body.len() as u64);
    let unreached = UNREACHED.get(&ctx).unwrap().unwrap();
    assert_eq!(
        (unreached.released, unreached.released_bytes),
        (4, sizes.iter().sum())
    );
}

#[test]
fn what_is_named_again_before_the_run_that_would_let_it_go_stays() {
    let host = host();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    let top = tag(&own, 1);
    stores(&ctx, &[&own, &top]);
    named(&ctx, &oid_of(&top)).unwrap();
    comes_to_rest(&ctx);
    unnamed(&ctx, [oid_of(&top)]).unwrap();
    named(&ctx, &oid_of(&top)).unwrap();
    comes_to_rest(&ctx);
    assert!(holds(&ctx, &top) && holds(&ctx, &own));
}

#[test]
fn what_landed_is_counted_no_more_and_nothing_takes_it_away() {
    let host = host();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    let top = tag(&own, 1);
    stores(&ctx, &[&own, &top]);
    landed(&ctx, &oid_of(&top)).unwrap();
    comes_to_rest(&ctx);
    assert!(NAMED.all(&ctx).unwrap().is_empty());
    let later = tag(&own, 2);
    stores(&ctx, &[&later]);
    let its_row = NAMED
        .get(&ctx, &oid_of(&later).as_bytes().to_vec())
        .unwrap();
    assert!(
        its_row.unwrap().names.unwrap().is_empty(),
        "what stays is not counted"
    );
    comes_to_rest(&ctx);
    assert!(!holds(&ctx, &later));
    unnamed(&ctx, [oid_of(&top)]).unwrap();
    comes_to_rest(&ctx);
    assert!(holds(&ctx, &top) && holds(&ctx, &own));
}

#[test]
fn what_forge_lacks_is_counted_while_something_names_it_and_takes_the_count_over() {
    let host = host();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    for _ in 0..2 {
        assert!(named(&ctx, &oid_of(&own)).unwrap());
    }
    assert_eq!(times(&ctx, &own), Some((false, 2)));
    assert!(!holds(&ctx, &own));
    unnamed(&ctx, [oid_of(&own)]).unwrap();
    comes_to_rest(&ctx);
    assert_eq!(times(&ctx, &own), Some((false, 1)));
    stores(&ctx, &[&own]);
    comes_to_rest(&ctx);
    assert_eq!(times(&ctx, &own), Some((true, 1)));
    assert!(holds(&ctx, &own));
    unnamed(&ctx, [oid_of(&own)]).unwrap();
    comes_to_rest(&ctx);
    named(&ctx, &oid_of(&own)).unwrap();
    unnamed(&ctx, [oid_of(&own)]).unwrap();
    comes_to_rest(&ctx);
    assert!(NAMED.all(&ctx).unwrap().is_empty());
}

#[test]
fn until_what_forge_lacks_is_counted_all_it_stores_stays() {
    let host = MockHost::default();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    let top = tag(&own, 1);
    named(&ctx, &oid_of(&top)).unwrap();
    stores(&ctx, &[&own, &top]);
    unnamed(&ctx, [oid_of(&top)]).unwrap();
    page(&ctx, 0).unwrap();
    assert!(NAMED.all(&ctx).unwrap().is_empty() && TO_SETTLE.all(&ctx).unwrap().is_empty());
    COUNTED.put(&ctx, &1);
    unnamed(&ctx, [oid_of(&top)]).unwrap();
    comes_to_rest(&ctx);
    assert!(holds(&ctx, &top) && holds(&ctx, &own));
}

fn chain(length: usize) -> Vec<Object> {
    let mut chain = vec![file(b"the end\n")];
    for link in 1..length {
        chain.push(tag(&chain[link - 1], link));
    }
    chain
}

#[test]
fn a_long_history_goes_a_run_at_a_time_and_ends_where_something_names_it_again() {
    let host = host();
    let ctx = at(&host, 1);
    let chain = chain(200);
    stores(&ctx, &chain.iter().collect::<Vec<_>>());
    let top = oid_of(chain.last().unwrap());
    named(&ctx, &top).unwrap();
    comes_to_rest(&ctx);
    unnamed(&ctx, [top]).unwrap();
    for height in 2..6 {
        let work = worked(&host, || page(&at(&host, height), 0).unwrap());
        assert!(work.sets + work.deletes < ROWS_A_RUN + 20, "{work:?}");
    }
    let still = chain.iter().filter(|object| holds(&ctx, object)).count();
    assert!((20..180).contains(&still), "{still} still there");
    let kept = &chain[still / 2];
    named(&at(&host, 6), &oid_of(kept)).unwrap();
    let runs = comes_to_rest(&at(&host, 7));
    assert!(runs > 1);
    let held: Vec<bool> = chain.iter().map(|object| holds(&ctx, object)).collect();
    let expected: Vec<bool> = (0..chain.len()).map(|at| at <= still / 2).collect();
    assert_eq!(held, expected);
}

fn worked(host: &MockHost, act: impl FnOnce()) -> Work {
    host.borrow_mut().work = Work::default();
    act();
    host.borrow().work
}

fn uploads(ctx: &ExecCtx, objects: &[&Object]) {
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1);
    writer.make(identified(objects)).unwrap();
    let upload = Upload {
        by: &Principal::Account(2),
        repo: "kept",
    };
    writer.flush(Some(&upload), true).unwrap();
}

fn goes_on_run_by_run(host: &MockHost, from: u64) -> usize {
    let mut runs = 0;
    while has_more(&at(host, from)).unwrap() {
        let work = worked(host, || page(&at(host, from), 0).unwrap());
        assert!(work.sets + work.deletes < ROWS_A_RUN + 20, "{work:?}");
        runs += 1;
    }
    runs
}

// Each such question costs a call to the blobs program, for an object nobody holds yet.
#[test]
fn an_object_is_asked_after_once_whichever_comes_first_it_or_the_folder_that_names_it() {
    let files: Vec<Object> = (0..10_u32).map(|n| file(&n.to_le_bytes())).collect();
    let folder = &folder_of(&files);
    let folder_first: Vec<&Object> = [folder].into_iter().chain(&files).collect();
    let folder_last: Vec<&Object> = files.iter().chain([folder]).collect();
    for made in [folder_first, folder_last] {
        let host = host();
        let work = worked(&host, || stores(&at(&host, 1), &made));
        assert_eq!(work.blob_stats, made.len() as u64, "{work:?}");
    }
}

// A folder may name more than any one run could write.
#[test]
fn a_folder_of_thousands_is_counted_and_goes_a_run_at_a_time() {
    const FILES: usize = 5_000;
    let host = host();
    let ctx = at(&host, 1);
    let files: Vec<Object> = (0..FILES).map(|n| file(&n.to_le_bytes())).collect();
    let folder = folder_of(&files);
    uploads(&ctx, &files.iter().collect::<Vec<_>>());
    let work = worked(&host, || uploads(&ctx, &[&folder]));
    assert!(
        work.sets < 20,
        "it only notes what is to be counted: {work:?}"
    );
    assert!(goes_on_run_by_run(&host, 2) > FILES / ROWS_A_RUN as usize);
    assert_eq!(STAGED_IN.all(&ctx).unwrap().len(), 1, "the folder alone");
    assert_eq!(times(&ctx, &files[0]), Some((true, 1)));
    let kept = tag(&files[0], 1);
    stores(&ctx, &[&kept]);
    named(&ctx, &oid_of(&kept)).unwrap();
    let staged = STAGED_IN.all(&ctx).unwrap().remove(0);
    STAGED_IN.remove(&ctx, &staged);
    unnamed(&ctx, [oid_of(&folder)]).unwrap();
    goes_on_run_by_run(&host, 3);
    assert!(!holds(&ctx, &folder));
    let held = files.iter().filter(|file| holds(&ctx, file)).count();
    assert!(held == 1 && holds(&ctx, &files[0]));
}

// Each row of such a folder is as wide as the folder, however often one is named.
#[test]
fn a_run_ends_by_the_names_it_reads_too() {
    const WIDE: usize = 20;
    let host = host();
    let ctx = at(&host, 1);
    let names = vec![blob_id_of(&oid_of(&file(b"own\n"))); 10_000];
    let folders: Vec<BlobId> = (0..WIDE)
        .map(|n| {
            let folder = oid_of(&file(&n.to_le_bytes()));
            let names = Some(names.clone());
            NAMED.put(&ctx, &key_of(&folder), &Named { times: 1, names });
            blob_id_of(&folder)
        })
        .collect();
    let twice: Vec<(BlobId, u64)> = folders.iter().map(|folder| (*folder, 1)).collect();
    let mut queues = Queues::of(&ctx).unwrap();
    queues.add_to_count(&None, &twice);
    queues.add_to_settle(false, &folders);
    queues.kept().unwrap();
    let runs = goes_on_run_by_run(&host, 2);
    assert!(runs >= WIDE, "{runs} runs");
    let rows = NAMED.all(&ctx).unwrap();
    assert!(rows.len() == WIDE && rows.iter().all(|(_, row)| row.times == 1));
}

#[test]
fn an_object_that_stands_by_its_blob_alone_is_kept_for_good_with_what_it_names() {
    let host = host();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    let top = tag(&own, 1);
    stores(&ctx, &[&own, &top]);
    NAMED.remove(&ctx, &oid_of(&top).as_bytes().to_vec());
    let of_its_own = Named {
        times: 1,
        names: Some(Vec::new()),
    };
    NAMED.put(&ctx, &oid_of(&own).as_bytes().to_vec(), &of_its_own);
    named(&ctx, &oid_of(&top)).unwrap();
    unnamed(&ctx, [oid_of(&top)]).unwrap();
    comes_to_rest(&ctx);
    assert!(OBJECTS.has(&ctx, &oid_of(&top).as_bytes().to_vec()));
    assert!(holds(&ctx, &top) && holds(&ctx, &own));
}

#[test]
fn what_an_older_object_names_uncounted_stays_though_it_is_sent_again() {
    let host = host();
    let ctx = at(&host, 1);
    let own = file(b"own\n");
    let (older, later) = (tag(&own, 1), tag(&own, 2));
    stores(&ctx, &[&own, &older]);
    landed(&ctx, &oid_of(&older)).unwrap();
    comes_to_rest(&ctx);
    OBJECTS.remove(&ctx, &oid_of(&own).as_bytes().to_vec());
    stores(&ctx, &[&own, &later]);
    comes_to_rest(&ctx);
    assert!(!holds(&ctx, &later));
    assert!(holds(&ctx, &older) && holds(&ctx, &own));
}

// A build that let go of objects in any order may have left what names one it no longer held.
#[test]
fn what_an_older_object_names_and_forge_no_longer_held_stays_once_both_are_sent_again() {
    let own = file(b"own\n");
    let older = tag(&own, 1);
    let ways: [&[&[&Object]]; 2] = [&[&[&own, &older]], &[&[&own], &[&older]]];
    for way in ways {
        let host = host();
        let ctx = at(&host, 1);
        stores(&ctx, &[&own, &older]);
        landed(&ctx, &oid_of(&older)).unwrap();
        comes_to_rest(&ctx);
        OBJECTS.remove(&ctx, &key_of(&oid_of(&own)));
        ctx.blob_release(blob_id_of(&oid_of(&own)));
        assert!(holds(&ctx, &older) && !holds(&ctx, &own));
        for sent in way {
            uploads(&ctx, sent);
            comes_to_rest(&ctx);
        }
        for stage in STAGED_IN.all(&ctx).unwrap() {
            STAGED_IN.remove(&ctx, &stage);
            unnamed(&ctx, oid_from(&stage.2)).unwrap();
        }
        comes_to_rest(&ctx);
        assert!(holds(&ctx, &older) && holds(&ctx, &own));
        assert_eq!(times(&ctx, &own), None, "it landed");
        let work = worked(&host, || stores(&ctx, &[&own, &older]));
        assert_eq!(work.sets + work.deletes, 0, "{work:?}");
    }
}
