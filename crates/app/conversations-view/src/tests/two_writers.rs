//! One message edited from two places at once, in the box a person edits it in: an edit goes once, over
//! what it was written over, its words stand in the box until it is there, and what is written as a
//! conversation closes can still be taken away.
use super::kept_drafts::{another_pane, hears_the_change};
use super::seals::left_and_reopened;
use super::*;
use conversations::{Op, Posting};
use conversations_contract::message::Attachment;
use conversations_contract::{Block, parse_message};
use view::host::Error;
use view::methods::{ClipboardWrite, Held, HeldEnd, OpHeld, Submitted};
use view::{MouseButton, MouseDownEvent};

const BEGAN: &str = "Bring milk\nBring bread\nBring salt";
const ADA: &str = "<@8>";

fn said(text: &str, rev: u32) -> MsgRow {
    MsgRow {
        rev,
        edited: rev > 0,
        blocks: parse_message(text),
        ..row(1, 7, text)
    }
}

fn edit() -> String {
    format!("edit-{}-1", place())
}

fn field(cx: &TestAppContext) -> Option<String> {
    cx.field_text(&format!("{}/editor", edit()))
}

pub(super) fn writes(cx: &mut TestAppContext, text: &str) {
    cx.simulate_input(&format!("{}/editor", edit()), text);
    cx.run_until_parked();
}

pub(super) fn saves(cx: &mut TestAppContext, touch: bool) {
    match touch {
        true => cx.simulate_click("send"),
        false => cx.simulate_click(&format!("{}/send", edit())),
    }
    cx.run_until_parked();
}

fn presses_enter(cx: &mut TestAppContext) {
    cx.simulate_field_key(&format!("{}/editor", edit()), "enter");
    cx.run_until_parked();
}

fn begins(cx: &mut TestAppContext, touch: bool) {
    let press = MouseDownEvent {
        button: MouseButton::Right,
        ..Default::default()
    };
    match touch {
        true => {
            lifted::held(cx, "m1");
            lifted::laid(cx);
            cx.simulate_click("chat-actions-edit");
        }
        false => {
            cx.simulate_mouse_down("chat-message-m1-row", press);
            cx.run_until_parked();
            cx.simulate_click("chat-menu-edit");
        }
    }
    cx.run_until_parked();
}

fn takes_edits(cx: &TestAppContext, talk: &Talk) {
    let sent = talk.posted.clone();
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(move |op| {
            sent.borrow_mut().push(op);
            Ok(view::testing::applied(Vec::new()))
        });
}

pub(super) fn editing(touch: bool, text: &str) -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0] = said(text, 0);
    let (mut cx, view, talk) = open_on(talk, |_| {});
    takes_edits(&cx, &talk);
    begins(&mut cx, touch);
    assert!(is_editing(&view));
    (cx, view, talk)
}

fn is_editing(view: &Entity<Conversation>) -> bool {
    view.read(|chat| chat.editing().is_some())
}

fn theirs(talk: &Talk, text: &str) {
    let rev = talk.rows.borrow()[0].rev + 1;
    talk.rows.borrow_mut()[0] = said(text, rev);
}

fn edit_over(text: &str, began: &str) -> Op {
    Op::EditOver {
        resource: crate::place::resource(&place()),
        seq: 1,
        blocks: parse_message(text),
        over: parse_message(began),
    }
}

fn edits(talk: &Talk) -> Vec<Op> {
    let sent = talk.posted.borrow();
    let edits = sent.iter();
    edits
        .filter(|op| matches!(op, Op::Edit { .. } | Op::EditOver { .. }))
        .cloned()
        .collect()
}

fn cancels(cx: &mut TestAppContext) {
    cx.simulate_click(&format!("{}/cancel", edit()));
    cx.run_until_parked();
}

fn refuses(cx: &TestAppContext) {
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Err(Error::new("refused", "Not permitted"))
        });
}

fn holds_the_save(cx: &TestAppContext) {
    cx.host().never::<Submit<::conversations::Conversations>>();
}

