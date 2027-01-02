//! One room's details open to two at once: a save goes once, over the text it was written over, and the
//! field shows what then stands.
use super::channel_meta::{details, details_after};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

const FIELD: &str = "chat-details-description";
const SAVE: &str = "chat-details-set-description";
const BEGAN: &str = "Plans for spring\nMeets on Monday\nNotes are in the shared folder";

type Room = Rc<RefCell<ChannelInfo>>;
type Sent = Rc<RefCell<Vec<Op>>>;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn theirs(room: &Room, text: &str) {
    let mut room = room.borrow_mut();
    room.meta.insert("description".into(), text.into());
}

fn hears(cx: &mut TestAppContext) {
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
}

fn takes(cx: &TestAppContext) -> Sent {
    let sent = Sent::default();
    let taken = sent.clone();
    cx.host().handle::<Submit<::chat::Chat>>(move |op| {
        taken.borrow_mut().push(op);
        Ok(view::testing::applied(Vec::new()))
    });
    sent
}

fn over(value: Option<&str>, over: Option<&str>) -> Op {
    Op::SetChannelMetaOver {
        channel_id: "general".into(),
        key: "description".into(),
        value: value.map(Into::into),
        over: over.map(Into::into),
    }
}

fn opened(touch: bool) -> (TestAppContext, Room) {
    let (mut cx, _view, room) = details(touch, 7);
    theirs(&room, BEGAN);
    hears(&mut cx);
    assert_eq!(cx.field_text(FIELD).as_deref(), Some(BEGAN));
    (cx, room)
}

fn refuses(cx: &TestAppContext) {
    cx.host().handle::<Submit<::chat::Chat>>(|_| {
        Err(view::host::Error::new("refused", "Not permitted"))
    });
}

#[test]
fn an_untouched_field_follows_the_room() {
    for touch in [false, true] {
        let (mut cx, room) = opened(touch);
        let next = "Plans for summer";
        theirs(&room, next);
        hears(&mut cx);
        assert_eq!(cx.field_text(FIELD).as_deref(), Some(next));
        assert!(cx.interactivity(SAVE).on_click.is_none());
    }
}

#[test]
fn a_field_being_written_in_is_left_as_it_is() {
    let (mut cx, room) = opened(false);
    let mine = "Plans for spring and summer";
    cx.simulate_input(FIELD, mine);
    theirs(&room, "Nothing planned");
    hears(&mut cx);
    assert_eq!(cx.field_text(FIELD).as_deref(), Some(mine));
    cx.simulate_input(FIELD, "");
    theirs(&room, "Plans for autumn");
    hears(&mut cx);
    assert_eq!(cx.field_text(FIELD).as_deref(), Some(""));
}

#[test]
fn a_save_goes_once_and_the_field_shows_what_stands_after_it() {
    for (touch, is_news_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cx, room) = opened(touch);
        let mine = BEGAN.replace("spring", "summer");
        let both = mine.replace("shared folder", "Files folder");
        cx.simulate_input(FIELD, &mine);
        theirs(&room, &BEGAN.replace("shared folder", "Files folder"));
        hears(&mut cx);
        let sent = match is_news_first {
            true => {
                cx.host().never::<Submit<::chat::Chat>>();
                press(&mut cx, SAVE);
                theirs(&room, &both);
                hears(&mut cx);
                assert_eq!(cx.field_text(FIELD).as_ref(), Some(&mine));
                let sent = takes(&cx);
                cx.host().answer_held::<Submit<::chat::Chat>>();
                sent
            }
            false => {
                let sent = takes(&cx);
                press(&mut cx, SAVE);
                theirs(&room, &both);
                sent
            }
        };
        hears(&mut cx);
        assert_eq!(*sent.borrow(), [over(Some(&mine), Some(BEGAN))]);
        assert_eq!(cx.field_text(FIELD), Some(both));
        assert!(cx.interactivity(SAVE).on_click.is_none());
    }
}

#[test]
fn a_text_just_saved_is_not_offered_again_while_its_room_says_the_old_one() {
    for touch in [false, true] {
        let (mut cx, _room) = opened(touch);
        let sent = takes(&cx);
        let mine = BEGAN.replace("spring", "summer");
        cx.simulate_input(FIELD, &mine);
        assert!(cx.interactivity(SAVE).on_click.is_some());
        press(&mut cx, SAVE);
        assert_eq!(*sent.borrow(), [over(Some(&mine), Some(BEGAN))]);
        assert_eq!(cx.field_text(FIELD), Some(mine));
        assert!(cx.interactivity(SAVE).on_click.is_none());
    }
}

