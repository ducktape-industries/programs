//! AI accounts opened by a link: the form that adds an account of the provider it names, or the one that puts
//! the account it names back in use, for whoever added that account.
use super::*;

const ADD: &str = "Add an AI account";
const AGAIN: &str = "Sign in again: Eddy's Max";

fn led_to(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.to_owned());
    cx.run_until_parked();
}

fn signed_out() -> AccountStatus {
    let revoked = State::Lapsed("revoked".into());
    held("claude-18-1", Some("Eddy's Max"), revoked)
}

#[test]
fn a_link_to_a_provider_opens_the_form_that_adds_an_account_of_it() {
    for touch in [false, true] {
        let (mut cx, _) = seated(Vec::new());
        cx.simulate_touch(touch);
        led_to(&mut cx, "google");
        assert!(shows(&cx, ADD), "{:?}", cx.texts());
        assert!(shows(&cx, "Google"), "{:?}", cx.texts());
        assert!(cx.find("account-key").is_some(), "its one way is a key");
    }
}

#[test]
fn a_link_to_an_account_of_the_readers_own_opens_the_form_that_puts_it_back_in_use() {
    for touch in [false, true] {
        let (mut cx, _) = seated(vec![signed_out()]);
        cx.simulate_touch(touch);
        led_to(&mut cx, "anthropic/claude-18-1");
        assert!(shows(&cx, AGAIN), "{:?}", cx.texts());
        tap(&mut cx, "account-cancel");
        assert!(!shows(&cx, AGAIN), "it is opened once");
        cx.host().stand::<model::Model>().moved();
        cx.run_until_parked();
        assert!(!shows(&cx, AGAIN), "and by nothing that moves later");
        led_to(&mut cx, "anthropic/claude-18-1");
        assert!(shows(&cx, AGAIN), "until the link is pressed again");
    }
}

#[test]
fn a_link_waits_until_the_accounts_and_their_reader_are_known() {
    let mut cx = opened(vec![signed_out()]).0;
    led_to(&mut cx, "anthropic/claude-18-1");
    assert!(!shows(&cx, AGAIN), "nobody is known to read it");
    seat(&mut cx);
    assert!(shows(&cx, AGAIN), "{:?}", cx.texts());
}

#[test]
fn a_link_to_an_account_that_needs_nothing_of_the_reader_opens_no_form() {
    let ready = held("claude-18-1", Some("Eddy's Max"), State::Ready);
    let mut somebodys = signed_out();
    somebodys.account.owner = 16;
    let mut left = signed_out();
    left.account.name = "claude-18-2".into();
    for account in [ready, somebodys, left] {
        let (mut cx, _) = seated(vec![account]);
        led_to(&mut cx, "anthropic/claude-18-1");
        assert!(cx.find("account-cancel").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_link_to_a_provider_or_an_account_there_is_none_of_opens_no_form_and_says_so() {
    for touch in [false, true] {
        for route in ["nowhere", "anthropic/claude-18-9"] {
            let (mut cx, _) = seated(vec![signed_out()]);
            cx.simulate_touch(touch);
            cx.simulate_link_to_nothing(route);
            assert!(!shows(&cx, ADD), "{route}: {:?}", cx.texts());
            tap(&mut cx, "accounts-add");
            assert!(cx.find(design::OPENS_NOTHING).is_none(), "{route}");
        }
    }
}

#[test]
fn a_link_is_said_to_open_nothing_only_once_the_providers_are_known() {
    let (mut cx, _) = opened(Vec::new());
    cx.host().never::<Query<halo_role::Contract>>();
    cx.open::<Models>();
    frame(&mut cx, FrameLayout::Fill);
    seat(&mut cx);
    led_to(&mut cx, "nowhere");
    assert!(cx.find(design::OPENS_NOTHING).is_none(), "{:?}", cx.texts());
    assert!(!shows(&cx, ADD), "{:?}", cx.texts());
    with_model_on(&cx, &[1]);
    cx.host().answer_held::<Query<halo_role::Contract>>();
    cx.run_until_parked();
    assert!(cx.find(design::OPENS_NOTHING).is_some(), "{:?}", cx.texts());
    assert!(!shows(&cx, ADD), "{:?}", cx.texts());
}

#[test]
fn before_agents_has_the_tab_the_standalone_form_offers_no_link_to_it() {
    let (mut cx, _) = opened_with_tab(vec![signed_out()], false);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "ab".repeat(32),
        chain_id: "garage#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host()
        .fills(agents_trait::NAME, Some(harness_contract::PROGRAM));
    cx.host().fills(harness_provider_trait::NAME, Some(RUNS_AS));
    led_to(&mut cx, "anthropic/claude-18-1");
    assert!(shows(&cx, AGAIN));
    tap(&mut cx, "account-cancel");
    assert!(cx.find("accounts-in-agents").is_none());
}

#[test]
fn an_old_link_opens_the_form_itself_and_leads_to_the_tab_only_where_it_stands() {
    for touch in [false, true] {
        let (mut cx, _) = seated(vec![signed_out()]);
        cx.simulate_touch(touch);
        cx.host().stream::<HostSession>().send(Session {
            account: Some(EDDY),
            signer: "ab".repeat(32),
            chain_id: "garage#0a1b2c3d".into(),
            ..Session::default()
        });
        cx.host().fills(agents_trait::NAME, Some("other/agents"));
        cx.host().fills(harness_provider_trait::NAME, Some(RUNS_AS));
        led_to(&mut cx, "anthropic/claude-18-1");
        assert!(shows(&cx, AGAIN));
        tap(&mut cx, "account-cancel");
        assert!(cx.find("accounts-in-agents").is_none());
        cx.host()
            .fills(agents_trait::NAME, Some(harness_contract::PROGRAM));
        cx.run_until_parked();
        assert!(cx.host().visited(LinkPlace::Here).is_empty());
        tap(&mut cx, "accounts-in-agents");
        assert_eq!(
            cx.host().visited(LinkPlace::Here),
            ["duck://garage-0a1b2c3d/@ducktape-industries/harness/accounts"]
        );
        frame(&mut cx, FrameLayout::Flow);
        assert!(cx.find("accounts-in-agents").is_none());
    }
}

#[test]
fn in_the_agents_tab_the_form_opens_on_the_page_that_frames_it() {
    for touch in [false, true] {
        let (mut cx, _) = seated(vec![signed_out()]);
        cx.simulate_touch(touch);
        frame(&mut cx, FrameLayout::Flow);
        assert!(cx.find("models-scroll").is_none());
        assert!(cx.find("accounts-in-agents").is_none());
        led_to(&mut cx, "anthropic/claude-18-1");
        assert!(shows(&cx, AGAIN), "{:?}", cx.texts());
        tap(&mut cx, "account-cancel");
        tap(&mut cx, "accounts-add");
        assert!(shows(&cx, ADD), "{:?}", cx.texts());
    }
}