fn answers_the_save(cx: &mut TestAppContext, talk: &Talk) {
    takes_edits(cx, talk);
    cx.host()
        .answer_held::<Submit<::conversations::Conversations>>();
    cx.run_until_parked();
}

fn offers_to_restore(cx: &TestAppContext) -> bool {
    cx.find(&format!("{}/restore", edit())).is_some()
}

fn hears_nothing_is_held(cx: &mut TestAppContext) {
    cx.host().stream::<OpHeld>().send(Held::Now {
        holding: Vec::new(),
        ended: Vec::new(),
    });
    cx.run_until_parked();
}

fn restores(cx: &mut TestAppContext) {
    cx.simulate_click(&format!("{}/restore", edit()));
    cx.run_until_parked();
}

#[test]
fn an_edit_goes_once_over_the_message_as_its_box_opened() {
    for (touch, is_heard) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cx, view, talk) = editing(touch, BEGAN);
        let mine = BEGAN.replace("milk", "oat milk");
        writes(&mut cx, &mine);
        theirs(&talk, &BEGAN.replace("milk", "soy milk"));
        if is_heard {
            moved(&mut cx);
            assert_eq!(field(&cx).as_deref(), Some(mine.as_str()));
        }
        saves(&mut cx, touch);
        assert_eq!(edits(&talk), [edit_over(&mine, BEGAN)]);
        assert!(!is_editing(&view), "the box closed");
    }
}

#[test]
fn an_edit_names_whom_the_message_named_and_carries_its_files_on_both_sides() {
    let talk = Talk::new();
    let file = Block::Attachment(Attachment {
        path: "/m1/list.pdf".into(),
        snapshot: [3; 32],
        name: "list.pdf".into(),
        size: 5,
        content_type: "application/pdf".into(),
    });
    let began = format!("{ADA} brings milk");
    talk.rows.borrow_mut()[0] = said(&began, 0);
    talk.rows.borrow_mut()[0].blocks.push(file.clone());
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    takes_edits(&cx, &talk);
    begins(&mut cx, false);
    let (box_reads, box_says) = ("@ada brings milk", "Nobody brings milk");
    assert_eq!(field(&cx).as_deref(), Some(box_reads));
    writes(&mut cx, box_says);
    saves(&mut cx, false);
    let with_file = |text: &str| {
        let mut blocks = parse_message(text);
        blocks.push(file.clone());
        blocks
    };
    let sent = Op::EditOver {
        resource: crate::place::resource(&place()),
        seq: 1,
        blocks: with_file(box_says),
        over: with_file(&began),
    };
    assert_eq!(edits(&talk), [sent]);
}

#[test]
fn saving_an_edit_box_left_as_it_opened_sends_nothing() {
    for touch in [false, true] {
        for is_heard in [false, true] {
            let (mut cx, view, talk) = editing(touch, BEGAN);
            theirs(&talk, &BEGAN.replace("bread", "rolls"));
            if is_heard {
                moved(&mut cx);
            }
            saves(&mut cx, touch);
            assert!(edits(&talk).is_empty());
            assert!(!is_editing(&view));
        }
    }
}

#[test]
fn an_edits_words_stand_in_its_box_until_it_is_there_and_go_with_it() {
    for touch in [false, true] {
        for is_shown_first in [false, true] {
            let (mut cx, view, talk) = editing(touch, BEGAN);
            holds_the_save(&cx);
            let mine = BEGAN.replace("milk", "oat milk");
            writes(&mut cx, &mine);
            saves(&mut cx, touch);
            assert!(is_editing(&view), "it is on its way");
            assert_eq!(field(&cx).as_ref(), Some(&mine), "with its words");
            match is_shown_first {
                true => {
                    theirs(&talk, &mine);
                    moved(&mut cx);
                }
                false => answers_the_save(&mut cx, &talk),
            }
            assert!(!is_editing(&view), "shown first: {is_shown_first}");
        }
    }
}

