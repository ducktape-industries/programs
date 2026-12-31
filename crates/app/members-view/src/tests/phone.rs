//! The phone's screens (`ui/phone/`): the roster and the member page as
//! the Expo app draws them, under a finger. The fixtures are the desk's
//! (`super`): the same network, read the same way.
use super::*;

fn phone() -> TestAppContext {
    let (mut cx, _) = ready();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        chain_id: "testnet#0a1b2c3d".into(),
        signer: "0102".into(),
        ..Session::default()
    });
    on_a_phone(&mut cx);
    cx
}

pub(super) fn on_a_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

fn last_link(cx: &TestAppContext) -> Option<String> {
    cx.host()
        .visited(view::methods::LinkPlace::Here)
        .last()
        .cloned()
}

#[test]
fn sweep() {
    let mut cx = phone();
    view::testing::sweep(&mut cx, |cx| {
        assert_eq!(cx.back_handler(), None);
        for chip in 0..4 {
            presses_44(cx, &format!("members-chip-{chip}"), 32.);
        }
        cx.simulate_click("members-filter-open");
        cx.simulate_input("members-filter", "sc");
        cx.simulate_click("members-filter-close");
        cx.simulate_click("members-chip-3");
        cx.simulate_click("members-chip-0");
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        cx.simulate_click("members-manages-9");
        cx.run_until_parked();
        cx.simulate_click("members-manager");
        cx.run_until_parked();
        for _ in 0..3 {
            cx.simulate_back();
        }
        cx.simulate_click("members-row-8");
        cx.run_until_parked();
        cx.simulate_back();
        assert_eq!(cx.back_handler(), None);
    });
}

#[test]
fn the_root_picks_the_phone_screens_by_the_pointer_alone() {
    let (mut cx, _) = ready();
    cx.simulate_resize(360., 780.);
    assert!(cx.find("members-list-pane").is_some());
    cx.simulate_touch(true);
    assert!(cx.find("members-list-pane").is_none());
    assert!(cx.find("members-roster").is_some());
    cx.simulate_resize(1000., 780.);
    assert!(cx.find("members-roster").is_some());
    assert!(cx.find("members-list-resize").is_none());
}

#[test]
fn the_phone_roster_groups_people_agents_and_programs_and_says_what_each_is() {
    let cx = phone();
    let texts = cx.texts();
    let at = |text: &str| texts.iter().rposition(|t| t == text).unwrap();
    assert!(at("Members") < at("All") && at("All") < at("People"));
    assert!(at("People") < at("eddy") && at("eddy") < at("ada"));
    assert!(at("ada") < at("Agents") && at("Agents") < at("scout"));
    assert!(at("relay") < at("Programs") && at("Programs") < at("chat"));
    for text in [
        "testnet · 5 accounts",
        "you",
        "User",
        "Program",
        "managed by eddy",
        "Active",
        "Suspended",
        "  5",
    ] {
        assert!(cx.has_text(text), "{text}: {texts:?}");
    }
    for gone in [
        "5 accounts",
        "Choose a member",
        "Agent · external · managed by eddy",
    ] {
        assert!(!texts.iter().any(|t| t == gone), "{gone}");
    }
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn the_phone_roster_says_it_is_reading_until_the_roster_lands() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Identity>>();
    cx.host().fills(rooms_trait::NAME, None);
    cx.open::<Members>();
    on_a_phone(&mut cx);
    assert!(cx.is_reading("Reading the roster"));
    assert!(
        cx.find("members-chips").is_none(),
        "no chips with nobody listed"
    );
}

#[test]
fn a_refused_phone_roster_says_why_and_retry_asks_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "identity is not running here");
    cx.host().fills(rooms_trait::NAME, None);
    cx.open::<Members>();
    on_a_phone(&mut cx);
    assert!(cx.has_text("identity is not running here"));
    respond(&mut cx);
    cx.simulate_click("members-retry");
    cx.run_until_parked();
    assert!(cx.find("members-row-7").is_some());
}

