//! Rows with too little room: on a phone in large letters an agent's words go on, and what it used is
//! read whole, and on a desk a conversation takes a second line before a column is pushed out.
use super::*;

const PHONE: f32 = 320.;

fn at(touch: bool, width: f32) -> TestAppContext {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.simulate_touch(touch);
    cx.simulate_resize(width, 844.);
    cx.run_until_parked();
    cx
}

fn cuts(cx: &TestAppContext, words: &str) -> bool {
    assert!(cx.has_text(words), "{words}: {:?}", cx.texts());
    cx.cut().iter().any(|cut| cut == words)
}

#[test]
fn an_agents_row_is_read_whole_in_large_letters() {
    let waits = format!("in #general · waiting for the model {}", since());
    let mut cx = at(true, PHONE);
    assert!(cuts(&cx, "Scout") && cuts(&cx, &waits));
    cx.simulate_resize(PHONE - 1., 844.);
    cx.run_until_parked();
    assert!(!cuts(&cx, "Scout") && !cuts(&cx, &waits));
}

#[test]
fn what_an_agent_used_is_read_whole_in_large_letters() {
    let mut cx = at(true, PHONE);
    cx.simulate_click("agents-tab-stats");
    cx.run_until_parked();
    let said = ["Scout", "tokens each", "from cache"];
    assert!(said.iter().all(|words| cuts(&cx, words)));
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert!(!said.iter().any(|words| cuts(&cx, words)), "{:?}", cx.cut());
}

#[test]
fn a_conversations_row_takes_a_second_line_where_its_columns_have_no_room() {
    let wraps = div().flex_wrap().style().flex_wrap;
    for (width, is_wrapped) in [(1180., false), (760., true)] {
        let mut cx = at(false, width);
        for key in ["agent-12", "agent-tab-conversations"] {
            cx.simulate_click(key);
            cx.run_until_parked();
        }
        let row = cx.style("thread-7").flex_wrap;
        assert_eq!(row == wraps, is_wrapped, "{width}");
    }
}