#[test]
fn a_desktop_edit_keeps_both_buttons_under_the_start_of_the_line() {
    let at = arriving::general();
    let room = at.place_key();
    let edit = format!("edit-{room}-4");
    let before = "The harbor report is ready, please look at the second page.";
    let after = "The harbor report is ready.\nPlease look at the first page.";
    for (thread, beside, width) in [
        (None, false, 1440.),
        (Some(2), false, 800.),
        (Some(2), true, 360.),
    ] {
        let (mut cx, _view, talk) = writing::opened_at(&at);
        cx.simulate_resize(width, 900.);
        let rows = match thread {
            None => &talk.rows,
            Some(_) => &talk.replies,
        };
        rows.borrow_mut().push(MsgRow {
            root_key: at.root_key(),
            thread,
            blocks: parse_message(before),
            ..row(4, 7, before)
        });
        moved(&mut cx);
        let list = if beside {
            let address = crate::place::in_thread(&room, thread);
            let route = conversations::link::path(&address, None).join("/");
            cx.host().stream::<HostRoute>().send(route);
            frame::framed(&mut cx, None, true);
            cx.simulate_rem_size(20.);
            "chat-thread-rows"
        } else if thread.is_some() {
            cx.simulate_click("chat-message-m2-replies");
            "chat-thread-below-2-replies"
        } else {
            "chat-timeline"
        };
        cx.run_until_parked();
        threads::list_rests_at_its_end(&mut cx, list, 0..usize::MAX);
        let draft = match thread {
            None => format!("draft-{room}/editor"),
            Some(root) => format!("draft-{room}/{root}/editor"),
        };
        cx.simulate_input(&draft, "Not sent yet");
        cx.run_until_parked();
        takes_edits(&cx, &talk);
        let check = |cx: &TestAppContext| {
            let pane = width * design::ROOT as f32 / f32::from(cx.rem_size());
            let laid = view::testing::laid::laid(cx.node("edited"), cx.styles(), pane);
            let part = |name| laid.place(&format!("{edit}/{name}")).unwrap();
            let (words, cancel, save) = (part("text"), part("cancel"), part("send"));
            assert_eq!(cancel.left, words.left);
            assert!(cancel.top >= words.bottom);
            assert_eq!(cancel.top, save.top);
            assert!(cancel.width() > 0. && save.width() > 0.);
            assert!(cancel.right < save.left);
            assert!(save.right < words.right && words.right <= pane);
        };
        for action in ["cancel", "send"] {
            cx.simulate_click_at("chat-message-m4-more", (width - 30., 790.));
            cx.run_until_parked();
            cx.simulate_click("chat-menu-edit");
            cx.run_until_parked();
            let editor = format!("{edit}/editor");
            assert_eq!(cx.field_text(&editor).as_deref(), Some(before));
            check(&cx);
            cx.simulate_input(&editor, after);
            cx.run_until_parked();
            check(&cx);
            cx.simulate_click(&format!("{edit}/{action}"));
            cx.run_until_parked();
            assert!(cx.find("chat-message-editing").is_none());
            assert_eq!(cx.field_text(&draft).as_deref(), Some("Not sent yet"));
            assert_eq!(edits(&talk).len(), usize::from(action == "send"));
        }
    }
}

