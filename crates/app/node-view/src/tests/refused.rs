//! What the page asks its node at a block: a question refused for good is asked once a visit, one that
//! may pass at every block, and nothing while nobody draws the page.
use view::methods::refusal::{NODE_FAILED, UNKNOWN_REQUEST};

use super::sections::{opened, serve_storage};
use super::*;

fn refuses_what_it_tells(cx: &TestAppContext, code: &str) {
    let host = cx.host();
    host.refuse::<Tells<tells::Network>>(code, "no");
    host.refuse::<Tells<tells::Traffic>>(code, "no");
    host.refuse::<Tells<tells::Storage>>(code, "no");
    host.refuse::<Tells<tells::SlowBlocks>>(code, "no");
}

fn times_each_is_asked(cx: &TestAppContext) -> [usize; 4] {
    let host = cx.host();
    [
        host.requests::<Tells<tells::Network>>().len(),
        host.requests::<Tells<tells::Traffic>>().len(),
        host.requests::<Tells<tells::Storage>>().len(),
        host.requests::<Tells<tells::SlowBlocks>>().len(),
    ]
}

fn stands_at(cx: &TestAppContext, height: u64) {
    cx.host()
        .handle::<ChainStatus>(move |()| Ok(NodeStatus { height, ..status() }));
}

fn at_block(cx: &mut TestAppContext, heads: &StreamSender<ChainHeads>, height: u64) {
    stands_at(cx, height);
    heads.send(head());
    cx.run_until_parked();
}

#[test]
fn what_a_node_never_tells_this_reader_is_asked_once_a_visit_and_said() {
    for code in [UNKNOWN_REQUEST, "unauthorized"] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        refuses_what_it_tells(&cx, code);
        let heads = cx.host().stream::<ChainHeads>();
        respond(&mut cx);
        cx.open::<Nodes>();
        cx.run_until_parked();
        let first = times_each_is_asked(&cx);
        assert!(!first.contains(&0), "{code}: {first:?}");
        assert!(cx.has_text(say!(this_node_doesnt_report_its)));
        assert!(cx.has_text(say!(this_node_does_not_report_slow_blocks)));
        click(&mut cx, "nodes-row-0");
        for height in 4201..=4203 {
            at_block(&mut cx, &heads, height);
        }
        assert_eq!(times_each_is_asked(&cx), first, "{code}");
        assert!(cx.has_text(say!(this_node_does_not_report)));
        assert!(cx.has_text(say!(this_node_does_not_report_its)));
        assert!(cx.find("nodes-traffic-retry").is_none());

        cx.simulate_drawn(false);
        cx.run_until_parked();
        stands_at(&cx, 4207);
        cx.simulate_drawn(true);
        cx.run_until_parked();
        let again = times_each_is_asked(&cx);
        let was_asked_anew = again.iter().zip(first).all(|(again, first)| *again > first);
        assert!(was_asked_anew, "{code}: {first:?} {again:?}");
    }
}

#[test]
fn what_may_pass_is_asked_again_at_the_next_block() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    refuses_what_it_tells(&cx, NODE_FAILED);
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    let first = times_each_is_asked(&cx);
    at_block(&mut cx, &heads, 4201);
    let again = times_each_is_asked(&cx);
    assert!(
        again.iter().zip(first).all(|(again, first)| *again > first),
        "{first:?} {again:?}"
    );
    serve_storage(&cx, 0, 0);
    at_block(&mut cx, &heads, 4202);
    assert!(shows(&cx, "80%"), "{:?}", cx.texts());
}

#[test]
fn a_page_nobody_draws_asks_its_node_nothing_and_is_read_anew_as_it_is_drawn() {
    let (mut cx, heads) = opened(0);
    let before = (
        times_each_is_asked(&cx),
        cx.host().requests::<ChainStatus>().len(),
    );
    cx.simulate_drawn(false);
    at_block(&mut cx, &heads, 4207);
    let hidden = (
        times_each_is_asked(&cx),
        cx.host().requests::<ChainStatus>().len(),
    );
    assert_eq!(hidden, before);
    cx.simulate_drawn(true);
    cx.run_until_parked();
    assert!(cx.has_text("Heights 4,108–4,207"), "{:?}", cx.texts());
    at_block(&mut cx, &heads, 4208);
    assert!(cx.has_text("Heights 4,109–4,208"), "{:?}", cx.texts());
}

#[test]
fn a_node_that_is_back_is_asked_what_it_refused_before() {
    let (mut cx, heads) = ready();
    assert!(!shows(&cx, "80%"));
    serve_storage(&cx, 0, 0);
    at_block(&mut cx, &heads, 4201);
    assert!(!shows(&cx, "80%"));
    heads.refuse("unavailable", "The node could not be reached.");
    cx.run_until_parked();
    at_block(&mut cx, &heads, 4202);
    assert!(shows(&cx, "80%"), "{:?}", cx.texts());
}
