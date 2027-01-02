//! The fetching end of a blob asked of a link, run call by call over a host that serves only what a
//! halo's host serves a placed run.
use abi::BlobId;
use abi::prove::{Changes, Prove};
use abi::role::halo::{
    LAND, LOCK, Lock, PLACEMENT, PROVE, PROVE_CHANGES, Placement, QUERY, QueryAsk, Row, Rows,
    SUBMIT,
};
use blob::contract::Holding;
use crosspond_contract::{Carriage, Carrying, Op, Relay, Taken, carriage_key};
use program::awaiting::{Step, resume, start};
use program::{Awaiting, Ctx, Env, Error, MockHost, Program, QueryCtx};
use store::{Item, Map, Set};

use super::{FAR, change, seats, under};
use crate::wire::Letter;

const OURS: [u8; 32] = [7; 32];
const REQUEST: u64 = 1;
const CODE: BlobId = BlobId::Sha256([4; 32]);
const LEN: u64 = 1_377_431;

const HALOS: Item<Vec<Relay>> = Item::new("halos");
const CARRIAGES: Map<u64, Carriage> = Map::new("carriages/");
const CLAIMS: Set<(Vec<u8>, u64)> = Set::new("claims/");

struct Carries;

impl Program for Carries {
    const NAME: &'static str = "carries";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Carries {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        crate::carried::carry(&ctx).await
    }
}

struct Wants;

impl Program for Wants {
    const NAME: &'static str = "wants";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Wants {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let wanted = crate::owed::wanted(&ctx, FAR).await?;
        crate::owed::asking(&ctx, None, &wanted.carriages)
            .await
            .map(drop)
    }
}

struct Leads;

impl Program for Leads {
    const NAME: &'static str = "leads";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Leads {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let theirs = Taken {
            next_in: 0,
            epoch: 3,
            validators: seats(&[1, 2]),
            header: None,
            low_out: 0,
            at: 0,
            reported: None,
        };
        let mut letters = crate::owed::Letters::default();
        letters.after.push(Letter::Carries(vec![under(&[1, 3])]));
        let told = letters.told(&ctx, FAR, Some(&theirs)).await?;
        assert!(matches!(
            told.as_slice(),
            [Letter::Land(_), Letter::Carries(_)]
        ));
        Ok(())
    }
}

pub(super) fn env() -> Env {
    Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..MockHost::env("crosspond")
    }
}

fn claimed() -> Carriage {
    Carriage {
        link: FAR,
        port: "crosspond/release".to_owned(),
        blob: CODE,
        len: LEN,
        program: "release".to_owned(),
        told: None,
        state: Carrying::Claimed { key: OURS.to_vec() },
    }
}

pub(super) fn placement() -> Placement {
    Placement {
        id: 1,
        node: OURS.to_vec(),
        program: "crosspond".to_owned(),
        code: CODE,
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 0,
    }
}

fn held(len: u64) -> Option<Holding> {
    let kind = "program".to_owned();
    Some(Holding {
        bundle: 1,
        len: blob::header(&kind, len).len() as u64 + len,
        kind,
        since: 1,
    })
}

pub(super) fn a_halo_with_a_claimed_request() -> MockHost {
    let crosspond = MockHost::default();
    let ctx = crosspond.exec(env());
    let ours = Relay {
        key: OURS.to_vec(),
        at: String::new(),
    };
    HALOS.put(&ctx, &vec![ours]);
    CARRIAGES.put(&ctx, &REQUEST, &claimed());
    CLAIMS.insert(&ctx, &(OURS.to_vec(), REQUEST));
    let rows: program::Sibling = Box::new(move |_, request| {
        let scan: abi::Scan = abi::decode(request).map_err(program::kernel::error_from)?;
        let held = crosspond.borrow();
        let admitted = held.state.iter().filter(|(key, _)| scan.admits(key));
        let rows = admitted
            .map(|(key, value)| Row {
                key: key.clone(),
                value: value.clone(),
            })
            .collect();
        Ok(abi::encode(&Rows { rows, next: None }))
    });
    let host = MockHost::placed();
    host.borrow_mut()
        .siblings
        .insert("crosspond".to_owned(), rows);
    host
}

type Made = Vec<(String, Vec<u8>)>;