#[test]
fn saving_at_the_end_never_leaves_the_edits_height_under_the_changed_message() {
    let at = arriving::general();
    let field = format!("edit-{}-4/editor", at.place_key());
    let before = "The harbor report is ready, please look at the second page.";
    let after = format!("{before} It is short.");
    for thread in [None, Some(2)] {
        let (mut cx, _view, talk) = writing::opened_at(&at);
        cx.simulate_resize(800., 600.);
        let rows = match thread {
            Some(_) => &talk.replies,
            None => &talk.rows,
        };
        let last = |text: &str, rev| MsgRow {
            root_key: at.root_key(),
            thread,
            rev,
            edited: rev > 0,
            blocks: parse_message(text),
            ..row(4, 7, text)
        };
        rows.borrow_mut().push(last(before, 0));
        moved(&mut cx);
        let list = match thread {
            Some(_) => {
                cx.simulate_click("chat-message-m2-replies");
                cx.run_until_parked();
                "chat-thread-below-2-replies"
            }
            None => "chat-timeline",
        };
        threads::list_rests_at_its_end(&mut cx, list, 0..usize::MAX);
        for (rev, text) in [(1, after.as_str()), (2, "First page\nSecond page")] {
            let press = MouseDownEvent {
                button: MouseButton::Right,
                position: view::Point {
                    x: px(400.),
                    y: px(550.),
                },
                ..Default::default()
            };
            cx.simulate_mouse_down("chat-message-m4-row", press);
            cx.run_until_parked();
            cx.simulate_click("chat-menu-edit");
            cx.run_until_parked();
            assert!(menus::holds(cx.node("edited"), "chat-message-editing"));
            let motion = cx.interactivity("edited").motion.as_deref().unwrap();
            assert!(motion.height.as_ref().unwrap().duration_ms > 0);
            holds_the_save(&cx);
            cx.simulate_input(&field, text);
            cx.run_until_parked();
            cx.simulate_field_key(&field, "enter");
            cx.run_until_parked();
            assert_eq!(cx.field_text(&field).as_deref(), Some(text));
            let show = |cx: &mut TestAppContext| {
                *rows.borrow_mut().last_mut().unwrap() = last(text, rev);
                moved(cx);
                assert!(cx.has_text("edited"));
                assert!(heard::line(cx, "chat-message-m4").contains("edited"));
            };
            let shown_first = rev == 1;
            match shown_first {
                true => show(&mut cx),
                false => answers_the_save(&mut cx, &talk),
            }
            assert!(cx.find("chat-message-editing").is_none());
            let motion = cx.interactivity("edited").motion.as_deref().unwrap();
            assert_eq!(motion.height.as_ref().unwrap().duration_ms, 0);
            match shown_first {
                true => answers_the_save(&mut cx, &talk),
                false => show(&mut cx),
            }
        }
    }
}

#[test]
fn what_is_written_while_an_edit_is_saved_stays_and_goes_over_what_was_saved() {
    let (mut cx, view, talk) = editing(false, BEGAN);
    holds_the_save(&cx);
    let mine = BEGAN.replace("milk", "oat milk");
    writes(&mut cx, &mine);
    saves(&mut cx, false);
    let more = mine.replace("salt", "sea salt");
    writes(&mut cx, &more);
    theirs(&talk, &mine);
    moved(&mut cx);
    assert!(is_editing(&view));
    assert_eq!(field(&cx).as_ref(), Some(&more));
    takes_edits(&cx, &talk);
    saves(&mut cx, false);
    assert_eq!(edits(&talk), [edit_over(&more, &mine)]);
    assert!(!is_editing(&view));
}

#[test]
fn words_put_back_while_an_edit_is_saved_stay_and_go_over_what_was_saved() {
    let (mut cx, view, talk) = editing(false, BEGAN);
    holds_the_save(&cx);
    let mine = BEGAN.replace("milk", "oat milk");
    writes(&mut cx, &mine);
    presses_enter(&mut cx);
    writes(&mut cx, BEGAN);
    presses_enter(&mut cx);
    assert!(is_editing(&view), "the save is on its way");
    theirs(&talk, &mine);
    moved(&mut cx);
    assert!(is_editing(&view), "it says something else than was saved");
    assert_eq!(field(&cx).as_deref(), Some(BEGAN));
    takes_edits(&cx, &talk);
    presses_enter(&mut cx);
    assert_eq!(edits(&talk), [edit_over(BEGAN, &mine)]);
    assert!(!is_editing(&view));
}

