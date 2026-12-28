//! What waits on an account's answer, as its phone shows it.
use super::*;
use notifications_contract::{Panel, PanelAbout, PanelMark, PanelsFor};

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
