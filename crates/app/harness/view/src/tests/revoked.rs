//! A revoked agent on the desktop list: out of its group, in a closed fold below the rest. The
//! phone's root is held to the same in `phone`.
use super::*;

pub(super) fn revoke_in(mut net: Net, number: u64) -> Net {
    for setup in net.setups.iter_mut().filter(|setup| setup.agent == number) {
        setup.standing = Standing::Revoked;
    }
    let accounts = net.accounts.iter_mut();
    for account in accounts.filter(|account| account.number == number) {
        if let identity_role::Control::Program { life, .. } = &mut account.control {
            *life = identity_role::Life::Revoked;
        }
    }
    net
}

#[test]
fn a_revoked_agent_waits_in_a_closed_fold_below_the_rest() {
    let (mut cx, _) = seated(revoke_in(Net::default(), ATLAS), EDDY);
    assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agent-24").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text("Other agents"), "{:?}", cx.texts());
    assert!(cx.has_text("Revoked"), "{:?}", cx.texts());
    cx.simulate_click("agents-revoked");
    cx.run_until_parked();
    assert!(cx.find("agent-24").is_some(), "{:?}", cx.texts());
    cx.simulate_click("agents-revoked");
    cx.run_until_parked();
    assert!(cx.find("agent-24").is_none(), "{:?}", cx.texts());

    let (cx, _) = seated(Net::default(), EDDY);
    assert!(cx.find("agents-revoked").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_chosen_agent_revoked_beside_its_page_keeps_its_row_in_an_open_fold() {
    let (mut cx, shared) = seated(Net::default(), EDDY);
    cx.simulate_resize(2400., 900.);
    cx.run_until_parked();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    let revoked = revoke_in(std::mem::take(&mut *shared.borrow_mut()), SCOUT);
    *shared.borrow_mut() = revoked;
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(cx.find("agents-revoked").is_some(), "{:?}", cx.texts());
    assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.find("agent-12").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_revoked_agents_pages_ask_nobody_for_a_model() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let served = "Anthropic · 0 accounts ready";
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    for stands in ["agent-unserved", "agent-edit"] {
        assert!(cx.find(stands).is_some(), "{stands}: {:?}", cx.texts());
    }
    presses(&mut cx, &["agent-tab-setup"]);
    assert!(cx.find("setup-edit").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text(served), "{:?}", cx.texts());

    shared.borrow_mut().setups[0].standing = Standing::Revoked;
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(cx.find("setup-edit").is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text(served), "{:?}", cx.texts());
    assert!(cx.has_text("Anthropic"), "{:?}", cx.texts());
    presses(&mut cx, &["agent-tab-conversations"]);
    for gone in ["agent-unserved", "agent-edit"] {
        assert!(cx.find(gone).is_none(), "{gone}: {:?}", cx.texts());
    }
    presses(&mut cx, &["thread-7"]);
    opens_its_usage(&mut cx);
    assert!(cx.find("thread-unserved").is_none(), "{:?}", cx.texts());
}
