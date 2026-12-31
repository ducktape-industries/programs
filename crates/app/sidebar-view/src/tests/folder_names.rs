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
fn two_names_share_a_line_only_where_they_fit() {
    let mut cx = desk("security", ROOM);
    let key = open_key("chat", "notes");
    for width in [COLUMN, 200., 290., 365., COLUMN] {
        let list = column(&mut cx, width);
        let folder = name(&list, "security");
        let title = name(&list, ROOM);
        let loose = name(&list, "#general");
        assert!(whole(&folder), "{folder:?}");
        assert_eq!(title.within.width(), title.whole.min(loose.within.width()));
        if width >= 290. {
            together(&folder, &title);
        } else {
            assert!(folder.within.bottom <= title.within.top);
            assert_eq!(folder.within.left, title.within.left);
        }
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
        let list = column(&mut desk(place, title), COLUMN);
        let (folder, title) = (name(&list, place), name(&list, title));
        assert!(whole(&folder) & whole(&title));
        together(&folder, &title);
    }
    for (place, title) in [("App", LONG), (LONG, "#everyone"), (LONG, ROOM)] {
        let list = column(&mut desk(place, title), COLUMN);
        let (folder, title) = (name(&list, place), name(&list, title));
        assert!(folder.within.bottom <= title.within.top);
        let room = name(&list, "#general").within.width();
        let slash = name(&list, "/").within;
        let left = room - (slash.right - folder.within.right);
        assert_eq!(folder.within.width(), folder.whole.min(left));
        assert_eq!(title.within.width(), title.whole.min(room));
    }
}

#[test]
fn only_the_pairs_that_wrap_take_two_lines_in_a_mixed_desk() {
    let first = "⏳ T-1234 · A network decides how wide it is open to other networks";
    let second = "📝 T-2345 · Every request says who needs to answer and why";
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(3, "security"));
    tree.put(Parent::Top, folder(4, "engineering"));
    tree.put(Parent::Folder(3), filed("chat/daily"));
    tree.put(Parent::Folder(4), filed("chat/help"));
    tree.put(Parent::Top, folder(1, "mobile"));
    tree.put(Parent::Top, folder(2, "release"));
    tree.put(Parent::Folder(1), filed("task/1234"));
    tree.put(Parent::Folder(2), filed("task/2345"));
    let mut cx = TestAppContext::new();
    cx.simulate_resize(COLUMN, 800.);
    workspace_host(&cx, &tree);
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[
        ("chat", "icons/messages-square.svg"),
        ("task", "icons/list-checks.svg"),
    ]));
    openings.send(opened(0, "chat", "daily", ROOM));
    openings.send(opened(0, "chat", "help", "#help"));
    openings.send(opened(0, "task", "1234", first));
    openings.send(opened(0, "task", "2345", second));
    cx.run_until_parked();
    cx.host()
        .stream::<view::methods::WatchSlotWindows>()
        .send(windows(1, 1, &[(1, "task", "1234")]));
    cx.run_until_parked();
    let key = open_key("task", "1234");
    let id = format!("row-{key}");
    assert_eq!(cx.interactivity(&id).aria.selected, Some(true));
    for width in [COLUMN, 290., 365., COLUMN] {
        let before = column(&mut cx, width);
        cx.simulate_hover(&id, true);
        let list = column(&mut cx, width);
        cx.simulate_hover(&id, false);
        let spoken = cx.interactivity(&id).aria.description.as_deref().unwrap();
        assert!(spoken.contains("mobile"));
        let daily = open_key("chat", "daily");
        let help = open_key("chat", "help");
        let a = list.place(&format!("row-{daily}")).unwrap();
        let b = list.place(&format!("row-{help}")).unwrap();
        let c = list.place(&id).unwrap();
        let height = if width == COLUMN { 38. } else { 26. };
        assert_eq!(a.height(), height);
        assert_eq!(b.top - a.top, height);
        assert_eq!(b.height(), 26.);
        assert_eq!(c.top - b.top, 26.);
        together(&name(&list, "engineering"), &name(&list, "#help"));
        for room in [daily, help] {
            for part in ["row", "star", "remove"] {
                let id = format!("{part}-{room}");
                assert_eq!(before.place(&id).unwrap(), list.place(&id).unwrap());
            }
        }
        let title = name(&list, first).within;
        let next = name(&list, "release").within;
        assert!(next.top - title.bottom >= 8.);
        for (number, folder, words) in [("1234", "mobile", first), ("2345", "release", second)] {
            let key = open_key("task", number);
            for part in ["row", "star", "remove"] {
                let id = format!("{part}-{key}");
                assert_eq!(before.place(&id).unwrap(), list.place(&id).unwrap());
            }
            let row = list.place(&format!("row-{key}")).unwrap();
            let place = name(&list, folder).within;
            let title = name(&list, words).within;
            assert_eq!(name(&before, words).within, title);
            assert_eq!(row.height(), 38.);
            assert_eq!(place.left - row.left, 28.);
            assert_eq!(place.left, title.left);
            assert_eq!(place.bottom, title.top);
            assert_eq!(title.width(), width - 98.);
            assert!(title.right < list.place(&format!("star-{key}")).unwrap().left);
        }
    }
}

