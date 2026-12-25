//! What a person who doesn't see the page hears of it, and where the keys stand after a press.
use super::*;

fn searched(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input("explorer-search", text);
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
}

fn hears(cx: &TestAppContext, words: &str) -> bool {
    cx.heard().iter().any(|heard| heard == words)
}

fn has_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() && held == cx.node(key).identity()
}

#[test]
fn a_page_that_opens_says_its_name_and_a_search_that_finds_nothing_says_so() {
    let (mut cx, _) = ready();
    assert!(!hears(&cx, "Block 11"));
    searched(&mut cx, "11");
    assert!(hears(&cx, "Block 11"), "{:?}", cx.heard());
    cx.simulate_click("explorer-next");
    cx.run_until_parked();
    assert!(hears(&cx, "Block 12"), "{:?}", cx.heard());
    searched(&mut cx, "nobody");
    let nothing = "Nothing here is called “nobody”.";
    assert!(hears(&cx, nothing), "{:?}", cx.heard());
}

#[test]
fn the_suggestions_are_counted_and_the_field_names_the_list_its_arrows_walk() {
    let (mut cx, _) = ready();
    cx.simulate_input("explorer-search", "e");
    cx.run_until_parked();
    assert!(hears(&cx, "2 suggestions"), "{:?}", cx.heard());
    let view::wire::Node::Field { options, .. } = cx.node("explorer-search") else {
        panic!("no field");
    };
    let list = view::wire::ElementIdWire::Name("explorer-suggestions".into());
    assert_eq!(options.walks, Some(list));
    cx.simulate_focus("explorer-search");
    cx.simulate_field_key("explorer-search", "down");
    cx.run_until_parked();
    let walked = &cx
        .interactivity("explorer-suggestion-program/identity")
        .aria;
    assert!(walked.active_descendant);
    assert_eq!(walked.label.as_deref(), Some("identity"));
    assert_eq!(walked.description.as_deref(), Some("program"));
}

#[test]
fn a_blocks_row_says_what_it_carries_and_its_hash_is_read_in_letters() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.simulate_touch(touch);
        cx.simulate_click("explorer-tab-blocks");
        cx.run_until_parked();
        let row = &cx.interactivity("explorer-block-11").aria;
        let says = row.description.as_deref().unwrap_or_default();
        assert!(says.starts_with("2 "), "touch {touch}: {says}");
        cx.simulate_click("explorer-block-11");
        cx.run_until_parked();
        let id = match touch {
            true => "block-hash",
            false => "explorer-block-hash",
        };
        let read = cx.interactivity(id).aria.description.clone();
        let spelled = design::spelled(&abi::hex(&[111; 32]));
        assert_eq!(read.as_deref(), Some(spelled.as_str()), "touch {touch}");
    }
}

#[test]
fn a_press_on_a_blocks_hashes_and_its_proposers_key_copies_each_whole() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.simulate_touch(touch);
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        cx.simulate_click("explorer-tab-blocks");
        cx.run_until_parked();
        cx.simulate_click("explorer-block-11");
        cx.run_until_parked();
        let (hash, parent) = match touch {
            true => ("block-hash", "parent-hash"),
            false => ("explorer-block-hash", "explorer-parent-hash"),
        };
        for value in [hash, parent, "explorer-proposer-key"] {
            cx.simulate_click(value);
            cx.run_until_parked();
        }
        let whole = [&[111; 32], &[110; 32], &VALIDATOR].map(|bytes| abi::hex(bytes));
        assert_eq!(
            cx.host().requests::<ClipboardWrite>(),
            whole,
            "touch {touch}"
        );
    }
}

#[test]
fn a_row_says_the_same_as_blocks_come() {
    for touch in [false, true] {
        let (mut cx, tip) = ready();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let says = |cx: &TestAppContext| {
            ["explorer-block-11", "explorer-tx-11-0"].map(|row| {
                let says = cx.interactivity(row).aria.description.as_deref();
                says.unwrap_or_default().to_owned()
            })
        };
        let said = says(&cx);
        *tip.borrow_mut() = 14;
        cx.host().stream::<ChainHeads>().send(Head {
            height: 14,
            time: T0 + 14_000,
            id: [114; 32],
        });
        cx.run_until_parked();
        assert!(cx.has_text("13–14 · 2 empty blocks"), "{:?}", cx.texts());
        assert_eq!(says(&cx), said, "touch {touch}");
        let mut said = said.iter();
        assert!(said.all(|says| says.ends_with(", less than a minute ago")));
    }
}

#[test]
fn larger_letters_turn_a_page_at_a_time_and_the_keys_go_with_it() {
    for width in [567., 353.] {
        let (mut cx, _) = ready();
        cx.simulate_resize(width, 420.);
        cx.simulate_click("explorer-tab-blocks");
        cx.run_until_parked();
        cx.simulate_focus("explorer-block-11");
        cx.simulate_click("explorer-block-11");
        cx.run_until_parked();
        assert!(cx.find("explorer-block-11").is_none(), "{width} wide");
        assert!(has_the_keys(&cx, "explorer-block-back"), "{width} wide");
        cx.simulate_click("explorer-block-back");
        cx.run_until_parked();
        assert!(cx.find("explorer-block-11").is_some(), "{width} wide");
        assert!(cx.focused().is_some(), "{width} wide");
    }
}

#[test]
fn a_change_is_made_by_the_keys_and_its_refusal_is_said() {
    let mut cx = super::access::ada();
    let upgrade = "explorer-upgrade-chat";
    assert_eq!(name(&cx, upgrade).as_deref(), Some("Upgrade chat"));
    cx.simulate_focus(upgrade);
    cx.simulate_click(upgrade);
    cx.run_until_parked();
    assert!(has_the_keys(&cx, "explorer-form-code"));
    cx.simulate_input("explorer-form-code", "not a code");
    cx.simulate_click("explorer-form-submit");
    cx.run_until_parked();
    let why = "A code id is sha256: and 64 hex digits.";
    assert!(hears(&cx, why), "{:?}", cx.heard());
    cx.simulate_click("explorer-form-close");
    cx.run_until_parked();
    assert!(has_the_keys(&cx, upgrade));
}
