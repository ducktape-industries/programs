//! Notifications frames the screen of whichever program tells this network's accounts, and says so where none
//! does.
use super::*;

pub(super) const TELLS: &str = "acme/bell";

pub(super) fn told_by(cx: &TestAppContext, program: Option<&'static str>) {
    cx.host().fills(notifications_trait::NAME, program);
}

fn framed(cx: &TestAppContext) -> Option<String> {
    match cx.find("settings/notifications")? {
        wire::Node::Embed { link, .. } => Some(link.clone()),
        _ => panic!("what rings the account is no frame"),
    }
}

fn opened(touch: bool, program: Option<&'static str>) -> TestAppContext {
    let mut cx = fixture("ready", false);
    told_by(&cx, program);
    cx.run_until_parked();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let way = if touch { "strip" } else { "nav" };
    cx.simulate_click(&format!("settings/{way}/notifications"));
    cx.run_until_parked();
    cx
}

#[test]
fn the_screen_of_whichever_program_tells_accounts_stands_in_the_pane() {
    for touch in [false, true] {
        for program in [TELLS, "ducktape-industries/attribution"] {
            let cx = opened(touch, Some(program));
            let link = framed(&cx).unwrap();
            let own = format!("/@{program}");
            assert!(link.ends_with(&own), "{link}, touch {touch}");
        }
    }
}

#[test]
fn where_no_program_tells_accounts_the_pane_says_so() {
    let cx = opened(false, None);
    assert_eq!(framed(&cx), None);
    assert!(cx.find("settings/notifications/none").is_some());
}

#[test]
fn a_key_with_no_account_is_offered_no_notifications() {
    let cx = fixture("unregistered", false);
    assert!(cx.find("settings/nav/notifications").is_none());
}
