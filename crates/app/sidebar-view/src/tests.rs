//! The sidebar's rows over the host's events, natively: what an opening, a retitle, a notice the
//! person was told, a star and a removal write, and the order the rows show in.
use std::collections::BTreeSet;

use view::methods::{
    LinkPlace, SlotPane, SlotShowing, SlotUnread, SlotUnreadItem, SlotWindow, SlotWindows,
};

use abi::BlobId;
use abi::open::Open;
use programs::Programs;
use view::methods::{
    BlobManifest, BlobSection, CarriedView, HostHaptic, Manifested, Sectioned, SlotFace, SlotRail,
    SlotRow, SlotShowingFrom, WatchSlotRail, WatchSlotShowingFrom,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;
use view::wire::manifest::Manifest;

use crate::model::{KeptRow, OpenItem, Rows, Writes, open_key, told_the_person};
use crate::workspace::Holder;
use crate::{Mode, Node, Sidebar};
use attribution::Filed;
use hierarchy::{Hierarchy, Parent, Placed};
use std::rc::Rc;

mod apart;
mod apps;
mod archived;
mod asking;
mod begins;
mod by_hand;
mod by_keys;
mod coming;
mod devices;
mod finding;
mod folder_names;
mod glances;
mod groups;
mod korean;
mod letters;
mod names;
mod new_code;
mod phone;
mod previews;
mod pulling;
mod screens;
mod tidy_line;
mod two_writers;
mod waits;

fn windows(here: u32, front: u32, panes: &[(u32, &str, &str)]) -> SlotWindows {
    let mut windows: Vec<SlotWindow> = Vec::new();
    for (window, program, item) in panes {
        let pane = SlotPane {
            program: (*program).into(),
            item: (*item).into(),
            title: format!("#{item}"),
        };
        match windows.iter_mut().find(|seen| seen.window == *window) {
            Some(seen) => seen.panes.push(pane),
            None => windows.push(SlotWindow {
                window: *window,
                panes: vec![pane],
                front_pane: 0,
            }),
        }
    }
    SlotWindows {
        here,
        front: Some(front),
        windows,
    }
}

fn opened(window: u32, program: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
        window,
        program: program.into(),
        item: item.into(),
        title: title.into(),
        retitled: false,
        before: String::new(),
    }
}

fn turned(program: &str, before: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
        before: before.into(),
        ..opened(1, program, item, title)
    }
}

fn shown_titles(rows: &Rows) -> Vec<String> {
    (rows.shown().into_iter())
        .map(|(_, item)| item.title.clone())
        .collect()
}

fn retitled(window: u32, program: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
        retitled: true,
        ..opened(window, program, item, title)
    }
}

struct Openings(view::testing::StreamSender<WatchSlotShowingFrom>);

impl Openings {
    fn send(&self, showing: SlotShowing) {
        self.0.send(SlotShowingFrom {
            showing,
            origin: None,
        });
    }
}

fn openings(cx: &TestAppContext) -> Openings {
    Openings(cx.host().stream::<WatchSlotShowingFrom>())
}

fn unread(items: &[(&str, &str, u64)]) -> SlotUnread {
    SlotUnread {
        items: items
            .iter()
            .map(|(program, item, posted)| SlotUnreadItem {
                program: (*program).into(),
                item: (*item).into(),
                title: format!("#{item}"),
                unread: 1,
                posted: *posted,
            })
            .collect(),
    }
}

fn applied(rows: &mut Rows, writes: Writes) {
    rows.apply(&writes);
}

fn shown_items(rows: &Rows) -> Vec<String> {
    (rows.shown().into_iter())
        .map(|(_, item)| item.item.clone())
        .collect()
}

fn notified(program: &str, item: &str) -> Filed {
    Filed {
        program: program.into(),
        item: item.into(),
        title: format!("#{item}"),
        conversation: None,
    }
}

fn in_words(notice: attribution::Notice, filed: bool) -> Open<attribution::Told> {
    let object = &notice.change.source.object;
    let item = notified(&notice.change.source.program, object.id());
    let words = attribution::Words {
        title: item.title.clone(),
        body: notice.change.reason.said(),
        link: None,
        filed: filed.then_some(item),
        leave: None,
        waits: false,
    };
    Open::from(attribution::Told::from(attribution::Worded {
        words: Some(words),
        stands: true,
        ends: None,
        notice,
    }))
}

/// A notice taken back since: what it told is not said again.
fn taken_back(notice: attribution::Notice) -> Open<attribution::Told> {
    Open::from(attribution::Told::from(attribution::Worded {
        words: None,
        stands: false,
        ends: None,
        notice,
    }))
}

/// The page of `notices` after `after` as the role answers it, each finished by `finish`.
fn told_since(
    notices: &[attribution::Notice],
    after: u64,
    finish: impl Fn(attribution::Notice) -> Open<attribution::Told>,
) -> attribution::Reply {
    let newer = || notices.iter().filter(|notice| notice.change.seq > after);
    let told = newer().filter(|notice| notice.strength != attribution::Strength::Quiet);
    attribution::Reply::ToldSince(attribution::ToldPage {
        height: 1,
        items: told.cloned().map(finish).collect(),
        through: newer()
            .next_back()
            .map_or(after, |notice| notice.change.seq),
        more: false,
    })
}

fn notice(
    seq: u64,
    strength: attribution::Strength,
    kind: attribution::Kind,
) -> attribution::Notice {
    attribution::Notice {
        change: attribution::Change {
            seq,
            source: attribution::Source {
                program: "pages".into(),
                object: attribution::Object::new("page", format!("p{seq}")).unwrap(),
            },
            revision: 0,
            recipient: READER,
            reason: attribution::Reason::Mention,
            kind,
            detail: Vec::new(),
            actor: attribution::Actor::Account(8),
            cause: attribution::Cause::Direct,
            height: seq,
        },
        strength,
    }
}

const READER: u64 = 7;

fn filer_here() -> SlotWindows {
    windows(1, 1, &[(1, "chat", "x")])
}

#[test]
fn a_write_carries_only_what_moved_and_a_new_row_is_only_offered_its_place() {
    use files_sealed::settings::Write;
    let fields = |rows: &Rows, writes: &Writes| {
        let edits = crate::sharing::edits(&rows.open, writes);
        let fields = edits.iter().flat_map(|(write, items)| {
            let named = items.iter().map(|(key, _)| key.split('/').nth(1).unwrap());
            named.map(|field| (*write, field.to_owned()))
        });
        fields.collect::<Vec<_>>()
    };
    let named = |write, fields: &[&str]| {
        let fields = fields.iter().map(|field| (write, (*field).to_owned()));
        fields.collect::<Vec<_>>()
    };
    let mut rows = Rows::default();
    let new = rows.opened(&opened(1, "chat", "general", "#general"));
    let placed = [named(Write::Edit, &["row"]), named(Write::Add, &["place"])];
    assert_eq!(fields(&rows, &new), placed.concat());
    applied(&mut rows, new);
    let titled = rows.opened(&retitled(1, "chat", "general", "#town"));
    assert_eq!(fields(&rows, &titled), named(Write::Edit, &["row"]));
    applied(&mut rows, titled);
    let starred = rows.starred("chat", "general", "");
    assert_eq!(fields(&rows, &starred), named(Write::Edit, &["star"]));
    applied(&mut rows, starred);
    let removed = rows.removed(&open_key("chat", "general"));
    let all = named(Write::Edit, &["group", "place", "row", "star"]);
    assert_eq!(fields(&rows, &removed), all);
}

#[test]
fn a_notice_raises_a_row_only_where_its_strength_told_the_person() {
    use attribution::{Kind, Strength};
    let cases = [
        (Strength::Ring, true, true),
        (Strength::Alert, true, true),
        (Strength::Present, true, false),
        (Strength::Quiet, false, false),
    ];
    for (strength, followed_live, caught_up_on) in cases {
        let added = notice(1, strength, Kind::Added);
        assert_eq!(
            told_the_person(&added, false),
            followed_live,
            "{strength:?} as it happens"
        );
        assert_eq!(
            told_the_person(&added, true),
            caught_up_on,
            "{strength:?} caught up on"
        );
    }
    let withdrawn = notice(1, Strength::Alert, Kind::Withdrawn);
    assert!(
        !told_the_person(&withdrawn, false),
        "a withdrawal raises nothing"
    );
}

#[test]
fn desk_with_no_point_starts_at_the_newest_notice_and_keeps_a_point_it_has() {
    let started = Writes {
        noticed: Some(7),
        ..Writes::default()
    };
    assert_eq!(Rows::default().started(7), started);
    let kept = Rows {
        noticed: Some(3),
        ..Rows::default()
    };
    assert!(kept.started(7).is_empty());
}

#[test]
fn notices_append_a_row_each_below_the_rows_and_move_the_point_to_the_last_read() {
    let mut rows = Rows {
        noticed: Some(3),
        ..Rows::default()
    };
    let writes = rows.opened(&opened(1, "pages", "7", "Plans"));
    applied(&mut rows, writes);
    let writes = rows.noticed(
        &filer_here(),
        Some(5),
        &[notified("chat", "a"), notified("chat", "b")],
    );
    assert_eq!(writes.noticed, Some(5));
    applied(&mut rows, writes);
    assert_eq!(shown_items(&rows), ["7", "a", "b"]);
    assert_eq!(rows.noticed, Some(5));
}

#[test]
fn a_notice_about_a_row_already_there_adds_none_and_the_point_never_moves_back() {
    let mut rows = Rows {
        noticed: Some(6),
        ..Rows::default()
    };
    let writes = rows.opened(&opened(1, "chat", "a", "#a"));
    applied(&mut rows, writes);
    let writes = rows.noticed(&filer_here(), Some(4), &[notified("chat", "a")]);
    assert!(writes.is_empty());
    let writes = rows.noticed(
        &filer_here(),
        Some(8),
        &[notified("chat", "b"), notified("chat", "b")],
    );
    assert_eq!(
        writes.open.len(),
        1,
        "two notices about one item raise one row"
    );
}

#[test]
fn only_the_filer_window_takes_notices_in() {
    let rows = Rows {
        noticed: Some(1),
        ..Rows::default()
    };
    let other = windows(2, 1, &[(1, "chat", "x"), (2, "chat", "y")]);
    assert!(
        rows.noticed(&other, Some(2), &[notified("chat", "a")])
            .is_empty()
    );
}

#[test]
fn cleared_drops_every_unstarred_row_and_keeps_the_starred() {
    let mut rows = Rows::default();
    for item in ["a", "b", "c"] {
        let writes = rows.opened(&opened(1, "chat", item, item));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("chat", "b", "");
    applied(&mut rows, starred);
    let cleared = rows.cleared();
    applied(&mut rows, cleared);
    assert_eq!(shown_items(&rows), ["b"]);
}

#[test]
fn starring_an_item_with_no_row_pins_a_new_row_and_unstarring_keeps_its_order() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "a", "#a"));
    applied(&mut rows, writes);
    let starred = rows.starred("pages", "9", "Spec");
    applied(&mut rows, starred);
    assert_eq!(
        shown_items(&rows),
        ["9", "a"],
        "a starred row is pinned first"
    );
    assert!(rows.is_starred("pages", "9"));
    let unstarred = rows.starred("pages", "9", "Spec");
    applied(&mut rows, unstarred);
    assert_eq!(
        shown_items(&rows),
        ["a", "9"],
        "unstarred, it sits at its place"
    );
}

#[test]
fn an_opening_in_any_window_of_the_network_adds_its_row_and_only_when_absent() {
    let popped = Rows::default().opened(&opened(2, "pages", "7", "Plans"));
    assert_eq!(
        popped.open.len(),
        1,
        "a pane in a window of its own is a frame too"
    );
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "general", "#general"));
    assert_eq!(writes.open.len(), 1);
    assert_eq!(writes.open[0].0, open_key("chat", "general"));
    applied(&mut rows, writes);
    let starred = rows.starred("chat", "general", "");
    applied(&mut rows, starred);
    assert!(
        rows.opened(&opened(1, "chat", "general", "#general"))
            .is_empty(),
        "opening a known item again rewrites nothing, so its star stays"
    );
    assert!(rows.opened(&opened(1, "chat", "", "")).is_empty());
}

#[test]
fn a_frame_turning_to_another_item_takes_its_row_over_in_place() {
    let mut rows = Rows::default();
    for (item, title) in [("1231", "T-1231"), ("1244", "T-1244")] {
        let writes = rows.opened(&opened(1, "task", item, title));
        applied(&mut rows, writes);
    }
    let writes = rows.opened(&turned("task", "1231", "1258", "T-1258"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_titles(&rows),
        ["T-1258", "T-1244"],
        "the frame's row is the item it shows now, where the row stood"
    );
    let writes = rows.opened(&turned("task", "1258", "1244", "T-1244"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_titles(&rows),
        ["T-1244"],
        "turning to an item that has its row already leaves that one row"
    );
}

#[test]
fn a_starred_row_stays_when_its_frame_turns_away() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "task", "1231", "T-1231"));
    applied(&mut rows, writes);
    let starred = rows.starred("task", "1231", "");
    applied(&mut rows, starred);
    let writes = rows.opened(&turned("task", "1231", "1258", "T-1258"));
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["T-1231", "T-1258"]);
}

#[test]
fn a_frame_coming_to_its_first_item_or_retitled_takes_no_row_over() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "task", "1231", "T-1231"));
    applied(&mut rows, writes);
    let writes = rows.opened(&turned("task", "", "1244", "T-1244"));
    applied(&mut rows, writes);
    let retitled_with_before = SlotShowing {
        retitled: true,
        ..turned("task", "1231", "1244", "T-1244, renamed")
    };
    let writes = rows.opened(&retitled_with_before);
    assert!(writes.dropped.is_empty());
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["T-1231", "T-1244, renamed"]);
}

#[test]
fn a_removed_row_stays_gone_through_everything_but_a_new_opening() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "Plans"));
    applied(&mut rows, writes);
    let key = open_key("pages", "7");
    let removed = rows.removed(&key);
    applied(&mut rows, removed);
    for title in ["Plans", "Plans, commented", "Plans, written"] {
        assert!(
            rows.opened(&retitled(1, "pages", "7", title)).is_empty(),
            "work in the page it still shows renames no row into being"
        );
    }
    let again = rows.opened(&opened(1, "pages", "7", "Plans"));
    assert_eq!(again.open.len(), 1, "opened again, it is a row again");
    assert_eq!(again.open[0].0, key);
}

#[test]
fn a_title_lands_only_on_the_row_of_the_item_it_names() {
    let mut rows = Rows::default();
    for (room, title) in [("general", "#general"), ("all", "#engineering/all")] {
        let writes = rows.opened(&opened(1, "chat", room, title));
        applied(&mut rows, writes);
    }
    let titles: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.title.as_str())
        .collect();
    assert_eq!(titles, ["#general", "#engineering/all"]);
}

#[test]
fn an_item_unread_in_the_centre_raises_no_row_and_the_row_a_notice_raised_wears_its_dot() {
    let mut rows = Rows::default();
    rows.heard_unread(unread(&[("chat", "general", 12)]));
    assert!(
        rows.open.is_empty(),
        "the centre's unread list raises nothing"
    );
    let raised = rows.noticed(&filer_here(), Some(12), &[notified("chat", "general")]);
    applied(&mut rows, raised);
    assert!(rows.is_unread("chat", "general"));
}

#[test]
fn the_dot_is_the_centres_unread_wherever_it_was_read_and_a_row_already_there_stays_put() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "dm", "Kevin"));
    applied(&mut rows, writes);
    let elsewhere = windows(1, 1, &[(1, "pages", "7")]);
    let mention = unread(&[("chat", "dm", 12)]);
    rows.heard_unread(mention.clone());
    let listed = rows.noticed(&elsewhere, Some(12), &[notified("chat", "dm")]);
    assert!(
        listed.open.is_empty(),
        "the row already there is not written again"
    );
    applied(&mut rows, listed);
    assert!(rows.unread.contains(&open_key("chat", "dm")));
    let (_, item) = rows.shown()[0];
    assert_eq!((item.title.as_str(), item.place), ("Kevin", 0));
    rows.heard_unread(unread(&[]));
    assert!(rows.unread.is_empty(), "read anywhere, the dot goes");
}

#[test]
fn with_no_window_focused_the_lowest_window_files_and_the_open_item_lights() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "dm", "Kevin"));
    applied(&mut rows, writes);
    let unfocused = |here| SlotWindows {
        front: None,
        ..windows(here, 1, &[(1, "chat", "dm"), (2, "pages", "7")])
    };
    let mention = unread(&[("chat", "dm", 10)]);
    let told = [notified("chat", "dm")];
    assert!(
        rows.noticed(&unfocused(2), Some(10), &told).is_empty(),
        "one copy files"
    );
    assert_eq!(
        rows.noticed(&unfocused(1), Some(10), &told).noticed,
        Some(10)
    );
    rows.heard_unread(mention.clone());
    assert!(
        rows.unread.contains(&open_key("chat", "dm")),
        "the room on screen out of focus lights"
    );
}

#[test]
fn a_listed_item_keeps_its_place_when_opened_and_opening_it_reads_nothing_here() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let listed = rows.noticed(&front, Some(10), &[notified("chat", "general")]);
    applied(&mut rows, listed);
    let renamed = rows.opened(&retitled(1, "chat", "general", "#lobby"));
    assert_eq!(renamed.open[0].1.title, "#lobby");
    applied(&mut rows, renamed);
    assert!(
        rows.opened(&opened(1, "chat", "general", "#lobby"))
            .open
            .is_empty(),
        "the centre owns read: an opening writes nothing"
    );
    assert_eq!(rows.open[&open_key("chat", "general")].place, 0);
}

#[test]
fn starred_rows_come_first_then_the_order_they_were_opened() {
    let mut rows = Rows::default();
    let item = |program: &str, item: &str, place, favourite| OpenItem {
        program: program.into(),
        item: item.into(),
        title: String::new(),
        place,
        favourite,
        pushed: false,
        group: None,
    };
    rows.open
        .insert(open_key("chat", "a"), item("chat", "a", 0, false));
    rows.open
        .insert(open_key("chat", "b"), item("chat", "b", 1, true));
    rows.open
        .insert(open_key("chat", "c"), item("chat", "c", 2, false));
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.item.as_str())
        .collect();
    assert_eq!(order, ["b", "a", "c"]);
}

fn grouped_desk(rows: &[(&str, u64, bool, Option<&str>)]) -> Rows {
    let mut desk = Rows::default();
    for (item, place, favourite, group) in rows {
        let row = OpenItem {
            program: "chat".into(),
            item: (*item).into(),
            title: String::new(),
            place: *place,
            favourite: *favourite,
            pushed: false,
            group: group.map(str::to_owned),
        };
        desk.open.insert(open_key("chat", item), row);
    }
    desk
}

fn shown_groups(rows: &Rows) -> Vec<(&str, Option<&str>)> {
    (rows.shown().into_iter())
        .map(|(_, row)| (row.item.as_str(), row.shown_group()))
        .collect()
}

#[test]
fn a_group_shows_at_its_first_rows_place_and_a_starred_row_outside_its_group() {
    let rows = grouped_desk(&[
        ("a", 0, false, None),
        ("b", 1, false, Some("Release")),
        ("c", 2, false, None),
        ("d", 3, false, Some("Release")),
        ("e", 4, true, Some("Release")),
    ]);
    assert_eq!(
        shown_groups(&rows),
        [
            ("e", None),
            ("a", None),
            ("b", Some("Release")),
            ("d", Some("Release")),
            ("c", None),
        ]
    );
}

#[test]
fn a_row_placed_onto_a_row_of_another_group_joins_it_and_onto_an_ungrouped_row_leaves_its_own() {
    let mut rows = grouped_desk(&[
        ("a", 0, false, None),
        ("b", 1, false, Some("Release")),
        ("c", 2, false, None),
        ("d", 3, false, Some("Release")),
    ]);
    let key = |item: &str| open_key("chat", item);
    let writes = rows.placed(&key("c"), &key("b"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_groups(&rows),
        [
            ("a", None),
            ("c", Some("Release")),
            ("b", Some("Release")),
            ("d", Some("Release")),
        ]
    );
    let writes = rows.placed(&key("d"), &key("a"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_groups(&rows),
        [
            ("d", None),
            ("a", None),
            ("c", Some("Release")),
            ("b", Some("Release")),
        ]
    );
}

#[test]
fn a_row_in_a_group_stays_when_its_frame_turns_away_and_what_it_turned_to_is_in_none() {
    let mut rows = grouped_desk(&[("a", 0, false, Some("Release")), ("b", 1, false, None)]);
    let writes = rows.opened(&turned("chat", "a", "c", "#c"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_groups(&rows),
        [("a", Some("Release")), ("b", None), ("c", None)]
    );
    let writes = rows.opened(&turned("chat", "c", "a", "#a"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_groups(&rows),
        [("a", Some("Release")), ("b", None)],
        "turning back leaves Desk as it was"
    );
}

#[test]
fn a_retitle_renames_its_row_keeping_its_star_and_an_empty_title_keeps_the_one_kept() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "#7"));
    applied(&mut rows, writes);
    let starred = rows.starred("pages", "7", "");
    applied(&mut rows, starred);
    let writes = rows.opened(&retitled(1, "pages", "7", "Plans"));
    let (_, item) = &writes.open[0];
    assert_eq!(item.title, "Plans");
    assert!(item.favourite, "a new title keeps the star");
    applied(&mut rows, writes);
    assert!(
        rows.opened(&retitled(1, "pages", "7", "")).is_empty(),
        "an empty title keeps the one kept"
    );
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let listed = rows.noticed(&front, Some(10), &[notified("chat", "general")]);
    assert_eq!(listed.open[0].1.title, "#general");
}

#[test]
fn a_row_placed_onto_another_of_its_section_moves_only_the_rows_between_and_a_new_one_goes_last() {
    let mut rows = Rows::default();
    for item in ["a", "b", "c", "d"] {
        let writes = rows.opened(&opened(1, "chat", item, ""));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("chat", "d", "");
    applied(&mut rows, starred);
    let key = |item: &str| open_key("chat", item);
    assert!(
        rows.placed(&key("a"), &key("d")).is_empty(),
        "a starred row is another section"
    );
    assert!(rows.placed(&key("a"), &key("a")).is_empty());
    let writes = rows.placed(&key("a"), &key("c"));
    assert_eq!(writes.open.len(), 3);
    applied(&mut rows, writes);
    let writes = rows.opened(&opened(1, "chat", "e", ""));
    applied(&mut rows, writes);
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.item.as_str())
        .collect();
    assert_eq!(order, ["d", "b", "c", "a", "e"]);
    let writes = rows.placed(&key("e"), &key("b"));
    assert_eq!(writes.open.len(), 4, "e, b, c and a each move one place");
}

#[test]
fn rows_kept_on_one_place_are_placed_apart_when_one_is_dragged_onto_the_other() {
    let mut rows = Rows::default();
    let item = |item: &str| OpenItem {
        program: "chat".into(),
        item: item.into(),
        title: String::new(),
        place: 5,
        favourite: false,
        pushed: false,
        group: None,
    };
    rows.open.insert(open_key("chat", "a"), item("a"));
    rows.open.insert(open_key("chat", "b"), item("b"));
    let writes = rows.placed(&open_key("chat", "b"), &open_key("chat", "a"));
    applied(&mut rows, writes);
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| (item.item.as_str(), item.place))
        .collect();
    assert_eq!(order, [("b", 5), ("a", 6)]);
}

