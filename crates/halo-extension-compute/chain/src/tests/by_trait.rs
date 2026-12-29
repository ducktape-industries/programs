//! compute asked by the `runner` trait, over a program that knows no more of it than that: what the
//! asker hears of its run, how it stops one, and who holds what the run put.
use pending_trait::withdrawal;
use runner_trait::Told;

use super::*;

const ASKER: &str = "asker";

const SAID: Item<Vec<(u64, Event)>> = Item::new("said");
const LET_GO: Item<Answers> = Item::new("let-go");

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Does {
    Ask { n: u64, job: Vec<u8> },
    Stop { n: u64 },
    Hear { n: u64, event: Event },
    StopUnawaited { n: u64 },
}

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Does;
    type Query = ();
    type Reply = (Vec<(u64, Event)>, Answers);

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        let said = SAID.get(ctx)?.unwrap_or_default();
        Ok((said, LET_GO.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, does: Does) -> Result<(), Error> {
        let answer = match does {
            Does::Hear { n, event } => {
                let mut said = SAID.get(&ctx)?.unwrap_or_default();
                said.push((n, event));
                SAID.put(&ctx, &said);
                return Ok(());
            }
            Does::StopUnawaited { n } => {
                let deliver = told_as(n);
                let stop = withdrawal(Delivery::Events { deliver });
                ctx.emit(PROGRAM, &stop, ::program::Reply::None);
                return Ok(());
            }
            Does::Ask { n, job } => {
                let run = runner_trait::Run {
                    job,
                    labels: Vec::new(),
                    keep: "/home/asker/runs/1".into(),
                    deliver: told_as(n),
                };
                runner_trait::run(&ctx, run).await.map(|()| Vec::new())
            }
            Does::Stop { n } => {
                let deliver = told_as(n);
                let stop = withdrawal(Delivery::Events { deliver });
                ctx.call_raw(PROGRAM, stop.bytes()).await
            }
        };
        let mut answers = LET_GO.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        LET_GO.put(&ctx, &answers);
        Ok(())
    }
}

fn told_as(n: u64) -> Vec<u8> {
    [vec![2], abi::encode(&n)].concat()
}

fn with_asker() -> MockChain {
    let roles = MockHost::roles_with(runner_trait::NAME, PROGRAM);
    let World { mut chain, .. } = founded(roles);
    chain.seat_awaiting::<Asker>(ASKER);
    registered(&chain, ASKER);
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    chain
}

fn does(chain: &MockChain, does: &Does) {
    let someone = Origin::Signed(OTHER_KEY.to_vec());
    chain.submit(someone, ASKER, does).unwrap();
}

fn asks(chain: &MockChain, n: u64, job: Value) {
    let job = job.to_string().into_bytes();
    does(chain, &Does::Ask { n, job });
}

fn said(chain: &MockChain) -> (Vec<(u64, Told)>, Answers) {
    let (said, answers): (Vec<(u64, Event)>, Answers) = chain.query(ASKER, &()).unwrap();
    let read = |event: Event| Told::read(&event.data).unwrap().expect("a word of a run");
    let said = said.into_iter().map(|(n, event)| (n, read(event)));
    (said.collect(), answers)
}

#[test]
fn a_run_says_it_is_accepted_and_where_it_is_then_how_it_ended_and_its_asker_holds_what_it_put() {
    let chain = with_asker();
    let keep = json!({ "outputs": "handed", "kind": "program" });
    asks(&chain, 7, json!({ "command": ["make"], "keep": keep }));
    let [(7, Told::Note(note))] = &said(&chain).0[..] else {
        panic!("one word as it is accepted: {:?}", said(&chain).0)
    };
    let accepted = note.accepted.as_ref().unwrap();
    assert_eq!(
        (accepted.at.as_deref(), &accepted.waits),
        (Some("@ducktape-industries/compute/run/1"), &None)
    );
    assert_eq!(handed(&chain, 1), Some(NODE));

    chain.at(2, 0);
    let blob = BlobId::Sha256([2; 32]);
    let kept = KeptFiles {
        outcome: Outcome::Failed,
        exit_code: Some(101),
        line: "exit code 101".into(),
        tail: String::new(),
        files: Vec::new(),
        outputs: vec![crate::Output {
            path: "code.wasm".into(),
            blob,
            size: 9,
        }],
    };
    let sent = Op::KeptFiles {
        id: 1,
        events: 0,
        kept,
    };
    from_the_node(&chain, &sent).unwrap();

    let (words, answers) = said(&chain);
    let Some((7, Told::Ended(ended))) = words.last() else {
        panic!("its end comes last: {words:?}")
    };
    assert_eq!(ended.outcome, Outcome::Failed);
    let put = ended.outputs.as_ref().unwrap();
    assert_eq!((put[0].path.as_str(), put[0].blob), ("code.wasm", Id(blob)));
    assert!(held(&chain).is_empty(), "its asker was handed it");
    assert_eq!(answers.len(), 1, "the call ends once the run is over");
}

