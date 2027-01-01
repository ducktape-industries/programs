//! What a person who doesn't see the page hears of it, and where the keys stand after a press.
use super::voting::sheet;
use super::*;
use validators_role::Voted;
use view::methods::Submit;

fn read(cx: &TestAppContext, key: &str) -> String {
    let aria = cx.interactivity(key).aria.clone();
    aria.label
        .map(|words| words.to_string())
        .unwrap_or_default()
}

pub(super) fn has_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() && held == cx.node(key).identity()
}

#[test]
fn larger_letters_turn_the_list_into_a_page_whose_back_gives_the_keys_to_its_row() {
    for width in [567., 353.] {
        let (mut cx, _) = ready();
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        assert!(cx.find("nodes-pane").is_none(), "{width} wide");
        cx.simulate_focus("nodes-row-0");
        click(&mut cx, "nodes-row-0");
        assert!(cx.find("nodes-row-0").is_none(), "{width} wide");
        assert!(has_the_keys(&cx, "nodes-picked-back"), "{width} wide");
        click(&mut cx, "nodes-picked-back");
        assert!(has_the_keys(&cx, "nodes-row-0"), "{width} wide");
    }
}

#[test]
fn a_node_says_how_it_stands_beside_its_key() {
    let (cx, _) = ready();
    let aria = &cx.interactivity("nodes-row-0").aria;
    let says = aria.description.as_deref().unwrap_or_default();
    assert!(
        says.contains("in sync") || says.contains("In sync"),
        "{says}"
    );
    assert!(
        says.contains("connected computer") || says.contains("Connected computer"),
        "{says}"
    );
    let network = &cx.interactivity("nodes-network").aria;
    let says = network.description.as_deref().unwrap_or_default();
    assert!(says.starts_with("Connected. height "), "{says}");
}

#[test]
fn a_table_row_is_read_with_what_each_value_is() {
    let (mut cx, _) = super::sections::opened(0);
    click(&mut cx, "nodes-row-0");
    assert_eq!(
        read(&cx, "nodes-traffic-row-0"),
        "Peer 9 c 1 e, Path direct, Signed 4,100, Out 0 B, In 3.0 KiB"
    );
    assert_eq!(
        read(&cx, "nodes-storage-namespace-0"),
        "Namespace ducktape-industries/chat, Program ducktape-industries/chat, Keys 12, Bytes 1.0 KiB"
    );
    assert_eq!(read(&cx, "nodes-storage-next"), "Next namespaces");
    click(&mut cx, "nodes-traffic-lanes-tab");
    assert_eq!(read(&cx, "nodes-traffic-next"), "Next lanes");
}

#[test]
fn a_vote_that_would_enact_brings_the_keys_to_its_question_and_gives_them_back() {
    let mut cx = sheet(&THIS, 1, Vec::new());
    click(&mut cx, "nodes-row-3");
    cx.simulate_focus("nodes-promote");
    click(&mut cx, "nodes-promote");
    assert!(has_the_keys(&cx, "nodes-confirm-no"));
    let asked = cx.heard();
    let asks = asked.iter().any(|heard| heard.contains("to validator"));
    assert!(asks, "{asked:?}");
    click(&mut cx, "nodes-confirm-no");
    assert!(has_the_keys(&cx, "nodes-promote"));
}

#[test]
fn what_a_vote_did_is_said() {
    let mut cx = sheet(&THIS, 1, Vec::new());
    cx.host()
        .handle::<Submit<Validators>>(|_| Ok(view::testing::applied(abi::encode(&Voted::Enacted))));
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    let heard = cx.heard();
    assert!(heard.iter().any(|words| words == "Enacted"), "{heard:?}");
}