#[test]
fn an_answer_to_a_save_leaves_the_box_opened_since_as_it_is() {
    let (mut cx, view, talk) = editing(false, BEGAN);
    holds_the_save(&cx);
    let mine = BEGAN.replace("milk", "oat milk");
    writes(&mut cx, &mine);
    saves(&mut cx, false);
    theirs(&talk, &mine);
    moved(&mut cx);
    assert!(!is_editing(&view));
    begins(&mut cx, false);
    let more = mine.replace("salt", "sea salt");
    writes(&mut cx, &more);
    answers_the_save(&mut cx, &talk);
    assert!(is_editing(&view));
    assert_eq!(field(&cx).as_ref(), Some(&more));
}

#[test]
fn a_refused_edit_goes_again_from_its_box_as_its_words_stand_there() {
    for touch in [false, true] {
        let (mut cx, view, talk) = editing(touch, BEGAN);
        refuses(&cx);
        let mine = BEGAN.replace("milk", "oat milk");
        writes(&mut cx, &mine);
        saves(&mut cx, touch);
        assert!(is_editing(&view));
        takes_edits(&cx, &talk);
        saves(&mut cx, touch);
        assert_eq!(edits(&talk), [edit_over(&mine, BEGAN)]);
        assert!(!is_editing(&view));
    }
}

#[test]
fn the_words_of_an_edit_refused_as_its_message_is_gone_stay_in_its_box() {
    for touch in [false, true] {
        let (mut cx, view, _talk) = editing(touch, BEGAN);
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(|_| {
                Err(Error::new("wrong_state", "the message is deleted"))
            });
        writes(&mut cx, "Bring nothing");
        saves(&mut cx, touch);
        assert!(is_editing(&view));
        let texts = cx.texts();
        assert!(
            texts.iter().any(|text| text.contains("is deleted")),
            "{texts:?}"
        );
        assert_eq!(field(&cx).as_deref(), Some("Bring nothing"));
        assert!(!offers_to_restore(&cx), "the box says them already");
    }
}

#[test]
fn words_restored_in_a_box_opened_again_go_over_what_they_were_written_over() {
    let (mut cx, view, talk) = editing(false, BEGAN);
    refuses(&cx);
    let mine = BEGAN.replace("milk", "oat milk");
    writes(&mut cx, &mine);
    saves(&mut cx, false);
    cancels(&mut cx);
    assert!(!is_editing(&view));

    takes_edits(&cx, &talk);
    let theirs_now = BEGAN.replace("salt", "pepper");
    theirs(&talk, &theirs_now);
    moved(&mut cx);
    begins(&mut cx, false);
    assert_eq!(field(&cx), Some(theirs_now));
    restores(&mut cx);
    assert_eq!(field(&cx).as_ref(), Some(&mine));
    saves(&mut cx, false);
    assert_eq!(edits(&talk), [edit_over(&mine, BEGAN)]);
}

#[test]
fn an_edit_cut_off_as_the_app_closed_goes_over_what_it_was_written_over() {
    for is_refused in [true, false] {
        let (mut cx, view, talk) = editing(false, BEGAN);
        cx.host().never::<Submit<::conversations::Conversations>>();
        let mine = BEGAN.replace("milk", "oat milk");
        writes(&mut cx, &mine);
        saves(&mut cx, false);
        let call = view.read(|chat| chat.drafts.get(&edit()).unwrap().calls[0].0.clone());
        let theirs_now = BEGAN.replace("salt", "pepper");
        theirs(&talk, &theirs_now);
        cx.close();

        let (mut next, _view, talk) = another_pane(&cx, talk, 1);
        takes_edits(&next, &talk);
        let refused = HeldEnd {
            call,
            answer: Ok(Submitted::Refused {
                frame: [0; 32],
                until: 9,
                refusal: Error::new("refused", "Not permitted"),
            }),
        };
        next.host().stream::<OpHeld>().send(Held::Now {
            holding: Vec::new(),
            ended: is_refused.then_some(refused).into_iter().collect(),
        });
        next.run_until_parked();
        begins(&mut next, false);
        assert_eq!(field(&next), Some(theirs_now));
        restores(&mut next);
        assert_eq!(field(&next).as_ref(), Some(&mine));
        saves(&mut next, false);
        assert_eq!(edits(&talk), [edit_over(&mine, BEGAN)]);
    }
}

