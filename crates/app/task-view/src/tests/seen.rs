//! A press on a picture a question came with, at a desktop's width and a phone's: it is seen whole over
//! Tasks, and whatever closes it leaves the question as it stood.
use view::methods::{
    ALL, FileSave, FileShrink, HostMethods, Hosted, LinkVisit, Method as _, SaveFile, ShrinkPicture,
};
use view::wire::FullBleed;
use view::wire::gpui::TouchPhase;

use super::answering::{
    LOCK, LOST, Talk, UNDO, hosting, in_parts, is_ticked, keeps_its_file, seen, shown_with,
};
use super::answers::is_busy;
use super::parts::a_block_moved_it;
use super::*;

const WHOLE: &str = "gallery/image";

fn hosting_with(names: &'static [&'static str]) -> TestAppContext {
    let cx = hosting(Some(in_parts(&[(UNDO, true), (LOCK, true)])));
    keeps_its_file(&cx);
    cx.host()
        .handle::<Talk>(move |query| shown_with(names, query));
    cx.host()
        .handle::<FileShrink>(|_| Ok(vec![[40, 90, 160, 255], [20, 30, 60, 255]]));
    cx
}

fn press_picture(cx: &mut TestAppContext, at: usize) {
    cx.simulate_press(&format!("asks-picture-{at}"));
    cx.run_until_parked();
}

fn has_its_room(cx: &mut TestAppContext) {
    cx.simulate_bounds("gallery/room", (0., 100.), (390., 400.));
    cx.run_until_parked();
}

fn sees_whole(names: &'static [&'static str], at: usize, touch: bool) -> TestAppContext {
    let mut cx = seen(hosting_with(names), touch);
    press_picture(&mut cx, at);
    has_its_room(&mut cx);
    cx
}

fn goes_by(cx: &TestAppContext, key: &str) -> Option<String> {
    cx.find(key)?;
    let motion = cx.interactivity(key).motion.as_ref()?;
    motion.moves.as_ref()?.name.clone()
}

fn on_the_card(cx: &TestAppContext, at: usize) -> Option<String> {
    goes_by(cx, &format!("asks-picture-{at}/stands"))
}

fn went_nowhere(cx: &TestAppContext) -> bool {
    cx.host().requests::<LinkVisit>().is_empty()
}

#[test]
fn a_press_opens_the_picture_out_of_its_card_and_leads_nowhere() {
    for touch in [false, true] {
        let mut cx = seen(hosting_with(&["undo.png"]), touch);
        let stood = on_the_card(&cx, 0);
        assert!(stood.is_some());
        press_picture(&mut cx, 0);
        assert_eq!(cx.style("gallery").opacity, Some(0.), "it has no room yet");
        assert_eq!(on_the_card(&cx, 0), stood, "it stays on the card meanwhile");
        assert!(cx.find(WHOLE).is_none());
        has_its_room(&mut cx);
        assert_ne!(cx.style("gallery").opacity, Some(0.));
        assert_eq!((on_the_card(&cx, 0), goes_by(&cx, WHOLE)), (None, stood));
        let halves = ShrinkPicture {
            blobs: vec![[9; 32]],
            columns: 1,
            rows: 2,
        };
        assert_eq!(cx.host().requests::<FileShrink>(), [halves]);
        let bled = cx.interactivity("gallery").full_bleed;
        assert_eq!(bled, Some(FullBleed { dark: true }));
        assert!(went_nowhere(&cx));
    }
}

#[test]
fn whichever_way_it_is_closed_the_question_stands_as_it_did() {
    let closes: [fn(&mut TestAppContext); 3] = [
        |cx| cx.simulate_press("gallery/close"),
        |cx| cx.simulate_dismiss("tasks-pictures"),
        TestAppContext::simulate_back,
    ];
    for close in closes {
        for touch in [false, true] {
            let mut cx = seen(hosting_with(&["undo.png"]), touch);
            press(&mut cx, "asks-part-1");
            let stood = on_the_card(&cx, 0);
            press_picture(&mut cx, 0);
            has_its_room(&mut cx);
            close(&mut cx);
            cx.run_until_parked();
            assert!(cx.find("gallery").is_none());
            assert_eq!(on_the_card(&cx, 0), stood);
            assert_eq!([0, 1].map(|part| is_ticked(&cx, part)), [true, false]);
            assert!(went_nowhere(&cx));
        }
    }
}

