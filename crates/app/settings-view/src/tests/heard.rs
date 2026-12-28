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
fn an_invite_made_and_one_withdrawn_are_each_said() {
    let mut cx = fixture("ready", false);
    invites::made_by_seven(&cx, invites::LINK);
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    assert_eq!(cx.heard(), Vec::<String>::new());
    presses(&mut cx, "settings/device-invite/button");
    assert_eq!(cx.heard(), ["Invite made"]);
    let older = "settings/device-invites/5a5a5a5a5a5a/withdraw";
    assert!(
        says(&cx, older, "Withdraw invite 5 a 5 a, 5 a 5 a, 5 a 5 a"),
        "{:?}",
        cx.interactivity(older).aria.label
    );
    presses(&mut cx, older);
    assert_eq!(cx.heard(), ["Invite withdrawn"]);
}

#[test]
fn a_refused_invite_is_said_as_it_comes() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/invites");
    cx.run_until_parked();
    cx.host()
        .refuse::<view::methods::InviteDevice>("unauthorized", "This key may invite nobody.");
    presses(&mut cx, "settings/device-invite/button");
    let heard = cx.heard();
    assert!(
        heard.iter().any(|said| said.contains("may invite nobody")),
        "{heard:?}"
    );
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

#[test]
fn a_rename_takes_the_keys_to_its_field_and_says_the_new_name() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    let (rename, field) = ("settings/agents/12/rename", "settings/agents/12/name");
    presses(&mut cx, rename);
    assert!(holds_the_keys(&cx, field), "{:?}", cx.focused());
    presses(&mut cx, "settings/agents/12/rename-cancel");
    assert!(holds_the_keys(&cx, rename), "{:?}", cx.focused());

    presses(&mut cx, rename);
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_input(field, "Scout II");
    cx.simulate_submit(field);
    cx.run_until_parked();
    assert_eq!(cx.heard(), ["Renamed Scout II"]);
}

#[test]
fn an_agents_row_says_its_keys_and_its_standing() {
    let mut cx = fixture("ready", false);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    let row = "settings/agents/12/row";
    assert!(
        says(&cx, row, "Scout, account 12 · 0 keys, active"),
        "{:?}",
        cx.interactivity(row).aria.label
    );
}

#[test]
fn a_person_removed_is_named_on_the_press_and_when_they_are_gone() {
    let (mut cx, _) = answering(listed(&[8]));
    let remove = "settings/agents/12/answers/8/remove";
    let name = cx.interactivity(remove).aria.label.clone();
    let name = name.expect("a name").to_string();
    let whom = name.strip_prefix("Remove ").expect("the drawn word first");
    assert!(cx.has_text(whom), "{whom:?} in {:?}", cx.texts());
    presses(&mut cx, remove);
    let heard = cx.heard();
    assert!(heard.contains(&format!("Removed {whom}")), "{heard:?}");
}