fn manifest_naming(icon: &str) -> Manifested {
    Manifested {
        size: 512,
        view: Some(CarriedView {
            size: 256,
            manifest: Some(Manifest {
                wire_id: String::new(),
                name: "Chat".into(),
                description: String::new(),
                capabilities: Vec::new(),
                min_width: 0,
                targets: Vec::new(),
                icon: icon.into(),
                tint: view::Tint::None,
                width: None,
            }),
        }),
    }
}

fn wearing(faces: &[(&str, &str)]) -> SlotRail {
    let rows = faces.iter().map(|(program, icon)| SlotRow {
        program: (*program).into(),
        label: (*program).into(),
        face: Some(SlotFace {
            icon: (*icon).into(),
            tint: view::Tint::Green,
        }),
        ..SlotRow::default()
    });
    SlotRail {
        rows: rows.collect(),
    }
}

fn code_reads(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Asked<Programs>>();
    let rosters = (asked.iter()).filter(|query| matches!(query, programs::Query::Roster));
    rosters.count() + cx.host().requests::<BlobManifest>().len()
}

#[test]
fn an_open_row_draws_the_face_the_rail_tells_with_no_node_and_the_next_one_it_tells() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = openings(&cx);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "general", "#general"));
    let row = |cx: &TestAppContext| {
        let row = cx.node(&format!("row-{}", open_key("chat", "general")));
        format!("{row:?}")
    };
    let read = code_reads(&cx);
    for icon in ["icons/messages-square.svg", "icons/bell.svg"] {
        rail.send(wearing(&[("chat", icon)]));
        cx.run_until_parked();
        let row = row(&cx);
        assert!(row.contains(icon), "{row}");
    }
    rail.send(wearing(&[("chat", "")]));
    cx.run_until_parked();
    let row = row(&cx);
    assert!(!row.contains("icons/bell.svg"), "{row}");
    assert_eq!(code_reads(&cx), read, "a told face reads no code");
}

#[test]
fn an_open_row_draws_the_icon_its_programs_view_manifest_names_where_the_rail_tells_no_face() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = openings(&cx);
    cx.host().handle::<Asked<Programs>>(|query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: vec![programs::Entry {
                    program: "chat".into(),
                    code: BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }],
                views: Vec::new(),
            },
            programs::Query::Program(_) => programs::Reply::Program {
                height: 10,
                entry: None,
            },
            programs::Query::Renames(10) => programs::Reply::Renames(Vec::new()),
            programs::Query::Views { .. } => view::testing::no_view_alone(),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<BlobManifest>(|_| Ok(Some(manifest_naming("icons/messages-square.svg"))));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "general", "#general"));
    rail.send(SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    let row = format!(
        "{:?}",
        cx.node(&format!("row-{}", open_key("chat", "general")))
    );
    assert!(row.contains("icons/messages-square.svg"), "{row}");
    assert_eq!(
        cx.host().requests::<BlobManifest>(),
        [format!("sha256:{}", "01".repeat(32))]
    );
    rail.send(SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            badge: 2,
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<BlobManifest>().len(),
        1,
        "a program whose icon is read is not asked again"
    );
}

fn press(position: view::Point<view::Pixels>) -> view::MouseDownEvent {
    view::MouseDownEvent {
        button: view::MouseButton::Left,
        position,
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    }
}

fn moved(position: view::Point<view::Pixels>) -> view::MouseMoveEvent {
    view::MouseMoveEvent {
        position,
        pressed_button: Some(view::MouseButton::Left),
        modifiers: Default::default(),
    }
}

fn release(position: view::Point<view::Pixels>) -> view::MouseUpEvent {
    view::MouseUpEvent {
        button: view::MouseButton::Left,
        position,
        modifiers: Default::default(),
        click_count: 1,
    }
}

fn holds(node: &view::wire::Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn comes_in(cx: &TestAppContext, row: &str) -> bool {
    let motion = cx.interactivity(row).motion.as_ref();
    let motion = motion.unwrap_or_else(|| panic!("{row} moves where it stands"));
    assert!(motion.moves.is_some(), "{row} slides to a new place");
    assert!(motion.repeat.is_none(), "{row} comes to rest");
    motion.enter.is_some()
}

#[test]
fn a_row_that_comes_to_desk_comes_in_and_the_rest_slide_inside_what_tells_their_place() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let openings = openings(&cx);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let [first, second] = ["a", "b"].map(|item| open_key("chat", item));
    let row = |key: &str| format!("row-{key}");
    openings.send(opened(0, "chat", "a", "#a"));
    cx.run_until_parked();
    assert!(!comes_in(&cx, &row(&first)), "Desk is first drawn with it");
    openings.send(opened(0, "chat", "b", "#b"));
    cx.run_until_parked();
    assert!(comes_in(&cx, &row(&second)));
    assert!(!comes_in(&cx, &row(&first)));
    cx.simulate_click(&format!("star-{second}"));
    cx.run_until_parked();
    assert!(drawn_after(&cx, "#b", "#a"), "starred first");
    for key in [first, second] {
        let told = cx
            .find(&format!("bounds-row-{key}"))
            .expect("told its place");
        assert!(holds(told, &row(&key)), "a slide moves inside its sensor");
    }
}

#[test]
fn an_open_row_dragged_onto_another_of_its_section_takes_its_place() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let openings = openings(&cx);
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    for item in ["a", "b", "c"] {
        openings.send(opened(0, "chat", item, &format!("#{item}")));
    }
    cx.run_until_parked();
    let keys: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|item| open_key("chat", item))
        .collect();
    for (at, key) in keys.iter().enumerate() {
        let top = 30. * at as f32;
        cx.simulate_bounds(&format!("bounds-row-{key}"), (0., top), (200., 30.));
    }
    let at = |row: usize| view::Point {
        x: view::px(100.),
        y: view::px(15. + 30. * row as f32),
    };
    cx.simulate_mouse_down(&format!("row-{}", keys[0]), press(at(0)));
    cx.simulate_mouse_move(&format!("row-{}", keys[2]), moved(at(2)));
    told_where_it_is_carried(&mut cx, crate::DESK);
    assert!(cx.find(&format!("row-{}-left", keys[0])).is_some());
    assert!(
        drawn_after(&cx, "#a", "#b") & drawn_after(&cx, "#b", "#c"),
        "no row moves before it is let go"
    );
    let mut felt_at = |row: usize| {
        cx.simulate_mouse_move(&format!("row-{}", keys[row]), moved(at(row)));
        cx.run_until_parked();
        cx.host().requests::<HostHaptic>().len()
    };
    assert_eq!(felt_at(0), 0, "it is over its own place");
    assert_eq!([felt_at(2), felt_at(2)], [1, 1]);
    cx.simulate_mouse_up(&format!("row-{}", keys[2]), release(at(2)));
    cx.run_until_parked();
    let shown = view.read(|sidebar| {
        (sidebar.desk.rows.shown().into_iter())
            .map(|(_, item)| item.item.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(shown, ["b", "c", "a"], "from above, it lands below");
    assert!(view.read(|sidebar| sidebar.carrying.carried().is_none()));
    assert!(cx.find(&format!("row-{}-left", keys[0])).is_none());
}

#[test]
fn a_tidys_groups_draw_under_their_names_on_every_device_and_a_row_dragged_into_one_joins_it() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let openings = openings(&cx);
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    for item in ["a", "b", "c", "d"] {
        openings.send(opened(0, "chat", item, &format!("#{item}")));
    }
    cx.run_until_parked();
    let key = |item: &str| open_key("chat", item);
    let tidy: crate::tidy::Answer = serde_json::from_str(
        r#"{"groups": [{"name": "Release", "rows": [1, 3]}, {"name": "Review", "rows": [2]}]}"#,
    )
    .unwrap();
    let sent = vec![key("a"), key("b"), key("c")];
    cx.update(&view, |sidebar, _, cx| {
        let writes = sidebar.desk.rows.tidied(&sent, &[], &tidy);
        sidebar.write(writes, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("desk-group-Release").is_some());
    assert!(cx.find("desk-group-Review").is_some());
    let group =
        |cx: &TestAppContext, item: &str| shared_row(cx, &key(item)).and_then(|row| row.group);
    assert_eq!(
        group(&cx, "a").as_deref(),
        Some("Release"),
        "the group is the account's, shared"
    );
    assert_eq!(
        group(&cx, "d"),
        None,
        "a row the tidy was not sent keeps none"
    );
    let shown = |view: &view::Entity<Sidebar>| {
        view.read(|sidebar| {
            (sidebar.desk.rows.shown().into_iter())
                .map(|(_, item)| item.item.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(shown(&view), ["a", "c", "b", "d"]);
    for (at, item) in ["a", "c", "b", "d"].iter().enumerate() {
        let top = 30. * at as f32;
        cx.simulate_bounds(&format!("bounds-row-{}", key(item)), (0., top), (200., 30.));
    }
    let at = |row: usize| view::Point {
        x: view::px(100.),
        y: view::px(15. + 30. * row as f32),
    };
    cx.simulate_mouse_down(&format!("row-{}", key("d")), press(at(3)));
    cx.simulate_mouse_move(&format!("row-{}", key("c")), moved(at(1)));
    told_where_it_is_carried(&mut cx, crate::DESK);
    cx.simulate_mouse_up(&format!("row-{}", key("c")), release(at(1)));
    cx.run_until_parked();
    assert_eq!(shown(&view), ["a", "d", "c", "b"]);
    assert_eq!(group(&cx, "d").as_deref(), Some("Release"));
}

#[test]
fn a_refused_roster_is_not_asked_again_on_a_later_rail() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let rail = cx.host().stream::<WatchSlotRail>();
    cx.host()
        .refuse::<Asked<Programs>>("unavailable", "the node is behind");
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let chat = |badge| SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            badge,
            ..SlotRow::default()
        }],
    };
    rail.send(chat(0));
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Asked<Programs>>().len(),
        8,
        "the rail's icons, what finds by name, the renames and whether quickchat runs, each once more as the blocks are followed"
    );
    rail.send(chat(3));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Asked<Programs>>().len(), 8);
    assert!(cx.host().requests::<BlobManifest>().is_empty());
}

#[test]
fn a_removed_row_closes_its_item_everywhere_as_the_slot_close_scenario_plays() {
    use view::testing::Replay;
    use view::wire::scenario::{self, Seat};
    let played = scenario::read("slot-close-showing").expect("the scenario reads");
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let mut replay = Replay::new(&cx, &played, Seat::Slot);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    replay.until(&mut cx, "slot.close");
    let key = open_key("rooms", "room-9");
    assert!(
        cx.find(&format!("row-{key}")).is_some(),
        "the opening in this window adds the item's row"
    );
    cx.simulate_click(&format!("remove-{key}"));
    replay.rest(&mut cx);
    assert!(cx.find(&format!("row-{key}")).is_none());
}

#[test]
fn a_programs_titles_rename_only_its_own_rows_keeping_their_star_and_place() {
    use view::methods::ListRow;
    let mut rows = Rows::default();
    for (program, item, title) in [("pages", "7", "Spec"), ("chat", "7", "#seven")] {
        let writes = rows.opened(&opened(1, program, item, title));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("pages", "7", "");
    applied(&mut rows, starred);
    let told = [
        ListRow {
            item: "7".into(),
            title: "Spec, shipped".into(),
            ..ListRow::default()
        },
        ListRow {
            item: "9".into(),
            title: "Not a row".into(),
            ..ListRow::default()
        },
    ];
    let writes = rows.titled("pages", &told);
    assert_eq!(
        writes.open.len(),
        1,
        "only the row of the item told, of that program"
    );
    let (key, item) = &writes.open[0];
    assert_eq!(key, &open_key("pages", "7"));
    assert_eq!(
        (item.title.as_str(), item.favourite, item.place),
        ("Spec, shipped", true, 0)
    );
    applied(&mut rows, writes);
    assert!(
        rows.titled("pages", &told).is_empty(),
        "a title the row already holds writes nothing"
    );
}

#[test]
fn an_item_its_program_tells_ended_drops_its_row_unless_starred() {
    let mut rows = Rows::default();
    for (program, item, title) in [
        ("chat", "jobs", "#jobs"),
        ("chat", "kept", "#kept"),
        ("pages", "jobs", "Jobs"),
    ] {
        let writes = rows.opened(&opened(1, program, item, title));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("chat", "kept", "");
    applied(&mut rows, starred);
    let ended: Vec<String> = vec!["jobs".into(), "kept".into(), "never-opened".into()];
    let writes = rows.ended("chat", &ended);
    assert_eq!(
        writes.dropped,
        [open_key("chat", "jobs")],
        "only the unstarred row of that program's ended item goes"
    );
    applied(&mut rows, writes);
    assert!(!rows.open.contains_key(&open_key("chat", "jobs")));
    assert!(rows.open.contains_key(&open_key("chat", "kept")));
    assert!(rows.open.contains_key(&open_key("pages", "jobs")));
    assert!(
        rows.ended("chat", &ended).is_empty(),
        "an ended item with no row left writes nothing"
    );
}

fn titles_asked(cx: &TestAppContext) -> Vec<(String, Vec<String>)> {
    (cx.host()
        .requests::<view::methods::SlotTitles>()
        .into_iter())
    .map(|ask| (ask.program, ask.items))
    .collect()
}

#[test]
fn a_program_slot_titled_names_is_asked_its_rows_titles_and_an_answer_renames_the_row_it_names() {
    use view::methods::{ListRow, SlotListed, SlotTitles, Titles, WatchSlotTitled};
    let mut cx = TestAppContext::new();
    let openings = openings(&cx);
    let titled = cx.host().stream::<WatchSlotTitled>();
    let titles = cx.host().stream::<SlotTitles>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "pages", "7", "Spec"));
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    assert!(
        titles_asked(&cx).is_empty(),
        "no program is asked before slot.titled names it"
    );
    titled.send(SlotListed {
        programs: vec!["pages".into()],
    });
    cx.run_until_parked();
    assert_eq!(
        titles_asked(&cx),
        [("pages".to_owned(), vec!["7".to_owned()])]
    );
    titles.send(Titles {
        rows: vec![ListRow {
            item: "7".into(),
            title: "Spec, shipped".into(),
            ..ListRow::default()
        }],
    });
    cx.run_until_parked();
    let key = open_key("pages", "7");
    assert!(cx.has_text("Spec, shipped"));
    assert_eq!(
        shared_row(&cx, &key).map(|item| item.title),
        Some("Spec, shipped".to_owned()),
        "the store keeps the title told, so the next launch shows it first"
    );

    openings.send(opened(0, "pages", "8", "Plans"));
    cx.run_until_parked();
    assert_eq!(
        titles_asked(&cx).last(),
        Some(&("pages".to_owned(), vec!["7".to_owned(), "8".to_owned()]))
    );
    assert_eq!(
        titles.subscriptions(),
        1,
        "the ask of the rows before closes as the new one opens"
    );

    titled.send(SlotListed {
        programs: Vec::new(),
    });
    cx.run_until_parked();
    assert_eq!(
        titles.subscriptions(),
        0,
        "a program gone from slot.titled has its ask closed"
    );
}

#[test]
fn a_host_without_titles_is_asked_none_and_a_row_keeps_the_title_it_holds() {
    use view::methods::{WatchSlotTitled, refusal};
    let mut cx = TestAppContext::new();
    let openings = openings(&cx);
    cx.host()
        .refuse::<WatchSlotTitled>(refusal::UNKNOWN_REQUEST, "unknown request");
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "pages", "7", "Spec"));
    cx.run_until_parked();
    assert!(titles_asked(&cx).is_empty());
    assert!(cx.has_text("Spec"));
}

fn chat_on_the_rail() -> SlotRail {
    SlotRail {
        rows: vec![
            SlotRow {
                program: "chat".into(),
                label: "Chat".into(),
                ..SlotRow::default()
            },
            SlotRow {
                program: "forge".into(),
                label: "Forge".into(),
                ..SlotRow::default()
            },
        ],
    }
}

fn chat_listed() -> view::methods::SlotListed {
    view::methods::SlotListed {
        programs: vec!["chat".into()],
    }
}

fn chat_top() -> view::methods::FolderListing {
    use view::methods::{FolderListing, FolderPage, FolderRow, ListRow};
    FolderListing::Page(FolderPage {
        rows: vec![
            FolderRow::Folder {
                path: "jobs".into(),
                title: "jobs".into(),
                own: None,
            },
            FolderRow::Folder {
                path: "extra".into(),
                title: "extra".into(),
                own: Some("extra".into()),
            },
            FolderRow::Item(ListRow {
                item: "general".into(),
                title: "#general".into(),
                ..ListRow::default()
            }),
        ],
        more: true,
    })
}

fn levels_asked(cx: &TestAppContext) -> Vec<(String, Option<String>)> {
    (cx.host()
        .requests::<view::methods::SlotFolderList>()
        .into_iter())
    .map(|ask| (ask.program, ask.folder))
    .collect()
}

#[test]
fn desk_sits_above_the_mode_picker_in_every_mode_once_it_holds_a_row() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("sidebar-desk").is_none(), "no row draws no Desk");
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    let key = open_key("programs", "a");
    cx.simulate_click(&format!("star-{key}"));
    cx.run_until_parked();
    for mode in ["mode-resources", "mode-workspace"] {
        cx.simulate_click(mode);
        cx.run_until_parked();
        assert!(cx.find("sidebar-desk").is_some(), "{mode} draws Desk");
        assert!(
            cx.find(&format!("row-{key}")).is_some(),
            "{mode} draws the starred row"
        );
    }
}

#[test]
fn desk_takes_at_most_half_the_column_and_scrolls_past_it() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    cx.simulate_click(&format!("star-{}", open_key("programs", "a")));
    cx.run_until_parked();
    let group = cx.style("sidebar-desk-group");
    assert_eq!(
        group.max_size.height,
        Some(view::relative(0.5).into()),
        "Desk takes at most half the column until its height is set"
    );
    let list = cx.style("sidebar-desk");
    assert_eq!(
        (list.flex_grow, list.flex_shrink),
        (Some(0.), Some(1.)),
        "Desk's rows shrink into that half"
    );
    assert_eq!(list.min_size.height, Some(view::px(0.).into()));
    assert_eq!(
        format!("{:?}", list.overflow.y),
        "Some(Scroll)",
        "and scroll past it"
    );
}

#[test]
fn the_wheel_on_the_line_under_desk_leaves_its_height_alone() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    cx.simulate_resize(300., 800.);
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    cx.simulate_click(&format!("star-{}", open_key("programs", "a")));
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-desk-drawn", (0., 0.), (300., 300.));
    cx.simulate_bounds("sidebar-desk-head-drawn", (0., 8.), (300., 28.));
    cx.simulate_bounds("sidebar-modes-drawn", (0., 308.), (300., 40.));
    let height = |cx: &TestAppContext| cx.style("sidebar-desk-group").size.height;
    let wheeled = |cx: &TestAppContext| {
        (
            cx.interactivity("sidebar-desk-edge").on_scroll_wheel,
            cx.interactivity("sidebar").on_scroll_wheel,
        )
    };
    assert_eq!(height(&cx), None, "sized by its rows at first");
    assert_eq!(
        wheeled(&cx),
        (None, None),
        "the wheel over the line under Desk reaches nothing that sizes it"
    );

    cx.simulate_drag("sidebar-desk-edge", 0., 50.);
    assert_eq!(
        height(&cx),
        Some(view::px(350.).into()),
        "a drag of the line sets the height"
    );
    assert_eq!(
        wheeled(&cx),
        (None, None),
        "and with a height set the wheel still moves nothing"
    );
}

#[test]
fn pressing_the_line_under_desk_and_dragging_sets_the_same_height_past_half() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    cx.simulate_resize(300., 800.);
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    cx.simulate_click(&format!("star-{}", open_key("programs", "a")));
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-desk-drawn", (0., 0.), (300., 300.));
    cx.simulate_bounds("sidebar-desk-head-drawn", (0., 8.), (300., 28.));
    cx.simulate_bounds("sidebar-modes-drawn", (0., 308.), (300., 40.));
    let row = f32::from(view::design::POINTER.row.to_pixels(cx.rem_size()));
    let height = |cx: &TestAppContext| cx.style("sidebar-desk-group").size.height;
    let hold = |cx: &TestAppContext| match cx.find("sidebar-desk-edge") {
        Some(view::wire::Node::ResizeHandle { hold, .. }) => *hold,
        _ => panic!("the line under Desk is a resize handle"),
    };
    assert_eq!(
        hold(&cx),
        None,
        "with no height set, a drag moves Desk move by move"
    );

    cx.simulate_drag("sidebar-desk-edge", 0., 50.);
    assert_eq!(
        height(&cx),
        Some(view::px(350.).into()),
        "the first drag starts from the height Desk is drawn at"
    );
    let group = cx.style("sidebar-desk-group");
    assert_eq!(
        (
            group.max_size.height,
            group.flex_shrink,
            group.min_size.height
        ),
        (
            None,
            Some(crate::DESK_YIELDS),
            Some(view::Rems(view::design::POINTER.row.0 * crate::DESK_LEAST).into())
        ),
        "a set height has no half cap and gives way to a shorter column, down to its head and a row"
    );
    assert_eq!(
        hold(&cx),
        Some(view::wire::ResizeHold {
            side: view::wire::HoldSide::Before,
            axis: view::wire::HoldAxis::Height,
            size: 350.,
            min: 36. + row,
            max: 752.,
        }),
        "then the host holds Desk at the drag until the line is let go"
    );

    cx.simulate_drag("sidebar-desk-edge", 0., 1000.);
    assert_eq!(
        height(&cx),
        Some(view::px(752.).into()),
        "past half, up to the column less the line and the picker"
    );
    cx.simulate_drag("sidebar-desk-edge", 0., -1000.);
    assert_eq!(
        height(&cx),
        Some(view::px(36. + row).into()),
        "at least its head and one row"
    );

    let renders = cx.renders();
    cx.simulate_resize(340., 801.);
    assert_eq!(
        hold(&cx).map(|hold| hold.max),
        Some(753.),
        "a taller column has more to give Desk"
    );
    assert_eq!(cx.renders(), renders, "and nothing is built to say so");
}

#[test]
fn clear_drops_every_unstarred_row_of_desk_and_keeps_the_starred() {
    let mut cx = TestAppContext::new();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    let (open, kept) = (open_key("programs", "a"), open_key("programs", "b"));
    cx.simulate_click(&format!("star-{kept}"));
    cx.run_until_parked();
    cx.simulate_click("desk-clear");
    cx.run_until_parked();
    assert!(
        cx.find(&format!("row-{open}")).is_none(),
        "Clear drops the unstarred row"
    );
    assert!(
        cx.find(&format!("row-{kept}")).is_some(),
        "Clear keeps the starred row"
    );
    assert!(
        cx.find("desk-clear").is_none(),
        "with no unstarred row there is nothing to clear"
    );
}

