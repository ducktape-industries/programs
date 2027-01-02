//! What a person who doesn't see the screen hears here: how each act ended, which row a repeated
//! verb acts on, and a key in letters; and where the keys stand after a press.
use super::*;

fn presses(cx: &mut TestAppContext, key: &str) {
    cx.simulate_focus(key);
    cx.simulate_click(key);
    cx.run_until_parked();
}

pub(super) fn holds_the_keys(cx: &TestAppContext, key: &str) -> bool {
    cx.focused().and_then(wire::Node::identity) == cx.node(key).identity()
}

#[test]
fn a_keys_actions_name_it_and_its_sheet_reads_it_in_letters() {
    let mut cx = fixture("ready", false);
    let more = "settings/key/abcd/more";
    assert!(
        says(&cx, more, "Key actions for Laptop key"),
        "{:?}",
        cx.interactivity(more).aria.label
    );
    presses(&mut cx, more);
    let read = |id: &str| {
        let aria = &cx.interactivity(&format!("settings/key-sheet/{id}")).aria;
        assert_eq!(aria.label, aria.value, "the words are the line's value");
        aria.label.as_deref().unwrap_or_default().to_owned()
    };
    assert_eq!(read("key"), "Ed25519, key a b c d");
    let fingerprint = read("fingerprint");
    let letters = fingerprint.strip_prefix("Fingerprint ").expect("its name");
    assert!(
        letters.split([' ', ',']).all(|letter| letter.len() <= 1),
        "{letters:?}"
    );
}