#[test]
fn an_asker_stops_its_run_by_how_it_is_told_of_it_whether_a_node_has_it_or_not() {
    let chain = with_asker();
    asks(&chain, 7, json!({ "command": ["make"] }));
    asks(&chain, 8, json!({ "command": ["make"] }));
    assert_eq!(handed(&chain, 1), Some(NODE));
    does(&chain, &Does::Stop { n: 7 });
    assert_eq!(state(&chain, 1), None);
    assert_eq!(handed(&chain, 2), Some(NODE), "the place it left is taken");
    does(&chain, &Does::Stop { n: 8 });
    assert_eq!(state(&chain, 2), None);

    does(&chain, &Does::Stop { n: 8 });
    let (_, answers) = said(&chain);
    let over = answers.last().unwrap().as_ref().unwrap_err();
    assert_eq!(over.code, code::NOT_FOUND);
}

#[test]
fn an_asker_that_waits_for_no_answer_stops_its_run_whether_a_node_has_it_or_not() {
    let chain = with_asker();
    asks(&chain, 7, json!({ "command": ["make"] }));
    asks(&chain, 8, json!({ "command": ["make"] }));
    assert_eq!(handed(&chain, 1), Some(NODE));
    does(&chain, &Does::StopUnawaited { n: 8 });
    assert_eq!(state(&chain, 2), None, "it waited for a place");
    does(&chain, &Does::StopUnawaited { n: 7 });
    assert_eq!(state(&chain, 1), None, "a node had it");
}

#[test]
fn a_check_an_earlier_build_ran_is_told_of_as_a_run_from_the_upgrade_on() {
    use crate::migrate::{CHECK_OF, RUN_OF, UNCLAIMED, told_as_runs};
    let chain = with_asker();
    asks(&chain, 7, json!({ "command": ["make"] }));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let untold = Vec::new();
    halo_queue::redeliver(&ctx, 1, Delivery::Events { deliver: untold }).unwrap();
    CHECK_OF.put(&ctx, &1, &42);
    RUN_OF.put(&ctx, &(5, 42), &1);
    UNCLAIMED.insert(&ctx, &1);

    assert!(!told_as_runs(&ctx, 8).unwrap());
    let call = halo_queue::call_of(&ctx, 1).unwrap().unwrap();
    let deliver = [vec![16], abi::encode(&42u64)].concat();
    assert_eq!(call.delivery, Delivery::Events { deliver });
    assert!(CHECK_OF.all(&ctx).unwrap().is_empty());
    assert!(RUN_OF.all(&ctx).unwrap().is_empty());
}

fn waits_for(chain: &MockChain, n: u64) -> String {
    asks(chain, n, json!({ "command": ["make"] }));
    let words = said(chain).0;
    let Some((asked, Told::Note(note))) = words.last() else {
        panic!("one word as it is accepted: {words:?}")
    };
    assert_eq!(*asked, n);
    let accepted = note.accepted.as_ref().unwrap();
    accepted.waits.clone().expect("no computer takes it now")
}

fn opens(chain: &MockChain, node: [u8; 32]) -> String {
    let terms = json!({ "terms": { "id": slot_on(chain, &node), "terms": {
        "labels": [halo::node_label(&node)],
        "reserved": false,
        "callers": null,
    } } });
    format!("the validators' vote opens it to everyone with halo's op {terms}")
}

#[test]
fn a_run_a_computer_kept_for_some_accounts_could_take_names_the_vote_that_opens_it() {
    let chain = with_asker();
    let named = offer(&["host=a"], true);
    offered(&chain, OWNER_KEY, NODE, Some(named)).unwrap();
    let why = waits_for(&chain, 6);
    assert!(why.starts_with("no computer offered now takes"), "{why}");
    assert!(!why.contains("opens it"), "{why}");

    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    let its_owners_alone = halo::Op::Attach {
        node: NODE.to_vec(),
        attached: false,
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain
        .submit(owner, halo::PROGRAM, &its_owners_alone)
        .unwrap();
    let why = waits_for(&chain, 7);
    let attach = json!({ "attach": { "node": abi::hex(&NODE), "attached": true } });
    let after = format!(
        "{}, once its owner lets the chain place there with {attach}.",
        opens(&chain, NODE)
    );
    assert!(why.contains(&after), "{why}");

    let mut kept = offer(&[&halo::node_label(&RESERVED)], true);
    kept.terms.callers = Some(vec![1]);
    offered(&chain, OTHER_KEY, RESERVED, Some(kept)).unwrap();
    let why = waits_for(&chain, 8);
    let at_once = format!("{}.", opens(&chain, RESERVED));
    assert!(why.contains(&at_once), "{why}");

    let opened = offer(&[&halo::node_label(&RESERVED)], false);
    offered(&chain, OTHER_KEY, RESERVED, Some(opened)).unwrap();
    assert_eq!(handed(&chain, 2), Some(RESERVED));
    assert_eq!(handed(&chain, 3), Some(RESERVED));
}
