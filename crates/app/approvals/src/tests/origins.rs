//! Where a request came from: that no request but a program's own choice is asked without it, what
//! names it, and the first line of a why as the request's name.
use ::program::within::Sealed;
use ::program::{MockChain, code};

use super::{
    ASKER, ORTHORY, PROGRAM, TASK, ask, asked_choice, chain, from_probe, probe, signed, waiting_for,
};
use crate::{Op, PageRequest, ProgramOp, Query, Reply, Target};

const WHY: &str = "tech may write in your notes folder\n\nYou asked for the minutes there.\n  You can take it back at any time.";

fn asked_from(from: &str) -> Op {
    Op::AskFrom {
        target: probe(),
        why: WHY.into(),
        signers: vec![ORTHORY],
        from: from.into(),
    }
}

fn origins(chain: &MockChain, paths: &[&[&str]]) -> Vec<Option<String>> {
    let path = |path: &&[&str]| path.iter().map(|part| part.to_string()).collect();
    let asked = Query::LinkOrigins(::store::labels::LinkPreviews {
        paths: paths.iter().map(path).collect(),
        page: PageRequest::first(paths.len() as u64),
    });
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkOrigins(page) => page.items.into_iter().map(|(_, from)| from).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_request_asked_without_its_origin_is_refused_and_told_which_op_takes_it() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let several = Target::Ops(vec![ProgramOp {
        program: "probe".into(),
        payload: vec![1],
    }]);
    for target in [probe(), vote, several] {
        let asked = Op::Ask {
            target,
            why: WHY.into(),
            signers: vec![ORTHORY],
        };
        let refused = chain.submit(signed(ASKER), PROGRAM, &asked).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
        assert!(refused.message.contains("ask_from"), "{refused:?}");
    }
    assert!(waiting_for(&chain, ORTHORY).is_empty());
}

#[test]
fn an_origin_is_the_link_of_one_thing_in_a_program() {
    let chain = chain();
    let program_alone = "duck://example-0a1b2c3d/@ducktape-industries/task";
    for from in ["", "task 7", "https://example.com/7", program_alone] {
        let refused = chain.submit(signed(ASKER), PROGRAM, &asked_from(from));
        assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT, "{from}");
    }
    assert!(waiting_for(&chain, ORTHORY).is_empty());
    let elsewhere = "duck://other-99aabbcc/@ducktape-industries/pages/12";
    let asked = chain.submit(signed(ASKER), PROGRAM, &asked_from(elsewhere));
    let n: u64 = abi::decode(&asked.unwrap()).unwrap();
    let path = n.to_string();
    assert_eq!(origins(&chain, &[&[&path]]), [Some(elsewhere.to_owned())]);
}

#[test]
fn what_an_app_asks_may_come_from_a_programs_first_screen() {
    let chain = chain();
    let screen = "duck://example-0a1b2c3d/@ducktape-industries/connect";
    let asked_by_app = |from: &str| {
        let to_sign = approvals_trait::Op::AskToSign(approvals_trait::ToSign {
            target: approvals_trait::Target::Op {
                program: "probe".into(),
                op: vec![7],
            },
            why: WHY.into(),
            signers: vec![ORTHORY],
            from: from.into(),
        });
        let sealed = Sealed::of::<approvals_trait::Op>(&to_sign);
        chain.submit(signed(ORTHORY), PROGRAM, &sealed)
    };
    let n: u64 = abi::decode(&asked_by_app(screen).unwrap()).unwrap();
    let path = n.to_string();
    assert_eq!(origins(&chain, &[&[&path]]), [Some(screen.to_owned())]);
    let no_link = asked_by_app("connect").unwrap_err();
    assert_eq!(no_link.code, code::INVALID_INPUT);
}

#[test]
fn a_link_answers_its_requests_origin_and_nothing_for_a_choice_or_no_request() {
    let chain = chain();
    let asked = ask(&chain, probe(), vec![ORTHORY]).to_string();
    let choice = from_probe(&chain, &asked_choice("7")).unwrap();
    let choice = abi::decode::<u64>(&choice).unwrap().to_string();
    let paths: [&[&str]; 4] = [&[&asked], &[&choice], &["9"], &["waiting"]];
    let task = Some(TASK.to_owned());
    assert_eq!(origins(&chain, &paths), [task, None, None, None]);
}

#[test]
fn the_first_line_of_a_why_names_the_request_and_the_whole_of_it_is_kept() {
    let chain = chain();
    let asked = chain.submit(signed(ASKER), PROGRAM, &asked_from(TASK));
    let n: u64 = abi::decode(&asked.unwrap()).unwrap();
    let path = vec![n.to_string()];
    let named = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![path.clone()],
        page: PageRequest::default(),
    });
    let Reply::LinkPreviews(named) = chain.query(PROGRAM, &named).unwrap() else {
        panic!("the label of request {n}");
    };
    let label = format!("Approval {n}: tech may write in your notes folder");
    assert_eq!(named.items, [(path.clone(), Some(label))]);
    let preview = Query::LinkPreview { path, lines: 5 };
    let Reply::LinkPreview(Some(preview)) = chain.query(PROGRAM, &preview).unwrap() else {
        panic!("a preview of request {n}");
    };
    assert_eq!(preview.title, "tech may write in your notes folder");
    assert_eq!(waiting_for(&chain, ORTHORY)[0].why, WHY);
    let told: Vec<&str> = crate::lines(WHY).skip(1).collect();
    let under = [
        "You asked for the minutes there.",
        "You can take it back at any time.",
    ];
    assert_eq!(told, under);
}