#[test]
fn a_phone_roster_with_nobody_in_it_says_so() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Query<Identity>>(knows(vec![]));
    cx.host().handle::<Query<Validators>>(seats(None));
    cx.host().fills(rooms_trait::NAME, None);
    cx.open::<Members>();
    on_a_phone(&mut cx);
    assert!(cx.has_text("No accounts"));
    assert!(cx.has_text("People and agents show here once they join."));
    assert!(cx.find("members-chips").is_none());
}

#[test]
fn the_phone_filter_takes_the_title_and_close_filter_empties_it() {
    let mut cx = phone();
    assert!(cx.find("members-filter").is_none());
    cx.simulate_click("members-filter-open");
    assert!(
        cx.find("members-roster-heading").is_none(),
        "the field in its place"
    );
    cx.simulate_input("members-filter", "sc");
    assert!(cx.find("members-row-9").is_some() && cx.find("members-row-7").is_none());
    cx.simulate_input("members-filter", "zz");
    assert!(cx.has_text("Nothing matches"), "{:?}", cx.texts());
    assert!(cx.has_text("No account has this name or number."));
    cx.simulate_click("members-filter-close");
    assert!(cx.find("members-filter").is_none());
    assert!(cx.find("members-row-7").is_some() && cx.find("members-row-9").is_some());
}

#[test]
fn the_filter_carries_its_keyboard_hints() {
    let mut cx = phone();
    cx.simulate_click("members-filter-open");
    let Some(Node::Field { options, .. }) = cx.find("members-filter") else {
        panic!("no filter field");
    };
    assert!(options.text_input.autocorrect && options.text_input.suggestions);
    assert_eq!(
        options.text_input.autocapitalize,
        view::wire::Autocapitalize::Sentences
    );
}

#[test]
fn the_filter_edge_is_the_fields_own() {
    let mut cx = phone();
    cx.simulate_click("members-filter-open");
    let hairline = StyleRefinement::default().border_1();
    assert_eq!(
        style(&cx, "members-filter").border_widths.left,
        hairline.border_widths.left
    );
    let around = parent(cx.root(), "members-filter").expect("the field's box");
    let around = around.style().map(|style| &cx.styles()[style]);
    assert!(around.is_none_or(|style| style.border_widths.left.is_none()));
}

#[test]
fn a_phone_chip_narrows_the_roster_to_its_group() {
    let mut cx = phone();
    cx.simulate_click("members-chip-3");
    assert!(cx.find("members-row-8").is_some() && cx.find("members-row-7").is_none());
    cx.simulate_click("members-chip-0");
    assert!(cx.find("members-row-7").is_some());
}

#[test]
fn the_phone_arrows_move_a_cursor_and_open_nothing() {
    let mut cx = phone();
    cx.simulate_focus("members-list");
    cx.simulate_key_down("members-list", "down");
    assert_eq!(cx.back_handler(), None, "still the roster");
    assert_eq!(cx.interactivity("members-row-11").aria.selected, Some(true));
    cx.simulate_key_down("members-list", "enter");
    cx.run_until_parked();
    assert!(cx.has_text("User · 1 device"));
}

