//! Desk's names in the scrolling column, beside a program icon and both buttons.
use view::methods::WatchSlotUnread;
use view::testing::laid::{Laid, Said, laid_within};

use super::*;

const COLUMN: f32 = 220.;
const ROOM: &str = "#engineering-daily";
const LONG: &str = "Everything we decided about the winter release and why";

fn desk(folder_name: &str, title: &str) -> TestAppContext {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, folder_name));
    tree.put(Parent::Folder(1), filed("chat/notes"));
    let mut cx = TestAppContext::new();
    cx.simulate_resize(COLUMN, 800.);
    workspace_host(&cx, &tree);
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[("chat", "icons/messages-square.svg")]));
    openings.send(opened(0, "chat", "notes", title));
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    cx
}

fn column(cx: &mut TestAppContext, width: f32) -> Laid {
    cx.simulate_resize(width, 800.);
    cx.run_until_parked();
    // The layout engine in tests measures in design pixels, including its fixed-width letters.
    let scale = f32::from(cx.rem_size()) / view::design::ROOT as f32;
    let pane = (width / scale, 800. / scale);
    laid_within(cx.node("sidebar"), cx.styles(), pane)
}

fn name(desk: &Laid, words: &str) -> Said {
    desk.said().into_iter().find(|s| s.says == words).unwrap()
}

fn whole(said: &Said) -> bool {
    said.within.width() >= said.whole
}

fn together(folder: &Said, title: &Said) {
    assert_eq!(
        folder.within.top + folder.within.bottom,
        title.within.top + title.within.bottom
    );
    assert!(folder.within.right < title.within.left);
}

#[test]
fn dragging_the_column_switches_folders_together_and_keeps_their_spoken_names() {
    let mut cx = desk(LONG, ROOM);
    let key = open_key("chat", "notes");
    let id = format!("row-{key}");
    for width in [
        COLUMN, 267., 268., 289., 290., 292., 365., 268., 267., COLUMN,
    ] {
        let list = column(&mut cx, width);
        let title = name(&list, ROOM);
        let loose = name(&list, "#general");
        let row = list.place(&format!("row-{key}")).unwrap();
        assert_eq!(row.height(), 26.);
        assert_eq!(loose.within.left - row.left, 28.);
        assert!(title.within.top >= row.top);
        assert!(title.within.bottom <= row.bottom);
        assert!(whole(&title), "{width}: {title:?}");
        let spoken = cx.interactivity(&id).aria.description.as_deref().unwrap();
        assert!(spoken.contains(LONG));
        let place = list.place(&format!("place-{key}"));
        if width < 268. {
            assert!(place.is_none());
            assert_eq!(title.within.left, loose.within.left);
        } else {
            let folder = name(&list, LONG);
            together(&folder, &title);
            assert_eq!(folder.within.left, loose.within.left);
            assert!(!whole(&folder));
            assert_eq!(
                place.unwrap().width(),
                loose.within.width() - 2. - title.whole
            );
        }
        assert_eq!(title.within.right, loose.within.right);
        let star = list.place(&format!("star-{key}")).unwrap();
        let remove = list.place(&format!("remove-{key}")).unwrap();
        assert!(title.within.right < star.left);
        assert_eq!(star.right, remove.left);
        assert_eq!(star.width(), star.height());
        assert_eq!(remove.width(), star.width());
        assert!(remove.right < width);
    }
}

#[test]
fn short_names_are_whole_together_and_neither_long_name_squeezes_its_neighbour() {
    for (place, title) in [("App", "#qa"), ("스펙", "목록")] {
        let mut cx = desk(place, title);
        let slim = column(&mut cx, COLUMN);
        let key = open_key("chat", "notes");
        assert!(slim.place(&format!("place-{key}")).is_none());
        assert!(whole(&name(&slim, title)));
        let list = column(&mut cx, 290.);
        let (folder, title) = (name(&list, place), name(&list, title));
        assert!(whole(&folder) & whole(&title));
        together(&folder, &title);
    }
    let list = column(&mut desk("security", ROOM), 340.);
    assert!(whole(&name(&list, "security")));
    assert!(whole(&name(&list, ROOM)));
}

#[test]
fn even_a_short_folder_starts_at_the_icon_gap_and_takes_only_its_own_width() {
    let mut cx = desk("tf", LONG);
    for width in [268., 365.] {
        let list = column(&mut cx, width);
        let folder = name(&list, "tf");
        let title = name(&list, LONG);
        let loose = name(&list, "#general");
        together(&folder, &title);
        assert!(whole(&folder));
        assert_eq!(folder.within.left, loose.within.left);
        let slash = name(&list, "/");
        assert_eq!(slash.within.left, folder.within.left + folder.whole + 4.);
        assert_eq!(title.within.left, slash.within.right + 2.);
        assert_eq!(title.within.right, loose.within.right);
    }
}

