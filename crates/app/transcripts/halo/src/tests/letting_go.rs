//! What a run left, let go of over the blobs program itself, with the one validator that holds it.
use abi::BlobId;
use abi::role::halo::{LAND, QUERY, QueryAsk};
use blob::contract::{Entry, Op, Query, Reply};
use blob::parts::KIND;
use blobs::Blobs;
use program::{Awaiting, Ctx, Error, MockHost, Program, ProgramId, QueryCtx};
use valset::{Genesis, Member, QueryPolicy, Valset};

const VALIDATOR: [u8; 32] = [7; 32];

struct LetsGo;

impl Program for LetsGo {
    const NAME: &'static str = transcripts::PROGRAM;
    type Op = Vec<BlobId>;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for LetsGo {
    async fn execute(ctx: Ctx, logs: Vec<BlobId>) -> Result<(), Error> {
        crate::hosted::let_go(&ctx, logs).await;
        Ok(())
    }
}

fn custody() -> MockHost {
    let genesis = Genesis {
        validators: vec![Member {
            key: VALIDATOR.to_vec(),
            address: None,
            halo: "node.example.org:9100".into(),
        }],
        member_cap: 1,
        queries: QueryPolicy::Signed,
    };
    let seated = MockHost::default();
    let founding = seated.exec(MockHost::env(valset::PROGRAM).root());
    Valset::init(&founding, &abi::encode(&genesis)).unwrap();
    let host = MockHost::default();
    host.sibling::<Valset>(valset::PROGRAM, &seated);
    host
}

fn landed(custody: &MockHost, op: Op) -> Result<Vec<u8>, Error> {
    Blobs::execute(&custody.exec(MockHost::env(blobs::PROGRAM)), op)?;
    Ok(custody.take_output())
}

fn asked(custody: &MockHost, query: Query) -> Result<Reply, Error> {
    Blobs::query(&custody.query(MockHost::env(blobs::PROGRAM)), query)
}

fn left(custody: &MockHost, bodies: &[&str]) -> Vec<BlobId> {
    let entry = |body: &&str| Entry::of(&blob::frame(KIND, body.as_bytes()).unwrap()).unwrap();
    let blobs: Vec<Entry> = bodies.iter().map(entry).collect();
    let ids = blobs.iter().map(|entry| entry.id).collect();
    let bundle = landed(custody, Op::Put { blobs }).unwrap();
    let bundle = abi::decode(&bundle).unwrap();
    let validator = MockHost::env(blobs::PROGRAM).signed(VALIDATOR, None);
    Blobs::execute(&custody.exec(validator), Op::Receipt { bundle }).unwrap();
    ids
}

#[test]
fn all_a_run_left_is_let_go_of_by_its_log_and_what_another_run_left_stays_held() {
    let custody = custody();
    let heard = left(&custody, &["the log of a hearing", "what was said"]);
    let built = left(&custody, &["the log of a build", "what was built"]);
    let held = |blob: &BlobId| {
        let holding = asked(&custody, Query::Held { blob: *blob }).unwrap();
        matches!(holding, Reply::Held(Some(_)))
    };
    assert!(heard.iter().chain(&built).all(held));
    let (ran, _) = MockHost::default().run_placed::<LetsGo>(&vec![heard[0]], |call| {
        let (program, answer) = match call.target.as_str() {
            QUERY => {
                let ask: QueryAsk = abi::decode(&call.payload).unwrap();
                let query = abi::decode(&ask.query).unwrap();
                let answer = asked(&custody, query).map(|reply| abi::encode(&reply));
                (ask.program, answer)
            }
            LAND => {
                let (program, op): (ProgramId, Vec<u8>) = abi::decode(&call.payload).unwrap();
                (program, landed(&custody, abi::decode(&op).unwrap()))
            }
            other => panic!("letting go called {other}"),
        };
        assert_eq!(program.as_str(), blobs::PROGRAM);
        answer
    });
    ran.unwrap();
    assert!(!heard.iter().any(held));
    assert!(built.iter().all(held));
}
