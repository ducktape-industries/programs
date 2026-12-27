//! What an upload in more than one run keeps, and what whoever staged it gives up.
use gitcore::Oid;
use program::{ExecCtx, MockHost, Work};
use runtime::price;

use super::{GIVEN_UP_A_RUN, given_up, staged};
use crate::state::{BOUNDS, STAGED_IN};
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
    host
}

fn at(host: &MockHost) -> ExecCtx {
    host.exec(MockHost::env("forge"))
}

fn object(n: u64) -> Oid {
    let mut bytes = [0; 20];
    bytes[..8].copy_from_slice(&n.to_be_bytes());
    crate::held::oid_from(&bytes).unwrap()
}

fn kept(ctx: &ExecCtx, by: &Principal, repo: &str) -> usize {
    let theirs = STAGED_IN.prefix_of(&(by.clone(), repo.to_owned()));
    STAGED_IN.scan(ctx, theirs).unwrap().len()
}

#[test]
fn who_staged_an_upload_gives_up_their_own_in_that_repository_alone() {
    let host = host(bounds());
    let ctx = at(&host);
    let (ada, bo) = (Principal::Account(2), Principal::Account(3));
    for (by, repo) in [(&ada, "kept"), (&ada, "other"), (&bo, "kept")] {
        staged(&ctx, by, repo, &[object(1)]);
    }
    assert!(!given_up(&ctx, &ada, "kept".into()).unwrap());
    let left =
        [(&ada, "kept"), (&ada, "other"), (&bo, "kept")].map(|(by, repo)| kept(&ctx, by, repo));
    assert_eq!(left, [0, 1, 1]);
}

#[test]
fn an_upload_past_a_page_is_given_up_a_page_at_a_time() {
    let host = host(bounds());
    let ctx = at(&host);
    let ada = Principal::Account(2);
    let objects: Vec<Oid> = (0..=WALK).map(object).collect();
    staged(&ctx, &ada, "kept", &objects);
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap(), "one is left");
    assert!(!given_up(&ctx, &ada, "kept".into()).unwrap());
    assert_eq!(kept(&ctx, &ada, "kept"), 0);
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
    let objects: Vec<Oid> = (0..GIVEN_UP_A_RUN).map(object).collect();
    staged(&ctx, &ada, "kept", &objects);
    host.borrow_mut().work = Work::default();
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap());
    let work = host.borrow().work;
    let charged = (work.gets + work.scanned) * price::ROW_READ
        + (work.sets + work.deletes) * price::ROW_WRITTEN;
    let most = abi::kernel::validators::Limits::default().fuel / 10 * 9;
    assert!(charged <= most, "{charged} fuel: {work:?}");
}
