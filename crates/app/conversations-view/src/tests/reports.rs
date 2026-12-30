//! Reports as whoever runs the network reads and answers them, opened by its link, on the desk and
//! on a phone.
use super::*;
use conversations::{Op, ReportRow, Settled};

pub(super) fn reported(number: u64, seq: u64) -> ReportRow {
    ReportRow {
        number,
        resource: a_page(),
        seq: Some(seq),
        author: Some(Principal::Account(8)),
        text: Some("hi there".into()),
        note: Some("Threatens me".into()),
        by: 7,
        time: 1_799_999_000_000,
        settled: None,
    }
}

fn link_of(number: u64) -> String {
    let report = conversations::Resource::new(
        conversations::PROGRAM,
        conversations::attributed::REPORT,
        &number.to_string(),
    );
    conversations::link::path(&Address::of(report), None).join("/")
}

pub(super) fn settled(number: u64) -> ReportRow {
    ReportRow {
        settled: Some(Settled {
            by: 7,
            time: 1_799_999_500_000,
        }),
        ..reported(number, 2)
    }
}

const A_PAGE: usize = 2;

pub(super) fn operating(
    route: &str,
    touch: bool,
    reports: Vec<ReportRow>,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    let answering = talk.clone();
    let (mut cx, view, talk) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                Ok(match query {
                    conversations::Query::Reports { page: asked } => {
                        let from = asked.after.map_or(0, |after| usize::from(after[0]));
                        let to = reports.len().min(from + A_PAGE);
                        conversations::Reply::Reports(::chat::PageResponse {
                            next: (to < reports.len()).then(|| vec![to as u8]),
                            ..page(reports[from..to].to_vec())
                        })
                    }
                    query => answering.answer(query),
                })
            });
        let accounts = [person(7, "eddy"), person(8, "ada")];
        cx.host()
            .handle::<Ask<Identity>>(move |query| in_the_roster(&accounts, query));
        cx.host()
            .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    });
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    (cx, view, talk)
}

#[test]
fn on_the_desk_the_first_report_stands_beside_the_list_and_another_is_picked_from_it() {
    let (mut cx, view, _) = operating("reports", false, vec![reported(2, 2), settled(1)]);
    view.read(|chat| assert!(chat.room.is_none(), "it takes the room's place"));
    assert!(cx.find("report-settle").is_some(), "{:?}", cx.texts());
    cx.simulate_click("report-1");
    cx.run_until_parked();
    assert!(cx.find("report-settle").is_none(), "it is settled already");
    assert!(cx.find("report-settling").is_some());
}

#[test]
fn the_reports_are_walked_by_arrows_and_each_says_what_who_and_when() {
    let (mut cx, view, _) = operating("reports", false, vec![reported(2, 2), settled(1)]);
    let heard = |cx: &TestAppContext, row: &str| {
        let label = cx.interactivity(row).aria.label.as_ref();
        label.map(ToString::to_string).unwrap_or_default()
    };
    let new = heard(&cx, "report-2");
    assert!(new.starts_with("Message by ada, New, eddy, "), "{new}");
    let is_in_words = [" minute ago", " minutes ago"].map(|age| new.ends_with(age));
    assert!(is_in_words.contains(&true), "{new}");
    assert_eq!(cx.interactivity("report-2").aria.selected, Some(true));
    cx.simulate_focus("reports-walked");
    cx.simulate_key_down("reports-walked", "down");
    cx.run_until_parked();
    assert!(cx.interactivity("report-1").aria.active_descendant);
    cx.simulate_key_down("reports-walked", "enter");
    cx.run_until_parked();
    let shown = view.read(|chat| chat.reports.shown().map(|row| row.number));
    assert_eq!(shown, Some(1));
}

#[test]
fn an_answer_to_a_report_says_what_it_did() {
    let (mut cx, _view, _) = operating("reports", false, vec![reported(2, 2)]);
    let told = |cx: &TestAppContext, place: &str| {
        let said = cx.find(place).and_then(|told| told.children().first());
        let said = said.and_then(|said| said.interactivity());
        let label = said.and_then(|said| said.aria.label.as_ref());
        label.map(ToString::to_string).unwrap_or_default()
    };
    cx.simulate_click("report-delete");
    cx.run_until_parked();
    cx.simulate_slide_to("report-delete-it");
    assert_eq!(told(&cx, "results"), "Message deleted");
    cx.simulate_click("report-settle");
    cx.run_until_parked();
    assert_eq!(told(&cx, "results"), "Settled");
    cx.simulate_click("report-suspend");
    cx.run_until_parked();
    cx.simulate_click("trust-confirm");
    cx.run_until_parked();
    assert_eq!(told(&cx, "trust-told"), "Suspended ada");
}