#[test]
fn desk_starts_at_the_newest_notice_then_raises_a_row_for_each_notice_that_told_the_person() {
    use attribution::{Attribution, Kind, Strength};
    use std::cell::RefCell;
    use view::methods::{
        HostSession, Session, StoreChanges, Submit, WatchSlotUnread, WatchSlotWindows,
    };
    const FILED_NOWHERE: u64 = 7;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    shared(&cx, &tree);
    let workspace = cx.host().stand::<Hierarchy>();
    network_running(&cx, &[]);
    let record = Rc::new(RefCell::new(vec![notice(2, Strength::Alert, Kind::Added)]));
    let answering = record.clone();
    cx.host().handle::<Asked<Attribution>>(move |query| {
        Ok(match query {
            attribution::Query::Head => attribution::Reply::Head(3),
            attribution::Query::ToldSince {
                recipient: READER,
                after,
                ..
            } => told_since(&answering.borrow(), after, |notice| {
                let filed = notice.change.seq != FILED_NOWHERE;
                in_words(notice, filed)
            }),
            attribution::Query::Received { account: READER } => attribution::Reply::Received(None),
            attribution::Query::Asks { .. } => attribution::Reply::Asks(Vec::new()),
            other => panic!("Desk asked attribution {other:?}"),
        })
    });
    let notices = cx.host().stand::<Attribution>();
    cx.host()
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().keep("stream/7", &3u64);
    let store_changes = cx.host().stream::<StoreChanges>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        connected: true,
        ..Session::default()
    });
    slot_windows.send(windows(1, 1, &[(1, "chat", "x")]));
    centre.send(unread(&[("chat", "general", 9)]));
    cx.run_until_parked();
    let row = |cx: &TestAppContext, program: &str, item: &str| {
        cx.find(&format!("row-{}", open_key(program, item)))
            .is_some()
    };
    assert!(
        !row(&cx, "pages", "p2"),
        "a notice from before Desk first read raises nothing"
    );
    assert_eq!(cx.host().kept::<u64>("noticed"), Some(3));
    assert!(
        cx.host().requests::<Submit<Attribution>>().is_empty(),
        "starting at the newest notice tells attribution nothing was received"
    );
    assert!(
        !row(&cx, "chat", "general"),
        "an item unread in the centre raises no row"
    );

    record.borrow_mut().extend([
        notice(4, Strength::Quiet, Kind::Added),
        notice(5, Strength::Alert, Kind::Added),
        notice(6, Strength::Present, Kind::Added),
        notice(FILED_NOWHERE, Strength::Alert, Kind::Added),
    ]);
    notices.moved();
    cx.run_until_parked();
    assert!(row(&cx, "pages", "p5"), "an alert raises its row");
    assert!(
        row(&cx, "pages", "p6"),
        "a present notice heard as it happens raises its row"
    );
    assert!(!row(&cx, "pages", "p4"), "a quiet one raises none");
    assert!(
        !row(&cx, "pages", "p7"),
        "an alert its program files nowhere raises none"
    );
    assert_eq!(cx.host().kept::<u64>("noticed"), Some(FILED_NOWHERE));
    assert!(
        cx.host().requests::<Submit<Attribution>>().is_empty(),
        "a page Desk takes in tells attribution nothing"
    );
    for shown in [5u64, 6] {
        cx.host().keep("stream/7/shown", &shown);
        store_changes.send("stream/7/shown".to_string());
        cx.run_until_parked();
    }
    assert_eq!(
        cx.host().requests::<Submit<Attribution>>(),
        [
            attribution::Op::Received { through: 5 },
            attribution::Op::Received { through: 6 },
        ],
        "each notice this device showed is told received"
    );

    tree.put(Parent::Top, filed("chat/later", Parent::Top));
    workspace.moved();
    cx.run_until_parked();
    assert!(
        !row(&cx, "chat", "later"),
        "an entry filed in Workspace raises no row"
    );
}

fn told_received(kept: &[(&str, u64)], received: Option<u64>) -> Vec<attribution::Op> {
    use attribution::Attribution;
    use view::methods::{HostSession, Session, Submit, WatchSlotUnread, WatchSlotWindows};
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let _workspace = cx.host().stand::<Hierarchy>();
    network_running(&cx, &[]);
    cx.host().handle::<Asked<Attribution>>(move |query| {
        Ok(match query {
            attribution::Query::ToldSince { after, .. } => told_since(&[], after, taken_back),
            attribution::Query::Received { account: READER } => {
                attribution::Reply::Received(received)
            }
            attribution::Query::Asks { .. } => attribution::Reply::Asks(Vec::new()),
            other => panic!("Desk asked attribution {other:?}"),
        })
    });
    let _notices = cx.host().stand::<Attribution>();
    cx.host()
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().keep("noticed", &9u64);
    for (key, place) in kept {
        cx.host().keep(key, place);
    }
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        connected: true,
        ..Session::default()
    });
    slot_windows.send(windows(1, 1, &[(1, "chat", "x")]));
    centre.send(unread(&[("chat", "general", 0)]));
    cx.run_until_parked();
    cx.host().requests::<Submit<Attribution>>()
}

#[test]
fn a_sidebar_opened_after_a_notice_was_shown_tells_it_received() {
    let shown = [("stream/7", 9), ("stream/7/shown", 9)];
    assert_eq!(
        told_received(&shown, Some(4)),
        [attribution::Op::Received { through: 9 }]
    );
    assert_eq!(
        told_received(&shown, None),
        [attribution::Op::Received { through: 9 }]
    );
    assert!(
        told_received(&shown, Some(9)).is_empty(),
        "what attribution already holds is not told again"
    );
}

#[test]
fn a_device_that_only_started_reading_tells_nothing_received() {
    assert!(told_received(&[("stream/7", 9)], None).is_empty());
}

#[test]
fn desk_catching_up_raises_a_row_only_for_a_notice_that_still_stands() {
    use attribution::{Attribution, Kind, Strength};
    use view::methods::{HostSession, Session, Submit, WatchSlotUnread, WatchSlotWindows};
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let _workspace = cx.host().stand::<Hierarchy>();
    network_running(&cx, &[]);
    cx.host().handle::<Asked<Attribution>>(|query| {
        Ok(match query {
            attribution::Query::ToldSince {
                recipient: READER,
                after,
                ..
            } => {
                let missed = [4, 5].map(|seq| notice(seq, Strength::Alert, Kind::Added));
                told_since(&missed, after, |notice| match notice.change.seq {
                    4 => in_words(notice, true),
                    _ => taken_back(notice),
                })
            }
            attribution::Query::Received { account: READER } => attribution::Reply::Received(None),
            attribution::Query::Asks { .. } => attribution::Reply::Asks(Vec::new()),
            other => panic!("Desk asked attribution {other:?}"),
        })
    });
    let _notices = cx.host().stand::<Attribution>();
    cx.host()
        .handle::<Submit<Attribution>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().keep("noticed", &3u64);
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        connected: true,
        ..Session::default()
    });
    slot_windows.send(filer_here());
    centre.send(unread(&[]));
    cx.run_until_parked();
    let row = |item: &str| {
        cx.find(&format!("row-{}", open_key("pages", item)))
            .is_some()
    };
    assert!(row("p4"), "a notice that still stands raises its row");
    assert!(!row("p5"), "one taken back while Desk was away raises none");
    assert_eq!(cx.host().kept::<u64>("noticed"), Some(5));
}

#[test]
fn a_room_its_program_tells_ended_leaves_open_and_the_store() {
    use view::methods::{Endings, SlotEndings, SlotListed, WatchSlotTitled};
    let mut cx = TestAppContext::new();
    let openings = openings(&cx);
    let titled = cx.host().stream::<WatchSlotTitled>();
    let endings = cx.host().stream::<SlotEndings>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "jobs", "#jobs-done"));
    cx.run_until_parked();
    titled.send(SlotListed {
        programs: vec!["chat".into()],
    });
    cx.run_until_parked();
    assert!(cx.has_text("#jobs-done"));
    endings.send(Endings {
        items: vec!["jobs".into()],
    });
    cx.run_until_parked();
    assert!(!cx.has_text("#jobs-done"), "the row is gone from Open");
    assert_eq!(
        shared_row(&cx, &open_key("chat", "jobs")),
        None,
        "and from the store, so the next launch does not bring it back"
    );
}

#[test]
fn a_key_seated_after_the_sidebar_opened_reads_that_keys_rows() {
    use view::methods::{HostSession, Session};
    let item = |program: &str, item: &str, title: &str| KeptRow {
        program: program.into(),
        item: item.into(),
        title: title.into(),
        place: 0,
        favourite: false,
        pushed: false,
    };
    let seated = |signer: &str| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        signer: signer.into(),
        ..Session::default()
    };
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host()
        .keep(&open_key("pages", "7"), &item("pages", "7", "Device spec"));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(seated(""));
    cx.run_until_parked();
    assert!(cx.has_text("Device spec"));

    cx.host().keep(
        &open_key("chat", "general"),
        &item("chat", "general", "Keyed room"),
    );
    session.send(seated(""));
    cx.run_until_parked();
    assert!(
        !cx.has_text("Keyed room"),
        "the same key reads nothing again"
    );

    session.send(seated("aa01"));
    cx.run_until_parked();
    assert!(
        cx.has_text("Keyed room"),
        "the key seated later shows its rows"
    );
}

#[test]
fn the_plus_menu_offers_what_the_views_make_and_asks_the_slot_to_make_it() {
    use view::methods::{Creatable, Creatables, Created, SlotCreate, WatchSlotCreatables};
    let chat = Creatable {
        program: "chat".into(),
        label: "Chat".into(),
        said: None,
    };
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let creatables = cx.host().stream::<WatchSlotCreatables>();
    cx.host().handle::<SlotCreate>(|_| Ok(Created::Cancelled));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    creatables.send(Creatables {
        rows: vec![chat.clone()],
    });
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    assert!(cx.has_text("New chat"));
    cx.simulate_click("sidebar-menu/new-chat");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SlotCreate>(), vec![chat]);
    assert!(cx.find("workspace-refused").is_none());

    cx.host()
        .refuse::<SlotCreate>("unavailable", "No view here makes that.");
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    cx.simulate_click("sidebar-menu/new-chat");
    cx.run_until_parked();
    let said = "New chat didn’t open: No view here makes that.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(!cx.has_text(said));
}

#[test]
fn the_row_under_the_pointer_shows_its_preview_until_the_pointer_leaves_the_sidebar() {
    use view::methods::{HostSession, Session, WatchSlotWindows};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    slot_windows.send(filer_here());
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    let key = open_key("programs", "a");
    cx.simulate_bounds(&format!("bounds-row-{key}"), (0., 40.), (200., 30.));
    let row = format!("row-{key}");
    cx.simulate_hover(&row, true);
    cx.simulate_mouse_move(&row, view::MouseMoveEvent::default());
    cx.run_until_parked();
    assert!(
        cx.find("sidebar-preview").is_some(),
        "the row under the pointer shows its preview"
    );
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert!(
        cx.find("sidebar-preview").is_none(),
        "leaving the sidebar closes it"
    );
}

#[test]
fn resources_leaves_out_a_program_whose_view_has_no_door_and_an_older_host_lists_every_one() {
    use view::methods::{SlotDoorless, WatchSlotDoorless, refusal};
    let rail_of = || SlotRail {
        rows: vec![
            SlotRow {
                program: "chat".into(),
                label: "Chat".into(),
                ..SlotRow::default()
            },
            SlotRow {
                program: "conversations".into(),
                label: "Conversations".into(),
                ..SlotRow::default()
            },
        ],
    };
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let doorless = cx.host().stream::<WatchSlotDoorless>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    doorless.send(SlotDoorless {
        programs: vec!["conversations".into()],
    });
    rail.send(rail_of());
    cx.run_until_parked();
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    assert!(cx.find("app-chat").is_some());
    assert!(
        cx.find("app-conversations").is_none(),
        "a view with no door of its own is no app of Resources"
    );
    doorless.send(SlotDoorless::default());
    cx.run_until_parked();
    assert!(
        cx.find("app-conversations").is_some(),
        "a view that has a door again is listed again"
    );

    let mut older = TestAppContext::new();
    let rail = older.host().stream::<WatchSlotRail>();
    older
        .host()
        .refuse::<WatchSlotDoorless>(refusal::UNKNOWN_REQUEST, "no such method");
    older.host().never::<Asked<Programs>>();
    shared(&older, &Rc::new(Tree::default()));
    older.open::<Sidebar>();
    older.run_until_parked();
    rail.send(rail_of());
    older.run_until_parked();
    older.simulate_click("mode-resources");
    older.run_until_parked();
    assert!(
        older.find("app-conversations").is_some(),
        "a host that names no doorless programs has every program listed"
    );
    assert!(older.find("app-chat").is_some());
}

#[test]
fn a_finger_in_an_app_has_its_list_flat_and_nothing_is_followed_outside_one() {
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    assert!(cx.find("app-chat").is_none(), "Workspace shows no programs");
    let followed = |sidebar: &Sidebar| -> Vec<(String, Option<String>)> {
        sidebar.followed.keys().cloned().collect()
    };
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    cx.simulate_click("app-chat");
    cx.run_until_parked();
    assert!(
        view.read(followed).is_empty(),
        "under a pointer an app opens and unfolds no list"
    );

    phone::in_resources(&mut cx);
    assert!(
        cx.find("app-forge").is_some(),
        "a program with no list is an app too"
    );
    assert!(
        view.read(followed).is_empty(),
        "nothing is followed before a finger is in an app"
    );
    phone::tap(&mut cx, "app-chat");
    assert_eq!(levels_asked(&cx).last(), Some(&("chat".to_owned(), None)));
    levels.send(chat_top());
    cx.run_until_parked();
    assert!(cx.find("entry-chat/general").is_some());
    assert!(
        cx.find("entry-chat/extra").is_some(),
        "a listed folder with a room of its own is that room"
    );
    assert!(
        cx.find("entry-chat/jobs").is_some(),
        "a listed folder is one more row of the flat list"
    );
    assert!(
        cx.find("folder-chat/jobs").is_none(),
        "Resources draws no folders"
    );
    let fits = cx.update(&view, |_, _, cx| crate::fits(cx));
    assert!(
        cx.find(&format!("more-list-chat-{fits}")).is_some(),
        "the list ends in its own mark where more follows"
    );
    assert_eq!(view.read(followed), [("chat".to_owned(), None)]);

    phone::tap(&mut cx, "sidebar-back");
    assert!(view.read(followed).is_empty(), "a list left is let go");
}

/// A question the fake hierarchy can be held back on, answering it as the tree stood then.
#[derive(Clone, Debug, PartialEq)]
enum Question {
    Level(Parent),
    Where,
    Holds,
}

/// The tree as it stood when a question was held back, and the addresses asked of it by then.
struct Shot {
    question: Question,
    rows: Vec<(Parent, Placed)>,
    height: u64,
    asked: std::collections::BTreeSet<String>,
}

#[derive(Default)]
pub(crate) struct Tree {
    rows: std::cell::RefCell<Vec<(Parent, Placed)>>,
    height: std::cell::Cell<u64>,
    asked_where: std::cell::RefCell<std::collections::BTreeSet<String>>,
    asked_holds: std::cell::RefCell<std::collections::BTreeSet<String>>,
    held: std::cell::RefCell<Vec<Shot>>,
    ungrouped: std::cell::RefCell<Vec<String>>,
    personal: std::cell::RefCell<Vec<String>>,
    kept: std::cell::RefCell<std::collections::BTreeSet<u64>>,
}

impl Tree {
    fn put(&self, parent: Parent, placed: Placed) {
        self.rows.borrow_mut().push((parent, placed));
        self.height.set(self.height.get() + 1);
    }

    fn refile(&self, address: &str, parent: Parent) {
        let elsewhere = |(_, placed): &(Parent, Placed)| match placed {
            Placed::Entry(entry) => entry.address != address,
            Placed::Folder(_) => true,
        };
        let mut rows = self.rows.borrow_mut();
        rows.retain(elsewhere);
        rows.push((parent.clone(), filed(address, parent)));
        self.height.set(self.height.get() + 1);
    }

    fn hold(&self, question: Question) {
        let asked = match &question {
            Question::Where => self.asked_where.borrow().clone(),
            Question::Holds => self.asked_holds.borrow().clone(),
            Question::Level(_) => Default::default(),
        };
        let shot = Shot {
            question,
            rows: self.rows.borrow().clone(),
            height: self.height.get(),
            asked,
        };
        self.held.borrow_mut().push(shot);
    }

    fn let_go(&self, question: &Question) {
        self.held
            .borrow_mut()
            .retain(|shot| shot.question != *question);
    }

    fn answer(&self, asked: hierarchy::Query) -> hierarchy::Reply {
        let question = match &asked {
            hierarchy::Query::Level { parent, .. } => Some(Question::Level(parent.clone())),
            hierarchy::Query::Where { addresses } => {
                self.asked_where
                    .borrow_mut()
                    .extend(addresses.iter().cloned());
                Some(Question::Where)
            }
            hierarchy::Query::Holds { addresses } => {
                self.asked_holds
                    .borrow_mut()
                    .extend(addresses.iter().cloned());
                Some(Question::Holds)
            }
            hierarchy::Query::Folder { .. }
            | hierarchy::Query::Trails { .. }
            | hierarchy::Query::Ungrouped { .. }
            | hierarchy::Query::Personal { .. }
            | hierarchy::Query::IsUngrouped { .. }
            | hierarchy::Query::Kept { .. }
            | hierarchy::Query::LinksFound(_) => None,
        };
        let held = self.held.borrow();
        let shot = (held.iter()).find(|shot| Some(&shot.question) == question.as_ref());
        let now = self.rows.borrow();
        let (rows, height) = match shot {
            Some(shot) => (&shot.rows, shot.height),
            None => (&*now, self.height.get()),
        };
        let answered_then = |address: &String| shot.is_none_or(|shot| shot.asked.contains(address));
        match asked {
            hierarchy::Query::Level { parent, page } => {
                let mut items: Vec<Placed> = (rows.iter())
                    .filter(|(under, _)| *under == parent)
                    .map(|(_, placed)| placed.clone())
                    .collect();
                let limit = page.limit.map_or(usize::MAX, |limit| limit as usize);
                let next = (items.len() > limit).then(Vec::new);
                items.truncate(limit);
                hierarchy::Reply::Level(hierarchy::PageResponse {
                    items,
                    next,
                    height,
                })
            }
            hierarchy::Query::Where { addresses } => hierarchy::Reply::Where(
                (addresses.into_iter())
                    .filter(answered_then)
                    .map(|address| {
                        let under = rows.iter().find_map(|(under, placed)| match placed {
                            Placed::Entry(entry) if entry.address == address => Some(under.clone()),
                            _ => None,
                        });
                        (address, under)
                    })
                    .collect(),
            ),
            hierarchy::Query::Folder { folder } => {
                hierarchy::Reply::Folder(rows.iter().find_map(|(_, placed)| match placed {
                    Placed::Folder(held) if held.id == folder => Some(held.clone()),
                    _ => None,
                }))
            }
            hierarchy::Query::Holds { addresses } => hierarchy::Reply::Holds(
                (addresses.into_iter())
                    .filter(answered_then)
                    .map(|address| {
                        let holds = (rows.iter())
                            .any(|(under, _)| *under == Parent::Entry(address.clone()));
                        (address, holds)
                    })
                    .collect(),
            ),
            hierarchy::Query::Trails { addresses } => hierarchy::Reply::Trails(
                (addresses.into_iter())
                    .map(|address| {
                        let within = trail_in(rows, &address);
                        (address, within)
                    })
                    .collect(),
            ),
            hierarchy::Query::Ungrouped { program, .. } => {
                let of_program = (self.ungrouped.borrow().iter())
                    .filter(|address| {
                        crate::workspace::resource(address).is_some_and(|(of, _)| of == program)
                    })
                    .cloned()
                    .collect();
                hierarchy::Reply::Ungrouped(listed(of_program, height))
            }
            hierarchy::Query::Personal { .. } => {
                hierarchy::Reply::Personal(listed(self.personal.borrow().clone(), height))
            }
            hierarchy::Query::IsUngrouped { addresses } => hierarchy::Reply::IsUngrouped(
                (addresses.into_iter())
                    .map(|address| {
                        let is_ungrouped = self.ungrouped.borrow().contains(&address);
                        (address, is_ungrouped)
                    })
                    .collect(),
            ),
            hierarchy::Query::Kept { children } => hierarchy::Reply::Kept(
                (children.into_iter())
                    .map(|child| {
                        let owner = match &child {
                            hierarchy::Child::Folder(folder) => {
                                self.kept.borrow().contains(folder).then_some(7)
                            }
                            hierarchy::Child::Entry(_) => None,
                        };
                        (child, owner)
                    })
                    .collect(),
            ),
            hierarchy::Query::LinksFound(asked) => {
                panic!("a finder asks by the name alone: {asked:?}")
            }
        }
    }
}

fn listed(items: Vec<String>, height: u64) -> hierarchy::PageResponse<String> {
    hierarchy::PageResponse {
        items,
        next: None,
        height,
    }
}

fn trail_in(rows: &[(Parent, Placed)], address: &str) -> Option<Vec<hierarchy::Step>> {
    let under_of = |address: &str| {
        rows.iter().find_map(|(under, placed)| match placed {
            Placed::Entry(entry) if entry.address == address => Some(under.clone()),
            _ => None,
        })
    };
    let mut parent = under_of(address)?;
    let mut within = Vec::new();
    loop {
        parent = match parent {
            Parent::Top => break,
            Parent::Folder(id) => {
                let (under, name) = rows.iter().find_map(|(under, placed)| match placed {
                    Placed::Folder(held) if held.id == id => {
                        Some((under.clone(), held.name.clone()))
                    }
                    _ => None,
                })?;
                within.push(hierarchy::Step::Folder { folder: id, name });
                under
            }
            Parent::Entry(held) => {
                let above = under_of(&held);
                within.push(hierarchy::Step::Entry(held));
                match above {
                    Some(above) => above,
                    None => break,
                }
            }
        };
    }
    within.reverse();
    Some(within)
}

#[test]
fn a_row_that_comes_to_a_long_desk_is_asked_of_hierarchy_without_the_rows_before_it() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let come = |cx: &mut TestAppContext, room: usize| {
        openings.send(opened(1, "chat", &format!("room-{room:02}"), "#room"));
        cx.run_until_parked();
    };
    let asked = |cx: &TestAppContext| -> Vec<Vec<String>> {
        let asked = cx.host().requests::<Asked<Hierarchy>>().into_iter();
        let of_rows = asked.filter_map(|asked| match asked {
            hierarchy::Query::Trails { addresses }
            | hierarchy::Query::IsUngrouped { addresses } => Some(addresses),
            _ => None,
        });
        of_rows.collect()
    };
    for room in 0..40 {
        come(&mut cx, room);
    }
    let before = asked(&cx).len();
    come(&mut cx, 40);
    let came = asked(&cx).split_off(before);
    assert_eq!(
        came,
        [["chat/room-40"], ["chat/room-40"]],
        "where it sits, and whether it sits nowhere"
    );
}