#[test]
fn a_save_that_lands_as_the_details_are_closed_leaves_nothing_of_it_behind() {
    let (mut cx, room) = opened(false);
    cx.host().never::<Submit<::chat::Chat>>();
    cx.simulate_input(FIELD, &BEGAN.replace("Monday", "Tuesday"));
    press(&mut cx, SAVE);
    press(&mut cx, "chat-details-close");
    let both = BEGAN.replace("Monday", "Friday Tuesday");
    theirs(&room, &both);
    takes(&cx);
    cx.host().answer_held::<Submit<::chat::Chat>>();
    hears(&mut cx);
    press(&mut cx, "chat-room-details");
    assert_eq!(cx.field_text(FIELD), Some(both));

    let (later, _view, _room) = details_after(&cx, false);
    assert_eq!(later.field_text(FIELD).as_deref(), Some(""));
}

#[test]
fn a_text_kept_since_the_app_closed_goes_over_what_it_was_written_over() {
    let (mut cx, _room) = opened(false);
    let mine = BEGAN.replace("spring", "summer");
    cx.simulate_input(FIELD, &mine);
    cx.run_until_parked();

    let (mut later, _view, room) = details_after(&cx, false);
    assert_eq!(later.field_text(FIELD), Some(mine.clone()));
    theirs(&room, &BEGAN.replace("Monday", "Friday"));
    hears(&mut later);
    let sent = takes(&later);
    press(&mut later, SAVE);
    assert_eq!(*sent.borrow(), [over(Some(&mine), Some(BEGAN))]);
}

#[test]
fn clearing_a_text_names_what_was_read_and_shows_what_is_left() {
    let (mut cx, room) = opened(false);
    let sent = takes(&cx);
    theirs(&room, &BEGAN.replace("Monday", "Friday"));
    cx.simulate_input(FIELD, "");
    press(&mut cx, SAVE);
    assert_eq!(*sent.borrow(), [over(None, Some(BEGAN))]);
    let left = "Meets on Friday";
    theirs(&room, left);
    hears(&mut cx);
    assert_eq!(cx.field_text(FIELD).as_deref(), Some(left));
}

#[test]
fn a_name_left_as_it_opened_undoes_no_rename() {
    let (mut cx, room) = opened(false);
    room.borrow_mut().channel.name = "Spring plans".into();
    hears(&mut cx);
    let name = cx.field_text("chat-details-name-input");
    assert_eq!(name.as_deref(), Some("Spring plans"));
    let rename = |cx: &TestAppContext| cx.interactivity("chat-details-rename-button").aria.disabled;
    assert_eq!(rename(&cx), Some(true), "it is called so already");
    cx.simulate_submit("chat-details-name-input");
    cx.run_until_parked();
    assert_eq!(room.borrow().channel.name, "Spring plans");

    cx.simulate_input("chat-details-name-input", "Summer plans");
    assert_ne!(rename(&cx), Some(true));
    room.borrow_mut().channel.name = "Plans".into();
    hears(&mut cx);
    let name = cx.field_text("chat-details-name-input");
    assert_eq!(name.as_deref(), Some("Summer plans"));
    let sent = takes(&cx);
    cx.simulate_submit("chat-details-name-input");
    cx.run_until_parked();
    let sent = sent.borrow();
    assert!(
        matches!(sent.as_slice(), [Op::RenameChannel { name, .. }] if name == "Summer plans"),
        "Enter renames: {sent:?}"
    );
}

#[test]
fn an_account_refused_as_a_member_stays_in_the_field() {
    let (mut cx, _room) = opened(false);
    refuses(&cx);
    cx.simulate_input("chat-details-member-input", "10");
    press(&mut cx, "chat-details-add-member");
    assert!(cx.has_text("That didn’t go through: Not permitted"));
    let typed = cx.field_text("chat-details-member-input");
    assert_eq!(typed.as_deref(), Some("10"));
}

#[test]
fn what_a_phone_sheet_sent_and_was_refused_is_in_it_when_it_opens_again() {
    let (mut cx, _room) = opened(true);
    refuses(&cx);
    for (row, field, words) in [
        ("Add a member…", "chat-details-add/account", "10"),
        ("Rename channel", "chat-details-rename/name", "Spring plans"),
    ] {
        press(&mut cx, row);
        cx.simulate_input(field, words);
        cx.simulate_submit(field);
        cx.run_until_parked();
        assert!(cx.find("chat-details-sheet").is_none());
        assert!(cx.has_text("That didn’t go through: Not permitted"));
        press(&mut cx, row);
        assert_eq!(cx.field_text(field).as_deref(), Some(words));
        cx.simulate_back();
        press(&mut cx, row);
        assert_ne!(cx.field_text(field).as_deref(), Some(words));
        cx.simulate_back();
    }
}
