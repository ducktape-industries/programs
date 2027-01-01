//! What an agent drew on the canvas somebody has open, as it is said there and taken back.
use canvas_contract::{Contract, Drawn, Edit, Op, PROGRAM, Query as Asks, Reply as Told};
use view::methods::{Submit, Submitted};

use super::*;

const ADA: u64 = 24;

type Newest = Rc<RefCell<Option<Edit>>>;

fn button(edit: u64) -> Edit {
    Edit {
        edit,
        canvas: MAIN.to_owned(),
        by: ADA,
        at: 0,
        said: Some("a button under the card".to_owned()),
        nodes: vec!["d1".to_owned()],
        taken_back: None,
    }
}

/// The canvas at `MAIN` on the screen, whose newest draw is what the cell holds.
fn drawn_on(newest: Option<Edit>) -> (TestAppContext, Newest) {
    let newest = Rc::new(RefCell::new(newest));
    let mut cx = TestAppContext::new();
    holds(&mut cx, MAIN, Some(framed()));
    let held = newest.clone();
    cx.host().handle::<Query<Contract>>(move |asked| {
        let Asks::Edits { canvas, .. } = asked else {
            panic!("unexpected query: {asked:?}");
        };
        assert_eq!(canvas, MAIN);
        Ok(Told::Edits(PageResponse {
            height: 1,
            items: held.borrow().iter().cloned().collect(),
            next: None,
        }))
    });
    cx.host().handle::<Query<identity_role::Contract>>(|query| {
        let ada = identity_role::Profile {
            number: ADA,
            name: "Ada".into(),
            kind: identity_role::Kind::User,
        };
        let answer = identity_role::mock::found(&[ada.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected query: {query:?}")))
    });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(MAIN.to_owned());
    cx.run_until_parked();
    laid_out(&mut cx);
    (cx, newest)
}

fn lands(cx: &mut TestAppContext, newest: &Newest, edit: Edit) {
    newest.replace(Some(edit));
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
}

const SAID: &str = "Ada: a button under the card";

#[test]
fn a_draw_that_lands_while_the_canvas_is_open_is_said_and_one_from_before_is_not() {
    let (mut cx, newest) = drawn_on(Some(button(1)));
    assert!(cx.find("canvas/drew").is_none(), "{:?}", cx.texts());
    lands(&mut cx, &newest, button(2));
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    cx.simulate_click("canvas/shut");
    cx.run_until_parked();
    assert!(cx.find("canvas/drew").is_none(), "{:?}", cx.texts());
    lands(&mut cx, &newest, button(3));
    assert!(cx.has_text(SAID), "the next one is said again");
}

#[test]
fn a_press_takes_that_very_draw_back_and_nothing_is_said_of_it_after() {
    let (mut cx, newest) = drawn_on(None);
    lands(&mut cx, &newest, button(7));
    cx.host().handle::<Submit<Contract>>(|_| {
        let drawn = Drawn {
            edit: None,
            link: String::new(),
            stands: String::new(),
            faults: Vec::new(),
        };
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 0,
            output: abi::encode(&drawn),
        })
    });
    cx.simulate_click("canvas/take-back");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Contract>>();
    assert_eq!(sent, [Op::TakeBack { edit: 7 }], "sent to {PROGRAM}");
    let taken_back = Some(ADA);
    lands(
        &mut cx,
        &newest,
        Edit {
            taken_back,
            ..button(7)
        },
    );
    assert!(cx.find("canvas/drew").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_draw_that_cannot_be_taken_back_says_why_in_its_place() {
    let (mut cx, newest) = drawn_on(None);
    lands(&mut cx, &newest, button(7));
    refuses(&cx);
    cx.simulate_click("canvas/take-back");
    cx.run_until_parked();
    assert!(!cx.has_text(SAID), "{:?}", cx.texts());
    let texts = cx.texts().concat().to_lowercase();
    assert!(texts.contains("too old to take back"), "{texts}");
}

fn refuses(cx: &TestAppContext) {
    cx.host().handle::<Submit<Contract>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: Error::new("not_found", "this draw is too old to take back"),
        })
    });
}

#[test]
fn a_late_refusal_does_not_speak_for_the_draw_that_came_after() {
    let (mut cx, newest) = drawn_on(None);
    lands(&mut cx, &newest, button(7));
    cx.host().never::<Submit<Contract>>();
    cx.simulate_click("canvas/take-back");
    cx.run_until_parked();
    lands(&mut cx, &newest, button(9));
    refuses(&cx);
    cx.host().answer_held::<Submit<Contract>>();
    cx.run_until_parked();
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    cx.simulate_click("canvas/take-back");
    cx.run_until_parked();
    let asked = cx.host().requests::<Submit<Contract>>();
    assert_eq!(asked, [Op::TakeBack { edit: 7 }, Op::TakeBack { edit: 9 }]);
}

#[test]
fn saying_what_was_drawn_never_moves_the_paper_under_the_hand() {
    for (touch, width, desk) in [
        (false, 1440., false),
        (true, 390., false),
        (false, 1440., true),
    ] {
        let (mut cx, newest) = drawn_on(None);
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        let paper = match desk {
            true => {
                super::edits::goes_to_the_desk(&mut cx);
                "canvas/desk-paper"
            }
            false => aloud::DRAWN,
        };
        let room = |cx: &TestAppContext| {
            view::testing::laid::laid_within(cx.root(), cx.styles(), (width, 844.))
                .place(paper)
                .unwrap()
        };
        let before = room(&cx);
        lands(&mut cx, &newest, button(2));
        assert!(cx.has_text(SAID));
        assert_eq!(room(&cx), before);
        cx.simulate_click("canvas/shut");
        cx.run_until_parked();
        assert_eq!(room(&cx), before);
    }
}

#[test]
fn a_phone_gives_the_bar_to_the_draw_and_the_whole_reason_it_must_stand() {
    let (mut cx, newest) = drawn_on(None);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.find("canvas/next").is_some());
    let name = view::testing::cut(cx.node("canvas/name"), cx.styles());
    assert_eq!(
        name.len(),
        1,
        "a long name ends on its line, and no line of it is hidden"
    );
    lands(&mut cx, &newest, button(7));
    let readable = |cx: &TestAppContext, id: &str| {
        let drawn = view::testing::laid::laid_within(cx.root(), cx.styles(), (390., 844.));
        let room = drawn.place(id).unwrap();
        assert!(room.width() >= 200., "{room:?}");
        assert_eq!(cx.style(id).overflow.y, Some(wire::gpui::Overflow::Scroll));
        assert!(cx.find("canvas/next").is_none());
        assert!(view::testing::cut(cx.node(id), cx.styles()).is_empty());
    };
    readable(&cx, "canvas/change");
    refuses(&cx);
    cx.simulate_click("canvas/take-back");
    cx.run_until_parked();
    readable(&cx, "canvas/refusal");
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert!(view::testing::cut(cx.node("canvas/refusal"), cx.styles()).is_empty());
    cx.simulate_click("canvas/shut");
    cx.run_until_parked();
    assert!(cx.find("canvas/next").is_some());
    assert!(cx.find("canvas/refusal").is_none());
}
