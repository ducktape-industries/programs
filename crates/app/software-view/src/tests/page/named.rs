//! An app this network runs by another name than its node's pack gives it, and new code that calls one
//! by a name the network does not run it by.
use super::*;

const RENAMED: &str = "mallard/chat";

fn runs_chat_as(name: &'static str) -> Network {
    Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (name, 8)],
        ..Network::default()
    }
}

fn chat_is_no_new_app(cx: &TestAppContext) {
    has_none(cx, &["app-ducktape-industries/chat"]);
}

#[test]
fn an_app_that_runs_without_its_owner_in_its_name_is_not_offered_as_a_new_one() {
    let mut cx = network(runs_chat_as("chat"));
    chat_is_no_new_app(&cx);
    reads(&cx, &["2 new versions"]);
    press(&mut cx, "app-chat");
    reads(
        &cx,
        &[
            "Chat",
            "This network runs it as chat, and this node's pack names it ducktape-industries/chat. It cannot be updated here until both names are the same.",
        ],
    );
    has_none(&cx, &["apps-add", "apps-update"]);
    press(&mut cx, "apps-update-all");
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
}

#[test]
fn a_programs_too_old_to_say_what_was_renamed_leaves_the_page_as_it_is() {
    let cx = network(Network {
        renames: None,
        ..runs_chat_as("chat")
    });
    reads(&cx, &["2 new versions"]);
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
    chat_is_no_new_app(&cx);
}

#[test]
fn new_code_that_calls_an_app_by_a_name_the_network_does_not_run_it_by_waits() {
    let renames = Some(vec![(CHAT, RENAMED)]);
    for (name, renames) in [("chat", Some(Vec::new())), (RENAMED, renames)] {
        let mut cx = network(Network {
            accounts_offered: CALLS_CHAT,
            renames,
            ..runs_chat_as(name)
        });
        chat_is_no_new_app(&cx);
        assert!(cx.find(&format!("app-{name}")).is_some());
        press(&mut cx, "app-identity");
        press(&mut cx, "apps-update");
        let says = format!(
            "It calls ducktape-industries/chat, which this network runs as {name}. It waits until both names are the same."
        );
        reads(&cx, &[&says]);
        has_none(&cx, &["apps-update-checked"]);
        assert!(started(&cx).is_empty());
    }
}