#[test]
fn a_new_folder_line_waits_for_the_hand_to_leave_then_takes_only_its_own_space() {
    for (width, scale) in [(COLUMN, 1.), (365., 1.), (COLUMN, 1.4)] {
        let tree = Rc::new(Tree::default());
        let place_name = "Every meeting of the winter release team";
        tree.put(Parent::Top, folder(1, place_name));
        tree.put(Parent::Folder(1), filed("chat/notes"));
        let mut cx = TestAppContext::new();
        cx.simulate_resize(width, 800.);
        cx.simulate_rem_size(view::design::ROOT as f32 * scale);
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
        let held = column(&mut cx, width);
        assert!(held.place(&place).is_none());
        cx.simulate_hover("sidebar", false);
        let after = column(&mut cx, width);
        assert!(after.place(&place).unwrap().bottom <= name(&after, LONG).within.top);
        if scale > 1. {
            assert!(!cx.cut().contains(&LONG.to_owned()));
            let line = name(&after, "#general").drawn.height();
            assert!(name(&after, LONG).drawn.height() > line);
            assert_eq!(name(&after, place_name).drawn.height(), line);
        }
        for room in ["notes", "general"] {
            let key = open_key("chat", room);
            for part in ["row", "star", "remove"] {
                let id = format!("{part}-{key}");
                let stood = before.place(&id).unwrap();
                assert_eq!(held.place(&id).unwrap(), stood, "{id}");
            }
        }
        let modes = "sidebar-modes-drawn";
        assert_eq!(before.place(modes).unwrap(), held.place(modes).unwrap());
        let first = format!("row-{}", open_key("chat", "notes"));
        let next = format!("row-{}", open_key("chat", "general"));
        let old = before.place(&first).unwrap();
        let new = after.place(&first).unwrap();
        let other = after.place(&next).unwrap();
        assert_eq!(new.top, old.top);
        assert_eq!(other.height(), before.place(&next).unwrap().height());
        assert_eq!(other.top, new.bottom);
        if scale == 1. {
            assert_eq!(old.height(), 26.);
            assert_eq!(new.height(), 38.);
            assert_eq!(other.height(), 26.);
        }
    }
}

#[test]
fn a_group_indents_both_names_not_the_buttons_even_as_the_type_grows() {
    let mut cx = desk("security", ROOM);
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
    for scale in [1., 1.4] {
        cx.simulate_rem_size(view::design::ROOT as f32 * scale);
        let list = column(&mut cx, COLUMN);
        let folder = name(&list, "security");
        let title = name(&list, ROOM);
        assert!(whole(&folder));
        assert!(folder.within.bottom <= title.within.top);
        assert_eq!(folder.within.left, title.within.left);
        assert!(title.within.left > name(&list, "#general").within.left);
        let group = list.place("desk-group-Release").unwrap();
        let item = list.place(&format!("row-{key}")).unwrap();
        if scale == 1. {
            let gear = list.place("desk-group-Release-gear").unwrap();
            let star = list.place(&format!("star-{key}")).unwrap();
            assert_eq!(gear.left, star.left);
            assert_eq!(group.height(), 24.);
            assert_eq!(item.height(), 38.);
            assert_eq!(title.within.width(), COLUMN - 116.);
        }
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
            assert_eq!(grouped.left, loose.left);
            assert_eq!(grouped.right, loose.right);
            assert!((dot.right <= grouped.left) | (dot.bottom <= grouped.top));
        }
    }
}