#[test]
fn desk_rows_name_their_nearest_folder_whole_and_the_panes_strips_the_whole_trail() {
    use view::methods::{
        ListRow, SetSlotTrails, SlotListed, SlotTitles, Titles, Trail, WatchSlotTitled,
        WatchSlotWindows,
    };
    let page = "@ducktape-industries/pages/7";
    let sub = "@ducktape-industries/pages/8";
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    let under_page = Parent::Entry(page.to_owned());
    tree.put(Parent::Top, folder(1, "Specs"));
    tree.put(Parent::Folder(1), folder(2, "App"));
    tree.put(Parent::Folder(2), filed(page, Parent::Folder(2)));
    tree.put(under_page.clone(), filed("chat/notes", under_page.clone()));
    tree.put(under_page.clone(), filed(sub, under_page));
    shared(&cx, &tree);
    let node = cx.host().stand::<Hierarchy>();
    let shown = cx.host().stream::<WatchSlotWindows>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(1, "chat", "notes", "#notes"));
    openings.send(opened(1, "chat", "general", "#general"));
    let panes = [
        (1, "chat", "notes"),
        (1, "ducktape-industries/pages", "8"),
        (1, "chat", "general"),
    ];
    shown.send(windows(1, 1, &panes));
    cx.host().stream::<WatchSlotTitled>().send(SlotListed {
        programs: vec!["ducktape-industries/pages".into()],
    });
    cx.run_until_parked();
    cx.host().stream::<SlotTitles>().send(Titles {
        rows: vec![ListRow {
            item: "7".into(),
            title: "Harbor".into(),
            ..ListRow::default()
        }],
    });
    cx.run_until_parked();

    let notes_place = format!("place-{}", open_key("chat", "notes"));
    let drawn = format!("{:?}", cx.node(&notes_place));
    assert!(drawn.contains("App"), "{drawn}");
    assert!(
        !drawn.contains("Specs"),
        "only the nearest folder is drawn, not the ones above it: {drawn}"
    );
    assert!(
        !drawn.contains("Harbor"),
        "nor the entry the item sits under: {drawn}"
    );
    assert_eq!(
        cx.style(&notes_place).flex_shrink,
        Some(0.),
        "the shorter of the two, here the folder, keeps its width and the title gives way"
    );
    let general_place = format!("place-{}", open_key("chat", "general"));
    assert!(
        cx.find(&general_place).is_none(),
        "an Ungrouped item draws its title alone"
    );
    let handed = cx.host().requests::<SetSlotTrails>();
    let last = handed.last().expect("the panes' trails go to the host");
    let within = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        last.rows,
        [
            Trail {
                program: "chat".into(),
                item: "notes".into(),
                within: within(&["Specs", "App", "Harbor"]),
            },
            Trail {
                program: "ducktape-industries/pages".into(),
                item: "8".into(),
                within: within(&["Specs", "App", "Harbor"]),
            },
        ],
        "a folder is its name, an entry its title, and an Ungrouped pane has no row"
    );

    shown.send(windows(1, 1, &[(1, "chat", "general")]));
    cx.run_until_parked();
    let handed = cx.host().requests::<SetSlotTrails>();
    let ready: Vec<&str> = (handed.last().unwrap().rows.iter())
        .map(|row| row.item.as_str())
        .collect();
    assert_eq!(
        ready,
        ["notes"],
        "what is on Desk is handed though no pane shows it, for a pane that turns to it"
    );
    shown.send(windows(1, 1, &panes));
    cx.run_until_parked();

    tree.refile("chat/notes", Parent::Top);
    node.moved();
    cx.run_until_parked();
    let handed = cx.host().requests::<SetSlotTrails>();
    let last = handed.last().unwrap();
    assert_eq!(
        last.rows
            .iter()
            .map(|row| row.item.as_str())
            .collect::<Vec<_>>(),
        ["8"],
        "an item moved to the top loses its names"
    );
    assert!(
        cx.find(&notes_place).is_none(),
        "and its Desk row draws its title alone"
    );
}

fn stamp() -> hierarchy::Stamp {
    hierarchy::Stamp { by: 1, height: 1 }
}

fn folder(id: u64, name: &str) -> Placed {
    Placed::Folder(hierarchy::Folder {
        id,
        name: name.to_owned(),
        description: String::new(),
        parent: None,
        position: Vec::new(),
        changed: stamp(),
    })
}

fn filed(address: &str, parent: Parent) -> Placed {
    Placed::Entry(hierarchy::Entry {
        address: address.to_owned(),
        parent,
        position: Vec::new(),
        changed: stamp(),
    })
}

pub(crate) fn shared(cx: &TestAppContext, tree: &Rc<Tree>) {
    let answering = tree.clone();
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: None })));
    cx.host()
        .handle::<Asked<Hierarchy>>(move |asked| Ok(answering.answer(asked)));
    cx.host().never::<Asked<Programs>>();
    cx.host().never::<Asked<subscriptions::Subscriptions>>();
    cx.host().never::<Asked<attribution::Attribution>>();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| match query {
            conversations::Query::Following { .. } => Ok(follows(&[])),
            other => panic!("the sidebar asked conversations {other:?}"),
        });
}

fn follows(rooms: &[&str]) -> conversations::Reply {
    let room = |id: &&str| conversations::Resource::new("chat", "room", id);
    conversations::Reply::Following(conversations::PageResponse {
        height: 1,
        items: rooms.iter().map(room).collect(),
        next: None,
    })
}

fn network_running(cx: &TestAppContext, runs: &'static [&'static str]) {
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: Vec::new(),
                views: Vec::new(),
            },
            programs::Query::Renames(10) => programs::Reply::Renames(Vec::new()),
            programs::Query::Program(program) => {
                let running = runs.iter().any(|name| *name == program);
                programs::Reply::Program {
                    height: 10,
                    entry: running.then(|| programs::Entry {
                        program,
                        code: BlobId::Sha256([1; 32]),
                        params: Vec::new(),
                    }),
                }
            }
            programs::Query::Views { .. } => view::testing::no_view_alone(),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn now_running(cx: &mut TestAppContext, runs: &'static [&'static str]) {
    network_running(cx, runs);
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
}

fn chat_rooms(rooms: &[&str]) -> view::methods::FolderListing {
    use view::methods::{FolderListing, FolderPage, FolderRow, ListRow};
    FolderListing::Page(FolderPage {
        rows: (rooms.iter())
            .map(|room| {
                FolderRow::Item(ListRow {
                    item: (*room).into(),
                    title: format!("#{room}"),
                    ..ListRow::default()
                })
            })
            .collect(),
        more: false,
    })
}

#[test]
fn workspace_draws_the_folders_at_its_top_unfolded_and_reads_no_programs_list() {
    use view::methods::{WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), folder(2, "releases"));
    tree.put(Parent::Folder(2), filed("chat/infra", Parent::Folder(2)));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    shared(&cx, &tree);
    let node = cx.host().stand::<Hierarchy>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    assert!(
        levels_asked(&cx).is_empty(),
        "Workspace reads no program's own list"
    );
    assert!(cx.find("folder-1").is_some());
    assert!(
        cx.find("filed-chat/notes").is_some(),
        "an entry filed at the top sits under the folders"
    );
    assert!(
        cx.find("folder-2").is_some(),
        "a folder at the top starts unfolded"
    );
    assert!(
        cx.find("filed-chat/infra").is_none(),
        "and one inside it folded"
    );
    assert!(
        cx.find("head-ungrouped").is_none(),
        "Workspace holds no Ungrouped"
    );
    assert!(
        cx.find("filed-chat/general").is_none(),
        "a room nothing files stays out of Workspace"
    );

    cx.simulate_click("folder-2");
    cx.run_until_parked();
    assert!(
        cx.find("filed-chat/infra").is_some(),
        "a folder unfolds in place"
    );
    assert!(view.read(|sidebar| sidebar.opened.contains(&Holder::Folder(2))));

    tree.refile("chat/general", Parent::Top);
    node.moved();
    cx.run_until_parked();
    assert!(
        cx.find("filed-chat/general").is_some(),
        "the shared hierarchy moving moves the sidebar"
    );
}

#[test]
fn a_room_with_unread_posts_wears_the_dot_in_workspace_as_in_the_open_list() {
    use view::methods::WatchSlotUnread;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().never::<Asked<Programs>>();
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.find("filed-chat/notes").is_some());
    assert!(cx.find("unread-filed-chat/notes").is_none());

    centre.send(unread(&[("chat", "notes", 3)]));
    cx.run_until_parked();
    assert!(
        cx.find("unread-filed-chat/notes").is_some(),
        "a filed room with unread posts wears the dot"
    );
    assert!(
        cx.find("unread-filed-chat/general").is_none(),
        "a read room wears none"
    );

    centre.send(unread(&[]));
    cx.run_until_parked();
    assert!(
        cx.find("unread-filed-chat/notes").is_none(),
        "read anywhere, the dot goes"
    );
}

fn lowered_until_parked(cx: &mut TestAppContext) -> BTreeSet<String> {
    let mut lowered = BTreeSet::new();
    loop {
        let tick = cx.tick(Vec::new());
        if tick.rendered {
            lowered.extend(cx.memos_lowered());
        }
        if !tick.busy & (tick.requests == 0) {
            return lowered;
        }
    }
}

#[test]
fn a_room_with_unread_posts_lowers_its_own_rows_and_no_other_however_many_stand() {
    use view::methods::WatchSlotUnread;
    for many in [3, 12] {
        let mut cx = TestAppContext::new();
        let tree = Rc::new(Tree::default());
        let rooms: Vec<String> = (0..many).map(|n| format!("r{n}")).collect();
        for room in &rooms {
            tree.put(Parent::Top, filed(&format!("chat/{room}"), Parent::Top));
        }
        shared(&cx, &tree);
        let _node = cx.host().stand::<Hierarchy>();
        let centre = cx.host().stream::<WatchSlotUnread>();
        let openings = openings(&cx);
        cx.open::<Sidebar>();
        cx.run_until_parked();
        for room in &rooms {
            openings.send(opened(0, "chat", room, &format!("#{room}")));
        }
        cx.run_until_parked();
        cx.memo_checks(false);
        let its_own = |room: &str| {
            let desk = format!("bounds-row-{}", open_key("chat", room));
            [desk, format!("bounds-filed-chat/{room}")]
        };

        centre.send(unread(&[("chat", "r1", 3)]));
        let lowered = lowered_until_parked(&mut cx);
        assert_eq!(lowered, BTreeSet::from(its_own("r1")), "of {many} rooms");

        centre.send(unread(&[("chat", "r2", 4)]));
        let lowered = lowered_until_parked(&mut cx);
        let both: BTreeSet<String> = its_own("r1").into_iter().chain(its_own("r2")).collect();
        assert_eq!(lowered, both, "of {many} rooms");
    }
}

#[test]
fn pressing_a_lit_room_reads_it_through_its_newest_message_threads_included() {
    use conversations::Conversations;
    use std::cell::RefCell;
    use view::methods::{
        ReadPlace, SlotItem, SlotOldestUnread, TellShown, Unseen, WatchSlotUnread, refusal,
    };
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().never::<Asked<Programs>>();
    let path = ["@ducktape-industries", "chat", "room", "notes", "7"];
    let reply = ducklink::mint(
        "testnet#0a1b2c3d",
        "ducktape-industries/conversations",
        &path,
    )
    .expect("a reply's link");
    let links = Rc::new(RefCell::new(vec![reply]));
    let held = links.clone();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<SlotOldestUnread>(move |item: SlotItem| {
        heard.borrow_mut().push(item);
        Ok(held.borrow_mut().pop())
    });
    cx.host().handle::<TellShown>(|_| Ok(()));
    cx.host()
        .handle::<Asked<Conversations>>(|query| match query {
            conversations::Query::Newest { resources } => {
                let heads = resources.into_iter().map(|resource| (resource, 9, false));
                Ok(conversations::Reply::Newest(heads.collect()))
            }
            _ => Err(view::host::Error::new(
                refusal::UNKNOWN_REQUEST,
                "not asked here",
            )),
        });
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    centre.send(unread(&[("chat", "notes", 3)]));
    cx.run_until_parked();
    assert!(
        cx.find("unread-filed-chat/notes").is_some(),
        "the reply lights the room"
    );

    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    let told = cx.host().requests::<TellShown>();
    let pressed = ReadPlace {
        conversation: "@ducktape-industries/chat/room/notes".into(),
        read_to: 9,
        threads: Vec::new(),
        since: 9,
        unseen: Unseen::through(9),
    };
    assert!(
        told.contains(&pressed),
        "the room is passed through its newest message, its unopened thread too, and nothing of it was \
         looked at: {told:?}"
    );
    let items: Vec<(String, String)> = (asked.borrow().iter())
        .map(|item| (item.program.clone(), item.item.clone()))
        .collect();
    let notes = ("chat".to_owned(), "notes".to_owned());
    assert_eq!(
        items,
        [notes.clone(), notes],
        "asked until the centre has none left"
    );
}

#[test]
fn clicking_a_lit_desk_row_reads_it_as_pressing_it_by_key_does() {
    use conversations::Conversations;
    use std::cell::RefCell;
    use view::methods::{
        HostSession, Session, SlotItem, SlotOldestUnread, TellShown, WatchSlotUnread, refusal,
    };
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let openings = openings(&cx);
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let chain = "testnet#0a1b2c3d";
    let path = ["@ducktape-industries", "chat", "room", "notes", "7"];
    let reply = ducklink::mint(chain, "ducktape-industries/conversations", &path);
    let links = Rc::new(RefCell::new(vec![reply.expect("a reply's link")]));
    cx.host()
        .handle::<SlotOldestUnread>(move |_: SlotItem| Ok(links.borrow_mut().pop()));
    cx.host().handle::<TellShown>(|_| Ok(()));
    cx.host()
        .handle::<Asked<Conversations>>(|query| match query {
            conversations::Query::Newest { resources } => {
                let heads = resources.into_iter().map(|resource| (resource, 9, false));
                Ok(conversations::Reply::Newest(heads.collect()))
            }
            _ => Err(view::host::Error::new(
                refusal::UNKNOWN_REQUEST,
                "not asked here",
            )),
        });
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: chain.into(),
        ..Session::default()
    });
    openings.send(opened(0, "chat", "notes", "#notes"));
    centre.send(unread(&[("chat", "notes", 3)]));
    cx.run_until_parked();
    let key = open_key("chat", "notes");
    assert!(
        cx.find(&format!("unread-{key}")).is_some(),
        "the reply lights the Desk row"
    );
    let opened_before = cx.host().visited(LinkPlace::Here).len();

    cx.simulate_click(&format!("row-{key}"));
    cx.run_until_parked();
    let told = cx.host().requests::<TellShown>();
    let notes = "@ducktape-industries/chat/room/notes";
    assert!(
        told.iter()
            .any(|place| place.conversation == notes && place.since == 9 && place.read_to == 9),
        "a click reads the Desk row's room as Enter does: {told:?}"
    );
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(
        opened.len(),
        opened_before + 1,
        "the click still opens the row's item: {opened:?}"
    );
}

#[test]
fn a_press_waits_past_a_task_notice_and_reads_a_block_through_its_part_head() {
    use conversations::Conversations;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use view::methods::{SlotItem, SlotOldestUnread, TellShown, WatchSlotUnread, refusal};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().never::<Asked<Programs>>();
    let chain = "testnet#0a1b2c3d";
    let step = ducklink::mint(chain, "ducktape-industries/task", &["task", "5"]);
    let step = step.expect("a task step's link");
    let path = [
        "@ducktape-industries",
        "pages",
        "page",
        "p1",
        "block:b2",
        "4",
    ];
    let comment = ducklink::mint(chain, "ducktape-industries/conversations", &path);
    let comment = comment.expect("a block comment's link");
    let links = Rc::new(RefCell::new(VecDeque::from([step])));
    let held = links.clone();
    cx.host().handle::<SlotOldestUnread>(move |_: SlotItem| {
        let mut held = held.borrow_mut();
        let oldest = held.front().cloned();
        if oldest
            .as_deref()
            .is_some_and(|link| link.contains("/conversations/"))
        {
            held.pop_front();
        }
        Ok(oldest)
    });
    cx.host().handle::<TellShown>(|_| Ok(()));
    cx.host()
        .handle::<Asked<Conversations>>(|query| match query {
            conversations::Query::PartHeads { parts, .. } => {
                let heads = parts.into_iter().map(|anchor| conversations::PartHead {
                    anchor,
                    count: 1,
                    head: 4,
                });
                Ok(conversations::Reply::Parts(conversations::PageResponse {
                    height: 0,
                    items: heads.collect(),
                    next: None,
                }))
            }
            _ => Err(view::host::Error::new(
                refusal::UNKNOWN_REQUEST,
                "not asked here",
            )),
        });
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    centre.send(unread(&[("chat", "notes", 2)]));
    cx.run_until_parked();

    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    assert!(
        cx.host().requests::<TellShown>().is_empty(),
        "a task step is the pane's to read"
    );

    let mut queued = links.borrow_mut();
    queued.clear();
    queued.push_back(comment);
    drop(queued);
    centre.send(unread(&[("chat", "notes", 1)]));
    cx.run_until_parked();
    let told = cx.host().requests::<TellShown>();
    let block = "@ducktape-industries/pages/page/p1/block:b2";
    assert!(
        told.iter()
            .any(|place| place.conversation == block && place.since == 4 && place.read_to == 4),
        "the walk resumes and reads the block through its head: {told:?}"
    );
}

#[test]
fn a_press_on_a_notice_of_a_message_not_listed_yet_reads_it_once_it_is() {
    use conversations::Conversations;
    use std::cell::Cell;
    use view::methods::{ReadPlace, SlotItem, SlotOldestUnread, TellShown, WatchSlotUnread};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    cx.host().never::<Asked<Programs>>();
    let path = ["@ducktape-industries", "chat", "room", "notes", "10"];
    let program = "ducktape-industries/conversations";
    let tenth = ducklink::mint("testnet#0a1b2c3d", program, &path).expect("a message's link");
    let (listed, read) = (Rc::new(Cell::new(9)), Rc::new(Cell::new(0)));
    let read_so_far = read.clone();
    cx.host().handle::<SlotOldestUnread>(move |_: SlotItem| {
        let is_unread = read_so_far.get() < 10;
        Ok(is_unread.then(|| tenth.clone()))
    });
    cx.host().handle::<TellShown>(move |place: ReadPlace| {
        read.set(place.read_to);
        Ok(())
    });
    let newest = listed.clone();
    cx.host()
        .handle::<Asked<Conversations>>(move |query| match query {
            conversations::Query::Newest { resources } => {
                let heads = resources
                    .into_iter()
                    .map(|resource| (resource, newest.get(), false));
                Ok(conversations::Reply::Newest(heads.collect()))
            }
            _ => Err(view::host::Error::new(
                view::methods::refusal::UNKNOWN_REQUEST,
                "not asked here",
            )),
        });
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    centre.send(unread(&[("chat", "notes", 1)]));
    cx.run_until_parked();
    let told = |cx: &TestAppContext| {
        let told = cx.host().requests::<TellShown>();
        told.iter().map(|place| place.read_to).collect::<Vec<_>>()
    };

    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    assert_eq!(told(&cx), [9], "read as far as the room lists");
    cx.host().landed();
    cx.run_until_parked();
    assert_eq!(told(&cx), [9], "another block brings nothing new");

    listed.set(10);
    cx.host().landed();
    cx.run_until_parked();
    assert_eq!(told(&cx), [9, 10], "the press goes on once it is listed");
}

#[test]
fn pressing_an_unlit_row_reads_nothing() {
    use view::methods::{SlotOldestUnread, TellShown};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    assert!(cx.host().requests::<SlotOldestUnread>().is_empty());
    assert!(cx.host().requests::<TellShown>().is_empty());
}

#[test]
fn the_item_in_front_wears_the_raised_row_in_workspace_as_in_the_open_list() {
    use view::methods::WatchSlotWindows;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let shown = cx.host().stream::<WatchSlotWindows>();
    cx.host().never::<Asked<Programs>>();
    let _view = cx.open::<Sidebar>();
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("filed-chat/notes").aria.selected,
        Some(false)
    );

    shown.send(windows(1, 1, &[(1, "chat", "notes")]));
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("filed-chat/notes").aria.selected,
        Some(true),
        "the filed room in front wears its row raised"
    );
    assert_eq!(
        cx.interactivity("filed-chat/general").aria.selected,
        Some(false)
    );

    shown.send(windows(1, 1, &[(1, "chat", "general")]));
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("filed-chat/general").aria.selected,
        Some(true),
        "the mark follows the front"
    );
    assert_eq!(
        cx.interactivity("filed-chat/notes").aria.selected,
        Some(false)
    );
}

#[test]
fn an_entry_folds_only_when_something_is_filed_under_it() {
    let page = "@ducktape-industries/pages/7";
    let sub = "@ducktape-industries/pages/8";
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed(page, Parent::Top));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(
        Parent::Entry(page.to_owned()),
        filed(sub, Parent::Entry(page.to_owned())),
    );
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(
        cx.find(&format!("filed-{page}-folds")).is_some(),
        "a page with a sub-page has a fold"
    );
    assert!(
        cx.find("filed-chat/notes-folds").is_none(),
        "a resource nothing is filed under has none"
    );
    assert!(cx.find(&format!("filed-{sub}")).is_none());
    cx.simulate_click(&format!("filed-{page}-folds"));
    cx.run_until_parked();
    assert!(
        cx.find(&format!("filed-{sub}")).is_some(),
        "its sub-page shows one step in"
    );
}

#[test]
fn an_apps_list_folds_its_ungrouped_and_its_menu_adds_one_to_workspace() {
    use view::methods::{SlotFolderList, Submit, WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    phone::in_resources(&mut cx);
    phone::tap(&mut cx, "app-chat");
    levels.send(chat_rooms(&["general", "notes"]));
    cx.run_until_parked();
    assert!(
        cx.find("ungrouped-chat").is_some(),
        "a program holding what is filed nowhere shows its Ungrouped"
    );
    assert!(cx.find("filed-chat/general").is_none(), "folded at first");
    phone::tap(&mut cx, "ungrouped-chat");
    assert!(
        cx.find("filed-chat/general").is_some(),
        "it holds what hierarchy answers Ungrouped"
    );
    assert!(cx.find("filed-chat/notes").is_none(), "and nothing filed");

    phone::hold(&mut cx, "entry-chat/notes");
    assert!(
        cx.find("sidebar-menu/file").is_none(),
        "an item filed somewhere is not offered"
    );
    phone::tap(&mut cx, "sidebar-menu/star");
    phone::hold(&mut cx, "filed-chat/general");
    phone::tap(&mut cx, "sidebar-menu/file");
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::File {
            filings: vec![hierarchy::Filing {
                address: "chat/general".to_owned(),
                parent: Parent::Top,
                spot: hierarchy::Spot::Last,
            }]
        }],
        "Add to Workspace files it last at the top"
    );
    assert_eq!(
        view.read(|sidebar| sidebar.mode),
        crate::Mode::Workspace,
        "and shows Workspace, where it landed"
    );
}

