//! A request of several ops: what it takes, the one `$bulk` op its link's Approve sends, how one
//! answer closes it, and the shape a reader of an older `Target` meets.
use ::program::preview::PreviewBody;
use ::program::{MockChain, code};

use super::{
    ASKER, ORTHORY, TASK, actions, answer, answered, approval, ask, chain, signed, status,
};
use crate::{Answered, Op, PROGRAM, ProgramOp, Query, Reply, State, Target, Tone};

fn op(program: &str, payload: u8) -> ProgramOp {
    ProgramOp {
        program: program.into(),
        payload: vec![payload],
    }
}

fn several() -> Target {
    Target::Ops(vec![op("files", 1), op("forge", 2), op("files", 3)])
}

fn refused(chain: &MockChain, ops: Vec<ProgramOp>) -> String {
    let asked = Op::AskFrom {
        target: Target::Ops(ops),
        why: String::new(),
        signers: vec![ORTHORY],
        from: TASK.into(),
    };
    let refused = chain.submit(signed(ASKER), PROGRAM, &asked);
    refused.unwrap_err().code
}

#[test]
fn approve_sends_every_op_and_ran_as_one_op_kept_all_or_none() {
    let chain = chain();
    let n = ask(&chain, several(), vec![ORTHORY]);
    let offered = actions(&chain, n, ORTHORY);
    let labels: Vec<&str> = offered.iter().map(|it| it.label.as_str()).collect();
    assert_eq!(labels, ["Approve", "Decline"]);
    let [send] = offered[0].sends.as_slice() else {
        panic!("one op: {offered:?}");
    };
    assert_eq!(send.program, abi::bulk::PROGRAM);
    let bulk: abi::bulk::Bulk = abi::decode(&send.op).unwrap();
    let steps: Vec<(String, Vec<u8>)> = (bulk.steps.into_iter())
        .map(|step| (step.target, step.payload))
        .collect();
    assert_eq!(
        steps,
        [
            ("files".into(), vec![1]),
            ("forge".into(), vec![2]),
            ("files".into(), vec![3]),
            (PROGRAM.into(), abi::encode(&Op::Ran { n })),
        ]
    );
}

#[test]
fn one_answer_closes_it_whole() {
    let chain = chain();
    let ran = ask(&chain, several(), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Ran { n: ran }).unwrap();
    assert_eq!(answered(&chain, ran), [(ORTHORY, Answered::Ran)]);
    assert_eq!(approval(&chain, ran).state, State::Closed);
    assert_eq!(status(&chain, ran), Some(("Approved".into(), Tone::Good)));
    let declined = ask(&chain, several(), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Decline { n: declined }).unwrap();
    let danger = Some(("Declined".into(), Tone::Danger));
    assert_eq!(status(&chain, declined), danger);
}

#[test]
fn it_names_at_least_one_op_and_none_of_approvals_own() {
    let chain = chain();
    assert_eq!(refused(&chain, Vec::new()), code::INVALID_INPUT);
    let hidden = ProgramOp {
        program: PROGRAM.into(),
        payload: abi::encode(&Op::Ran { n: 1 }),
    };
    let mixed = vec![op("files", 1), hidden];
    assert_eq!(refused(&chain, mixed), code::INVALID_INPUT);
}

#[test]
fn its_preview_says_how_many_ops_of_which_programs() {
    let chain = chain();
    let n = ask(&chain, several(), vec![ORTHORY]);
    let asked = Query::LinkPreview {
        path: vec![n.to_string()],
        lines: 5,
    };
    let Reply::LinkPreview(Some(preview)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a preview of request {n}");
    };
    let words = "3 ops run as one, kept all or none: files, forge";
    assert_eq!(preview.body, PreviewBody::Words(words.into()));
}

#[test]
fn targets_only_append() {
    let kinds = ["Op", "Vote", "Choice", "Ops", "Decision"];
    assert_eq!(describe::variants::<Target>(), &kinds[..4]);
    assert_eq!(describe::variants::<crate::Subject>(), kinds);
    assert_eq!(abi::encode(&Target::Ops(Vec::new())), [3, 0, 0, 0, 0]);
}
