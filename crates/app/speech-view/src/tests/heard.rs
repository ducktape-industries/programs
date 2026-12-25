//! What a call tells a person who does not see it, from the press or the event that caused it, and
//! that its controls stay in reach at large letters.
use super::*;
use view::wire::Node;

fn told(cx: &TestAppContext) -> Vec<String> {
    fn collect(node: &Node, said: &mut Vec<String>) {
        let live = node.interactivity().filter(|node| node.aria.live.is_some());
        said.extend(live.and_then(|node| node.aria.label.as_ref().map(ToString::to_string)));
        for child in node.children() {
            collect(child, said);
        }
    }
    let mut said = Vec::new();
    collect(cx.root(), &mut said);
    said
}

fn is_told(cx: &TestAppContext, words: &str) -> bool {
    told(cx).iter().any(|said| said == words)
}

#[test]
fn a_call_is_told_from_its_ring_to_its_end_and_nothing_is_said_over_its_voice() {
    let mut cx = rigged();
    offered(&mut cx);
    assert!(is_told(&cx, "Calling"), "{:?}", told(&cx));
    let call = cx.host().stream::<VoiceConnect>();
    call.send(VoiceItem::Connected);
    cx.run_until_parked();
    assert!(is_told(&cx, "Connected"), "{:?}", told(&cx));
    let orb = cx.interactivity("voice-orb");
    assert_eq!(orb.aria.label.as_deref(), Some("Listening"));
    assert!(orb.aria.live.is_none(), "read, never told");
    call.send(VoiceItem::Reconnecting);
    cx.run_until_parked();
    assert!(is_told(&cx, "Reconnecting"), "{:?}", told(&cx));
    call.send(VoiceItem::Closed {
        reason: "the budget is spent".into(),
    });
    cx.run_until_parked();
    assert!(
        is_told(&cx, "Call ended: the budget is spent"),
        "{:?}",
        told(&cx)
    );
}

#[test]
fn a_press_on_mute_says_what_it_did() {
    let mut cx = rigged();
    live(&mut cx);
    for said in ["Muted", "Unmuted"] {
        cx.simulate_click("mute");
        cx.run_until_parked();
        assert!(is_told(&cx, said), "{:?}", told(&cx));
    }
}

#[test]
fn what_goes_wrong_in_a_call_is_told_at_once() {
    let mut cx = rigged();
    cx.host()
        .handle::<MicrophoneDevices>(|_| Ok(a_phone_on(Some(AudioKind::Speaker))));
    cx.host()
        .refuse::<VoiceOutputRoute>(view::methods::refusal::HOST_FAULT, "the earpiece is gone");
    live(&mut cx);
    cx.simulate_click("voice-output-earpiece");
    cx.run_until_parked();
    let said = told(&cx);
    let is_there = said
        .iter()
        .any(|said| said.contains("the earpiece is gone"));
    assert!(is_there, "{said:?}");
}

#[test]
fn a_line_of_the_call_is_read_as_one_thing_with_who_and_when() {
    let mut cx = rigged();
    live(&mut cx);
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(said(12_000, "Check the release.")));
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("voice-said-0").aria.label.as_deref(),
        Some("You, 0:12: Check the release.")
    );
}

#[test]
fn enter_on_the_top_up_saves_it_and_says_so() {
    let mut cx = rigged();
    cx.simulate_click("voice-budget");
    cx.run_until_parked();
    cx.simulate_input("voice-budget-amount", "20");
    cx.simulate_submit("voice-budget-amount");
    cx.run_until_parked();
    assert!(cx.find("voice-budget-sheet").is_none(), "{:?}", cx.texts());
    assert!(is_told(&cx, "Budget saved"), "{:?}", told(&cx));
}

#[test]
fn a_window_small_from_large_letters_keeps_the_calls_controls_and_scrolls_the_rest() {
    let mut cx = rigged();
    live(&mut cx);
    assert!(cx.find("voice-below").is_none());
    cx.simulate_resize(449., 289.);
    cx.run_until_parked();
    assert!(cx.find("hang-up").is_some());
    for part in ["voice-above", "voice-below"] {
        assert!(cx.style(part).overflow.y.is_some(), "{part} scrolls");
    }
}

#[test]
fn why_an_agent_cannot_be_called_goes_on_to_the_next_line_in_a_phones_large_letters() {
    let (mut cx, _) = kept_out_of_the_room();
    cx.simulate_touch(true);
    for ((wide, tall), wraps) in [((390., 640.), false), ((125., 271.), true)] {
        cx.simulate_resize(wide, tall);
        cx.run_until_parked();
        assert!(shows(&cx, "chief can't answer here"), "{:?}", cx.texts());
        let bar = cx.style("voice-bar").flex_wrap;
        assert_eq!(bar == div().flex_wrap().style().flex_wrap, wraps, "{wide}");
    }
}
