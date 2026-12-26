//! A sign-in page opened on the node: it starts from the program the node keeps, and Google's newest is
//! fetched for the next one only after the page went out, so nobody waits for it.
use abi::role::halo::{
    Ended, LANE, LaneAsk, PROCESS, ProcessAsk, SECRETS, SecretAsk, Started, StreamId, Waited,
};
use contract::handed;
use contract::sign_in::{Answer, Given, Request};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx};

use crate::sign_in;

const PAGE: &str = "https://sign-in.example/page";
const KEPT: &str = "/node/antigravity/program";

struct Asked;

impl Program for Asked {
    const NAME: &'static str = contract::PROGRAM;
    type Op = StreamId;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Asked {
    async fn execute(ctx: Ctx, stream: StreamId) -> Result<(), Error> {
        sign_in::asked(&ctx, &[1; 32], stream).await
    }
}

fn ran(said: &str) -> Vec<u8> {
    abi::encode(&Ended {
        exit_code: Some(0),
        signal: None,
        stdout: said.as_bytes().to_vec(),
        stderr: Vec::new(),
    })
}

fn opening(program: &str) -> (Answer, Vec<String>) {
    let host = MockHost::placed();
    let mut steps = Vec::new();
    let mut answer = None;
    let mut unread = Some(abi::encode(&Request { sealed: Vec::new() }));
    let given = Given::Open {
        provider: handed::PROVIDER.to_owned(),
        way: handed::WAY.to_owned(),
    };
    let (done, _) = host.run_placed::<Asked>(&7_u64, |call| match call.target.as_str() {
        LANE => match abi::decode(&call.payload).unwrap() {
            LaneAsk::Read { .. } => Ok(unread.take().unwrap_or_default()),
            LaneAsk::Write { bytes, .. } => {
                steps.push("answered".to_owned());
                answer = Some(abi::decode(&bytes).unwrap());
                Ok(Vec::new())
            }
            LaneAsk::Finish { .. } => Ok(Vec::new()),
            other => panic!("{other:?}"),
        },
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Open { .. } => Ok(abi::encode(&abi::encode(&given))),
            SecretAsk::Random { len } => Ok(abi::encode(&vec![7_u8; usize::from(len)])),
            other => panic!("{other:?}"),
        },
        PROCESS => match abi::decode(&call.payload).unwrap() {
            ProcessAsk::RunIn { env, argv } => {
                assert_eq!(env.scope.folder, "antigravity/program");
                steps.push(argv[3].clone());
                Ok(ran(match argv[3].as_str() {
                    "program" => program,
                    _ => r#"{"ready":null}"#,
                }))
            }
            ProcessAsk::AskingIn { env, argv, .. } => {
                let reads = env.scope.opened.iter();
                let reads = reads.map(|opened| (opened.path.as_str(), opened.writable));
                assert_eq!(reads.collect::<Vec<_>>(), [(KEPT, false)]);
                steps.push(argv[3..].join(" "));
                Ok(abi::encode(&Started {
                    id: 1,
                    pid: 1,
                    log: None,
                }))
            }
            ProcessAsk::NextIn { .. } => {
                let asked = serde_json::json!({ "query": { "query": { "opened": PAGE } } });
                Ok(abi::encode(&Waited::Asked {
                    ask: "1".to_owned(),
                    body: asked.to_string().into_bytes(),
                }))
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other}"),
    });
    done.unwrap();
    (answer.expect("the ask is answered"), steps)
}

#[test]
fn a_page_opens_from_the_kept_program_and_the_newest_is_fetched_once_it_went_out() {
    let (answer, steps) = opening(&format!(r#"{{"program":"{KEPT}"}}"#));
    assert!(matches!(answer, Answer::Opened { url, .. } if url == PAGE));
    let login = format!("login {KEPT}");
    assert_eq!(steps, ["program", &login, "answered", "renew"]);
}

#[test]
fn a_program_that_could_not_be_fetched_is_said_and_opens_no_page() {
    let (answer, steps) = opening(r#"{"failed":"no room on the disk"}"#);
    assert_eq!(answer, Answer::Failed("no room on the disk".to_owned()));
    assert_eq!(steps, ["program", "answered", "renew"]);
}
