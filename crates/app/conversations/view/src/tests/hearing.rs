//! A link that drops and comes back for the same reader leaves the conversation drawn and asks
//! nothing again.
use super::*;

fn asked(cx: &TestAppContext) -> usize {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .len()
        + cx.host().requests::<Ask<Identity>>().len()
}

#[test]
fn a_link_that_dropped_and_came_back_keeps_the_conversation_and_reads_nothing() {
    let (mut cx, _view, _) = opened();
    let before = asked(&cx);
    for connected in [false, true] {
        cx.host().stream::<HostSession>().send(Session {
            connected,
            endpoint: "another address of the node".into(),
            ..session()
        });
        cx.run_until_parked();
        assert!(cx.has_text("a third"), "{:?}", cx.texts());
    }
    assert_eq!(asked(&cx), before);
}