#[test]
fn the_plus_menu_names_a_new_folder_at_the_top() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    cx.simulate_click("sidebar-menu/folder");
    cx.run_until_parked();
    assert!(
        view.read(|sidebar| sidebar.over.naming().is_some()),
        "a new folder is named at once"
    );
    assert!(
        cx.find("folder-naming").is_some(),
        "it is named where it goes, last at the top"
    );
}

#[test]
fn a_folders_field_says_what_is_named_and_a_personal_workspace_keeps_its_lock_beside_it() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "mine"));
    tree.put(Parent::Top, folder(2, "shared"));
    tree.kept.borrow_mut().insert(1);
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let is_named = |cx: &mut TestAppContext, offer: &str, says: &str, hint: &str| {
        let is_kept = says != hint;
        cx.simulate_click(&format!("sidebar-menu/{offer}"));
        cx.run_until_parked();
        let row = format!("{:?}", cx.node("folder-naming-row"));
        assert!(row.contains(says), "{offer}: {row}");
        let hinted = format!("placeholder: {hint:?}");
        assert!(row.contains(&hinted), "it stands whole there: {row}");
        assert_eq!(row.contains("icons/lock.svg"), is_kept, "{offer}: {row}");
        cx.simulate_field_key(crate::NAMING, "escape");
        cx.run_until_parked();
    };
    let a_folder = ["Folder name", "Folder name"];
    let a_workspace = ["Personal Workspace name", "Name"];
    for (offer, [says, hint]) in [("folder", a_folder), ("personal", a_workspace)] {
        cx.simulate_click("sidebar-new");
        cx.run_until_parked();
        cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
        cx.run_until_parked();
        is_named(&mut cx, offer, says, hint);
    }
    let what_goes = "What goes in this folder";
    for (row, [says, hint], what) in [
        ("folder-1", a_workspace, "What goes here"),
        ("folder-2", a_folder, what_goes),
    ] {
        right_press(&mut cx, row);
        is_named(&mut cx, "rename", says, hint);
        right_press(&mut cx, row);
        is_named(&mut cx, "describe", what_goes, what);
    }
}

#[test]
fn the_per_device_group_keys_are_removed_on_load() {
    let mut cx = TestAppContext::new();
    cx.host().keep("group/0", &7u64);
    cx.host().keep("in/open/chat/a", &1u64);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert_eq!(cx.host().kept::<u64>("group/0"), None);
    assert_eq!(cx.host().kept::<u64>("in/open/chat/a"), None);
}

#[test]
fn an_ungrouped_room_with_something_filed_under_it_unfolds_in_its_apps_list() {
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    let page = "@ducktape-industries/pages/8";
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(
        Parent::Entry("chat/general".to_owned()),
        filed(page, Parent::Entry("chat/general".to_owned())),
    );
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    phone::in_resources(&mut cx);
    phone::tap(&mut cx, "app-chat");
    levels.send(chat_rooms(&["general"]));
    cx.run_until_parked();
    phone::tap(&mut cx, "ungrouped-chat");
    assert!(
        cx.find("filed-chat/general-folds").is_some(),
        "an Ungrouped room something is filed under has a fold"
    );
    assert!(cx.find(&format!("filed-{page}")).is_none());
    phone::tap(&mut cx, "filed-chat/general-folds");
    assert!(
        cx.find(&format!("filed-{page}")).is_some(),
        "what is filed under it shows one step in"
    );
}

#[test]
fn a_filing_the_hierarchy_refuses_shows_its_refusal_until_pressed() {
    use view::methods::{Submit, Submitted};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: view::prelude::Error::new("invalid_input", "folder 1 is not yours to file in"),
        })
    });
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.find("workspace-refused").is_none());
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 26.));
    cx.simulate_bounds("bounds-filed-chat/general", (0., 100.), (200., 26.));
    let_go(&mut cx, ("filed-chat/general", 110.), ("folder-1", 50.));
    assert!(
        cx.find("workspace-refused").is_some(),
        "the refusal shows where the drag let go"
    );
    let is_told = |said: &String| said.contains("folder 1 is not yours to file in");
    assert!(cx.texts().iter().any(is_told), "{:?}", cx.texts());
    assert!(!cx.cut().iter().any(is_told), "{:?}", cx.cut());
    cx.simulate_click("workspace-refused");
    cx.run_until_parked();
    assert!(
        cx.find("workspace-refused").is_none(),
        "pressing it puts it away"
    );
}

fn drawn_after(cx: &TestAppContext, earlier: &str, later: &str) -> bool {
    use view::wire::{Node, TextNode};
    fn texts_and_filed_rooms(node: &Node, read: &mut Vec<String>) {
        let room = node.key().and_then(|key| key.strip_prefix("filed-chat/"));
        read.extend(room.map(str::to_owned));
        if let Node::Text(TextNode { content, .. }) = node {
            read.push(content.clone());
        }
        let busy = node.interactivity().filter(|own| own.aria.busy);
        let said = busy.and_then(|own| own.aria.label.as_ref());
        read.extend(said.map(ToString::to_string));
        (node.children().iter()).for_each(|held| texts_and_filed_rooms(held, read));
    }
    let mut read = Vec::new();
    texts_and_filed_rooms(cx.root(), &mut read);
    let at = |named: &str| read.iter().position(|drawn| drawn == named);
    matches!((at(earlier), at(later)), (Some(earlier), Some(later)) if earlier < later)
}

fn an_entry_moved_between_two_open_folders_while(held: Parent, drawn_while_held: bool) {
    let room = "chat/moved-room";
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "first-folder"));
    tree.put(Parent::Top, folder(2, "second-folder"));
    tree.put(Parent::Folder(1), filed(room, Parent::Folder(1)));
    shared(&cx, &tree);
    let node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(drawn_after(&cx, "first-folder", "moved-room"));
    assert!(drawn_after(&cx, "moved-room", "second-folder"));

    let question = Question::Level(held);
    tree.hold(question.clone());
    tree.refile(room, Parent::Folder(2));
    node.moved();
    cx.run_until_parked();
    assert_eq!(
        cx.find("filed-chat/moved-room").is_some(),
        drawn_while_held,
        "a moved entry is drawn at most once, under the level read latest"
    );
    if drawn_while_held {
        assert!(drawn_after(&cx, "second-folder", "moved-room"));
    }

    tree.let_go(&question);
    node.moved();
    cx.run_until_parked();
    assert!(drawn_after(&cx, "second-folder", "moved-room"));
    assert!(!drawn_after(&cx, "moved-room", "second-folder"));
}

#[test]
fn an_entry_moved_while_its_old_folder_is_behind_is_drawn_in_the_new_one() {
    an_entry_moved_between_two_open_folders_while(Parent::Folder(1), true);
}

#[test]
fn an_entry_moved_while_its_new_folder_is_behind_waits_for_it() {
    an_entry_moved_between_two_open_folders_while(Parent::Folder(2), false);
}

fn told_where_it_is_carried(cx: &mut TestAppContext, scroller: &str) {
    cx.run_until_parked();
    for sensor in ["carried-over", &format!("{scroller}-seen")] {
        if cx.find(sensor).is_some() {
            cx.simulate_bounds(sensor, (0., 0.), (200., 400.));
        }
    }
    cx.run_until_parked();
}

fn let_go_at(cx: &mut TestAppContext, from: (&str, f32), over: &str, onto: (f32, f32)) {
    let at = |(x, y): (f32, f32)| view::Point {
        x: view::px(x),
        y: view::px(y),
    };
    cx.simulate_mouse_down(from.0, press(at((100., from.1))));
    cx.simulate_mouse_move(over, moved(at(onto)));
    told_where_it_is_carried(cx, crate::LIST);
    cx.simulate_mouse_up(over, release(at(onto)));
    cx.run_until_parked();
}

fn let_go(cx: &mut TestAppContext, from: (&str, f32), onto: (&str, f32)) {
    let_go_at(cx, from, onto.0, (100., onto.1));
}

#[test]
fn a_held_line_or_folder_lands_before_after_or_inside_where_it_is_let_go() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, folder(2, "ops"));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 80.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 120.), (200., 40.));
    let_go(&mut cx, ("folder-2", 100.), ("folder-1", 45.));
    let_go(&mut cx, ("filed-chat/notes", 140.), ("folder-1", 45.));
    let_go(&mut cx, ("folder-1", 60.), ("filed-chat/notes", 150.));
    let_go(&mut cx, ("folder-1", 60.), ("folder-2", 100.));
    let_go(&mut cx, ("folder-2", 100.), ("folder-2", 110.));
    let notes = hierarchy::Child::Entry("chat/notes".to_owned());
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [
            hierarchy::Op::MoveFolder {
                folder: 2,
                parent: None,
                spot: hierarchy::Spot::Before(hierarchy::Child::Folder(1)),
            },
            hierarchy::Op::File {
                filings: vec![hierarchy::Filing {
                    address: "chat/notes".to_owned(),
                    parent: Parent::Top,
                    spot: hierarchy::Spot::Before(hierarchy::Child::Folder(1)),
                }]
            },
            hierarchy::Op::MoveFolder {
                folder: 1,
                parent: None,
                spot: hierarchy::Spot::After(notes),
            },
            hierarchy::Op::MoveFolder {
                folder: 1,
                parent: Some(2),
                spot: hierarchy::Spot::Last,
            },
        ]
    );
}

#[test]
fn a_drag_across_a_folders_name_or_description_being_written_moves_no_folder() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, folder(2, "ops"));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 80.), (200., 40.));
    for offer in ["rename", "describe"] {
        right_press(&mut cx, "folder-1");
        cx.run_until_parked();
        cx.simulate_click(&format!("sidebar-menu/{offer}"));
        cx.run_until_parked();
        let_go(&mut cx, (crate::NAMING, 60.), ("folder-2", 110.));
        assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
        cx.simulate_field_key(crate::NAMING, "escape");
        cx.run_until_parked();
    }
}

#[test]
fn a_line_let_go_off_the_list_moves_nothing_and_is_back_where_it_was() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    for off in [(600., 45.), (100., 600.)] {
        let_go_at(&mut cx, ("filed-chat/notes", 100.), "folder-1", off);
        assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
        assert!(drawn_after(&cx, "tf", "notes"));
    }
}

#[test]
fn a_line_let_go_stays_there_until_hierarchy_is_read_to_have_moved_it() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, folder(2, "ops"));
    tree.put(Parent::Folder(2), filed("chat/infra", Parent::Folder(2)));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(Parent::Top, filed("chat/plans", Parent::Top));
    shared(&cx, &tree);
    let node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 80.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/infra", (0., 120.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 160.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/plans", (0., 200.), (200., 40.));
    let_go(
        &mut cx,
        ("filed-chat/notes", 180.),
        ("filed-chat/infra", 130.),
    );
    let_go(&mut cx, ("filed-chat/plans", 220.), ("folder-1", 45.));
    let both_stand = |cx: &TestAppContext, when: &str| {
        assert!(drawn_after(cx, "plans", "tf"), "{when}");
        assert!(drawn_after(cx, "ops", "notes"), "{when}");
        assert!(drawn_after(cx, "notes", "infra"), "{when}");
    };
    both_stand(&cx, "before either is answered");

    tree.put(Parent::Top, folder(3, "made meanwhile"));
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("made meanwhile"));
    both_stand(&cx, "whatever else is read meanwhile");

    cx.host().never::<Asked<Hierarchy>>();
    cx.host()
        .handle::<Submit<Hierarchy>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    both_stand(&cx, "answered, and not read since");

    tree.refile("chat/notes", Parent::Folder(2));
    tree.refile("chat/plans", Parent::Top);
    shared(&cx, &tree);
    cx.host().answer_held::<Asked<Hierarchy>>();
    cx.run_until_parked();
    assert!(
        drawn_after(&cx, "infra", "notes") & drawn_after(&cx, "tf", "plans"),
        "once read, hierarchy says where each one is"
    );
}

#[test]
fn a_line_let_go_into_a_folder_past_what_is_read_of_it_is_drawn_there_only_until_its_answer() {
    use view::methods::Submit;
    let LongFolder { mut cx, tree, .. } = long_folder(true);
    let node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 300.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 320.), ("folder-1", 60.));
    tree.refile("chat/notes", Parent::Folder(1));
    node.moved();
    cx.run_until_parked();
    assert!(
        cx.find("filed-chat/notes").is_some(),
        "before the answer it is where it was let go"
    );
    cx.host()
        .handle::<Submit<Hierarchy>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert!(
        cx.find("filed-chat/notes").is_none(),
        "it is where hierarchy keeps it, in the part of the folder not read yet"
    );
    tree.refile("chat/notes", Parent::Top);
    node.moved();
    cx.run_until_parked();
    assert!(
        cx.find("filed-chat/notes").is_some(),
        "and where anyone moves it after that"
    );
}

#[test]
fn a_line_whose_move_is_refused_goes_back_and_one_let_go_after_it_stands() {
    use view::methods::{Submit, Submitted};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(Parent::Top, filed("chat/plans", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/plans", (0., 120.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 100.), ("folder-1", 45.));
    assert!(drawn_after(&cx, "notes", "tf"));
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: view::prelude::Error::new("invalid_input", "not yours to move"),
        })
    });
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.host().never::<Submit<Hierarchy>>();
    let_go(&mut cx, ("filed-chat/plans", 140.), ("folder-1", 45.));
    assert!(
        drawn_after(&cx, "tf", "notes"),
        "refused, it is back where it was"
    );
    assert!(drawn_after(&cx, "plans", "tf"));
}

#[test]
fn an_entry_is_never_let_go_under_itself() {
    use view::methods::Submit;
    let page = "@ducktape-industries/pages/7";
    let sub = "@ducktape-industries/pages/8";
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed(page, Parent::Top));
    let under_page = Parent::Entry(page.to_owned());
    tree.put(under_page.clone(), filed(sub, under_page));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let (page, sub) = (format!("filed-{page}"), format!("filed-{sub}"));
    cx.simulate_click(&format!("{page}-folds"));
    cx.run_until_parked();
    assert!(cx.find(&sub).is_some());
    cx.simulate_bounds(&format!("bounds-{page}"), (0., 40.), (200., 40.));
    cx.simulate_bounds(&format!("bounds-{sub}"), (0., 80.), (200., 40.));
    let_go(&mut cx, (&page, 60.), (&sub, 110.));
    assert!(cx.host().requests::<Submit<Hierarchy>>().is_empty());
    assert!(cx.find(&sub).is_some(), "nothing moved");
}

#[test]
fn a_held_line_clicks_once_for_each_place_it_would_land_and_not_where_it_stands() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    for room in ["chat/a", "chat/b", "chat/c"] {
        tree.put(Parent::Top, filed(room, Parent::Top));
    }
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    for (row, room) in ["chat/a", "chat/b", "chat/c"].iter().enumerate() {
        let sensor = format!("bounds-filed-{room}");
        cx.simulate_bounds(&sensor, (0., 40. * row as f32), (200., 40.));
    }
    let at = |y: f32| view::Point {
        x: view::px(100.),
        y: view::px(y),
    };
    cx.simulate_mouse_down("filed-chat/a", press(at(20.)));
    cx.simulate_mouse_move("filed-chat/a", moved(at(25.)));
    told_where_it_is_carried(&mut cx, crate::LIST);
    let mut felt_at = |y: f32| {
        cx.simulate_mouse_move("filed-chat/a", moved(at(y)));
        cx.run_until_parked();
        cx.host().requests::<HostHaptic>().len()
    };
    assert_eq!(felt_at(45.), 0, "before b is where a stands");
    assert_eq!(felt_at(75.), 1, "after b");
    assert_eq!(felt_at(85.), 1, "before c is after b");
    assert_eq!(felt_at(115.), 2, "after c");
    assert_eq!(felt_at(85.), 3, "back after b");
    assert_eq!(felt_at(45.), 3, "back where it stands");
}

#[test]
fn a_line_let_go_on_the_bottom_of_an_unfolded_folder_goes_first_inside_it() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), filed("chat/infra", Parent::Folder(1)));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.find("filed-chat/infra").is_some());
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 160.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 180.), ("folder-1", 75.));
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::File {
            filings: vec![hierarchy::Filing {
                address: "chat/notes".to_owned(),
                parent: Parent::Folder(1),
                spot: hierarchy::Spot::First,
            }]
        }]
    );
}

#[test]
fn a_look_retitles_the_row_it_names_and_adds_or_drops_none() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "Plans"));
    applied(&mut rows, writes);
    assert!(
        rows.looked(&opened(1, "chat", "a", "#a")).is_empty(),
        "a look adds no row"
    );
    assert!(
        rows.looked(&turned("pages", "7", "8", "Spec")).is_empty(),
        "nor takes over the row of the item its pane showed"
    );
    let writes = rows.looked(&opened(1, "pages", "7", "Plans, shipped"));
    let titles: Vec<&str> = (writes.open.iter())
        .map(|(_, item)| item.title.as_str())
        .collect();
    assert_eq!(titles, ["Plans, shipped"], "it retitles the row it has");
}

#[test]
fn raised_puts_an_unstarred_row_on_desk_once() {
    let mut rows = Rows::default();
    let writes = rows.raised("chat", "a", "#a");
    let added: Vec<(&str, bool)> = (writes.open.iter())
        .map(|(_, item)| (item.item.as_str(), item.favourite))
        .collect();
    assert_eq!(added, [("a", false)]);
    applied(&mut rows, writes);
    assert!(
        rows.raised("chat", "a", "#a").is_empty(),
        "a row it has stays as it is"
    );
    let starred = rows.starred("chat", "b", "#b");
    applied(&mut rows, starred);
    assert!(
        rows.raised("chat", "b", "#b").is_empty(),
        "and a starred row stays starred"
    );
}

struct Workspace {
    cx: TestAppContext,
    view: view::Entity<Sidebar>,
    openings: Openings,
}

fn notes_filed() -> Workspace {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    sharing(tree)
}

fn sharing(tree: Tree) -> Workspace {
    use view::methods::{HostSession, Session, WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(tree));
    let _node = cx.host().stand::<Hierarchy>();
    let session = cx.host().stream::<HostSession>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    Workspace { cx, view, openings }
}

#[test]
fn a_workspace_line_opens_for_a_look_and_a_double_click_puts_it_on_desk() {
    use view::methods::LinkVisit;
    let Workspace {
        mut cx,
        view,
        openings,
        ..
    } = notes_filed();
    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    let looks: Vec<Option<u64>> = (cx.host().requests::<LinkVisit>().into_iter())
        .map(|visit| visit.origin)
        .collect();
    let [Some(look)] = looks[..] else {
        panic!("a press opens its item once, for a look: {looks:?}");
    };
    openings.0.send(SlotShowingFrom {
        showing: opened(0, "chat", "notes", "#notes"),
        origin: Some(look),
    });
    cx.run_until_parked();
    assert!(
        view.read(|sidebar| sidebar.desk.rows.open.is_empty()),
        "the look leaves Desk alone"
    );
    openings.send(opened(0, "chat", "notes", "#notes"));
    cx.run_until_parked();
    let notes = open_key("chat", "notes");
    let held = notes.clone();
    assert!(
        view.read(move |sidebar| sidebar.desk.rows.open.contains_key(&held)),
        "an opening from anywhere else adds its row as before"
    );
    cx.simulate_clicks("filed-chat/general", 2);
    cx.run_until_parked();
    let general = open_key("chat", "general");
    let shown = view.read(|sidebar| (sidebar.desk.rows.open.keys().cloned()).collect::<Vec<_>>());
    assert_eq!(
        shown,
        [general, notes],
        "a double click puts the line's item on Desk"
    );
}

fn right_press(cx: &mut TestAppContext, key: &str) {
    let event = view::MouseDownEvent {
        button: view::MouseButton::Right,
        position: view::Point {
            x: view::px(40.),
            y: view::px(40.),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(key, event);
    cx.run_until_parked();
}

#[test]
fn an_item_lines_menu_offers_desk_and_star_and_nothing_its_program_keeps() {
    let Workspace { mut cx, view, .. } = notes_filed();
    right_press(&mut cx, "filed-chat/notes");
    for slug in ["desk", "star"] {
        let id = format!("sidebar-menu/{slug}");
        assert!(cx.find(&id).is_some(), "{id}");
    }
    for slug in ["act-rename", "act-delete"] {
        let id = format!("sidebar-menu/{slug}");
        assert!(cx.find(&id).is_none(), "a room's name is chat's: {id}");
    }
    right_press(&mut cx, "filed-chat/notes");
    cx.simulate_click("sidebar-menu/desk");
    cx.run_until_parked();
    let notes = open_key("chat", "notes");
    let held = notes.clone();
    assert!(view.read(move |sidebar| sidebar.desk.rows.open.contains_key(&held)));
    right_press(&mut cx, "filed-chat/notes");
    assert!(
        cx.find("sidebar-menu/desk").is_none(),
        "an item Desk holds is not offered again"
    );
    cx.simulate_click("sidebar-menu/star");
    cx.run_until_parked();
    assert!(view.read(|sidebar| sidebar.desk.rows.is_starred("chat", "notes")));
}

#[test]
fn the_menu_key_opens_the_menu_of_the_picked_line() {
    let Workspace { mut cx, view, .. } = notes_filed();
    cx.simulate_click("filed-chat/notes");
    cx.run_until_parked();
    cx.simulate_focus("sidebar-list");
    cx.simulate_key_down("sidebar-list", "menu");
    cx.run_until_parked();
    let target = view.read(|sidebar| sidebar.over.menu().map(|menu| menu.target.clone()));
    assert!(
        matches!(&target, Some(crate::menu::Target::Item(item)) if item.item == "notes"),
        "{target:?}"
    );
}

fn told(rows: &mut Rows, program: &str, told: &[(&str, &str)]) {
    let told: Vec<view::methods::ItemOf> = (told.iter())
        .map(|(address, item)| view::methods::ItemOf {
            address: (*address).into(),
            item: (*item).into(),
        })
        .collect();
    rows.items_told(program, &told);
}

#[test]
fn a_row_at_an_address_inside_an_item_folds_into_that_items_row_and_keeps_its_star() {
    let mut rows = Rows::default();
    for item in ["7", "7/2"] {
        let writes = rows.opened(&opened(1, "pages", item, "Spec"));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("pages", "7/2", "");
    applied(&mut rows, starred);
    rows.heard_itemed(vec!["pages".into()]);
    assert!(
        rows.folded().is_empty(),
        "nothing folds before the program's notifier answers"
    );
    told(&mut rows, "pages", &[("7/2", "7")]);
    assert!(
        rows.folded().is_empty(),
        "nor before it names that item as an item of its own"
    );
    told(&mut rows, "pages", &[("7", "7")]);
    let folded = rows.folded();
    assert_eq!(folded.dropped, [open_key("pages", "7/2")]);
    applied(&mut rows, folded);
    assert_eq!(shown_items(&rows), ["7"]);
    assert!(rows.is_starred("pages", "7"));
    assert!(rows.folded().is_empty(), "a folded row folds no further");
}

#[test]
fn a_row_alone_at_an_address_takes_its_items_key_and_a_row_of_no_item_goes() {
    let mut rows = Rows::default();
    for (program, item, title) in [
        ("pages", "7/2", "Spec"),
        ("task", "channel-1", "qa"),
        ("chat", "general/4", "#general"),
    ] {
        let writes = rows.opened(&opened(1, program, item, title));
        applied(&mut rows, writes);
    }
    rows.heard_itemed(vec!["pages".into(), "task".into()]);
    told(&mut rows, "pages", &[("7/2", "7"), ("7", "7")]);
    told(&mut rows, "task", &[("channel-1", "")]);
    let folded = rows.folded();
    applied(&mut rows, folded);
    assert_eq!(
        shown_items(&rows),
        ["7", "general/4"],
        "a program whose notifier answers no item asks keeps its rows as they are"
    );
    let (_, row) = rows.shown()[0];
    assert_eq!((row.title.as_str(), row.place), ("Spec", 0));
}

#[test]
fn a_program_that_names_no_address_its_own_item_folds_nothing() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "a", "A"));
    applied(&mut rows, writes);
    rows.heard_itemed(vec!["pages".into()]);
    told(&mut rows, "pages", &[("a", "b"), ("b", "a")]);
    assert!(rows.folded().is_empty());
    assert_eq!(rows.belongs("pages", "a"), None);
}