#[test]
fn a_window_small_from_large_letters_stacks_the_reports_over_the_picked_one() {
    let (mut cx, _view, _) = operating("reports", false, vec![reported(2, 2)]);
    assert!(cx.style("reports-list").border_widths.right.is_some());
    cx.simulate_resize(449., 289.);
    cx.run_until_parked();
    assert!(cx.style("reports-list").border_widths.right.is_none());
    assert!(cx.find("report-settle").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_reports_link_opens_that_one() {
    for touch in [false, true] {
        let (cx, view, _) = operating(&link_of(1), touch, vec![reported(2, 2), settled(1)]);
        let shown = view.read(|chat| chat.reports.shown().map(|row| row.number));
        assert_eq!(shown, Some(1), "touch {touch}: {:?}", cx.texts());
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_some(), "touch {touch}: it fills");
    }
}

#[test]
fn a_reports_link_reads_down_to_one_on_a_later_page() {
    let reports = (1..=7).rev().map(|number| reported(number, 2));
    let (cx, view, _) = operating(&link_of(1), false, reports.collect());
    let shown = view.read(|chat| chat.reports.shown().map(|row| row.number));
    assert_eq!(shown, Some(1), "{:?}", cx.texts());
}

#[test]
fn the_message_is_deleted_once_confirmed_and_the_report_settled() {
    let (mut cx, _view, talk) = operating("reports", false, vec![reported(2, 2)]);
    cx.simulate_click("report-delete");
    cx.run_until_parked();
    assert!(talk.posted.borrow().is_empty(), "it asks first");
    cx.simulate_slide_to("report-delete-it");
    assert!(cx.find("report-deleting").is_none());
    cx.simulate_click("report-settle");
    cx.run_until_parked();
    let delete = Op::Delete {
        resource: a_page(),
        seq: 2,
    };
    let settle = Op::SettleReport { number: 2 };
    assert_eq!(*talk.posted.borrow(), [delete, settle]);
}

#[test]
fn its_author_is_suspended_once_confirmed() {
    let (mut cx, _view, _) = operating("reports", false, vec![reported(2, 2)]);
    cx.simulate_click("report-suspend");
    cx.run_until_parked();
    cx.simulate_click("trust-confirm");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Identity>>();
    assert!(
        matches!(
            sent.as_slice(),
            [identity::Op::Pause {
                account: 8,
                paused: true
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_reported_account_is_judged_once_the_view_knows_who_keeps_the_accounts() {
    let people = "acme/people";
    let profile = ReportRow {
        resource: trust_view::account(people, 8),
        seq: None,
        author: None,
        text: None,
        ..reported(2, 2)
    };
    let (mut cx, _view, _) = operating("reports", false, vec![profile]);
    assert!(cx.find("report-suspend").is_none(), "{:?}", cx.texts());
    let accounts = [person(7, "eddy"), person(8, "ada")];
    cx.host()
        .handle::<Ask<identity_role::Contract>>(move |asked| {
            Ok(identity_role::mock::held(&accounts, &asked).expect("the role is asked"))
        });
    cx.host().fills(abi::role::IDENTITY, Some(people));
    cx.run_until_parked();
    assert!(cx.find("report-suspend").is_some(), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_back_lets_go_of_the_dialog_then_the_report() {
    let (mut cx, _view, _) = operating("reports", true, vec![reported(2, 2)]);
    assert!(cx.find("report-detail").is_none(), "the list first");
    cx.simulate_click("report-2");
    cx.run_until_parked();
    cx.simulate_click("report-delete");
    cx.run_until_parked();
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("report-deleting").is_none());
    assert!(cx.find("report-detail").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("report-detail").is_none());
    assert!(cx.find("report-2").is_some());
}

#[test]
fn a_rooms_route_puts_the_reports_away() {
    let (mut cx, view, _) = operating("reports", false, vec![reported(2, 2)]);
    cx.host().stream::<HostRoute>().send(route());
    cx.run_until_parked();
    view.read(|chat| assert!(!chat.reports.opened));
    assert!(cx.has_text("a third"), "{:?}", cx.texts());
}

#[test]
fn every_report_is_one_item_of_a_pane() {
    assert_eq!(crate::watch::item_of(&link_of(3)), "reports");
    assert_eq!(crate::watch::item_of("reports"), "reports");
    assert_ne!(crate::watch::item_of(&route()), "reports");
}
