//! An agent its manager suspended: a badge says so where another's says what it does, and its name is
//! its name alone wherever that is what is written.
use super::*;

fn suspended() -> Net {
    let mut net = Net::default();
    for setup in net.setups.iter_mut().filter(|setup| setup.agent == SCOUT) {
        setup.standing = Standing::Suspended;
    }
    let accounts = net.accounts.iter_mut();
    for account in accounts.filter(|account| account.number == SCOUT) {
        if let identity_role::Control::Program { life, .. } = &mut account.control {
            *life = identity_role::Life::Suspended { keys: Vec::new() };
        }
    }
    net
}

const NOTED: &str = "Scout (suspended)";

#[test]
fn a_suspended_agent_says_so_and_is_not_called_idle() {
    let mut net = suspended();
    net.threads[0].asking = Asking::Idle;
    let (mut cx, _) = seated(net, EDDY);
    let state = written(&cx, "agent-12-state");
    assert_eq!(state, ["Suspended"]);
    assert!(!cx.has_text(NOTED), "{:?}", cx.texts());
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    assert_eq!(written(&cx, "agent-state"), ["Suspended"]);
    let told = "agent · account 12 · managed by Eddy · claude-sonnet-5-5 · 3 tools";
    for text in [NOTED, told] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_narrow_page_leads_its_caption_with_that_and_keeps_the_name_whole() {
    let (mut cx, _) = seated(suspended(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let caption = "suspended · account 12 · managed by Eddy";
    for text in ["Scout", caption, "Suspended"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text(NOTED), "{:?}", cx.texts());
}

#[test]
fn a_suspended_agent_is_renamed_from_its_name_alone() {
    let (mut cx, _) = seated(suspended(), EDDY);
    presses(
        &mut cx,
        &["agent-12", "agent-tab-conversations", "agent-rename"],
    );
    let typed = cx.field_text("agent-rename-name");
    assert_eq!(typed.as_deref(), Some("Scout"));
}