#[test]
fn a_notice_about_an_address_raises_its_items_row_and_one_of_no_item_raises_none() {
    let mut rows = Rows::default();
    rows.heard_itemed(vec!["pages".into(), "task".into()]);
    let front = windows(1, 1, &[(1, "chat", "x")]);
    rows.heard_unread(unread(&[("pages", "7/2", 12)]));
    told(&mut rows, "pages", &[("7/2", "7"), ("7", "7")]);
    told(&mut rows, "task", &[("channel-1", "")]);
    let raised = rows.noticed(
        &front,
        Some(13),
        &[notified("pages", "7/2"), notified("task", "channel-1")],
    );
    let keys: Vec<&String> = raised.open.iter().map(|(key, _)| key).collect();
    assert_eq!(
        keys,
        [&open_key("pages", "7")],
        "an address of no item raises no row"
    );
    applied(&mut rows, raised);
    assert!(
        rows.is_unread("pages", "7"),
        "the item's row carries the dot of a notice about an address inside it"
    );
    let raised = rows.noticed(&front, Some(14), &[notified("pages", "9/1")]);
    applied(&mut rows, raised);
    told(&mut rows, "pages", &[("9/1", "9"), ("9", "9")]);
    let folded = rows.folded();
    applied(&mut rows, folded);
    assert_eq!(
        shown_items(&rows),
        ["7", "9"],
        "an address its program had not placed yet folds into its item once told"
    );
}

#[test]
fn desk_asks_the_addresses_of_its_rows_and_notices_and_the_items_they_were_told_to_be() {
    let mut rows = Rows::default();
    for (program, item) in [("pages", "7/2"), ("chat", "general")] {
        let writes = rows.opened(&opened(1, program, item, ""));
        applied(&mut rows, writes);
    }
    rows.heard_itemed(vec!["pages".into()]);
    rows.heard_unread(unread(&[("pages", "9/1", 3)]));
    let asked = |rows: &Rows| -> Vec<String> {
        let asked = rows.addresses_to_judge();
        assert_eq!(asked.len(), 1, "only the programs slot.itemed names");
        asked["pages"].iter().cloned().collect()
    };
    assert_eq!(asked(&rows), ["7/2", "9/1"]);
    told(&mut rows, "pages", &[("7/2", "7"), ("9/1", "")]);
    assert_eq!(asked(&rows), ["7", "7/2", "9/1"]);
}

#[test]
fn a_program_slot_itemed_names_is_asked_its_rows_addresses_and_the_answer_folds_the_rows() {
    use view::methods::{ItemOf, ItemsOf, SlotItemsOf, SlotListed, WatchSlotItemed};
    let mut cx = TestAppContext::new();
    let openings = openings(&cx);
    let itemed = cx.host().stream::<WatchSlotItemed>();
    let items = cx.host().stream::<SlotItemsOf>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "pages", "7", "Spec"));
    openings.send(opened(0, "pages", "7/2", "Spec"));
    openings.send(opened(0, "task", "channel-1", "qa"));
    cx.run_until_parked();
    assert!(
        cx.host().requests::<SlotItemsOf>().is_empty(),
        "no program is asked before slot.itemed names it"
    );
    itemed.send(SlotListed {
        programs: vec!["pages".into()],
    });
    cx.run_until_parked();
    let asked = cx.host().requests::<SlotItemsOf>().pop();
    assert_eq!(
        asked.map(|ask| (ask.program, ask.items)),
        Some(("pages".to_owned(), vec!["7".to_owned(), "7/2".to_owned()]))
    );
    let belongs = |address: &str, item: &str| ItemOf {
        address: address.into(),
        item: item.into(),
    };
    items.send(ItemsOf {
        rows: vec![belongs("7", "7"), belongs("7/2", "7")],
    });
    cx.run_until_parked();
    let kept = |item: &str| shared_row(&cx, &open_key("pages", item));
    assert_eq!(kept("7/2"), None);
    assert!(kept("7").is_some());
    let stray = shared_row(&cx, &open_key("task", "channel-1"));
    assert!(
        stray.is_some(),
        "a program slot.itemed does not name keeps its rows"
    );
}

#[test]
fn rows_read_from_the_store_after_their_program_answered_fold_as_they_load() {
    use view::methods::{
        HostSession, ItemOf, ItemsOf, Session, SlotItemsOf, SlotListed, WatchSlotItemed,
        WatchSlotUnread,
    };
    let seated = |signer: &str| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        signer: signer.into(),
        ..Session::default()
    };
    let row = |item: &str| KeptRow {
        program: "pages".into(),
        item: item.into(),
        title: "Spec".into(),
        place: 0,
        favourite: false,
        pushed: false,
    };
    let belongs = |address: &str, item: &str| ItemOf {
        address: address.into(),
        item: item.into(),
    };
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    let itemed = cx.host().stream::<WatchSlotItemed>();
    let items = cx.host().stream::<SlotItemsOf>();
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(seated(""));
    itemed.send(SlotListed {
        programs: vec!["pages".into()],
    });
    centre.send(unread(&[("pages", "7/2", 3)]));
    cx.run_until_parked();
    items.send(ItemsOf {
        rows: vec![belongs("7/2", "7"), belongs("7", "7")],
    });
    cx.run_until_parked();
    let asks = cx.host().requests::<SlotItemsOf>().len();
    cx.host().keep(&open_key("pages", "7"), &row("7"));
    cx.host().keep(&open_key("pages", "7/2"), &row("7/2"));
    session.send(seated("aa01"));
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<SlotItemsOf>().len(),
        asks,
        "the rows name no address Desk has not asked, so no answer comes again"
    );
    let kept = |item: &str| shared_row(&cx, &open_key("pages", item));
    assert_eq!(kept("7/2"), None);
    assert!(kept("7").is_some());
}

// The Desk row under `key` in the shared settings this device keeps.
fn shared_row(cx: &TestAppContext, key: &str) -> Option<OpenItem> {
    use files_sealed::settings::{Declared, Values};
    let values = cx.host().kept::<Values>("files-settings/values")?;
    let declared = Declared::new(crate::sharing::fields()).unwrap();
    let id = key.strip_prefix(crate::model::OPEN).unwrap_or(key);
    let field = |prefix: &str| values.value(&declared, &format!("{prefix}{id}"));
    let row: Vec<String> = view::methods::decode(&field("desk/row/")?).ok()?;
    let [program, item, title] = <[String; 3]>::try_from(row).ok()?;
    let favourite = field("desk/star/").and_then(|star| view::methods::decode(&star).ok());
    let place = field("desk/place/").and_then(|place| view::methods::decode(&place).ok());
    let group = field("desk/group/").and_then(|group| view::methods::decode(&group).ok());
    Some(OpenItem {
        program,
        item,
        title,
        favourite: favourite.unwrap_or_default(),
        place: place.unwrap_or_default(),
        pushed: false,
        group,
    })
}

/// New code takes over from the open sidebar, and neither the host nor the store nor a node tells it
/// anything yet: what it draws is its first picture.
pub(crate) fn taken_over(cx: &mut TestAppContext) {
    let state = cx.snapshot().expect("the sidebar hands its state on");
    let host = cx.host();
    host.never::<view::methods::StoreGet>();
    host.never::<Asked<Hierarchy>>();
    host.never::<Asked<Programs>>();
    host.never::<Asked<attribution::Attribution>>();
    host.never::<Asked<conversations::Conversations>>();
    host.never::<Asked<identity::Identity>>();
    host.never::<Asked<subscriptions::Subscriptions>>();
    (cx.restore::<Sidebar>(&state)).expect("new code takes it");
}

fn workspace_host(cx: &TestAppContext, tree: &Rc<Tree>) {
    shared(cx, tree);
    let _ = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
}

fn on_the_same_device(before: &TestAppContext, tree: &Rc<Tree>) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().share_store(&before.host());
    workspace_host(&cx, tree);
    cx
}

#[test]
fn workspace_stands_as_it_was_left_when_the_reader_comes_back_from_resources() {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), filed("chat/infra", Parent::Folder(1)));
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    assert!(cx.find("folder-1").is_none(), "Resources draws no folders");
    cx.host().never::<Asked<Hierarchy>>();
    cx.simulate_click("mode-workspace");
    cx.run_until_parked();
    assert!(cx.find("folder-1").is_some(), "it waits for no answer");
    assert!(cx.find("filed-chat/infra").is_some());
}

#[test]
fn the_folds_left_open_come_back_when_the_sidebar_is_built_again() {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), folder(2, "infra"));
    tree.put(Parent::Folder(2), filed("chat/infra", Parent::Folder(2)));
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    first.open::<Sidebar>();
    first.run_until_parked();
    first.simulate_click("folder-2");
    first.run_until_parked();
    assert!(first.find("filed-chat/infra").is_some());

    let mut again = on_the_same_device(&first, &tree);
    again.open::<Sidebar>();
    again.run_until_parked();
    assert!(
        again.find("filed-chat/infra").is_some(),
        "a sidebar built again on the device unfolds every folder left unfolded"
    );

    again.simulate_click("folder-2");
    again.run_until_parked();
    let mut third = on_the_same_device(&again, &tree);
    third.open::<Sidebar>();
    third.run_until_parked();
    assert!(
        third.find("folder-2").is_some(),
        "the folder above stays unfolded"
    );
    assert!(
        third.find("filed-chat/infra").is_none(),
        "and the one folded since stays folded"
    );
}

#[test]
fn a_folder_at_the_top_starts_unfolded_and_a_page_folded_and_each_stands_as_it_was_left() {
    let page = "@ducktape-industries/pages/7";
    let under_page = Parent::Entry(page.to_owned());
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), filed("chat/infra", Parent::Folder(1)));
    tree.put(Parent::Top, filed(page, Parent::Top));
    tree.put(under_page.clone(), filed("chat/notes", under_page));
    let shown = |cx: &TestAppContext| {
        ["infra", "notes"].map(|room| cx.find(&format!("filed-chat/{room}")).is_some())
    };
    let presses = ["folder-1".to_owned(), format!("filed-{page}-folds")];
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    for stood in [[true, false], [false, true]] {
        let left = stood.map(|is_shown| !is_shown);
        assert_eq!(shown(&cx), stood);
        for press in &presses {
            cx.simulate_click(press);
            cx.run_until_parked();
        }
        assert_eq!(shown(&cx), left);
        cx = on_the_same_device(&cx, &tree);
        cx.open::<Sidebar>();
        cx.run_until_parked();
        assert_eq!(shown(&cx), left, "as it was left");
    }
}

#[test]
fn a_device_that_kept_only_what_it_unfolded_finds_the_top_unfolded_and_keeps_the_rest() {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), folder(2, "unfolded before"));
    tree.put(Parent::Folder(1), folder(3, "never touched"));
    tree.put(Parent::Folder(2), filed("chat/infra", Parent::Folder(2)));
    tree.put(Parent::Folder(3), filed("chat/notes", Parent::Folder(3)));
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.host().keep("shape/mode", &Mode::Workspace);
    cx.host()
        .keep("shape/held/010200000000000000", &Holder::Folder(2));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.find("filed-chat/infra").is_some());
    assert!(cx.find("filed-chat/notes").is_none());
}

#[test]
fn a_direct_room_that_holds_something_starts_folded() {
    let room = Parent::Entry("chat/dm-7-9".to_owned());
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    tree.put(room.clone(), filed("chat/notes", room));
    workspace_host(&cx, &tree);
    seated_in_workspace(&mut cx);
    assert!(cx.find("filed-chat/dm-7-9-folds").is_some());
    assert!(cx.find("filed-chat/notes").is_none());
}

#[test]
fn a_fold_kept_for_a_folder_gone_since_reads_nothing() {
    let then = Rc::new(Tree::default());
    then.put(Parent::Top, folder(1, "tf"));
    then.put(Parent::Folder(1), folder(9, "old"));
    let mut first = TestAppContext::new();
    workspace_host(&first, &then);
    first.open::<Sidebar>();
    first.run_until_parked();
    first.simulate_click("folder-9");
    first.run_until_parked();

    let now = Rc::new(Tree::default());
    now.put(Parent::Top, folder(1, "tf"));
    let mut again = on_the_same_device(&first, &now);
    let view = again.open::<Sidebar>();
    again.run_until_parked();
    let read = |holder: Holder| view.read(|sidebar| sidebar.workspace.levels.contains_key(&holder));
    assert!(read(Holder::Folder(1)), "the folder still there unfolds");
    assert!(
        !read(Holder::Folder(9)),
        "a folder no level shows is never read"
    );
}

#[test]
fn the_way_picked_and_the_groups_unfolded_come_back_when_the_sidebar_is_built_again() {
    const A_LIST_LEFT_UNFOLDED: &str = "shape/node/01040000006368617400";
    let tree = Rc::new(Tree::default());
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    first.host().keep(A_LIST_LEFT_UNFOLDED, &1u8);
    let rail = first.host().stream::<WatchSlotRail>();
    first.open::<Sidebar>();
    first.run_until_parked();
    rail.send(phone::with_a_group());
    first.run_until_parked();
    first.simulate_click("mode-resources");
    first.run_until_parked();
    assert!(first.find("app-compute").is_none(), "folded at first");
    first.simulate_click("shelf-Monitor");
    first.run_until_parked();

    let mut again = on_the_same_device(&first, &tree);
    let rail = again.host().stream::<WatchSlotRail>();
    let view = again.open::<Sidebar>();
    again.run_until_parked();
    rail.send(phone::with_a_group());
    again.run_until_parked();
    assert!(view.read(|sidebar| sidebar.mode == Mode::Resources));
    let monitor = Node::Shelf("Monitor".to_owned());
    assert!(view.read(|sidebar| sidebar.unfolded.contains(&monitor)));
    assert!(again.find("app-compute").is_some(), "{:?}", again.texts());
    assert_eq!(
        again.host().kept::<u8>(A_LIST_LEFT_UNFOLDED),
        None,
        "a list an earlier sidebar unfolded here is forgotten"
    );
}

#[test]
fn desks_fold_and_height_come_back_when_the_sidebar_is_built_again() {
    use view::methods::{HostSession, Session};
    let tree = Rc::new(Tree::default());
    let mut first = TestAppContext::new();
    first.simulate_resize(300., 800.);
    let session = first.host().stream::<HostSession>();
    let openings = openings(&first);
    workspace_host(&first, &tree);
    first.open::<Sidebar>();
    first.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    first.run_until_parked();
    openings.send(opened(0, "programs", "a", "Roster"));
    first.run_until_parked();
    first.simulate_click(&format!("star-{}", open_key("programs", "a")));
    first.run_until_parked();
    first.simulate_bounds("sidebar-desk-drawn", (0., 0.), (300., 300.));
    first.simulate_bounds("sidebar-desk-head-drawn", (0., 8.), (300., 28.));
    first.simulate_bounds("sidebar-modes-drawn", (0., 308.), (300., 40.));
    first.simulate_drag("sidebar-desk-edge", 0., -100.);
    first.run_until_parked();
    first.simulate_click("desk-fold");
    first.run_until_parked();

    let mut again = on_the_same_device(&first, &tree);
    let view = again.open::<Sidebar>();
    again.run_until_parked();
    assert_eq!(
        view.read(|sidebar| (sidebar.desk_folded, sidebar.desk_height)),
        (true, Some(200.)),
        "Desk comes back folded, at the height set"
    );
}

#[test]
fn a_sidebar_swapped_in_from_before_keeps_its_folds_and_the_store_takes_them() {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), folder(2, "releases"));
    tree.put(Parent::Folder(2), filed("chat/infra", Parent::Folder(2)));
    tree.put(Parent::Top, folder(3, "old"));
    tree.put(Parent::Folder(3), filed("chat/notes", Parent::Folder(3)));
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    first.open::<Sidebar>();
    first.run_until_parked();
    for pressed in ["folder-2", "folder-3"] {
        first.simulate_click(pressed);
        first.run_until_parked();
    }
    let state = first.snapshot().expect("the sidebar's state");

    let mut swapped = TestAppContext::new();
    workspace_host(&swapped, &tree);
    swapped
        .restore::<Sidebar>(&state)
        .expect("the state restores");
    swapped.run_until_parked();
    assert!(
        swapped.find("filed-chat/infra").is_some(),
        "a store holding no shape yet leaves the folds the view holds"
    );
    assert!(swapped.find("filed-chat/notes").is_none());

    let mut again = on_the_same_device(&swapped, &tree);
    again.open::<Sidebar>();
    again.run_until_parked();
    assert!(
        again.find("filed-chat/infra").is_some(),
        "and keeps them, so the next sidebar built unfolds them"
    );
    assert!(again.find("filed-chat/notes").is_none());
}

#[test]
fn a_sidebar_built_with_no_node_reached_shows_the_workspace_it_last_showed() {
    use view::methods::{
        HostSession, ListRow, Session, SlotListed, SlotTitles, Titles, WatchSlotTitled,
    };
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), filed("chat/infra", Parent::Folder(1)));
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    let signed_in = Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(7),
        ..Session::default()
    };
    let mut before = TestAppContext::new();
    workspace_host(&before, &tree);
    let session = before.host().stream::<HostSession>();
    let titled = before.host().stream::<WatchSlotTitled>();
    let titles = before.host().stream::<SlotTitles>();
    before.open::<Sidebar>();
    before.run_until_parked();
    session.send(signed_in.clone());
    titled.send(SlotListed {
        programs: vec!["chat".into()],
    });
    before.run_until_parked();
    titles.send(Titles {
        rows: vec![ListRow {
            item: "infra".into(),
            title: "Infrastructure".into(),
            ..ListRow::default()
        }],
    });
    before.run_until_parked();
    let state = before.snapshot().expect("the sidebar's state");

    let mut away = TestAppContext::new();
    away.host().never::<Asked<Hierarchy>>();
    away.host().never::<Asked<Programs>>();
    away.host().never::<Asked<subscriptions::Subscriptions>>();
    away.host().never::<Asked<attribution::Attribution>>();
    let session = away.host().stream::<HostSession>();
    away.restore::<Sidebar>(&state).expect("the state restores");
    session.send(signed_in);
    away.run_until_parked();
    let infra = format!("{:?}", away.node("filed-chat/infra"));
    assert!(infra.contains("Infrastructure"), "{infra}");
    assert!(
        away.find("filed-chat/dm-7-9").is_some(),
        "the reader's direct rooms are theirs still"
    );
    assert!(
        !away.host().requests::<Asked<Hierarchy>>().is_empty(),
        "and what it shows is asked again"
    );
}

#[test]
fn a_shape_the_store_could_not_read_is_neither_applied_nor_written_over() {
    use view::methods::StoreGet;
    let tree = Rc::new(Tree::default());
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    first.open::<Sidebar>();
    first.run_until_parked();
    first.simulate_click("mode-resources");
    first.run_until_parked();

    let mut again = on_the_same_device(&first, &tree);
    again
        .host()
        .refuse::<StoreGet>(view::methods::refusal::UNKNOWN_REQUEST, "no store");
    again.open::<Sidebar>();
    again.run_until_parked();
    assert_eq!(
        again.host().kept::<Mode>("shape/mode"),
        Some(Mode::Resources),
        "a refused read keeps the stored way as it was"
    );
}

fn kept_row(program: &str, item: &str, place: u64, favourite: bool) -> (String, OpenItem) {
    let row = OpenItem {
        program: program.into(),
        item: item.into(),
        title: format!("#{item}"),
        place,
        favourite,
        pushed: false,
        group: None,
    };
    (open_key(program, item), row)
}

fn chat_renamed() -> std::collections::BTreeMap<String, String> {
    std::collections::BTreeMap::from([("chat".to_owned(), "ducktape-industries/chat".to_owned())])
}

#[test]
fn a_row_kept_under_a_programs_former_id_moves_to_the_id_it_runs_under_now() {
    let mut rows = Rows::default();
    rows.open.extend([
        kept_row("chat", "general", 0, true),
        kept_row("notes", "n1", 1, false),
    ]);
    assert!(
        rows.folded().is_empty(),
        "nothing moves before the renames are read"
    );
    rows.renames_heard(chat_renamed());
    let writes = rows.folded();
    applied(&mut rows, writes);
    let now = "ducktape-industries/chat";
    assert!(!rows.open.contains_key(&open_key("chat", "general")));
    let moved = &rows.open[&open_key(now, "general")];
    assert_eq!(
        (moved.program.as_str(), moved.place, moved.favourite),
        (now, 0, true)
    );
    assert!(rows.open.contains_key(&open_key("notes", "n1")));
    assert!(rows.folded().is_empty());
}

#[test]
fn an_item_kept_under_both_ids_shows_one_row_starred_if_either_was() {
    let mut rows = Rows::default();
    rows.open.extend([
        kept_row("chat", "general", 0, true),
        kept_row("ducktape-industries/chat", "general", 3, false),
    ]);
    rows.renames_heard(chat_renamed());
    let writes = rows.folded();
    applied(&mut rows, writes);
    assert_eq!(rows.open.len(), 1);
    let kept = &rows.open[&open_key("ducktape-industries/chat", "general")];
    assert_eq!((kept.place, kept.favourite), (0, true));
}

