//! One tab on both screens. The program in the seat gets the whole account path and owns the form.
use super::*;
use view::wire::Node;

fn framed(cx: &TestAppContext, id: &str, tail: &str) {
    let Node::Embed {
        link,
        body: true,
        flows: true,
        shares_layer: true,
        ..
    } = cx.node(id)
    else {
        panic!("{id} should be the provider's part of the page");
    };
    assert_eq!(
        link,
        &format!("duck://garage-0a1b2c3d/@{ASKS_MODELS}{tail}")
    );
}

#[test]
fn the_tab_opens_the_accounts_and_each_link_opens_its_own_form_again() {
    for (touch, prefix) in [(false, "home"), (true, "agents")] {
        let (mut cx, _) = seated(Net::default(), EDDY);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let tab = format!("{prefix}-tab-accounts");
        cx.simulate_turn(&tab);
        framed(&cx, "ai-accounts-0", "");
        assert!(cx.find("stats").is_none());
        for (id, tail) in [
            (1, "/anthropic"),
            (2, "/anthropic/work"),
            (3, "/anthropic/work"),
        ] {
            cx.host()
                .stream::<HostRoute>()
                .send(format!("accounts{tail}"));
            cx.run_until_parked();
            framed(&cx, &format!("ai-accounts-{id}"), tail);
        }
        cx.simulate_turn(&format!("{prefix}-tab-stats"));
        assert!(cx.find("stats").is_some());
        assert!(cx.find("ai-accounts-3").is_none());
        cx.simulate_turn(&tab);
        framed(&cx, "ai-accounts-3", "");
        cx.host().fills(harness_provider_trait::NAME, None);
        cx.run_until_parked();
        assert!(cx.find("ai-accounts-3").is_none());
        assert!(cx.has_text("This workspace has no program to manage AI accounts."));
        cx.host()
            .fills(harness_provider_trait::NAME, Some(ASKS_MODELS));
        cx.run_until_parked();
        framed(&cx, "ai-accounts-3", "");
    }
}

#[test]
fn a_provider_wanting_a_hand_marks_the_tab_even_before_it_is_opened() {
    use ::store::glance::{Glance, GlanceMark};
    for touch in [false, true] {
        for mark in [GlanceMark::Due, GlanceMark::Works] {
            let net = Net {
                account_glance: Some(Glance {
                    words: "The provider's words".into(),
                    mark,
                    who: Vec::new(),
                }),
                ..Net::default()
            };
            let (mut cx, _) = seated(net, EDDY);
            cx.simulate_touch(touch);
            cx.run_until_parked();
            assert_eq!(cx.find("account-due").is_some(), mark == GlanceMark::Due);
            cx.host()
                .fills(harness_provider_trait::NAME, Some("other/provider"));
            cx.run_until_parked();
            assert!(cx.find("account-due").is_none());
        }
    }
}

#[test]
fn without_an_account_program_only_a_link_brings_up_the_tab_and_says_why() {
    for (touch, prefix) in [(false, "home"), (true, "agents")] {
        let (mut cx, _) = seated(
            Net {
                runs_no_model: true,
                ..Net::default()
            },
            EDDY,
        );
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let tab = format!("{prefix}-tab-accounts");
        assert!(cx.find(&tab).is_none());
        cx.host().stream::<HostRoute>().send("accounts".to_owned());
        cx.run_until_parked();
        assert!(cx.has_text("This workspace has no program to manage AI accounts."));
        assert!(cx.find(&tab).is_some());
        cx.simulate_turn(&format!("{prefix}-tab-stats"));
        assert!(cx.find(&tab).is_none());
    }
}
