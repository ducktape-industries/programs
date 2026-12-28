//! compute as the runner of a CI program's checks, over a stand-in for that program that keeps what
//! compute tells it and when its call ended.
use abi::open::Later;
use forge_ci_contract::Op as Said;
use forge_ci_contract::runner::{
    Asked, Branch, Cache, CheckOffer, CheckOutput, Ended, From, Input, Keep,
};

use super::*;

const CHECKER: &str = "checker";
const HELD_NO_MORE: u64 = 99;

const TOLD: Item<Vec<Said>> = Item::new("told");
const LET_GO: Item<Answers> = Item::new("let-go");

/// `Hand` offers a check, one no computer here can take where its number is past 100, and `Rerun`
/// withdraws one by what ci heard of it: the address compute claimed it at, or none.
struct Checker;

impl Program for Checker {
    const NAME: &'static str = CHECKER;
    type Op = Said;
    type Query = ();
    type Reply = (Vec<Said>, Answers);

    fn query(ctx: &QueryCtx, (): ()) -> Result<(Vec<Said>, Answers), Error> {
        let told = TOLD.get(ctx)?.unwrap_or_default();
        Ok((told, LET_GO.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Checker {
    async fn execute(ctx: Ctx, said: Said) -> Result<(), Error> {
        let mut told = TOLD.get(&ctx)?.unwrap_or_default();
        let asked = match said {
            Said::Hand { check } => Asked::Offered(check_of(check).into()),
            Said::Rerun { check } => Asked::Withdrawn {
                check,
                at: claimed_at(&told, check),
            },
            Said::Claim { check, .. } | Said::Report { check, .. } if check == HELD_NO_MORE => {
                return Err(not_found("no such check"));
            }
            said => {
                told.push(said);
                TOLD.put(&ctx, &told);
                return Ok(());
            }
        };
        let payload = [TAKES_CHECKS.to_vec(), abi::encode(&asked)].concat();
        let answer = ctx.call_raw(PROGRAM, payload).await;
        let mut answers = LET_GO.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        LET_GO.put(&ctx, &answers);
        Ok(())
    }
}

fn claimed_at(told: &[Said], id: u64) -> Option<String> {
    told.iter().find_map(|said| match said {
        Said::Claim { check, at } if *check == id => at.clone(),
        _ => None,
    })
}

const OF_A_MERGE_LINE: u64 = 7;

fn check_of(check: u64) -> CheckOffer {
    let nowhere = check > 100;
    CheckOffer {
        check,
        repo: "notes".into(),
        commit: "c0".repeat(20),
        workflow: "gates.toml".into(),
        job: "tests".into(),
        attempt: 1,
        runs_on: Vec::new(),
        toolchain: nowhere.then(|| "rust-0".to_owned()),
        folder: "notes".into(),
        steps: vec!["cargo test".into(), "echo 'done'".into()],
        env: vec![("LEVEL".into(), "2".into())],
        inputs: vec![
            Input {
                path: "notes".into(),
                from: From::Forge {
                    repo: "notes".into(),
                    commit: "c0".repeat(20),
                    depth: 2,
                    beside: Some(Branch {
                        name: "main".into(),
                        commit: "b0".repeat(20),
                        depth: 1,
                    }),
                },
            },
            Input {
                path: "needs/build/code".into(),
                from: From::Blob(abi::BlobId::Sha256([1; 32])),
            },
            Input {
                path: "seed".into(),
                from: From::Files {
                    path: "/shared/seed".into(),
                },
            },
        ],
        keep: "/home/checker/checks/tests-1".into(),
        outputs: Keep::Blobs {
            kind: Some("program".into()),
        },
        cache: Cache {
            line: "notes/gates/tests main".into(),
            writes: true,
        },
        ahead: true,
        first: Later(check == OF_A_MERGE_LINE),
    }
}

fn with_checker() -> MockChain {
    let World { mut chain, .. } = world();
    chain.seat::<files::Files>(files::PROGRAM);
    super::inputs::written(&chain, "/shared/seed", "seed");
    chain.seat_awaiting::<Checker>(CHECKER);
    registered(&chain, CHECKER);
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    chain
}

fn checker(chain: &MockChain, said: Said) {
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), CHECKER, &said)
        .unwrap();
}

fn told(chain: &MockChain) -> (Vec<Said>, Answers) {
    chain.query(CHECKER, &()).unwrap()
}

fn claim(check: u64, run: u64) -> Said {
    Said::Claim {
        check,
        at: Some(format!("@{PROGRAM}/run/{run}")),
    }
}

#[test]
fn the_bytes_a_ci_program_puts_before_a_check_are_the_check_ops() {
    let withdrawn = Asked::Withdrawn { check: 1, at: None };
    let called = [TAKES_CHECKS.to_vec(), abi::encode(&withdrawn)].concat();
    assert_eq!(called, abi::encode(&Op::Check(withdrawn)));
}

#[test]
fn a_merge_lines_check_goes_first_and_another_someone_waits_on_goes_ahead() {
    let chain = with_checker();
    let said = [OF_A_MERGE_LINE, 8].map(|check| {
        checker(&chain, Said::Hand { check });
        let run = check - OF_A_MERGE_LINE + 1;
        let Some(State::Handed { call, .. }) = state(&chain, run) else {
            panic!("run {run} is handed")
        };
        let run: Run = abi::decode(&call.ask).unwrap();
        let body: Value = serde_json::from_slice(&run.body).unwrap();
        (body["turn"].clone(), body["ahead"].clone())
    });
    let first = (Value::from("first"), Value::Null);
    let ahead = (Value::Null, Value::from(true));
    assert_eq!(said, [first, ahead]);
}

#[test]
fn a_check_is_one_run_claimed_as_it_is_taken_and_reported_as_it_ends() {
    let chain = with_checker();
    checker(&chain, Said::Hand { check: 7 });
    let (said, let_go) = told(&chain);
    assert_eq!(said, [claim(7, 1)]);
    assert!(
        let_go.is_empty(),
        "the call stays open while compute has it"
    );
    assert_eq!(handed(&chain, 1), Some(NODE));

    let Some(State::Handed { call, .. }) = state(&chain, 1) else {
        panic!("run 1 is handed")
    };
    let run: Run = abi::decode(&call.ask).unwrap();
    assert_eq!(run.keep, "/home/checker/checks/tests-1");
    let body: Value = serde_json::from_slice(&run.body).unwrap();
    let script = "set -e\nexport NEEDS=\"$WORK/needs\"\ncd \"$WORK\"/'notes'\n\
                  printf '%s\\n' '$ cargo test'\ncargo test\n\
                  printf '%s\\n' '$ echo '\\''done'\\'''\necho 'done'\n";
    let checkout = serde_json::json!({
        "repo": "notes", "commit": "c0".repeat(20), "depth": 2,
        "target": {"branch": "main", "commit": "b0".repeat(20), "depth": 1},
    });
    let seed = chain.put_blob(files::CHUNK, b"seed".to_vec()).unwrap();
    let seed = [serde_json::json!({ "sha256": abi::hex(seed.digest()) })];
    let expected = serde_json::json!({
        "command": ["sh", "-c", script],
        "env": {"LEVEL": "2"},
        "inputs": [
            {"path": "notes", "forge": checkout},
            {"path": "needs/build/code", "blob": {"sha256": "01".repeat(32)}},
            {"path": "seed", "chunks": seed},
        ],
        "keep": {"outputs": "blobs", "kind": "program"},
        "label": "check 7 notes/gates/tests",
        "cache": {"line": "notes/gates/tests main", "writes": true},
        "turn": "first",
    });
    assert_eq!(body, expected);

    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    assert_eq!(told(&chain).0, [claim(7, 1)], "no beat is told");

    let blob = CheckOutput {
        path: "code.wasm".into(),
        blob: abi::BlobId::Sha256([2; 32]),
        size: 9,
    };
    let kept = KeptFiles {
        outcome: Outcome::Failed,
        exit_code: Some(101),
        line: "exit code 101".into(),
        tail: String::new(),
        files: Vec::new(),
        outputs: vec![crate::Output {
            path: blob.path.clone(),
            blob: blob.blob,
            size: blob.size,
        }],
    };
    let sent = Op::KeptFiles {
        id: 1,
        events: 1,
        kept,
    };
    from_the_node(&chain, &sent).unwrap();

    let (said, let_go) = told(&chain);
    let [
        _,
        Said::Report {
            check,
            ended,
            summary,
            outputs,
            ..
        },
    ] = &said[..]
    else {
        panic!("a claim and one report, not {said:?}")
    };
    assert_eq!((*check, *ended), (7, Ended::Failed));
    assert!(
        summary.starts_with("run 1 ended on node 070707070707: exit code 101"),
        "{summary}"
    );
    assert_eq!(outputs, &[blob]);
    assert!(
        held(&chain).is_empty(),
        "the CI program holds what its check put"
    );
    assert_eq!(let_go.len(), 1, "the call ends once it is reported");
    assert!(state(&chain, 1).is_none());
}

#[test]
fn a_check_an_earlier_build_claimed_as_it_was_queued_is_not_claimed_again() {
    let chain = with_checker();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    for check in 7..=9 {
        checker(&chain, Said::Hand { check });
    }
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for (of, run) in RUN_OF.all(&ctx).unwrap() {
        RUN_OF.remove(&ctx, &of);
        UNCLAIMED.remove(&ctx, &run);
    }
    checker(&chain, claim(8, 2));
    checker(&chain, claim(9, 3));
    let claimed = [claim(7, 1), claim(8, 2), claim(9, 3)];

    checker(&chain, Said::Rerun { check: 7 });
    assert_eq!(handed(&chain, 2), Some(NODE));
    assert_eq!(told(&chain).0, claimed);
    checker(&chain, Said::Rerun { check: 9 });
    assert_eq!(state(&chain, 3), None, "its address finds its run");
}

fn reports(chain: &MockChain) -> Vec<(u64, Ended, String)> {
    let reported = told(chain).0.into_iter().filter_map(|said| match said {
        Said::Report {
            check,
            ended,
            summary,
            ..
        } => Some((check, ended, summary)),
        _ => None,
    });
    reported.collect()
}

#[test]
fn a_check_is_claimed_once_as_a_node_is_first_handed_it() {
    let chain = with_checker();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    checker(&chain, Said::Hand { check: 7 });
    checker(&chain, Said::Hand { check: 8 });
    assert_eq!(told(&chain).0, [claim(7, 1)], "run 2 waits for a place");

    chain.at(2, 0);
    let given_back = Op::Requeue {
        id: 1,
        why: "the halo restarted".into(),
    };
    from_the_node(&chain, &given_back).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(told(&chain).0, [claim(7, 1)], "the check goes on");

    checker(&chain, Said::Rerun { check: 7 });
    assert_eq!(told(&chain).0, [claim(7, 1), claim(8, 2)]);
}

#[test]
fn a_run_that_ends_unwithdrawn_is_reported_with_the_reason_whatever_ended_it() {
    let chain = with_checker();
    for check in 7..=10 {
        checker(&chain, Said::Hand { check });
    }
    chain.at(2, 0);
    let why = serde_json::json!({ "run": 1, "error": "no such toolchain" }).to_string();
    let refused = Event {
        id: 1,
        seq: 0,
        data: stream::event("refused", &why),
    };
    from_the_node(&chain, &Op::Events(vec![refused])).unwrap();
    let end = |id, events, end| Op::End { id, events, end };
    let complete = || End::Complete(stream::end());
    from_the_node(&chain, &end(1, 1, complete())).unwrap();
    let killed = End::Cut("the halo was killed".into());
    from_the_node(&chain, &end(2, 0, killed)).unwrap();
    from_the_node(&chain, &end(3, 0, complete())).unwrap();
    let stopped = Op::KeptFiles {
        id: 4,
        events: 0,
        kept: KeptFiles {
            outcome: Outcome::Cancelled,
            exit_code: None,
            line: "its computer stopped it".into(),
            tail: String::new(),
            files: Vec::new(),
            outputs: Vec::new(),
        },
    };
    from_the_node(&chain, &stopped).unwrap();

    let whys = [
        "no such toolchain",
        "the halo was killed",
        "its node said nothing of how it ended",
        "its computer stopped it",
    ];
    let reports = reports(&chain);
    assert_eq!(reports.len(), whys.len(), "{reports:?}");
    for ((check, ended, summary), (of, why)) in reports.iter().zip((7..).zip(whys)) {
        assert_eq!((*check, *ended), (of, Ended::Errored));
        assert!(summary.contains(why), "{summary}");
    }
    assert_eq!(told(&chain).1.len(), whys.len(), "each call ends as well");
}

#[test]
fn a_check_its_program_holds_no_more_ends_and_frees_its_place() {
    let chain = with_checker();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    for check in [HELD_NO_MORE, 7] {
        checker(&chain, Said::Hand { check });
    }
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    ends(&chain, 1);
    assert!(state(&chain, 1).is_none());
    assert_eq!(told(&chain).0, [claim(7, 2)]);
}

#[test]
fn a_check_where_no_computer_offers_waits_and_that_is_said_at_once() {
    let chain = with_checker();
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    checker(&chain, Said::Hand { check: 7 });
    let [Said::Untaken { check: 7, why }] = &told(&chain).0[..] else {
        panic!("it says once that nobody offers: {:?}", told(&chain));
    };
    assert!(
        why.starts_with("no computer of this network runs checks"),
        "{why}"
    );

    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(told(&chain).0.last(), Some(&claim(7, 1)));
}

#[test]
fn a_check_no_computer_offered_takes_waits_and_what_it_waits_for_is_said_at_once() {
    let chain = with_checker();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], true))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    checker(&chain, Said::Hand { check: 7 });
    let [Said::Untaken { check: 7, why }] = &told(&chain).0[..] else {
        panic!("it says once that none takes it: {:?}", told(&chain));
    };
    assert!(why.starts_with("no computer offered now takes"), "{why}");
    assert!(!why.contains("opens it"), "{why}");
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
fn a_check_a_computer_kept_for_some_accounts_could_run_names_the_vote_that_opens_it() {
    let chain = with_checker();
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    let its_owners_alone = halo::Op::Attach {
        node: NODE.to_vec(),
        attached: false,
    };
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            halo::PROGRAM,
            &its_owners_alone,
        )
        .unwrap();
    checker(&chain, Said::Hand { check: 7 });
    let [Said::Untaken { check: 7, why }] = &told(&chain).0[..] else {
        panic!("it says once that none takes it: {:?}", told(&chain));
    };
    let attach = json!({ "attach": { "node": abi::hex(&NODE), "attached": true } });
    let after = format!(
        "{}, once its owner lets the chain place there with {attach}.",
        opens(&chain, NODE)
    );
    assert!(why.contains(&after), "{why}");

    let mut kept = offer(&[&halo::node_label(&RESERVED)], true);
    kept.terms.callers = Some(vec![1]);
    offered(&chain, OTHER_KEY, RESERVED, Some(kept)).unwrap();
    checker(&chain, Said::Hand { check: 8 });
    let [_, Said::Untaken { check: 8, why }] = &told(&chain).0[..] else {
        panic!("it says once that none takes it: {:?}", told(&chain));
    };
    let at_once = format!("{}.", opens(&chain, RESERVED));
    assert!(why.contains(&at_once), "{why}");

    let opened = offer(&[&halo::node_label(&RESERVED)], false);
    offered(&chain, OTHER_KEY, RESERVED, Some(opened)).unwrap();
    let told = told(&chain).0;
    assert!(told.contains(&claim(7, 1)), "{told:?}");
    assert!(told.contains(&claim(8, 2)), "{told:?}");
}