#[test]
fn the_readers_direct_rooms_show_under_direct_messages_and_never_drop_into_the_tree() {
    use view::methods::{HostSession, Session, Submit};
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    let session = cx.host().stream::<HostSession>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(
        cx.find("head-direct").is_none(),
        "with no account seated there are no direct rooms to read"
    );
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(7),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("head-direct").is_some());
    assert!(
        cx.find("filed-chat/dm-7-9").is_some(),
        "the reader's direct room shows at once, filed nowhere"
    );
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 26.));
    cx.simulate_bounds("bounds-filed-chat/dm-7-9", (0., 100.), (200., 26.));
    let_go(&mut cx, ("filed-chat/dm-7-9", 110.), ("folder-1", 50.));
    assert!(
        cx.host().requests::<Submit<Hierarchy>>().is_empty(),
        "a direct room is never put in the shared tree"
    );
}

fn seated_in_workspace(cx: &mut TestAppContext) {
    use view::methods::{HostSession, Session};
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(7),
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn direct_messages_is_headed_for_a_seated_reader_who_has_no_direct_room() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    shared(&cx, &tree);
    let node = cx.host().stand::<Hierarchy>();
    seated_in_workspace(&mut cx);
    assert!(
        cx.find("head-direct").is_some(),
        "the head shows whether or not there is a room under it"
    );
    let waits = cx.find("held-end-Direct").is_some();
    assert!(!waits, "no room is an answer, not a wait");
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    tree.height.set(tree.height.get() + 1);
    node.moved();
    cx.run_until_parked();
    assert!(drawn_after(&cx, "Direct Messages", "dm-7-9"));
}

#[test]
fn direct_rooms_that_could_not_be_read_say_so_under_their_head() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.personal.borrow_mut().push("chat/dm-7-9".to_owned());
    let answering = tree.clone();
    cx.host()
        .handle::<Asked<Hierarchy>>(move |asked| match asked {
            hierarchy::Query::Personal { .. } => Err(view::host::Error::new("internal", "no node")),
            asked => Ok(answering.answer(asked)),
        });
    cx.host().never::<Asked<Programs>>();
    cx.host().never::<Asked<subscriptions::Subscriptions>>();
    cx.host().never::<Asked<attribution::Attribution>>();
    let _node = cx.host().stand::<Hierarchy>();
    seated_in_workspace(&mut cx);
    assert!(cx.find("head-direct").is_some());
    assert!(cx.has_text("Try again"));
    shared(&cx, &tree);
    cx.simulate_click("held-end-Direct");
    cx.run_until_parked();
    assert!(cx.find("filed-chat/dm-7-9").is_some());
    assert!(!cx.has_text("Try again"));
}

#[test]
fn a_filed_line_let_go_on_move_to_ungrouped_is_unfiled() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(
        cx.find("head-ungrouped").is_none(),
        "Move to Ungrouped shows only while a filed line is held"
    );
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    let at = |y: f32| view::Point {
        x: view::px(100.),
        y: view::px(y),
    };
    cx.simulate_mouse_down("filed-chat/notes", press(at(100.)));
    cx.run_until_parked();
    assert!(
        cx.find("head-ungrouped").is_none(),
        "a press alone may be a click"
    );
    cx.simulate_mouse_move("filed-chat/notes", moved(at(110.)));
    cx.run_until_parked();
    assert!(cx.find("head-ungrouped").is_some());
    cx.simulate_bounds("bounds-head-ungrouped", (0., 120.), (200., 40.));
    cx.simulate_mouse_move("head-ungrouped", moved(at(140.)));
    told_where_it_is_carried(&mut cx, crate::LIST);
    cx.simulate_mouse_up("head-ungrouped", release(at(140.)));
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::Unfile {
            addresses: vec!["chat/notes".to_owned()]
        }]
    );
    assert!(
        cx.find("head-ungrouped").is_none(),
        "and goes once the line is let go"
    );
    assert!(
        cx.find("filed-chat/notes").is_none(),
        "with the line, before hierarchy has answered"
    );
}

#[test]
fn every_id_desk_is_told_reads_through_the_renames_before_it_keys_a_row() {
    let mut rows = Rows::default();
    rows.renames_heard(chat_renamed());
    let now = "ducktape-industries/chat";
    for program in ["chat", now] {
        let writes = rows.opened(&opened(1, program, "general", "#general"));
        applied(&mut rows, writes);
    }
    let starred = rows.starred("chat", "general", "");
    applied(&mut rows, starred);
    assert_eq!(
        rows.open.keys().collect::<Vec<_>>(),
        [&open_key(now, "general")]
    );
    assert!(rows.is_starred("chat", "general"));
    rows.heard_unread(unread(&[("chat", "general", 5)]));
    assert!(rows.is_unread(now, "general"));
}

#[test]
fn a_rename_read_from_the_programs_role_leaves_one_row_per_item_even_when_it_lands_later() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let openings = openings(&cx);
    let programs = cx.host().stand::<Programs>();
    let renamed = Rc::new(std::cell::Cell::new(false));
    let landed = renamed.clone();
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: Vec::new(),
                views: Vec::new(),
            },
            programs::Query::Renames(10) => {
                let renames = match landed.get() {
                    true => vec![("chat".to_owned(), "ducktape-industries/chat".to_owned())],
                    false => Vec::new(),
                };
                programs::Reply::Renames(renames)
            }
            programs::Query::Program(_) => programs::Reply::Program {
                height: 10,
                entry: None,
            },
            programs::Query::Views { .. } => view::testing::no_view_alone(),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    let keys = || view.read(|sidebar| sidebar.desk.rows.open.keys().cloned().collect::<Vec<_>>());
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    assert_eq!(keys(), [open_key("chat", "general")]);
    renamed.set(true);
    programs.moved();
    cx.run_until_parked();
    let now = open_key("ducktape-industries/chat", "general");
    assert_eq!(
        keys(),
        std::slice::from_ref(&now),
        "a rename landing while Desk runs moves its row"
    );
    openings.send(opened(0, "ducktape-industries/chat", "general", "#general"));
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    assert_eq!(
        keys(),
        [now],
        "an opening under either id finds that one row"
    );
}

#[test]
fn a_notice_under_a_programs_former_id_raises_its_row_under_the_id_it_runs_under_now() {
    let mut rows = Rows::default();
    rows.renames_heard(chat_renamed());
    let raised = rows.noticed(&filer_here(), Some(7), &[notified("chat", "general")]);
    let keys: Vec<&String> = raised.open.iter().map(|(key, _)| key).collect();
    assert_eq!(keys, [&open_key("ducktape-industries/chat", "general")]);
}

#[test]
fn an_involved_place_dots_its_row_untagged_until_it_is_read_and_a_press_reads_it() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "general", "#general"));
    applied(&mut rows, writes);
    let room = conversations::Resource::new("chat", "room", "general");
    let at = conversations::Address::at(room, vec![]);
    let lit = crate::model::Lit {
        program: "chat".into(),
        item: "general".into(),
        at: at.clone(),
    };
    rows.heard_involved(vec![lit]);
    assert!(
        rows.is_unread("chat", "general"),
        "no notice, yet the place the reader sits in lights"
    );
    assert_eq!(rows.involved_held("chat", "general"), vec![at]);
    assert!(rows.involved_held("chat", "other").is_empty());
    rows.heard_involved(Vec::new());
    assert!(
        !rows.is_unread("chat", "general"),
        "read to its head, the dot goes"
    );
}

#[test]
fn the_plus_menu_names_a_new_personal_workspace_at_the_top() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    assert!(cx.has_text("New Personal Workspace"));
    cx.simulate_click("sidebar-menu/personal");
    cx.run_until_parked();
    assert_eq!(
        view.read(|sidebar| (sidebar.over.naming()).map(|writing| writing.naming.clone())),
        Some(crate::menu::Naming::NewKept),
        "a Personal Workspace is named at once, at the top"
    );
    assert!(cx.find("folder-naming").is_some());
}

#[test]
fn the_plus_menu_grows_from_its_plus_in_a_slot_narrower_than_the_menu() {
    let grows_from_the_left = |here: u32| {
        let mut cx = TestAppContext::new();
        let slot = cx.host().stream::<view::methods::WatchSlotWindows>();
        shared(&cx, &Rc::new(Tree::default()));
        cx.host().never::<Asked<Programs>>();
        cx.open::<Sidebar>();
        cx.simulate_resize(270., 800.);
        slot.send(windows(here, 1, &[]));
        cx.run_until_parked();
        cx.simulate_click("sidebar-new");
        cx.run_until_parked();
        cx.simulate_bounds("sidebar-menu-anchor", (230., 100.), (24., 24.));
        cx.run_until_parked();
        let motion = cx.interactivity("ground").motion.as_ref();
        let shut = motion.and_then(|motion| motion.enter.as_ref()?.pose.style);
        let inset = &cx.styles()[shut.expect("the ground grows")].inset;
        (inset.left.is_none(), inset.right.is_none())
    };
    assert_eq!(grows_from_the_left(1), (true, false), "past the slot");
    assert_eq!(
        grows_from_the_left(0),
        (false, true),
        "in a pane, to the left"
    );
}

#[test]
fn a_line_let_go_out_of_a_personal_workspace_leaves_only_once_its_owner_says_so() {
    use view::methods::Submit;
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "mine"));
    tree.put(Parent::Top, folder(2, "shared"));
    tree.put(Parent::Folder(1), filed("chat/notes", Parent::Folder(1)));
    tree.kept.borrow_mut().insert(1);
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(
        cx.find("folder-1-kept").is_some(),
        "a Personal Workspace wears its lock"
    );
    assert!(cx.find("folder-2-kept").is_none());
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 120.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 100.), ("folder-2", 140.));
    assert!(
        cx.host().requests::<Submit<Hierarchy>>().is_empty(),
        "nothing leaves a Personal Workspace on a drop alone"
    );
    assert!(cx.find("sidebar-menu/leave").is_some());
    cx.simulate_click("sidebar-menu/leave");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::File {
            filings: vec![hierarchy::Filing {
                address: "chat/notes".to_owned(),
                parent: Parent::Folder(2),
                spot: hierarchy::Spot::Last,
            }]
        }]
    );
}

fn offered_acts(cx: &TestAppContext) -> Vec<(u64, String, String)> {
    let mut held: Vec<view::methods::ActOffer> = Vec::new();
    for offered in cx.host().requests::<view::methods::OfferActs>() {
        if offered.whole {
            held.clear();
        }
        held.retain(|offer| !offered.gone.contains(&offer.key));
        for offer in offered.put {
            match held.iter_mut().find(|kept| kept.key == offer.key) {
                Some(kept) => *kept = offer,
                None => held.push(offer),
            }
        }
    }
    (held.into_iter())
        .map(|offer| (offer.key, offer.target, offer.name))
        .collect()
}

fn acts_named(cx: &TestAppContext) -> Vec<(String, String)> {
    let mut named: Vec<(String, String)> = (offered_acts(cx).into_iter())
        .map(|(_, target, name)| (target, name))
        .collect();
    named.sort();
    named
}

fn act_key(cx: &TestAppContext, target: &str, name: &str) -> u64 {
    (offered_acts(cx).into_iter())
        .find(|(_, on, does)| (on.as_str(), does.as_str()) == (target, name))
        .map(|(key, ..)| key)
        .unwrap()
}

fn named(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    (pairs.iter())
        .map(|(target, name)| ((*target).to_owned(), (*name).to_owned()))
        .collect()
}

struct Acting {
    cx: TestAppContext,
    view: view::Entity<Sidebar>,
    session: view::testing::StreamSender<view::methods::HostSession>,
    runs: view::testing::StreamSender<view::methods::WatchActRuns>,
}

fn desk_of_two() -> Acting {
    use view::methods::{HostSession, Session, WatchActRuns};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let runs = cx.host().stream::<WatchActRuns>();
    let openings = openings(&cx);
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    Acting {
        cx,
        view,
        session,
        runs,
    }
}

fn answered(cx: &TestAppContext) -> Vec<view::methods::ActRan> {
    cx.host().requests::<view::methods::AnswerActRun>()
}

#[test]
fn each_desk_row_offers_its_star_or_unstar_and_its_removal() {
    let Acting { mut cx, .. } = desk_of_two();
    assert_eq!(
        acts_named(&cx),
        named(&[
            ("Plans", "Remove"),
            ("Plans", "Star"),
            ("Roster", "Remove"),
            ("Roster", "Star"),
        ])
    );
    let plans = open_key("programs", "b");
    cx.simulate_click(&format!("star-{plans}"));
    cx.run_until_parked();
    assert_eq!(
        acts_named(&cx),
        named(&[
            ("Plans", "Remove"),
            ("Plans", "Unstar"),
            ("Roster", "Remove"),
            ("Roster", "Star"),
        ]),
        "a star pressed on the row turns its act to Unstar"
    );
}

#[test]
fn a_run_acts_on_the_row_its_act_names_and_answers_once_it_is_done() {
    use view::methods::{ActOutcome, ActRan, ActRun};
    let Acting {
        mut cx, view, runs, ..
    } = desk_of_two();
    let star = act_key(&cx, "Plans", "Star");
    runs.send(ActRun {
        run: 1,
        key: star,
        values: Vec::new(),
    });
    cx.run_until_parked();
    assert!(view.read(|sidebar| sidebar.desk.rows.is_starred("programs", "b")));
    assert_eq!(
        answered(&cx),
        [ActRan {
            run: 1,
            outcome: ActOutcome::Done("Starred Plans".into()),
        }]
    );
    runs.send(ActRun {
        run: 2,
        key: star,
        values: Vec::new(),
    });
    let remove = act_key(&cx, "Roster", "Remove");
    runs.send(ActRun {
        run: 3,
        key: remove,
        values: Vec::new(),
    });
    cx.run_until_parked();
    let roster = open_key("programs", "a");
    assert!(view.read(move |sidebar| !sidebar.desk.rows.open.contains_key(&roster)));
    let outcomes: Vec<(u64, ActOutcome)> = (answered(&cx).into_iter())
        .map(|ran| (ran.run, ran.outcome))
        .collect();
    assert!(
        matches!(outcomes[1], (2, ActOutcome::Refused(_))),
        "a star already turned to Unstar is no longer offered: {outcomes:?}"
    );
    assert_eq!(
        outcomes[2],
        (3, ActOutcome::Done("Removed Roster from Desk".into()))
    );
    assert_eq!(
        acts_named(&cx),
        named(&[("Plans", "Remove"), ("Plans", "Unstar")])
    );
    runs.send(ActRun {
        run: 4,
        key: act_key(&cx, "Plans", "Remove"),
        values: vec!["now".into()],
    });
    cx.run_until_parked();
    let last = answered(&cx).pop().map(|ran| (ran.run, ran.outcome));
    assert!(
        matches!(last, Some((4, ActOutcome::Refused(_)))),
        "an act that asks for nothing takes no value: {last:?}"
    );
    assert!(view.read(|sidebar| !sidebar.desk.rows.open.is_empty()));
}

#[test]
fn another_account_seated_withdraws_every_act_until_its_desk_is_read() {
    use view::methods::{OfferActs, Session};
    let Acting {
        mut cx, session, ..
    } = desk_of_two();
    let before = cx.host().requests::<OfferActs>().len();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        signer: "aa01".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    let after = cx.host().requests::<OfferActs>();
    let first = &after[before];
    assert!(first.whole, "the new account's offer starts whole");
    assert!(first.put.is_empty(), "and empty, until its Desk is read");
}

#[test]
fn a_run_while_this_devices_store_is_unread_writes_nothing_closes_nothing_and_is_refused() {
    use view::methods::{ActOutcome, ActRun, CloseSlotItem};
    let Acting {
        mut cx, view, runs, ..
    } = desk_of_two();
    let remove = act_key(&cx, "Roster", "Remove");
    cx.update(&view, |sidebar, _, _| sidebar.desk.loaded = false);
    runs.send(ActRun {
        run: 1,
        key: remove,
        values: Vec::new(),
    });
    cx.run_until_parked();
    let roster = open_key("programs", "a");
    assert!(view.read(move |sidebar| sidebar.desk.rows.open.contains_key(&roster)));
    assert!(cx.host().requests::<CloseSlotItem>().is_empty());
    let last = answered(&cx).pop().map(|ran| (ran.run, ran.outcome));
    assert!(
        matches!(last, Some((1, ActOutcome::Refused(_)))),
        "a write Desk did not take is refused, never done: {last:?}"
    );
}

#[test]
fn a_host_that_takes_no_acts_is_offered_none() {
    use view::methods::{HostMethods, HostSession, Hosted, OfferActs, Session};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: 88,
            kinds: Vec::new(),
        })
    });
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.host().requests::<OfferActs>().is_empty());
}

#[test]
fn an_app_that_lists_no_choices_is_asked_for_none_and_is_not_called_older() {
    use view::methods::{self, HostMethods, Hosted, WatchSlotChoices, refusal};
    let mut cx = TestAppContext::new();
    let listed = (methods::ALL.iter()).filter(|kind| !kind.starts_with("slot.choices"));
    let kinds: Vec<String> = listed.map(|kind| (*kind).to_owned()).collect();
    cx.host().handle::<HostMethods>(move |()| {
        Ok(Hosted {
            level: 97,
            kinds: kinds.clone(),
        })
    });
    cx.host()
        .refuse::<WatchSlotChoices>(refusal::UNKNOWN_REQUEST, "unknown request `slot.choices`");
    cx.host().never::<Asked<Programs>>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.host().requests::<WatchSlotChoices>().is_empty());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

#[test]
fn in_a_pane_of_its_own_the_sidebar_does_not_call_the_app_older() {
    use view::methods::{self, HostMethods, Hosted, WatchSlotWindows};
    let mut cx = TestAppContext::new();
    let of_a_pane = (methods::ALL.iter()).filter(|kind| !kind.starts_with("slot."));
    let hosted = Hosted {
        level: view::wire::WIRE_LEVEL - 1,
        kinds: of_a_pane.map(|kind| (*kind).to_owned()).collect(),
    };
    cx.host().refuse_unlisted(&hosted);
    cx.host()
        .handle::<HostMethods>(move |()| Ok(hosted.clone()));
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<WatchSlotWindows>().len(), 1);
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
}

type Quickchat = Rc<std::cell::RefCell<Vec<conversations::MsgRow>>>;

const TIDIER: u64 = 17;

fn posted(
    seq: u64,
    author: u64,
    text: &str,
    blocks: Vec<conversations::Block>,
) -> conversations::MsgRow {
    conversations::MsgRow {
        seq,
        text: text.into(),
        blocks,
        ..conversations::MsgRow::by(conversations::Principal::Account(author))
    }
}

fn tidy_host(cx: &TestAppContext, quickchat: &Quickchat) {
    use view::methods::{HostRandom, Submit};
    shared(cx, &Rc::new(Tree::default()));
    network_running(cx, &[quickchat::PROGRAM]);
    cx.host().never::<Asked<attribution::Attribution>>();
    cx.host()
        .handle::<Asked<harness::Harness>>(|query| match query {
            harness::Query::Askable { .. } => Ok(harness::Reply::Askable(harness::PageResponse {
                height: 1,
                items: vec![harness::AskableAgent {
                    agent: TIDIER,
                    name: "chief".into(),
                }],
                next: None,
            })),
            other => panic!("Tidy asked harness {other:?}"),
        });
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        let chief = identity::Profile {
            number: TIDIER,
            name: "chief".into(),
            kind: identity::Kind::User,
        };
        let answer = identity::mock::found(&[chief.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("Tidy asked identity {query:?}")))
    });
    cx.host()
        .handle::<Asked<attribution::Attribution>>(|query| match query {
            attribution::Query::Head => Ok(attribution::Reply::Head(0)),
            attribution::Query::ToldSince { after, .. } => Ok(told_since(&[], after, taken_back)),
            attribution::Query::Received { .. } => Ok(attribution::Reply::Received(None)),
            attribution::Query::Asks { .. } => Ok(attribution::Reply::Asks(Vec::new())),
            other => panic!("Tidy asked attribution {other:?}"),
        });
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(abi::encode(&7u64))));
    let read = quickchat.clone();
    cx.host()
        .handle::<Asked<conversations::Conversations>>(move |query| {
            Ok(match query {
                conversations::Query::MessagesAround { seq, .. } => conversations::Reply::Messages(
                    (read.borrow().iter())
                        .filter(|row| row.seq >= seq)
                        .cloned()
                        .collect(),
                ),
                conversations::Query::MessageById { message_id } => conversations::Reply::Message(
                    (read.borrow().iter())
                        .find(|row| row.message_id == message_id)
                        .cloned(),
                ),
                conversations::Query::PlaceOf { .. } => conversations::Reply::Place(None),
                conversations::Query::Label { resource }
                    if resource.program == quickchat::PROGRAM =>
                {
                    conversations::Reply::Label(Some(conversations::Label {
                        title: "Tidy my Desk.".into(),
                        path: vec![resource.id],
                    }))
                }
                conversations::Query::Label { .. } => conversations::Reply::Label(None),
                conversations::Query::Following { .. } => follows(&[]),
                other => panic!("Tidy asked conversations {other:?}"),
            })
        });
}

fn seated(cx: &mut TestAppContext) -> Openings {
    seated_where(cx, Vec::new())
}

fn seated_where(cx: &mut TestAppContext, runs_as: Vec<(String, String)>) -> Openings {
    use view::methods::{HostSession, Session, WatchSlotWindows};
    let session = cx.host().stream::<HostSession>();
    let slot_windows = cx.host().stream::<WatchSlotWindows>();
    let openings = openings(cx);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        connected: true,
        runs_as,
        ..Session::default()
    });
    slot_windows.send(filer_here());
    cx.run_until_parked();
    openings
}

fn tidy_with_chief(cx: &mut TestAppContext) {
    let chief = format!("desk-tidier-{TIDIER}");
    for press in ["desk-tidy", "desk-tidy-go", &chief] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
}

fn is_tidied(cx: &TestAppContext, removed: usize) -> bool {
    cx.has_text("Tidied by chief") & cx.has_text(&format!("· {removed} removed"))
}

fn on_desk(cx: &TestAppContext, item: &str) -> bool {
    cx.find(&format!("row-{}", open_key("programs", item)))
        .is_some()
}

#[test]
fn an_agent_answering_without_a_tidy_ends_the_ask_with_its_words_and_desk_as_it_was() {
    let quickchat: Quickchat = Rc::default();
    quickchat
        .borrow_mut()
        .push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &quickchat);
    let talk = cx.host().stand::<conversations::Conversations>();
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    tidy_with_chief(&mut cx);
    assert!(cx.has_text("Stop"), "{:?}", cx.texts());
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());

    quickchat.borrow_mut().push(posted(
        2,
        TIDIER,
        "Which of these are finished? I can't tell from the links.",
        Vec::new(),
    ));
    talk.moved();
    cx.run_until_parked();
    assert!(
        !cx.has_text("Stop"),
        "the agent's first message ends the ask: {:?}",
        cx.texts()
    );
    assert!(
        cx.has_text("chief did not tidy: Which of these are finished?"),
        "{:?}",
        cx.texts()
    );
    assert!(
        on_desk(&cx, "a") & on_desk(&cx, "b"),
        "Desk stays as it was"
    );
}