fn calls_until_a_proof_or_the_end<P: Awaiting>(
    blobs_holds: Option<Holding>,
) -> (Made, Result<(), String>) {
    let host = a_halo_with_a_claimed_request();
    let mut made = Vec::new();
    let mut step = start::<P>(host.exec(env()), &[]);
    loop {
        let parked = match step {
            Step::Done(ended) => {
                return (made, ended.map(drop).map_err(|error| error.code));
            }
            Step::Parked(parked) => parked,
        };
        let calls = host.take_calls();
        assert_eq!(calls.len(), 1);
        let called = calls[0].clone();
        made.push((called.target.clone(), called.payload.clone()));
        let answer = match called.target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            QUERY => {
                let asked: QueryAsk = abi::decode(&called.payload).unwrap();
                assert_eq!(asked.program, "blobs");
                let whether_held = blob::contract::Query::Held { blob: CODE };
                assert_eq!(asked.query, abi::encode(&whether_held));
                abi::encode(&blob::contract::Reply::Held(blobs_holds.clone()))
            }
            LOCK => abi::encode(&Lock::Taken),
            LAND | SUBMIT => Vec::new(),
            _ => return (made, Ok(())),
        };
        step = resume(parked, env(), called.ticket, Ok(answer));
    }
}

fn targets(made: &[(String, Vec<u8>)]) -> Vec<&str> {
    made.iter().map(|(target, _)| target.as_str()).collect()
}

#[test]
fn a_claimed_blob_is_received_once_blobs_holds_it_at_the_length_asked_and_then_let_go_of() {
    let not_yet = Err("not_yet".to_owned());
    for still_to_come in [None, held(LEN + 1)] {
        let (asked, ended) = calls_until_a_proof_or_the_end::<Carries>(still_to_come);
        assert_eq!(targets(&asked), [LOCK, PLACEMENT, QUERY, LOCK]);
        assert_eq!(ended, not_yet);
    }
    let (brought, ended) = calls_until_a_proof_or_the_end::<Carries>(held(LEN));
    assert_eq!(ended, Ok(()));
    let looks_whether_a_letter_ends_it = [LOCK, LOCK];
    let made = [
        [LOCK, PLACEMENT, QUERY].as_slice(),
        &looks_whether_a_letter_ends_it,
        &[LAND, SUBMIT, LOCK],
    ];
    assert_eq!(targets(&brought), made.concat());
    let landed: (String, Vec<u8>) = abi::decode(&brought[5].1).unwrap();
    let received = Op::Received { request: REQUEST };
    assert_eq!(landed, ("crosspond".to_owned(), abi::encode(&received)));
    let sent: (String, Vec<u8>) = abi::decode(&brought[6].1).unwrap();
    let taken = blob::contract::Op::Taken { blobs: vec![CODE] };
    assert_eq!(sent, ("blobs".to_owned(), abi::encode(&taken)));
}

#[test]
fn a_claimed_blob_is_asked_of_its_link_until_blobs_holds_it() {
    let (asking, _) = calls_until_a_proof_or_the_end::<Wants>(None);
    assert_eq!(targets(&asking), [PLACEMENT, LOCK, LOCK, QUERY, PROVE]);
    let proving: Prove = abi::decode(&asking[4].1).unwrap();
    assert_eq!(proving.rows.len(), 1);
    assert_eq!(proving.rows[0].key, carriage_key(REQUEST));
    let (brought, ended) = calls_until_a_proof_or_the_end::<Wants>(held(LEN));
    assert_eq!(ended, Ok(()));
    assert_eq!(targets(&brought), [PLACEMENT, LOCK, LOCK, QUERY]);
}

#[test]
fn a_blob_is_asked_for_behind_the_headers_that_lead_to_its_proof() {
    let host = a_halo_with_a_claimed_request();
    let Step::Parked(parked) = start::<Leads>(host.exec(env()), &[]) else {
        panic!("the ask is proven under validators the other end does not trust");
    };
    let called = host.take_calls().remove(0);
    assert_eq!(called.target, PROVE_CHANGES);
    let since = Changes {
        changes: vec![change(5, &[1, 3])],
        next: None,
    };
    let step = resume(parked, env(), called.ticket, Ok(abi::encode(&since)));
    assert!(matches!(step, Step::Done(Ok(_))));
}