#[test]
fn two_rooms_and_three_long_tasks_each_keep_one_line_even_under_the_pointer() {
    let entries = [
        (1, "security", "chat", "daily", ROOM),
        (2, "engineering", "chat", "help", "#help"),
        (
            3,
            "mobile",
            "task",
            "12",
            "🛠 T-12 · Keep the keyboard below the message being edited",
        ),
        (
            4,
            "finance",
            "task",
            "15",
            "🛠 T-15 · Check the March invoices against the list of orders",
        ),
        (
            5,
            "support",
            "task",
            "17",
            "⏳ T-17 · Send the weekly report to everyone on the team",
        ),
    ];
    let tree = Rc::new(Tree::default());
    for (number, place, program, item, _) in entries {
        tree.put(Parent::Top, folder(number, place));
        tree.put(Parent::Folder(number), filed(&format!("{program}/{item}")));
    }
    let mut cx = TestAppContext::new();
    cx.simulate_resize(COLUMN, 800.);
    workspace_host(&cx, &tree);
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[
        ("chat", "icons/messages-square.svg"),
        ("task", "icons/list-checks.svg"),
    ]));
    for (_, _, program, item, title) in entries {
        openings.send(opened(0, program, item, title));
    }
    cx.run_until_parked();
    let id = format!("row-{}", open_key("task", "12"));
    cx.host()
        .stream::<view::methods::WatchSlotWindows>()
        .send(windows(1, 1, &[(1, "task", "12")]));
    cx.run_until_parked();
    assert_eq!(cx.interactivity(&id).aria.selected, Some(true));
    for width in [219., COLUMN, 267., 268., 289., 290., 292., 365., COLUMN] {
        let before = column(&mut cx, width);
        cx.simulate_hover(&id, true);
        let after = column(&mut cx, width);
        cx.simulate_hover(&id, false);
        let mut next = after
            .place(&format!("row-{}", open_key("chat", "daily")))
            .unwrap()
            .top;
        for (_, place, program, item, words) in entries {
            let key = open_key(program, item);
            for part in ["row", "star", "remove"] {
                let id = format!("{part}-{key}");
                assert_eq!(before.place(&id).unwrap(), after.place(&id).unwrap());
            }
            let row = after.place(&format!("row-{key}")).unwrap();
            assert_eq!(row.top, next);
            assert_eq!(row.height(), 26.);
            next = row.bottom;
            let title = name(&after, words);
            assert_eq!(name(&before, words).within, title.within);
            assert!(row.top <= title.within.top);
            assert!(title.within.bottom <= row.bottom);
            assert!(title.within.right < after.place(&format!("star-{key}")).unwrap().left);
            let prefix = after.place(&format!("place-{key}"));
            if width < 268. {
                assert!(prefix.is_none());
                assert_eq!(title.within.left - row.left, 28.);
                assert_eq!(title.within.width(), width - 98.);
            } else {
                together(&name(&after, place), &title);
                if program == "task" {
                    let prefix = prefix.unwrap().width();
                    assert!(prefix <= 48.);
                    assert_eq!(title.within.width(), width - 98. - prefix - 2.);
                }
            }
            if program == "task" {
                assert!(!whole(&title));
                assert!(cx.cut().iter().any(|cut| cut == words));
                assert!(title.within.width() >= 120.);
            }
        }
    }
}

#[test]
fn a_folder_read_after_the_row_stands_moves_no_target() {
    for width in [COLUMN, 365.] {
        let tree = Rc::new(Tree::default());
        let place_name = "Every meeting of the winter release team";
        tree.put(Parent::Top, folder(1, place_name));
        tree.put(Parent::Folder(1), filed("chat/notes"));
        let mut cx = TestAppContext::new();
        cx.simulate_resize(width, 800.);
        workspace_host(&cx, &tree);
        let answering = tree.clone();
        cx.host()
            .handle_or_hold::<Asked<Hierarchy>>(move |ask| match ask {
                hierarchy_trait::Query::Located { .. } => None,
                other => Some(Ok(answering.answer(other))),
            });
        let rail = cx.host().stream::<WatchSlotRail>();
        let openings = seated(&mut cx);
        rail.send(wearing(&[("chat", "icons/messages-square.svg")]));
        openings.send(opened(0, "chat", "notes", LONG));
        openings.send(opened(0, "chat", "general", "#general"));
        let before = column(&mut cx, width);
        cx.simulate_hover("sidebar", true);
        cx.run_until_parked();
        let place = format!("place-{}", open_key("chat", "notes"));
        assert!(before.place(&place).is_none());
        assert!(name(&before, LONG).within.top < name(&before, "#general").within.top);

        answers_as(&cx, &tree);
        cx.host().answer_held::<Asked<Hierarchy>>();
        let after = column(&mut cx, width);
        if width == COLUMN {
            assert!(after.place(&place).is_none());
            assert_eq!(name(&before, LONG).within, name(&after, LONG).within);
        } else {
            together(&name(&after, place_name), &name(&after, LONG));
        }
        for room in ["notes", "general"] {
            let key = open_key("chat", room);
            for part in ["row", "star", "remove"] {
                let id = format!("{part}-{key}");
                let stood = before.place(&id).unwrap();
                assert_eq!(after.place(&id).unwrap(), stood, "{id}");
            }
        }
        let modes = "sidebar-modes-drawn";
        assert_eq!(before.place(modes).unwrap(), after.place(modes).unwrap());
    }
}