#[test]
fn a_check_no_offer_can_run_is_refused_unclaimed_with_the_reason() {
    let chain = with_checker();
    checker(&chain, Said::Hand { check: 101 });
    let (said, let_go) = told(&chain);
    assert!(said.is_empty());
    let [refused] = let_go.try_into().unwrap();
    let why = refused.unwrap_err().message;
    assert!(why.contains("rust-0"), "{why}");
}

#[test]
fn a_withdrawn_check_cancels_its_run_claimed_or_not_and_reports_nothing() {
    let chain = with_checker();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    checker(&chain, Said::Hand { check: 7 });
    checker(&chain, Said::Hand { check: 8 });
    checker(&chain, Said::Rerun { check: 8 });
    checker(&chain, Said::Rerun { check: 7 });
    assert_eq!([state(&chain, 1), state(&chain, 2)], [None, None]);

    let (said, let_go) = told(&chain);
    assert_eq!(said, [claim(7, 1)]);
    let (withdrawn, handed): (Answers, Answers) = let_go.into_iter().partition(Result::is_ok);
    assert_eq!((withdrawn.len(), handed.len()), (2, 2));

    checker(&chain, Said::Rerun { check: 8 });
    let (_, let_go) = told(&chain);
    let unknown = let_go.last().unwrap().as_ref().unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
}
