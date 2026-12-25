//! What a person who doesn't see the screen hears here, and where the keys stand after a press.
use super::*;
use view::methods::Submit;

#[test]
fn the_filter_says_how_many_it_leaves_as_it_is_typed() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        if touch {
            super::phone::on_a_phone(&mut cx);
            cx.simulate_click("members-filter-open");
        }
        assert_eq!(cx.heard(), Vec::<String>::new(), "touch {touch}");
        cx.simulate_input("members-filter", "11");
        cx.run_until_parked();
        assert_eq!(cx.heard(), ["1 account matches"], "touch {touch}");
        cx.simulate_input("members-filter", "zzz");
        cx.run_until_parked();
        assert_eq!(
            cx.heard(),
            ["No account reads like “zzz”."],
            "touch {touch}"
        );
    }
}

#[test]
fn arrows_open_nothing_where_the_detail_would_cover_the_list() {
    let (mut cx, _) = ready();
    cx.simulate_resize(500., 640.);
    cx.simulate_focus("members-list");
    cx.simulate_key_down("members-list", "down");
    cx.run_until_parked();
    assert!(cx.find("members-detail-over").is_none());
    assert!(cx.interactivity("members-row-11").aria.active_descendant);
    cx.simulate_key_down("members-list", "enter");
    cx.run_until_parked();
    assert!(cx.find("members-detail-over").is_some());
    assert!(cx.has_text("ada's bio"), "{:?}", cx.texts());
}

#[test]
fn a_status_is_edited_by_the_keys_and_its_landing_is_said() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    cx.simulate_focus("members-status-edit");
    cx.simulate_click("members-status-edit");
    let field = cx.node("members-status-input").identity();
    assert_eq!(cx.focused().and_then(Node::identity), field);
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_input("members-status-input", "Scouting ahead");
    cx.simulate_submit("members-status-input");
    cx.run_until_parked();
    assert_eq!(cx.heard(), ["Status saved"]);
}

#[test]
fn a_devices_key_is_read_in_letters() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        if touch {
            super::phone::on_a_phone(&mut cx);
        }
        cx.host().handle::<ProgramDescribe>(|_| Ok(None));
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        assert!(cx.has_text("0102"), "{:?}", cx.texts());
        assert_eq!(
            cx.interactivity("key").aria.value.as_deref(),
            Some("Key 0 1 0 2"),
            "touch {touch}"
        );
    }
}
