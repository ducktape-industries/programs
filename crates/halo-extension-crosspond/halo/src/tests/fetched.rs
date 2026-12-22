//! The fetching end of a blob asked of a link, run call by call over a host that serves only what a
//! halo's host serves a placed run.
use abi::BlobId;
use abi::prove::Prove;
use abi::role::halo::{LAND, LOCK, Lock, PLACEMENT, PROVE, Placement, QUERY, QueryAsk, Row, Rows};
use blob::contract::Holding;
use crosspond_contract::{Carriage, Carrying, Op, Relay, carriage_key};
use program::awaiting::{Step, resume, start};
use program::{Awaiting, Ctx, Env, Error, MockHost, Program, QueryCtx};
use store::{Item, Map, Set};

use super::{FAR, HOME, link};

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

struct Delivers;

impl Program for Delivers {
    const NAME: &'static str = "delivers";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Delivers {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        crate::letters::deliver(&ctx, FAR, HOME, &link(None), &[]).await
    }
}

fn env() -> Env {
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

fn placement() -> Placement {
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

fn a_halo_with_a_claimed_request() -> MockHost {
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

fn calls_until_a_proof_or_the_end<P: Awaiting>(
    blobs_holds: Option<Holding>,
) -> Vec<(String, Vec<u8>)> {
    let host = a_halo_with_a_claimed_request();
    let mut made = Vec::new();
    let mut step = start::<P>(host.exec(env()), &[]);
    loop {
        let parked = match step {
            Step::Done(ended) => {
                ended.unwrap();
                return made;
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
            LAND => Vec::new(),
            _ => return made,
        };
        step = resume(parked, env(), called.ticket, Ok(answer));
    }
}

fn targets(made: &[(String, Vec<u8>)]) -> Vec<&str> {
    made.iter().map(|(target, _)| target.as_str()).collect()
}

#[test]
fn a_claimed_blob_is_received_once_blobs_holds_it_at_the_length_asked() {
    let unheld = calls_until_a_proof_or_the_end::<Carries>(None);
    assert_eq!(targets(&unheld), [PLACEMENT, QUERY]);
    let of_another_length = calls_until_a_proof_or_the_end::<Carries>(held(LEN + 1));
    assert_eq!(targets(&of_another_length), [PLACEMENT, QUERY]);
    let brought = calls_until_a_proof_or_the_end::<Carries>(held(LEN));
    assert_eq!(targets(&brought), [PLACEMENT, QUERY, LAND]);
    let landed: (String, Vec<u8>) = abi::decode(&brought[2].1).unwrap();
    let received = Op::Received { request: REQUEST };
    assert_eq!(landed, ("crosspond".to_owned(), abi::encode(&received)));
}

#[test]
fn a_claimed_blob_is_asked_of_its_link_until_blobs_holds_it() {
    let asking = calls_until_a_proof_or_the_end::<Delivers>(None);
    assert_eq!(targets(&asking), [PLACEMENT, QUERY, LOCK, LOCK, PROVE]);
    let proving: Prove = abi::decode(&asking[4].1).unwrap();
    assert_eq!(proving.rows.len(), 1);
    assert_eq!(proving.rows[0].key, carriage_key(REQUEST));
    assert_eq!(proving.rows[0].value, Some(abi::encode(&claimed())));
    let brought = calls_until_a_proof_or_the_end::<Delivers>(held(LEN));
    assert_eq!(targets(&brought), [PLACEMENT, QUERY]);
}
