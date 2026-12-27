//! Rows with too little room: on a phone in large letters an agent's words go on, what it used is read
//! whole, and so are the rows that lead to a conversation and all of its page that does not unfold.
use super::*;

const PHONE: f32 = 320.;

fn at(touch: bool, width: f32) -> TestAppContext {
    of(Net::default(), touch, width)
}

fn of(net: Net, touch: bool, width: f32) -> TestAppContext {
    let (mut cx, _) = seated(net, EDDY);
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
fn a_way_to_a_conversation_is_read_whole_in_large_letters() {
    const TOPIC: &str = "Finding why payments is slow since the deploy of Tuesday";
    let net = Net {
        topics: vec![(7, TOPIC.into())],
        ..Net::default()
    };
    let mut cx = of(net, true, PHONE);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let said = ["#general · 7", TOPIC];
    assert!(said.iter().all(|words| cuts(&cx, words)));
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert!(!said.iter().any(|words| cuts(&cx, words)), "{:?}", cx.cut());
}

#[test]
fn a_conversations_page_cuts_only_what_unfolds_in_large_letters() {
    let (mut cx, _) = conversation::listed(conversation::under_way(), true);
    presses(&mut cx, &[conversation::ITS_ROW]);
    let said = ["reading a file", "Write to Scout"];
    assert!(said.iter().all(|words| cuts(&cx, words)));
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    cx.simulate_bounds("moment-42-1-0-laid", (0., 0.), (100., 200.));
    cx.run_until_parked();
    let cut_of_the_page = |cx: &TestAppContext| -> Vec<String> {
        let made = written(cx, "conversation-made");
        let cut = cx.cut().into_iter().filter(|cut| !made.contains(cut));
        cut.collect()
    };
    let unfolds = [
        "The runner is written; eddy tries it next.",
        "Send the invoices on time",
    ];
    assert_eq!(cut_of_the_page(&cx), unfolds);
    presses(&mut cx, &["moment-line-1-press", "moment-42-1-0-press"]);
    assert_eq!(cut_of_the_page(&cx), [""; 0]);
}
