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
    SendOn { n: u64, op: Vec<u8> },
    StopSentOn { n: u64 },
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
            Does::SendOn { n, op } => {
                match pending_trait::named(&ctx, &PROGRAM.to_owned(), told_as(n), &op) {
                    Some(named) => ctx.call_raw(PROGRAM, named.bytes()).await,
                    None => Err(invalid("it is no op a name is given to")),
                }
            }
            Does::StopSentOn { n } => {
                let name = told_as(n);
                let stop = withdrawal(Delivery::Named { name });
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

fn sends_on(chain: &MockChain, n: u64, deliver: Vec<u8>) {
    let run = Op::Run {
        body: br#"{"command":["make"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 0,
        keep: "/home/asker/runs/1".into(),
        deliver,
        wait: None,
        unclaimed: None,
    };
    let op = abi::encode(&run);
    does(chain, &Does::SendOn { n, op });
}

#[test]
fn a_run_sent_on_for_whoever_wrote_it_answers_how_it_ended_though_its_computer_gave_it_back() {
    let chain = with_asker();
    sends_on(&chain, 7, Vec::new());
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    let requeue = Op::Requeue {
        id: 1,
        why: "the halo restarted while this run ran".into(),
    };
    from_the_node(&chain, &requeue).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE), "it is handed again");

    chain.at(3, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    let kept = KeptFiles {
        outcome: Outcome::Failed,
        exit_code: Some(101),
        line: "exit code 101".into(),
        tail: String::new(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    let ended = Op::KeptFiles {
        id: 1,
        events: 1,
        kept,
    };
    from_the_node(&chain, &ended).unwrap();

    let (words, answers) = said(&chain);
    assert!(words.is_empty(), "it is told nothing on the way: {words:?}");
    let [answered] = answers.try_into().unwrap();
    let response: Response = abi::decode(&answered.unwrap()).unwrap();
    let ended: Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(
        (&ended["run"], &ended["outcome"], &ended["exit_code"]),
        (&json!(1), &json!("failed"), &json!(101))
    );
}

#[test]
fn a_run_sent_on_is_stopped_by_its_name_and_one_that_hands_events_takes_no_name() {
    let chain = with_asker();
    sends_on(&chain, 7, Vec::new());
    sends_on(&chain, 8, Vec::new());
    assert_eq!(handed(&chain, 1), Some(NODE));
    does(&chain, &Does::StopSentOn { n: 7 });
    assert_eq!(state(&chain, 1), None);
    assert_eq!(handed(&chain, 2), Some(NODE), "the place it left is taken");
    does(&chain, &Does::StopSentOn { n: 8 });
    assert_eq!(state(&chain, 2), None);

    sends_on(&chain, 9, told_as(9));
    let (_, answers) = said(&chain);
    let unnamed = answers.last().unwrap().as_ref().unwrap_err();
    assert_eq!(unnamed.code, code::INVALID_INPUT);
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

fn once_the_vote_sends(node: [u8; 32]) -> String {
    let sends = json!({ "send_work": {
        "node": abi::hex(&node),
        "program": PROGRAM,
        "sends": true,
    } });
    let label = halo::node_label(&node);
    format!(
        "either the run names its label {label} or the validators' vote sends it the runs that name no computer with halo's op {sends}."
    )
}

#[test]
fn a_run_that_waits_names_the_op_by_which_a_computer_its_owner_rules_would_take_it() {
    let chain = with_asker();
    let named = offer(&["host=a"], true);
    offered(&chain, OWNER_KEY, NODE, Some(named)).unwrap();
    let why = waits_for(&chain, 6);
    assert!(why.starts_with("no computer offered now takes"), "{why}");
    assert!(!why.contains("takes it once"), "{why}");

    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    let mut kept = offer(&[&halo::node_label(&NODE)], true);
    kept.terms.callers = Some(vec![1]);
    offered(&chain, OWNER_KEY, NODE, Some(kept)).unwrap();
    let why = waits_for(&chain, 7);
    let node = abi::hex(&NODE);
    let lets_it_in = format!(
        r#"in with halo's op {{"place":{{"node":"{node}","program":"{PROGRAM}","does":[],"callers":{{"named":["#
    );
    let both = why.split_once(&lets_it_in);
    let (_, then) = both.unwrap_or_else(|| panic!("{why}"));
    let sends = format!("]}}}}}}, and {}", once_the_vote_sends(NODE));
    assert!(then.contains(&sends), "{why}");

    let opened = offer(&[&halo::node_label(&RESERVED)], true);
    offered(&chain, OTHER_KEY, RESERVED, Some(opened)).unwrap();
    let why = waits_for(&chain, 8);
    let alone = format!(
        "Computer {} takes it once {}",
        abi::hex(&RESERVED),
        once_the_vote_sends(RESERVED)
    );
    assert!(why.contains(&alone), "{why}");

    let sent = offer(&[&halo::node_label(&RESERVED)], false);
    offered(&chain, OTHER_KEY, RESERVED, Some(sent)).unwrap();
    assert_eq!(handed(&chain, 2), Some(RESERVED));
    assert_eq!(handed(&chain, 3), Some(RESERVED));
}