#[test]
fn what_takes_the_view_elsewhere_closes_it() {
    let leaves: [fn(&mut TestAppContext); 2] = [|cx| route(cx, "1111"), |cx| seat_as(cx, 21)];
    for leave in leaves {
        for touch in [false, true] {
            let mut cx = sees_whole(&["undo.png"], 0, touch);
            leave(&mut cx);
            assert!(cx.find("gallery").is_none());
        }
    }
}

#[test]
fn a_question_read_again_or_answered_elsewhere_leaves_its_picture_to_whoever_looks() {
    for touch in [false, true] {
        let mut cx = sees_whole(&["undo.png"], 0, touch);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Waits { .. } => Ok(Reply::Waits(page(Vec::new()))),
                query => answer(query, false),
            });
        a_block_moved_it(&mut cx);
        assert!(cx.find("asks").is_none());
        assert!(cx.find(WHOLE).is_some());
        cx.simulate_press("gallery/close");
        cx.run_until_parked();
        assert!(cx.find("gallery").is_none());
    }
}

#[test]
fn the_pictures_of_one_question_follow_each_other() {
    for touch in [false, true] {
        let mut cx = sees_whole(&["undo.png", "redo.png"], 0, touch);
        let first = goes_by(&cx, WHOLE);
        assert_eq!(on_the_card(&cx, 1), None, "only the one opened moves");
        match touch {
            true => {
                let across = [
                    (TouchPhase::Started, 0.),
                    (TouchPhase::Moved, -200.),
                    (TouchPhase::Ended, 0.),
                ];
                for (phase, by) in across {
                    cx.simulate_pan("gallery/stage", phase, by);
                }
                assert!(cx.has_text("2 of 2"));
            }
            false => {
                cx.simulate_press("gallery/next");
                cx.run_until_parked();
                assert!(cx.has_text("2 / 2"));
            }
        }
        let second = goes_by(&cx, WHOLE);
        assert!(second.is_some());
        assert_ne!(first, second);
        cx.simulate_press("gallery/close");
        cx.run_until_parked();
        let stand = [0, 1].map(|at| on_the_card(&cx, at));
        assert_eq!(stand, [first, second]);
    }
}

#[test]
fn its_download_is_seen_to_go_and_a_refusal_stands_until_it_is_asked_for_again() {
    for touch in [false, true] {
        let mut cx = sees_whole(&["undo.png", "redo.png"], 1, touch);
        cx.host().never::<FileSave>();
        cx.simulate_press("gallery/save");
        cx.run_until_parked();
        assert!(is_busy(&cx, "gallery/save"));
        let file = SaveFile {
            name: "redo.png".into(),
            blobs: vec![[9; 32]],
        };
        assert_eq!(cx.host().requests::<FileSave>(), [file]);
        cx.host()
            .refuse::<FileSave>("host_fault", "The disk is full.");
        cx.host().answer_held::<FileSave>();
        cx.run_until_parked();
        assert!(!is_busy(&cx, "gallery/save"));
        assert!(cx.find("gallery/unsaved").is_some());
        cx.host().handle::<FileSave>(|_| Ok(true));
        cx.simulate_press("gallery/save");
        cx.run_until_parked();
        assert!(cx.find("gallery/unsaved").is_none());
        assert_eq!(cx.answers().len(), 1, "{:?}", cx.answers());
    }
}

#[test]
fn a_picture_that_can_not_be_drawn_opens_where_it_was_asked_and_no_other_does() {
    for touch in [false, true] {
        let mut cx = sees_whole(&[LOST, "undo.png"], 1, touch);
        assert!(cx.find(WHOLE).is_some());
        assert!(!cx.has_text("1 of 2") && !cx.has_text("1 / 2"));
        cx.simulate_press("gallery/close");
        cx.run_until_parked();
        assert!(went_nowhere(&cx));
        press_picture(&mut cx, 0);
        assert!(cx.find("gallery").is_none());
        assert_eq!(cx.host().visited(LinkPlace::Beside), [ASKED_IN]);
    }
}

#[test]
fn an_app_that_reads_no_colours_shows_it_whole_too() {
    for touch in [false, true] {
        let cx = hosting_with(&["undo.png"]);
        cx.host().handle::<HostMethods>(|()| {
            let kinds = ALL.iter().filter(|kind| **kind != FileShrink::KIND);
            Ok(Hosted {
                level: 95,
                kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
            })
        });
        let mut cx = seen(cx, touch);
        press_picture(&mut cx, 0);
        has_its_room(&mut cx);
        assert!(cx.find(WHOLE).is_some());
        assert_eq!(cx.interactivity("gallery").full_bleed, None);
        assert!(cx.host().requests::<FileShrink>().is_empty());
    }
}
