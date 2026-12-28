//! The menu bar's rows, from what a device holds, against a fake host.
use view::methods::Hosted;
use view::testing::{StreamSender, TestNotifier};

use super::*;

const NOW: u64 = 1_798_459_200;

fn started(kinds: &[&str]) -> (TestNotifier<SidebarNotices>, StreamSender<WatchNotifyHeld>) {
    let mut cx = TestNotifier::new();
    let kinds: Vec<String> = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    cx.host().handle::<HostMethods>(move |()| {
        Ok(Hosted {
            level: view::wire::HELD_LEVEL,
            kinds: kinds.clone(),
        })
    });
    cx.host().handle::<SetNotifyMenu>(|_| Ok(()));
    let held = cx.host().stream();
    cx.start();
    cx.run_until_parked();
    (cx, held)
}

fn notice(id: u64, title: &str, body: &str) -> HeldNotice {
    HeldNotice {
        id,
        title: title.into(),
        body: body.into(),
        at: NOW - 100 + id,
        count: 1,
        ..HeldNotice::default()
    }
}

fn about(item: &str, notice: HeldNotice) -> HeldNotice {
    HeldNotice {
        program: "ducktape-industries/chat".into(),
        item: item.into(),
        item_title: format!("#{item}"),
        ..notice
    }
}

fn waits(notice: HeldNotice) -> HeldNotice {
    HeldNotice {
        attention: true,
        waits: true,
        ..notice
    }
}

fn newest_first(mut held: Vec<HeldNotice>) -> Vec<HeldNotice> {
    held.sort_by_key(|notice| Reverse(notice.at));
    held
}

fn said(part: &NoticeMenuPart) -> Vec<(Option<u64>, &str, u32)> {
    let rows = part.rows.iter();
    rows.map(|row| (row.opens, row.words.as_str(), row.count))
        .collect()
}

#[test]
fn who_rings_and_what_waits_stand_before_what_is_unread() {
    let rings = HeldNotice {
        rings: true,
        ..notice(5, "Grace is calling", "")
    };
    let held = newest_first(vec![
        waits(notice(1, "Approve?", "Move the domain to the new host?")),
        waits(notice(2, "Approve?", "Send the letter?")),
        notice(3, "ada replied", "Done"),
        rings,
        waits(notice(6, "Approve?", "Close the old room?")),
    ]);
    let menu = menu(&held);
    let titles: Vec<&str> = menu.parts.iter().map(|part| part.title.as_str()).collect();
    assert_eq!(titles, ["Needs you", "Unread"]);
    assert_eq!(
        said(&menu.parts[0]),
        [
            (Some(5), "Grace is calling", 0),
            (Some(1), "Move the domain to the new host?", 0),
            (Some(2), "Send the letter?", 0),
            (None, "1 more…", 0),
        ]
    );
    assert_eq!(menu.parts[0].rows[1].since, Some(NOW - 99));
    assert_eq!(
        menu.parts[0].rows[1].tip,
        "Approve?: Move the domain to the new host?"
    );
    assert_eq!(said(&menu.parts[1]), [(Some(3), "ada replied", 1)]);
}

#[test]
fn what_needs_the_reader_stands_apart_where_nothing_else_is_unread() {
    let menu = menu(&[waits(notice(1, "Approve?", "Send the letter?"))]);
    let titles: Vec<&str> = menu.parts.iter().map(|part| part.title.as_str()).collect();
    assert_eq!(titles, ["Needs you", ""]);
    assert!(menu.parts[1].rows.is_empty());
}

#[test]
fn what_is_unread_of_one_thing_is_one_row_that_opens_the_newest() {
    let read = HeldNotice {
        read: true,
        ..about("general", notice(6, "ada", "Morning"))
    };
    let several = HeldNotice {
        count: 3,
        ..about("general", notice(2, "ada", "Ready?"))
    };
    let held = newest_first(vec![
        several,
        about("release", notice(3, "grace", "Cut it")),
        about("general", notice(4, "kevin", "Yes")),
        notice(5, "A new version of the app", ""),
        read,
    ]);
    let menu = menu(&held);
    assert_eq!(
        said(&menu.parts[0]),
        [
            (Some(5), "A new version of the app", 1),
            (Some(4), "#general", 4),
            (Some(3), "#release", 1),
        ]
    );
}

#[test]
fn a_long_line_is_cut_and_whole_in_its_tip() {
    let long = "The night build failed on the third of the four machines we rent";
    let menu = menu(&[notice(1, long, "")]);
    let row = &menu.parts[0].rows[0];
    assert_eq!(row.words, "The night build failed on the third of…");
    assert_eq!(row.tip, long);
}

#[test]
fn the_app_is_told_each_time_the_menu_is_another() {
    let (mut cx, held) = started(&[SetNotifyMenu::KIND]);
    let item = |put: Vec<HeldNotice>, gone: Vec<u64>| HeldNotices {
        now: NOW,
        put,
        gone,
    };
    held.send(item(vec![notice(1, "ada replied", "Done")], Vec::new()));
    held.send(item(vec![notice(1, "ada replied", "Done")], Vec::new()));
    held.send(item(Vec::new(), vec![1]));
    cx.run_until_parked();
    let said = cx.host().requests::<SetNotifyMenu>();
    let parts: Vec<usize> = said.iter().map(|menu| menu.parts.len()).collect();
    assert_eq!(parts, [1, 0]);
}

#[test]
fn a_device_with_no_menu_bar_is_asked_for_nothing() {
    let (_cx, held) = started(&[]);
    assert!(!held.subscribed());
}
