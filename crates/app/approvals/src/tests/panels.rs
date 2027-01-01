//! What waits on an account's answer, as its phone shows it.
use super::*;
use notifier_trait::{Panel, PanelAbout, PanelMark, PanelRow, PanelsFor, Unanswered};

fn panels(chain: &MockChain, rows: u8) -> Vec<Panel> {
    let of = PanelsFor {
        account: ORTHORY,
        rows,
    };
    let asked = chain.query_as(Origin::Root, PROGRAM, &Query::Panels(of));
    let Reply::Panels(made) = asked.unwrap() else {
        panic!("Panels answers panels");
    };
    made.iter().map(|panel| panel.read().unwrap()).collect()
}

#[test]
fn a_panel_opens_each_request_that_waits_and_is_gone_once_all_are_answered() {
    let chain = chain();
    assert!(panels(&chain, 3).is_empty());
    let first = ask(&chain, probe(), vec![ORTHORY]);
    let second = ask(&chain, probe(), vec![ORTHORY, EDDY]);
    let shown = panels(&chain, 1).remove(0);
    assert_eq!(shown.about.0, Some(PanelAbout::Asks));
    assert_eq!(shown.count.as_deref(), Some("2"), "all are counted");
    let rows: Vec<_> = (shown.rows.iter()).map(|row| row.read().unwrap()).collect();
    let [newest] = rows.as_slice() else {
        panic!("one row was asked for");
    };
    assert_eq!((newest.who, newest.mark), (Some(ASKER), PanelMark::Due));
    assert_eq!(newest.text, "let tech write a file");
    let link = ducklink::path(PROGRAM, &[&second.to_string()]);
    assert_eq!(newest.link, link);
    assert_eq!(newest.press.0, None, "a signer reads the op first");
    for n in [first, second] {
        answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    }
    assert!(panels(&chain, 3).is_empty());
}

pub(super) fn waiting_on(chain: &MockChain, account: AccountNumber) -> Vec<PanelRow> {
    let of = PanelsFor { account, rows: 20 };
    let asked = chain.query_as(Origin::Root, PROGRAM, &Query::Asks(of));
    let Reply::Asks(rows) = asked.unwrap() else {
        panic!("Asks answers rows");
    };
    rows.iter().map(|row| row.read().unwrap()).collect()
}

#[test]
fn a_request_waits_on_its_signer_with_the_whole_of_why_until_it_is_answered() {
    let chain = chain();
    let asked = Op::AskFrom {
        target: probe(),
        why: "Give the new computer its seat\n\nIt votes from then on.\nYou can take it back."
            .into(),
        signers: vec![ORTHORY],
        from: TASK.into(),
    };
    let sent = chain.submit(signed(ASKER), PROGRAM, &asked).unwrap();
    let n: u64 = abi::decode(&sent).unwrap();
    let waiting = waiting_on(&chain, ORTHORY);
    let [request] = waiting.as_slice() else {
        panic!("one request waits: {waiting:?}");
    };
    assert_eq!((request.who, request.mark), (Some(ASKER), PanelMark::Due));
    assert_eq!(request.text, "Give the new computer its seat");
    assert_eq!(
        request.line.0,
        "It votes from then on.\nYou can take it back."
    );
    let link = ducklink::path(PROGRAM, &[&n.to_string()]);
    assert_eq!(request.link, link);
    assert_eq!(request.press.0, None, "a signer reads the op first");
    let declines = request.clears.0.as_ref().map(|clears| clears.op.clone());
    assert_eq!(declines, Some(abi::encode(&Op::Decline { n })));
    assert_eq!(waiting_on(&chain, EDDY), []);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(waiting_on(&chain, ORTHORY), []);
}

#[test]
fn one_press_declines_a_request_and_a_choice_whose_no_is_another_programs_has_none() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    let request = waiting_on(&chain, ORTHORY).remove(0);
    let clears = request.clears.0.expect("a press that declines it");
    assert_eq!(clears.leaves_it, Unanswered::Declined);
    let op: Op = abi::decode(&clears.op).unwrap();
    answer(&chain, ORTHORY, op).unwrap();
    assert_eq!(waiting_on(&chain, ORTHORY), []);
    assert_eq!(answered(&chain, n).len(), 1);

    from_probe(&chain, &asked_choice("7")).unwrap();
    let choice = waiting_on(&chain, ORTHORY).remove(0);
    assert_eq!(choice.clears.0, None);
}