#[test]
fn a_device_that_did_not_ask_reads_the_answer_applies_it_and_ends_the_record() {
    use files_sealed::settings::Values;
    let quickchat: Quickchat = Rc::default();
    quickchat
        .borrow_mut()
        .push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut asker = TestAppContext::new();
    tidy_host(&asker, &quickchat);
    let openings = seated(&mut asker);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    asker.run_until_parked();
    tidy_with_chief(&mut asker);
    assert!(asker.has_text("Stop"), "{:?}", asker.texts());
    let record = (asker.host())
        .kept::<Values>("files-settings/values")
        .expect("the shared record is kept");

    let block = conversations::Block::Code {
        lang: Some("desk-tidy".into()),
        text: r#"{"order": [], "remove": [1]}"#.into(),
    };
    quickchat
        .borrow_mut()
        .push(posted(2, TIDIER, "Roster is finished.", vec![block]));
    let mut other = TestAppContext::new();
    tidy_host(&other, &quickchat);
    other.host().keep("files-settings/values", &record);
    let _ = seated(&mut other);
    assert!(
        !other.has_text("Stop"),
        "a device that never pressed Tidy ends the record: {:?}",
        other.texts()
    );
    assert!(!on_desk(&other, "a"), "the answer took row 1 off");
    assert!(on_desk(&other, "b"), "and kept row 2");
    assert!(is_tidied(&other, 1), "{:?}", other.texts());

    let ended = (other.host())
        .kept::<Values>("files-settings/values")
        .expect("the ended record is kept");
    let mut pressing = TestAppContext::new();
    tidy_host(&pressing, &quickchat);
    pressing.host().share_store(&asker.host());
    pressing.host().keep("files-settings/values", &ended);
    let _ = seated(&mut pressing);
    assert!(
        is_tidied(&pressing, 1),
        "the device that pressed Tidy shows the end another device read: {:?}",
        pressing.texts()
    );
    now_running(&mut pressing, &[]);
    assert!(
        is_tidied(&pressing, 1) & pressing.find("desk-tidy").is_some(),
        "Undo is Desk's own and needs no quickchat: {:?}",
        pressing.texts()
    );
    pressing.simulate_click("desk-tidy-undo");
    pressing.run_until_parked();
    assert!(
        pressing.find("desk-tidy").is_none(),
        "nothing to undo or ask"
    );
    assert!(on_desk(&pressing, "a"), "its Undo puts row 1 back");
    assert!(
        !is_tidied(&pressing, 1),
        "and ends the line on every device: {:?}",
        pressing.texts()
    );
}

#[test]
fn desk_offers_tidy_only_while_quickchat_runs() {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &Quickchat::default());
    network_running(&cx, &[]);
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    assert!(cx.find("desk-clear").is_some(), "{:?}", cx.texts());
    assert!(cx.find("desk-tidy").is_none(), "{:?}", cx.texts());
    now_running(&mut cx, &[quickchat::PROGRAM]);
    assert!(cx.find("desk-tidy").is_some(), "{:?}", cx.texts());
    now_running(&mut cx, &[]);
    assert!(cx.find("desk-tidy").is_none(), "{:?}", cx.texts());
}

#[test]
fn desk_asks_nothing_of_tasks_or_approvals_where_both_run() {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &Quickchat::default());
    let both = &["ducktape-industries/task", "ducktape-industries/approvals"];
    network_running(&cx, both);
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    for query in cx.host().requests::<Asked<Programs>>() {
        if let programs::Query::Program(program) = query {
            assert_eq!(program, quickchat::PROGRAM, "whose code Desk asks for");
        }
    }
}

#[test]
fn a_refused_ask_says_why_only_where_tidy_was_pressed_until_the_next_ask() {
    use files_sealed::settings::Values;
    use view::methods::{Submit, Submitted};
    let quickchat = Quickchat::default();
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &quickchat);
    cx.host().handle::<Submit<quickchat::Quickchat>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 1,
            refusal: view::host::Error::new(error::code::UNKNOWN_PROGRAM, quickchat::PROGRAM),
        })
    });
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    tidy_with_chief(&mut cx);
    let said =
        "chief was not asked: This network runs no program called ducktape-industries/quickchat.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    assert!(!cx.has_text("Stop"));

    let record = (cx.host())
        .kept::<Values>("files-settings/values")
        .expect("the shared record is kept");
    let mut other = TestAppContext::new();
    tidy_host(&other, &quickchat);
    other.host().keep("files-settings/values", &record);
    let _ = seated(&mut other);
    assert!(on_desk(&other, "a"));
    assert!(
        other.find("desk-tidy-status").is_none(),
        "a refusal answers one press on one device: {:?}",
        other.texts()
    );

    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(abi::encode(&7u64))));
    cx.simulate_click("desk-tidy");
    cx.run_until_parked();
    cx.simulate_click("desk-tidy-go");
    cx.run_until_parked();
    assert!(cx.has_text("chief is tidying"));
    cx.simulate_click("desk-tidy");
    cx.run_until_parked();
    assert!(
        !cx.has_text(said),
        "the next ask let it go: {:?}",
        cx.texts()
    );
}

#[test]
fn pressing_tidy_opens_nothing_and_its_quickchat_raises_no_desk_row_while_tidy_holds_it() {
    use attribution::{Attribution, Kind, Strength};
    use std::cell::RefCell;
    let quickchat: Quickchat = Rc::default();
    quickchat
        .borrow_mut()
        .push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = TestAppContext::new();
    tidy_host(&cx, &quickchat);
    let record: Rc<RefCell<Vec<attribution::Notice>>> = Rc::default();
    let answering = record.clone();
    cx.host().handle::<Asked<Attribution>>(move |query| {
        Ok(match query {
            attribution::Query::Head => attribution::Reply::Head(1),
            attribution::Query::ToldSince {
                recipient: READER,
                after,
                ..
            } => told_since(&answering.borrow(), after, |notice| in_words(notice, true)),
            attribution::Query::Received { account: READER } => attribution::Reply::Received(None),
            attribution::Query::Asks { .. } => attribution::Reply::Asks(Vec::new()),
            other => panic!("Desk asked attribution {other:?}"),
        })
    });
    let notices = cx.host().stand::<Attribution>();
    let _workspace = cx.host().stand::<Hierarchy>();
    let talk = cx.host().stand::<conversations::Conversations>();
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    assert_eq!(
        cx.host().kept::<u64>("noticed"),
        Some(1),
        "Desk follows the notices from attribution's head"
    );
    let asked_in = format!("row-{}", open_key(quickchat::PROGRAM, "7"));

    tidy_with_chief(&mut cx);
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());
    assert!(
        cx.host().visited(LinkPlace::Here).is_empty(),
        "pressing Tidy leaves the person where they are"
    );

    let block = conversations::Block::Code {
        lang: Some("desk-tidy".into()),
        text: r#"{"remove": [1]}"#.into(),
    };
    quickchat
        .borrow_mut()
        .push(posted(2, TIDIER, "Roster is finished.", vec![block]));
    record.borrow_mut().push(told_in_quickchat(2));
    talk.moved();
    notices.moved();
    cx.run_until_parked();
    assert!(is_tidied(&cx, 1), "{:?}", cx.texts());
    assert!(
        cx.find(&asked_in).is_none(),
        "the agent's answer in Tidy's quickchat raises no Desk row"
    );
    assert_eq!(cx.host().kept::<u64>("noticed"), Some(2));
    assert!(
        cx.host().visited(LinkPlace::Here).is_empty(),
        "nor does the tidy's end open anything"
    );

    cx.simulate_click("desk-tidy-undo");
    cx.run_until_parked();
    record.borrow_mut().push(told_in_quickchat(3));
    notices.moved();
    cx.run_until_parked();
    assert!(
        cx.find(&asked_in).is_some(),
        "once Tidy holds it no more, a message there raises its row as any does"
    );

    fn told_in_quickchat(seq: u64) -> attribution::Notice {
        attribution::Notice {
            change: attribution::Change {
                seq,
                source: attribution::Source {
                    program: quickchat::PROGRAM.into(),
                    object: attribution::Object::new("quickchat", "7").unwrap(),
                },
                revision: 0,
                recipient: READER,
                reason: attribution::Reason::Defined("direct".into()),
                kind: Kind::Added,
                detail: Vec::new(),
                actor: attribution::Actor::Account(TIDIER),
                cause: attribution::Cause::Direct,
                height: seq,
            },
            strength: Strength::Alert,
        }
    }
}

#[test]
fn a_place_the_reader_takes_part_in_lights_as_its_answer_moves_and_one_read_asks_its_page_again() {
    use conversations::{Address, Conversations, Resource};
    use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let unread: Rc<std::cell::RefCell<BTreeSet<String>>> = Rc::default();
    let holding = unread.clone();
    cx.host().handle::<Asked<Conversations>>(move |query| {
        Ok(match query {
            conversations::Query::Unread { places } => conversations::Reply::Unread(
                (places.iter())
                    .map(|(at, _)| holding.borrow().contains(&at.resource.id))
                    .collect(),
            ),
            conversations::Query::Label { resource } => {
                conversations::Reply::Label(Some(conversations::Label {
                    title: resource.id.clone(),
                    path: vec![resource.id],
                }))
            }
            other => panic!("the sidebar asked conversations {other:?}"),
        })
    });
    let talk = cx.host().stand::<Conversations>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let places = cx.host().stream::<WatchReadPlaces>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    cx.run_until_parked();
    let read = |at: usize, through: u64| {
        let room = Address {
            resource: Resource {
                program: "chat".into(),
                kind: "room".into(),
                id: format!("room-{at}"),
            },
            anchor: Vec::new(),
        };
        ReadPlace {
            conversation: conversations::link::path(&room, None).join("/"),
            read_to: through,
            since: 1,
            ..ReadPlace::default()
        }
    };
    places.send(ReadPlaces {
        places: (0..25).map(|at| read(at, 1)).collect(),
    });
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| -> Vec<usize> {
        (cx.host().requests::<Asked<Conversations>>().into_iter())
            .filter_map(|asked| match asked {
                conversations::Query::Unread { places } => Some(places.len()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(asked(&cx), [20, 5]);
    let lit = |room: &str| view.read(|sidebar| sidebar.desk.rows.is_unread("chat", room));
    assert!(!lit("room-3"));

    unread.borrow_mut().insert("room-3".into());
    talk.moved();
    cx.run_until_parked();
    assert!(lit("room-3"));
    assert_eq!(asked(&cx).len(), 2, "the answer that moved came by itself");

    unread.borrow_mut().clear();
    places.send(ReadPlaces {
        places: vec![read(3, 9)],
    });
    cx.run_until_parked();
    assert!(!lit("room-3"));
    assert_eq!(
        asked(&cx),
        [20, 5, 20],
        "a place read asks its own page again and no other"
    );
}

fn scrolled_to(cx: &mut TestAppContext, mark: &str) {
    cx.simulate_bounds(&format!("{mark}-near"), (0., 0.), (200., 600.));
    cx.run_until_parked();
}

fn rooms_drawn(cx: &TestAppContext, of: u32) -> u32 {
    let drawn = |at: &u32| cx.find(&format!("filed-chat/room-{at}")).is_some();
    (0..of).filter(drawn).count() as u32
}

/// A folder of three pages of rooms, folded, with a line after it at the top.
struct LongFolder {
    cx: TestAppContext,
    tree: Rc<Tree>,
    fits: u32,
}

fn long_folder(stands: bool) -> LongFolder {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    shared(&cx, &tree);
    if stands {
        let _ = cx.host().stand::<Hierarchy>();
    }
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    let fits = cx.update(&view, |_, _, cx| crate::fits(cx));
    for at in 0..3 * fits {
        let room = filed(&format!("chat/room-{at}"), Parent::Folder(1));
        tree.put(Parent::Folder(1), room);
    }
    LongFolder { cx, tree, fits }
}

fn asks_of_the_folder(cx: &TestAppContext) -> Vec<Option<u64>> {
    (cx.host().requests::<Asked<Hierarchy>>().into_iter())
        .filter_map(|asked| match asked {
            hierarchy::Query::Level {
                parent: Parent::Folder(1),
                page,
            } => Some(page.limit),
            _ => None,
        })
        .collect()
}

#[test]
fn a_folder_in_the_middle_of_workspace_reads_its_next_page_as_it_is_scrolled_to_until_it_ends() {
    let LongFolder { mut cx, fits, .. } = long_folder(true);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    let of = 3 * fits;
    assert_eq!(rooms_drawn(&cx, of), fits);
    let mark = |asked: u32| format!("more-held-Folder(1)-{asked}");
    assert!(
        drawn_after(&cx, "Reading", "notes"),
        "the folder goes on above the line after it"
    );
    assert!(!cx.has_text("Show more"), "nothing is there to press");
    let page = view::Rems(view::design::POINTER.row_tall.0 * fits as f32);
    assert_eq!(
        cx.style(&format!("{}-near", mark(fits))).size.height,
        Some(page.into()),
        "a page is asked for while the lines after the folder are still a page away"
    );

    scrolled_to(&mut cx, &mark(fits));
    assert_eq!(rooms_drawn(&cx, of), 2 * fits);
    assert!(cx.find(&mark(fits)).is_none());

    scrolled_to(&mut cx, &mark(2 * fits));
    assert_eq!(rooms_drawn(&cx, of), of);
    assert!(
        cx.find(&mark(of)).is_none(),
        "the folder ends where hierarchy says nothing follows"
    );
    assert!(drawn_after(&cx, &format!("room-{}", of - 1), "notes"));

    cx.simulate_click("folder-1");
    cx.run_until_parked();
    assert_eq!(rooms_drawn(&cx, of), 0);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    assert_eq!(
        rooms_drawn(&cx, of),
        fits,
        "a folder folded let go of the pages it had read"
    );
}

#[test]
fn a_page_on_its_way_is_asked_once_and_its_mark_comes_back_with_it() {
    let LongFolder {
        mut cx, tree, fits, ..
    } = long_folder(false);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    let before = asks_of_the_folder(&cx).len();
    cx.host().never::<Asked<Hierarchy>>();
    let mark = format!("more-held-Folder(1)-{fits}");
    scrolled_to(&mut cx, &mark);
    assert_eq!(
        asks_of_the_folder(&cx)[before..],
        [Some(u64::from(2 * fits))]
    );
    assert_eq!(rooms_drawn(&cx, 3 * fits), fits, "the rows read stay");
    assert!(
        cx.find(&mark).is_none(),
        "while a page is on its way there is no mark to scroll to"
    );
    assert!(cx.find("held-end-Folder(1)").is_some());

    shared(&cx, &tree);
    cx.host().answer_held::<Asked<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(rooms_drawn(&cx, 3 * fits), 2 * fits);
    assert_eq!(asks_of_the_folder(&cx).len(), before + 1);
    let next = format!("more-held-Folder(1)-{}", 2 * fits);
    assert!(cx.find(&next).is_some());
}

#[test]
fn a_page_that_fails_keeps_the_rows_read_and_is_asked_again_only_by_a_press() {
    let LongFolder {
        mut cx, tree, fits, ..
    } = long_folder(false);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    let before = asks_of_the_folder(&cx).len();
    cx.host().refuse::<Asked<Hierarchy>>("internal", "no node");
    scrolled_to(&mut cx, &format!("more-held-Folder(1)-{fits}"));
    let asked = asks_of_the_folder(&cx).len();
    assert_eq!(asked, before + 2, "once more as the blocks are followed");
    assert_eq!(
        rooms_drawn(&cx, 3 * fits),
        fits,
        "a page refused takes no row away"
    );
    assert!(cx.has_text("Try again"));
    let again = format!("more-held-Folder(1)-{}", 2 * fits);
    for mark in [format!("more-held-Folder(1)-{fits}"), again.clone()] {
        assert!(cx.find(&mark).is_none(), "nothing asks by itself: {mark}");
    }

    shared(&cx, &tree);
    cx.simulate_click("held-end-Folder(1)");
    cx.run_until_parked();
    assert_eq!(rooms_drawn(&cx, 3 * fits), 2 * fits);
    assert!(!cx.has_text("Try again"));
    assert!(cx.find(&again).is_some(), "and it goes on from there");
}

#[test]
fn a_standing_level_that_refuses_its_next_page_keeps_the_rows_read() {
    let LongFolder {
        mut cx, tree, fits, ..
    } = long_folder(true);
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    cx.host().refuse::<Asked<Hierarchy>>("internal", "no node");
    scrolled_to(&mut cx, &format!("more-held-Folder(1)-{fits}"));
    assert_eq!(rooms_drawn(&cx, 3 * fits), fits);
    assert!(cx.has_text("Try again"));
    shared(&cx, &tree);
    cx.simulate_click("held-end-Folder(1)");
    cx.run_until_parked();
    assert_eq!(rooms_drawn(&cx, 3 * fits), 2 * fits);
}

#[test]
fn desk_draws_its_next_rows_as_it_is_scrolled_to_until_it_ends() {
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<view::methods::HostSession>();
    let openings = openings(&cx);
    shared(&cx, &Rc::new(Tree::default()));
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(view::methods::Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..view::methods::Session::default()
    });
    cx.run_until_parked();
    let fits = cx.update(&view, |_, _, cx| crate::fits(cx));
    let of = 2 * fits + 1;
    for at in 0..of {
        openings.send(opened(0, "programs", &format!("item-{at}"), "Roster"));
    }
    cx.run_until_parked();
    let drawn = |cx: &TestAppContext| {
        let row = |at: &u32| format!("row-{}", open_key("programs", &format!("item-{at}")));
        (0..of).filter(|at| cx.find(&row(at)).is_some()).count() as u32
    };
    assert_eq!(drawn(&cx), fits);
    assert!(!cx.has_text("Show more"), "nothing is there to press");
    scrolled_to(&mut cx, &format!("more-desk-{fits}"));
    assert_eq!(drawn(&cx), 2 * fits);
    for at in fits..2 * fits {
        let row = format!("row-{}", open_key("programs", &format!("item-{at}")));
        assert!(
            !comes_in(&cx, &row),
            "it was there before it was scrolled to"
        );
    }
    scrolled_to(&mut cx, &format!("more-desk-{}", 2 * fits));
    assert_eq!(drawn(&cx), of);
    assert!(
        cx.find(&format!("more-desk-{}", 3 * fits)).is_none(),
        "Desk ends with its last row"
    );
}

#[test]
fn a_programs_list_follows_its_next_page_as_it_is_scrolled_to_and_a_failed_one_by_a_press() {
    use view::methods::{FolderListing, SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    shared(&cx, &Rc::new(Tree::default()));
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    phone::in_resources(&mut cx);
    phone::tap(&mut cx, "app-chat");
    levels.send(chat_top());
    cx.run_until_parked();
    let fits = cx.update(&view, |_, _, cx| crate::fits(cx));
    let limits = |cx: &TestAppContext| -> Vec<u32> {
        (cx.host().requests::<SlotFolderList>().into_iter())
            .map(|ask| ask.limit)
            .collect()
    };
    let before = limits(&cx).len();

    scrolled_to(&mut cx, &format!("more-list-chat-{fits}"));
    assert_eq!(limits(&cx)[before..], [2 * fits]);
    assert!(
        cx.find(&format!("more-list-chat-{fits}")).is_none(),
        "while a page is on its way there is no mark to scroll to"
    );
    assert!(cx.find("entry-chat/general").is_some(), "the rows stay");

    levels.send(FolderListing::Failed("no node".into()));
    cx.run_until_parked();
    assert!(cx.find("entry-chat/general").is_some());
    assert!(cx.has_text("Try again"));
    assert_eq!(limits(&cx).len(), before + 1, "nothing asks by itself");

    phone::tap(&mut cx, "fold-end-chat");
    assert_eq!(limits(&cx)[before..], [2 * fits, 2 * fits]);
    levels.send(chat_top());
    cx.run_until_parked();
    assert!(!cx.has_text("Try again"));
    assert!(cx.find(&format!("more-list-chat-{}", 2 * fits)).is_some());
}

fn a_finger_in_chat() -> (
    TestAppContext,
    view::testing::StreamSender<view::methods::SlotFolderList>,
) {
    use view::methods::{
        HostSession, Session, SlotFolderList, WatchSlotFolderListed, WatchSlotListed,
    };
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    phone::in_resources(&mut cx);
    phone::tap(&mut cx, "app-chat");
    (cx, levels)
}

#[test]
fn an_app_with_nothing_in_its_list_says_so() {
    use view::methods::{FolderListing, FolderPage};
    let (mut cx, levels) = a_finger_in_chat();
    assert!(
        cx.find("nothing-chat").is_none(),
        "a list still being read is not an empty one"
    );

    levels.send(FolderListing::Page(FolderPage {
        rows: Vec::new(),
        more: false,
    }));
    cx.run_until_parked();
    assert!(cx.find("nothing-chat").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Nothing here"), "{:?}", cx.texts());

    levels.send(chat_top());
    cx.run_until_parked();
    assert!(cx.find("entry-chat/general").is_some());
    assert!(cx.find("nothing-chat").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_list_the_app_refuses_says_why_and_is_asked_for_again_by_a_press() {
    let (mut cx, levels) = a_finger_in_chat();
    let before = levels_asked(&cx).len();
    let why = "This node holds no copy of the program that lists these.";
    levels.end_refused("unavailable", why);
    cx.run_until_parked();
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(!cx.cut().contains(&why.to_owned()), "{:?}", cx.cut());

    phone::tap(&mut cx, "fold-end-chat");
    assert_eq!(levels_asked(&cx).len(), before + 1);
    assert!(!cx.has_text(why), "the press is answered at once");
    levels.send(chat_top());
    cx.run_until_parked();
    assert!(cx.find("entry-chat/general").is_some());
}

#[test]
fn a_program_that_keeps_no_list_says_so_and_offers_no_press() {
    let (mut cx, levels) = a_finger_in_chat();
    levels.send(view::methods::FolderListing::Unlisted);
    cx.run_until_parked();
    let line = cx.interactivity("fold-end-chat");
    assert!(line.on_click.is_none() && line.hover.is_none());
    assert!(!cx.has_text("Try again"));
}

#[test]
fn a_desk_that_started_again_says_so_until_the_person_puts_it_away() {
    use view::methods::StoreChanges;
    const NOTE: &str = "files-settings/started-again";
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let store_changes = cx.host().stream::<StoreChanges>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(cx.find("desk-started-again").is_none());

    cx.host().keep(NOTE, &true);
    store_changes.send(NOTE.to_string());
    cx.run_until_parked();
    assert!(cx.has_text("Your Desk started again"), "{:?}", cx.texts());

    cx.open::<Sidebar>();
    cx.run_until_parked();
    assert!(
        cx.find("desk-started-again").is_some(),
        "a sidebar opened later still says it"
    );
    cx.simulate_click("desk-started-again-heard");
    cx.run_until_parked();
    assert!(cx.find("desk-started-again").is_none());
    assert_eq!(cx.host().kept::<bool>(NOTE), None);
}