fn grouped_unread(title: &str) -> TestAppContext {
    let mut cx = desk("security", title);
    let key = open_key("chat", "notes");
    right_press(&mut cx, &format!("row-{key}"));
    cx.run_until_parked();
    by_hand::chosen(&mut cx, "groups");
    by_hand::chosen(&mut cx, "new-group");
    cx.simulate_input(crate::NAMING, "Release");
    cx.simulate_submit(crate::NAMING);
    cx.run_until_parked();
    assert!(cx.find("desk-group-Release").is_some());
    cx.host()
        .stream::<WatchSlotUnread>()
        .send(unread(&[("chat", "notes", 3)]));
    cx.run_until_parked();
    cx
}

#[test]
fn the_first_width_with_folders_reserves_a_title_even_beside_the_dot_inside_a_group() {
    let mut cx = grouped_unread(LONG);
    let key = open_key("chat", "notes");
    let list = column(&mut cx, 268.);
    let title = name(&list, LONG);
    together(&name(&list, "security"), &title);
    assert_eq!(title.within.width(), 102.);
    let dot = list.place(&format!("unread-{key}")).unwrap();
    assert!(title.within.right < dot.left);
    let gear = list.place("desk-group-Release-gear").unwrap();
    let star = list.place(&format!("star-{key}")).unwrap();
    assert_eq!(gear.left, star.left);
}

#[test]
fn a_group_indents_both_names_not_the_buttons_even_as_the_type_grows() {
    let mut cx = grouped_unread(ROOM);
    let key = open_key("chat", "notes");
    for width in [267., 268., 273., 274., 290.] {
        let list = column(&mut cx, width);
        let title = name(&list, ROOM);
        let has_folder = width >= 268.;
        assert_eq!(list.place(&format!("place-{key}")).is_some(), has_folder);
        let beside_prefix = 102. + (width - 268.);
        assert_eq!(whole(&title), !has_folder || beside_prefix >= title.whole);
        assert!(title.within.width() >= 102.);
    }
    cx.simulate_rem_size(view::design::ROOT as f32 * 1.25);
    let place = format!("place-{key}");
    assert!(column(&mut cx, 330.).place(&place).is_none());
    assert!(column(&mut cx, 331.).place(&place).is_some());
    assert!(column(&mut cx, 365.).place(&place).is_some());
    for (width, scale) in [(365., 1.), (COLUMN, 1.4)] {
        cx.simulate_rem_size(view::design::ROOT as f32 * scale);
        let list = column(&mut cx, width);
        let folder = name(&list, "security");
        let title = name(&list, ROOM);
        if scale > 1. {
            assert!(folder.within.bottom <= title.within.top);
            assert!(!cx.cut().contains(&ROOM.to_owned()));
        } else {
            together(&folder, &title);
            assert!(whole(&folder) & whole(&title));
        }
        assert!(title.within.left > name(&list, "#general").within.left);
        let group = list.place("desk-group-Release").unwrap();
        let item = list.place(&format!("row-{key}")).unwrap();
        assert!(group.bottom <= item.top);
        assert!(item.top <= folder.within.top);
        assert!(title.within.bottom <= item.bottom);
        let dot = list.place(&format!("unread-{key}")).unwrap();
        assert!(dot.width() > 0.);
        assert!(title.within.right < dot.left);
        let other = open_key("chat", "general");
        for button in ["star", "remove"] {
            let grouped = list.place(&format!("{button}-{key}")).unwrap();
            let loose = list.place(&format!("{button}-{other}")).unwrap();
            if scale == 1. {
                assert_eq!(grouped.left, loose.left);
                assert_eq!(grouped.right, loose.right);
            }
            assert!((dot.right <= grouped.left) | (dot.bottom <= grouped.top));
        }
    }
}