#[test]
fn a_phone_row_opens_its_member_and_back_returns() {
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    time_is(&mut cx, 12 * 60_000);
    assert!(cx.back_handler().is_some());
    assert!(cx.find("members-list").is_none(), "one page at a time");
    for text in [
        "eddy",
        "account 7",
        "User · 1 device",
        "Validator",
        "eddy's bio",
        "Explorer",
        "Devices",
        "laptop",
        "added 1 Jan 1970",
        "Manages",
        "account 9 · Agent",
        "Recent activity",
        "Post in #general",
        "Explorer 12 · 0",
        " · 0s",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        !cx.has_text("newest first"),
        "Expo's head has no count here"
    );
    assert!(cx.find("members-open-dm").is_none());
    cx.simulate_back();
    assert!(cx.find("members-list").is_some());
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_member_page_says_the_name_and_the_number_once_and_marks_the_reader() {
    for (number, name, me) in [(7, "eddy", 1), (11, "ada", 0)] {
        let mut cx = phone();
        cx.simulate_click(&format!("members-row-{number}"));
        cx.run_until_parked();
        let account = format!("account {number}");
        for (said, times) in [(name, 1), (account.as_str(), 1), ("you", me)] {
            let found = cx.texts().iter().filter(|text| *text == said).count();
            assert_eq!(found, times, "{said}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_members_name_and_face_go_on_from_their_row_to_their_page() {
    let mut cx = phone();
    for name in ["member-7-name", "member-7-face"] {
        carries(&cx, name);
    }
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(
        cx.find("members-row-7").is_none(),
        "the page took the row's place"
    );
    for name in ["member-7-name", "member-7-face"] {
        carries(&cx, name);
    }
}

fn carries(cx: &TestAppContext, name: &str) {
    let motion = cx.interactivity(name).motion.as_ref();
    let moves = motion.and_then(|motion| motion.moves.as_ref());
    assert_eq!(moves.and_then(|moves| moves.name.as_deref()), Some(name));
}

#[test]
fn a_member_page_marks_this_phone_and_links_what_it_sent_explorer_and_a_dm() {
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    let device = format!("{:?}", cx.node("members-device-0"));
    assert!(device.contains("icons/smartphone.svg"), "{device}");
    cx.simulate_click("members-tx-0");
    let sent = "duck://explorer/account/7/tx/12/0";
    assert_eq!(last_link(&cx).as_deref(), Some(sent));
    cx.simulate_click("members-explorer-open");
    assert_eq!(last_link(&cx).as_deref(), Some("duck://explorer/account/7"));
    cx.simulate_click("members-explorer");
    assert_eq!(last_link(&cx).as_deref(), Some("duck://explorer/account/7"));
    cx.simulate_back();
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    let device = format!("{:?}", cx.node("members-device-0"));
    assert!(device.contains("icons/key-round.svg"), "{device}");
    cx.simulate_click("members-open-dm");
    assert!(last_link(&cx).is_some_and(|link| link.contains("/rooms/")));
}

#[test]
fn an_agent_opens_over_its_manager_and_its_manager_over_that() {
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    cx.simulate_click("members-manages-9");
    cx.run_until_parked();
    for text in [
        "Agent · external · managed by ",
        "eddy",
        " · 1 device",
        "Active",
        "Its manager renames, suspends or revokes it, and keeps its keys, in Account → My agents.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("members-manager");
    cx.run_until_parked();
    assert!(cx.has_text("User · 1 device"));
    cx.simulate_back();
    assert!(cx.has_text("Agent · external · managed by "));
    cx.simulate_back();
    assert!(cx.has_text("User · 1 device"));
}

#[test]
fn a_program_page_has_no_devices_and_no_open_dm() {
    let mut cx = phone();
    cx.simulate_click("members-row-8");
    cx.run_until_parked();
    assert!(cx.has_text("account 8") && cx.has_text("Program") && cx.has_text("No devices"));
    assert!(!cx.has_text("Recent activity"));
    assert!(cx.find("members-open-dm").is_none());
}

#[test]
fn a_network_that_lists_nobodys_ops_shows_none() {
    let mut cx = phone();
    cx.host().fills(activity_trait::NAME, None);
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    assert!(cx.has_text("No activity recorded."), "{:?}", cx.texts());
    assert!(cx.find("members-retry").is_none(), "nothing to retry");
}

#[test]
fn a_member_page_with_no_such_account_says_so() {
    let mut cx = phone();
    let feed = cx.host().stand::<Identity>();
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    cx.host()
        .handle::<Query<Identity>>(knows(vec![person(7, "eddy", vec![key(EDDY, "laptop")])]));
    feed.moved();
    cx.run_until_parked();
    for text in [
        "Account 11",
        "No account #11",
        "No account has this number.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_back();
    assert!(cx.find("members-row-7").is_some());
}

fn ada_before_the_roster(answer: impl FnOnce(&mut TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    answer(&mut cx);
    cx.host().never::<Query<ownership_role::Contract>>();
    cx.host().fills(rooms_trait::NAME, None);
    let view = cx.open::<Members>();
    on_a_phone(&mut cx);
    cx.update(&view, |members, _, cx| members.open(11, cx));
    cx.run_until_parked();
    cx
}

#[test]
fn a_member_page_says_it_is_reading_the_account_until_it_lands() {
    let cx = ada_before_the_roster(|cx| cx.host().never::<Query<Identity>>());
    assert!(cx.has_text("account 11") && cx.is_reading("Reading the account"));
    assert!(cx.back_handler().is_some(), "Back leaves the page it draws");
}

#[test]
fn a_member_page_says_why_the_account_was_refused_and_retry_reads_it_again() {
    let mut cx = ada_before_the_roster(|cx| {
        cx.host()
            .refuse::<Query<Identity>>("unavailable", "identity is not running here");
    });
    assert!(cx.has_text("Account 11") && cx.has_text("identity is not running here"));
    respond(&mut cx);
    cx.run_until_parked();
    cx.simulate_click("members-retry");
    cx.run_until_parked();
    assert!(cx.has_text("User · 1 device"));
}

#[test]
fn a_phone_titles_activity_by_what_each_transaction_did() {
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    let row = format!("{:?}", cx.node("members-signed-0"));
    assert!(row.contains("\"Post in #general\""), "{row}");
    let places: Vec<_> = cx
        .host()
        .requests::<ChainTx>()
        .into_iter()
        .map(|ask| (ask.tx, ask.most))
        .collect();
    assert_eq!(
        places,
        [
            (
                TxRef::At {
                    height: 12,
                    position: 0
                },
                view::described::MOST_READ_FOR_A_ROW
            ),
            (
                TxRef::At {
                    height: 11,
                    position: 0
                },
                view::described::MOST_READ_FOR_A_ROW
            ),
        ]
    );
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    cx.simulate_back();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    assert!(cx.has_text("chat · 2 bytes"), "{:?}", cx.texts());
}

#[test]
fn a_frame_whose_transaction_the_chain_lacks_says_which_program_was_used() {
    let mut cx = phone();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    for at in 0..2 {
        let row = format!("{:?}", cx.node(&format!("members-signed-{at}")));
        assert!(row.contains("\"Used chat\""), "{row}");
    }
}

#[test]
fn a_refused_description_leaves_the_size_and_is_logged() {
    let mut cx = phone();
    cx.host()
        .refuse::<ProgramDescribe>("internal", "describe trapped");
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    assert!(cx.has_text("chat · 2 bytes"), "{:?}", cx.texts());
    let logged = cx.host().requests::<view::methods::HostLog>();
    assert!(
        logged
            .iter()
            .any(|line| line == "Members: a description refused: internal: describe trapped"),
        "{logged:?}"
    );
}

#[test]
fn a_restored_phone_titles_its_activity() {
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    let bytes = cx.snapshot().unwrap();
    cx.restore::<Members>(&bytes).unwrap();
    cx.run_until_parked();
    assert!(cx.has_text("Post in #general"), "{:?}", cx.texts());
}

#[test]
fn a_member_page_says_it_is_reading_its_activity() {
    let mut cx = phone();
    cx.host().never::<Query<activity_trait::Asked>>();
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    assert!(cx.is_reading("Reading the activity"));
}

#[test]
fn a_member_page_with_nothing_signed_says_no_activity_was_recorded() {
    let mut cx = phone();
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    assert!(cx.has_text("No activity recorded."));
}

#[test]
fn a_program_named_apart_from_its_program_says_which_it_runs() {
    let mut cx = phone();
    cx.host().handle::<Query<Identity>>(knows(vec![
        person(7, "eddy", vec![key(EDDY, "laptop")]),
        account(
            12,
            "relay desk",
            identity::Control::System {
                program: "relay".into(),
            },
        ),
    ]));
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Program") && !cx.has_text("Program · relay"));
    cx.simulate_click("members-row-12");
    cx.run_until_parked();
    assert!(cx.has_text("Program · relay"));
}

fn parent<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    node.children()
        .iter()
        .find_map(|child| match child.key() == Some(key) {
            true => Some(node),
            false => parent(child, key),
        })
}

fn presses_44(cx: &TestAppContext, key: &str, drawn: f32) {
    let frame = parent(cx.root(), key).unwrap_or_else(|| panic!("no {key}"));
    let frame = &cx.styles()[frame.style().expect("a styled frame")];
    let declared = StyleRefinement::default()
        .h(view::design::rem(f64::from(drawn)))
        .border_1();
    assert_eq!(frame.size.height, declared.size.height, "{key}'s frame");
    assert_eq!(
        frame.border_widths.top, declared.border_widths.top,
        "{key}'s edge"
    );
    let reach = (drawn - 44.) / 2. - 1.;
    let press = style(cx, key);
    assert_eq!(
        (
            view::testing::drawn_px(press.inset.top),
            view::testing::drawn_px(press.inset.bottom)
        ),
        (Some(reach), Some(reach)),
        "{key}"
    );
}

#[test]
fn every_chip_and_small_button_presses_44_tall_within_its_row() {
    let mut cx = phone();
    for chip in 0..4 {
        presses_44(&cx, &format!("members-chip-{chip}"), 32.);
    }
    let row = style(&cx, "members-chips");
    let padded = StyleRefinement::default().py(view::design::space::SM);
    assert_eq!(
        (row.padding.top, row.padding.bottom),
        (padded.padding.top, padded.padding.bottom)
    );
    cx.simulate_click("members-row-11");
    cx.run_until_parked();
    small_presses_44(&cx, "members-open-dm");
    small_presses_44(&cx, "members-explorer");
}

fn small_presses_44(cx: &TestAppContext, key: &str) {
    let press = style(cx, key);
    assert_eq!(
        view::testing::drawn_px(press.size.height),
        Some(44.),
        "{key}"
    );
    assert_eq!(
        (
            view::testing::drawn_px(press.margin.top),
            view::testing::drawn_px(press.margin.bottom)
        ),
        (Some(-4.), Some(-4.)),
        "{key}"
    );
    let face = &cx.node(key).children()[0];
    let face = &cx.styles()[face.style().expect("a styled face")];
    let drawn = StyleRefinement::default().h(view::design::rem(36.));
    assert_eq!(face.size.height, drawn.size.height, "{key}'s face");
}

#[test]
fn a_member_picked_on_the_roster_the_view_opened_on_is_a_visit_over_it() {
    use view::methods::{HostNavigate, Navigation};
    let mut cx = phone();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"7".to_vec())]);
}

#[test]
fn a_linked_member_is_the_windows_to_leave_and_the_roster_is_returned_to() {
    use view::methods::{HostNavigate, HostReturn, HostRoute, Navigation};
    let mut cx = phone();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"9".to_vec())));
    assert_eq!(cx.back_handler(), None);
    cx.simulate_click("members-member-back");
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Back));
    cx.simulate_click("members-member-list");
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(Vec::new())));
    assert!(cx.find("members-row-7").is_some(), "{:?}", cx.texts());
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(
        cx.find("members-member-list").is_none(),
        "Back leads there from a member opened there"
    );
    cx.host().stream::<HostReturn>().send(Vec::new());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_member_with_many_devices_and_much_activity_opens_as_soon_as_one_with_little() {
    let waited = |many: u8| {
        let mut cx = phone();
        let keys = (1..=many).map(|device| key(&[device; 3], "phone"));
        let eddy = person(7, "eddy", keys.collect());
        cx.host().handle::<Query<Identity>>(knows(vec![eddy]));
        let blocks = (1..=u64::from(many)).map(|height| block(height, vec![tx(EDDY)]));
        chain(&mut cx, blocks.collect());
        cx.simulate_click("members-row-7");
        let asked = cx.host().requests::<ChainTx>().len();
        assert_eq!(asked, usize::from(many), "a transaction for each row");
        cx.reports().len()
    };
    assert_eq!(
        waited(1),
        waited(8),
        "each device and row is asked while the others answer"
    );
}