#[test]
fn an_edit_that_landed_as_the_app_closed_is_not_offered_again() {
    let mine = BEGAN.replace("milk", "oat milk");
    let beside_theirs = mine.replace("salt", "pepper");
    let over_theirs = BEGAN.replace("milk", "soy oat milk");
    for stands in [&mine, &beside_theirs, &over_theirs] {
        for is_told_first in [false, true] {
            let (mut one, _view, talk) = editing(false, BEGAN);
            let (mut next, _view, talk) = another_pane(&one, talk, 1);
            if is_told_first {
                hears_nothing_is_held(&mut next);
            }
            one.host().never::<Submit<::conversations::Conversations>>();
            writes(&mut one, &mine);
            saves(&mut one, false);
            theirs(&talk, stands);
            one.close();
            moved(&mut next);
            left_and_reopened(&mut next);
            if !is_told_first {
                hears_nothing_is_held(&mut next);
            }
            begins(&mut next, false);
            assert_eq!(field(&next).as_ref(), Some(stands));
            assert!(next.find(&format!("{}/restore", edit())).is_none());
        }
    }
}

#[test]
fn an_edit_offered_over_a_message_not_read_yet_goes_as_the_message_shows_it() {
    let (mut one, _view, talk) = editing(false, BEGAN);
    one.host().never::<Submit<::conversations::Conversations>>();
    let mine = BEGAN.replace("milk", "oat milk");
    writes(&mut one, &mine);
    saves(&mut one, false);
    one.close();
    let (mut next, _view, talk) = another_pane(&one, talk, 1);
    hears_nothing_is_held(&mut next);
    begins(&mut next, false);
    let restore = format!("{}/restore", edit());
    assert!(next.find(&restore).is_some());
    theirs(&talk, &mine);
    moved(&mut next);
    assert!(next.find(&restore).is_none());
}

#[test]
fn an_open_box_keeps_its_words_as_another_pane_lets_go_of_the_ones_it_kept() {
    let (mut one, view, talk) = editing(false, BEGAN);
    refuses(&one);
    writes(&mut one, &BEGAN.replace("bread", "rye bread"));
    saves(&mut one, false);
    let record = view.read(|chat| chat.drafts.get(&edit()).unwrap().record.clone());
    let record = record.expect("words that did not land are kept");
    let (mut other, _view, _talk) = another_pane(&one, talk, 2);
    begins(&mut other, false);
    let mine = BEGAN.replace("salt", "pepper");
    writes(&mut other, &mine);
    cancels(&mut one);
    begins(&mut one, false);
    restores(&mut one);
    assert!(one.host().kept::<Vec<u8>>(&record).is_none());
    hears_the_change(&mut other, &record);
    assert_eq!(field(&other), Some(mine));
}

#[test]
fn what_is_written_as_a_conversation_closes_is_shown_to_be_copied() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = opened();
        cx.simulate_touch(touch);
        let draft = format!("draft-{}", place());
        cx.simulate_input(&format!("{draft}/editor"), "See you at noon");
        cx.run_until_parked();
        *talk.access.borrow_mut() = Some(Access {
            posting: Posting::Closed,
            ..Access::OPEN
        });
        moved(&mut cx);
        assert!(cx.find("chat-room-write-refusal").is_some());
        assert!(cx.field_text(&format!("{draft}/editor")).is_none());
        assert!(cx.has_text("See you at noon"), "{:?}", cx.texts());
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        cx.simulate_click(&format!("{draft}/copy-written"));
        cx.run_until_parked();
        assert_eq!(cx.answers(), [(1, words::WRITTEN_COPIED.said())]);
        let copied = cx.host().requests::<ClipboardWrite>();
        assert_eq!(copied, ["See you at noon"]);
    }
}
