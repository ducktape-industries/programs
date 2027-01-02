//! Cross the two orderings of an answer and a replay with changes from a second author.
mod by_hand;
mod by_keys;
mod controls;
mod in_line;
mod kept;
mod large;
mod parts;
mod two_writers;

use super::*;
use sketch::{Action, Area, Cell, Change, Object, Packet, Reason, Snapshot};

const OF_THE_BOARD: &str = "control-ellipsis";
const OF_WHAT_IS_CHOSEN: &str = "more-chosen";

/// The menu `button` drops in a wide pane, open and placed beside it.
fn opens_a_menu(cx: &mut TestAppContext, button: &str) {
    cx.simulate_press_over("paper", button);
    cx.run_until_parked();
    cx.simulate_bounds(&format!("{button}-anchor"), (300., 400.), (28., 28.));
    cx.run_until_parked();
}
fn picks_from_a_menu(cx: &mut TestAppContext, button: &str, act: &str) {
    opens_a_menu(cx, button);
    cx.simulate_press_over("paper", &format!("sketch-menu/{act}"));
    cx.run_until_parked();
}
fn names_shown(cx: &TestAppContext) -> Vec<String> {
    cx.host().requests::<HostTitle>()
}
fn rect() -> Batch {
    let p = Point::default();
    Gesture {
        drag: Drag::Box(Kind::Rectangle),
        since: 0,
        start: p,
        at: p,
    }
    .release(&Default::default(), &[], Editor::default().default_size())
}
fn commit(by: u64, key: &str, n: u64) -> Packet {
    let change = Change {
        number: n,
        request: key.into(),
        reason: Reason::Edit,
        by,
        objects: 1,
        title: None,
    };
    let cells = [
        Value::Life(true),
        Value::Area(Area::default()),
        Value::Text(String::new()),
    ]
    .into_iter()
    .map(|value| Cell {
        value,
        version: n,
        origin: n,
    })
    .collect();
    let object = Object {
        id: n,
        cells,
        points: 0,
        kind: Kind::Rectangle,
    };
    Packet {
        change,
        first: 0,
        objects: vec![Snapshot {
            object,
            ink: vec![],
            detached: vec![],
        }],
    }
}
#[test]
fn the_board_in_a_change_link_is_the_same_item() {
    assert_eq!(
        Route::parse("/7/change/6"),
        Route {
            board: Some(7),
            names: Some(Address::Change {
                board: 7,
                change: 6
            })
        }
    );
    assert_eq!(Route::parse("7"), Route::board(7));
    assert_eq!(Route::parse("7/one-day/3"), Route::board(7));
}
#[test]
fn a_board_opened_has_no_title_until_its_own_is_read() {
    let (cx, _) = open(false, true);
    assert_eq!(cx.host().requests::<HostTitle>(), ["", "Delivery"]);
}
#[test]
fn pen_returns_to_start_but_cancel_publishes_nothing() {
    let a = Point::default();
    let b = Point { x: 1, y: 1 };
    let mut editor = Editor::default();
    let gesture = || Gesture {
        drag: Drag::Ink(vec![a, b, a]),
        since: 0,
        start: a,
        at: a,
    };
    editor.hand.gesture = Some(gesture());
    editor.cancel();
    assert!(editor.hand.gesture.is_none());
    assert!(editor.paper.pending.is_empty());
    let batch = gesture().release(&editor.paper.scene, &[], editor.default_size());
    let Action::Add { points, .. } = &batch.actions[0] else {
        panic!()
    };
    assert_eq!(points, &[a, b, a]);
}
#[test]
fn a_waiting_question_resolves_only_its_own_object_and_edits_do_not_double_draw() {
    for answer_first in [false, true] {
        let mut p = Paper::default();
        let selection = p.stage("a".into(), rect(), 0);
        let temp = *selection.first().unwrap();
        let mut question = p.freeze(selection, 0);
        let mut text = Batch::default();
        text.actions.push(Action::Set {
            object: temp,
            since: 0,
            values: vec![Value::Text("hello".into())],
        });
        p.stage("b".into(), text, 0);
        assert_eq!(p.ready(8, Default::default()).len(), 1);
        if answer_first {
            p.pending[0].status = Status::Applied;
        }
        assert!(p.install(2, 0, vec![commit(3, "a", 1)]).is_empty());
        assert_eq!(p.scene.objects.len(), 2);
        assert!(!question.waiting.is_empty());
        let settled = p.install(2, 1, vec![commit(2, "a", 2)]);
        question.settle(&settled[0]);
        assert_eq!(p.scene.objects.len(), 2);
        assert_eq!(p.scene.objects[&2].text(), "hello");
        assert!(question.waiting.is_empty());
        assert_eq!(question.ids, Selection::from([2]));
        assert_eq!(question.newest(), 2);
        let sends = p.ready(8, Default::default());
        let pending::Step::Send(sketch::Op::Edit { edit, .. }) = &sends[0].1 else {
            panic!()
        };
        assert!(matches!(
            edit.actions[0],
            Action::Set {
                object: 2,
                since: 2,
                ..
            }
        ));
    }
}
#[test]
fn a_refusal_stops_only_dependent_drafts_and_never_expands_to_the_whole_board() {
    let mut p = Paper::default();
    let ids = p.stage("one".into(), rect(), 0);
    let mut ask = p.freeze(ids.clone(), 0);
    p.stage("erase".into(), Batch::delete(&ids, 0), 0);
    p.stage("elsewhere".into(), rect(), 0);
    assert_eq!(p.ready(8, Default::default()).len(), 2);
    let rejected = p.reject("one");
    assert_eq!(rejected.len(), 2);
    for (s, _) in rejected {
        ask.settle(&s);
    }
    assert!(ask.failed);
    assert_eq!(ask.ids, ids);
    assert_eq!(p.pending.len(), 1);
    assert_eq!(p.pending[0].request, "elsewhere");
    assert_eq!(p.scene.objects.len(), 1);
}

use sketch::{PageResponse, Query as Read, Reply};
use view::{
    methods::{
        ChainHeads, Framing, FramingGiven, HostMethods, HostRandom, HostRoute, HostSession,
        HostTitle, Query as Asked, Session as Identity,
    },
    testing::TestAppContext,
};

fn open(inline: bool, cancel: bool) -> (TestAppContext, Entity<Sketches>) {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stream::<FramingGiven>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<HostMethods>(move |_| {
        Ok(Hosted {
            level: if cancel {
                view::wire::PRESS_CANCEL_LEVEL
            } else {
                view::wire::PRESS_CANCEL_LEVEL - 1
            },
            kinds: match cancel {
                true => vec![<HostNavigate as view::methods::Method>::KIND.to_owned()],
                false => vec![],
            },
        })
    });
    cx.host().handle::<Asked<sketch::Sketch>>(|query| {
        Ok(match query {
            Read::Board { board, .. } => Reply::Board(Some(Head {
                board: Board {
                    id: board,
                    title: "Delivery".into(),
                    titled: 0,
                    title_origin: 0,
                    last: 0,
                    change: 0,
                },
                cursor: Default::default(),
            })),
            Read::Receipt { .. } => Reply::Receipt(None),
            Read::Objects { .. } => Reply::Objects(PageResponse {
                items: vec![],
                height: 1,
                next: None,
            }),
            Read::Mine { .. } => Reply::Boards(PageResponse {
                items: vec![],
                height: 1,
                next: None,
            }),
            other => panic!("unexpected query {other:?}"),
        })
    });
    cx.host().handle::<Submit<sketch::Sketch>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 1,
        })
    });
    cx.host().fills(questions_trait::NAME, Some("talks"));
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "example#0a1b2c3d".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.host().stream::<FramingGiven>().send(Framing {
        given: view::Given {
            inline,
            ..view::Given::default()
        }
        .to_bytes(),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
    (cx, entity)
}
#[test]
fn touch_lifting_at_start_and_cancelling_at_start_are_different() {
    let (mut cx, _) = open(false, true);
    cx.simulate_touch(true);
    cx.simulate_click("Draw (D)");
    for cancelled in [true, false] {
        cx.simulate_aux_click("paper");
        cx.simulate_mouse_move(
            "paper",
            MouseMoveEvent {
                position: view::Point {
                    x: px(17.),
                    y: px(21.),
                },
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            },
        );
        if cancelled {
            cx.simulate_press_cancel("paper");
        } else {
            cx.simulate_mouse_up(
                "paper",
                MouseUpEvent {
                    button: MouseButton::Left,
                    ..Default::default()
                },
            );
        }
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<Submit<sketch::Sketch>>().len(),
            usize::from(!cancelled)
        );
    }
}
#[test]
fn a_press_on_the_paper_is_its_own_so_a_drag_marks_no_words() {
    for touch in [false, true] {
        let (mut cx, _) = open(false, true);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.interactivity("paper").consumes_click, "touch: {touch}");
    }
}
#[test]
fn a_board_filling_a_phone_has_its_name_and_back_in_a_title_row_and_a_framed_one_has_none() {
    let (mut cx, _) = open(false, true);
    assert!(
        cx.find("sketch-page").is_none(),
        "a window has its own title"
    );
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("sketch-page-title").is_some());
    assert!(cx.has_text("Delivery"), "{:?}", cx.texts());
    cx.simulate_click("Rename board");
    cx.run_until_parked();
    assert!(cx.find("label").is_some(), "the name is typed on the board");
    cx.simulate_click("sketch-page-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Back),
        "the board a link landed on is the phone's to leave"
    );
    cx.simulate_click("sketch-page-list");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Replace(Vec::new())),
        "and My boards is one press away"
    );
    assert!(cx.has_text("My boards"), "{:?}", cx.texts());
    let (mut framed, _) = open(true, true);
    framed.simulate_touch(true);
    framed.run_until_parked();
    assert!(framed.find("sketch-page").is_none());
}
#[test]
fn my_boards_over_a_board_a_link_landed_on_shows_my_boards() {
    let (mut cx, _) = open(false, true);
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "boards");
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Visit(Vec::new()))
    );
}
#[test]
fn a_frame_is_passive_until_chosen_and_an_older_phone_can_tap() {
    let (mut cx, editor) = open(true, false);
    cx.simulate_touch(true);
    cx.update(&editor, |v, _, _| assert!(!v.editable()));
    assert!(cx.host().requests::<Submit<sketch::Sketch>>().is_empty());
    cx.simulate_click("Edit here");
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "r");
    cx.update(&editor, |v, _, _| {
        assert!(v.editable());
        assert!(v.editor.hand.tool == Tool::Draw(Kind::Rectangle));
        assert!(!v.session.cancel);
    });
    cx.simulate_click("paper");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<sketch::Sketch>>().len(), 1);
}
#[test]
fn a_board_copies_its_own_link_on_a_phone_and_in_a_page_and_leaves_it_to_a_computers_window() {
    let (mut cx, _) = open(false, true);
    assert!(cx.find("control-link").is_none());
    cx.simulate_touch(true);
    assert!(cx.find("control-link").is_some());
    let (mut cx, _) = open(true, true);
    cx.simulate_click("Edit here");
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("control-link");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>().len(), 1);
    assert_eq!(cx.answers(), [(1, "Board link copied")]);
    let named = cx.interactivity("control-link").aria.label.as_deref();
    assert_eq!(named, Some("Copy board link"));
}
#[test]
fn ask_agent_is_offered_only_where_questions_are_taken() {
    let (mut cx, _) = open(false, true);
    assert!(cx.find("ask").is_some(), "{:?}", cx.texts());
    cx.host().fills(questions_trait::NAME, None);
    cx.run_until_parked();
    assert!(cx.find("ask").is_none(), "{:?}", cx.texts());
}
#[test]
fn asking_about_an_unresolved_shape_never_sends_a_board_wide_request() {
    let (mut cx, editor) = open(false, true);
    cx.host().handle::<Asked<agents_trait::Asked>>(|_| {
        Ok(agents_trait::Reply::Askable(agents_trait::PageRows {
            next: None,
            items: vec![agents_trait::AskableAgent {
                agent: 2,
                name: "helper".into(),
            }],
        }))
    });
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.update(&editor, |v, _, cx| {
        v.commit(rect(), cx);
        v.compose(cx);
        v.editor.selected.clear();
    });
    cx.run_until_parked();
    cx.simulate_input("question", "Name this box");
    cx.simulate_click("Send");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<questions_trait::Asked>>()
            .is_empty()
    );
    cx.update(&editor, |v, _, cx| {
        let request = v.editor.paper.pending[0].request.clone();
        let settled = v.editor.paper.install(1, 0, vec![commit(1, &request, 1)]);
        v.editor.settled(&settled[0]);
        v.send_when_ready((1, 7), cx);
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<questions_trait::Asked>>();
    assert_eq!(sent.len(), 1);
    let questions_trait::Op::Ask { agent, blocks, .. } = &sent[0] else {
        panic!("it asks: {:?}", sent[0])
    };
    assert_eq!(*agent, 2);
    let [asks, about] = &blocks[..] else {
        panic!("her words and the link alone: {blocks:?}")
    };
    assert!(format!("{asks:?}").contains("Name this box"));
    let link = "duck://example-0a1b2c3d/@ducktape-industries/sketch/7/change/1/objects/1";
    assert!(format!("{about:?}").contains(link), "{about:?}");
}

#[test]
fn a_board_opens_a_page_at_a_time_and_an_opening_that_breaks_off_leaves_nothing_drawn() {
    use std::{cell::Cell as Flag, rc::Rc};
    #[derive(Clone, Copy)]
    enum Rest {
        Breaks,
        IsHeld,
        Lands,
    }
    let mut cx = TestAppContext::new();
    let rest = Rc::new(Flag::new(Rest::Breaks));
    let answered = rest.clone();
    let _ = cx.host().stand::<sketch::Sketch>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    let answer = move |query| {
        let rows = |id: u64, next: Option<Vec<u8>>| {
            Ok(Reply::Objects(PageResponse {
                height: 1,
                items: commit(1, "drawn", id).objects,
                next,
            }))
        };
        Some(match query {
            Read::Board { board, .. } => Ok(Reply::Board(Some(Head {
                board: Board {
                    id: board,
                    title: "Wide".into(),
                    titled: 0,
                    title_origin: 0,
                    last: 2,
                    change: 1,
                },
                cursor: Default::default(),
            }))),
            Read::Objects { page, .. } => {
                assert_eq!(page.limit, Some(100));
                match page.after {
                    None => rows(1, Some(b"on".to_vec())),
                    Some(_) => match answered.get() {
                        Rest::Breaks => Err(Error::new("unavailable", "the node is gone")),
                        Rest::IsHeld => return None,
                        Rest::Lands => rows(2, None),
                    },
                }
            }
            other => panic!("unexpected query {other:?}"),
        })
    };
    cx.host().handle_or_hold::<Asked<sketch::Sketch>>(answer);
    cx.host().fills(questions_trait::NAME, Some("talks"));
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "example#0a1b2c3d".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(cx.has_text("the node is gone"), "{:?}", cx.texts());
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.paper.scene.order, Vec::<u64>::new());
    });
    cx.simulate_bounds("paper-bounds", (0., 0.), (390., 700.));
    rest.set(Rest::IsHeld);
    cx.simulate_click("retry");
    cx.run_until_parked();
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.paper.scene.order, [1]);
    });
    assert!(
        cx.is_reading("Opening drawing"),
        "a part the paper shows whole waits for the rest: {:?}",
        cx.texts()
    );
    rest.set(Rest::Lands);
    cx.host().answer_held::<Asked<sketch::Sketch>>();
    cx.run_until_parked();
    assert!(!cx.is_reading("Opening drawing"), "{:?}", cx.texts());
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.paper.scene.order, [1, 2]);
        let whole = v.editor.paper.scene.whole().unwrap();
        assert!(v.editor.lens.shows(whole));
        assert_eq!(v.editor.number(), 1);
    });
}

#[test]
fn the_opening_cut_a_pushed_head_and_a_reconnect_each_replay_only_the_gap() {
    use std::{cell::Cell as Counter, rc::Rc};
    let mut cx = TestAppContext::new();
    let landed = Rc::new(Counter::new(1));
    let number = landed.clone();
    let node = cx.host().stand::<sketch::Sketch>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<Asked<sketch::Sketch>>(move |query| {
        Ok(match query {
            Read::Board { board, .. } => {
                let n = number.get();
                Reply::Board(Some(Head {
                    board: Board {
                        id: board,
                        title: "Cut".into(),
                        titled: 0,
                        title_origin: 0,
                        last: 1,
                        change: n,
                    },
                    cursor: Default::default(),
                }))
            }
            Read::Objects {
                find: sketch::Find::Drawing { through },
                ..
            } => {
                assert_eq!(through, 1);
                number.set(2);
                Reply::Objects(PageResponse {
                    height: 1,
                    items: commit(4, "before", 1).objects,
                    next: None,
                })
            }
            Read::Changes {
                since,
                through,
                details: true,
                ..
            } => {
                assert_eq!(since + 1, through);
                Reply::Changes(PageResponse {
                    height: through,
                    items: vec![commit(4, "agent", through)],
                    next: None,
                })
            }
            Read::Mine { .. } => Reply::Boards(PageResponse {
                items: vec![],
                height: 1,
                next: None,
            }),
            other => panic!("unexpected query {other:?}"),
        })
    });
    cx.host().fills(questions_trait::NAME, Some("talks"));
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "example#0a1b2c3d".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(node.standing(), 1);
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.number(), 2);
        assert_eq!(v.editor.paper.scene.order, [1, 2]);
    });
    landed.set(3);
    node.moved();
    cx.run_until_parked();
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.number(), 3);
        assert_eq!(v.editor.paper.scene.order, [1, 2, 3]);
    });
    landed.set(4);
    cx.host().stream::<Changes<sketch::Sketch>>().send(None);
    cx.run_until_parked();
    cx.update(&entity, |v, _, _| {
        assert_eq!(v.editor.number(), 4);
        assert_eq!(v.editor.paper.scene.order, [1, 2, 3, 4]);
    });
    assert!(cx.host().requests::<Submit<sketch::Sketch>>().is_empty());
}
#[test]
fn zoom_keeps_the_pointer_fixed_and_hit_testing_uses_the_resized_ink() {
    let mut c = scene::Camera::default();
    let point = Point { x: -15, y: 95 };
    let before = c.screen(point);
    c.zoom(before, 2.);
    assert_eq!(before, c.screen(point));
    let mut scene = scene::Scene::default();
    let mut row = commit(1, "pen", 1).objects.pop().unwrap();
    row.object.kind = Kind::Stroke;
    row.object.write(Cell {
        value: Value::Area(Area {
            origin: point,
            width: 100,
            height: 200,
        }),
        version: 2,
        origin: 2,
    });
    row.ink = vec![Point::default(), Point { x: 1, y: 1 }];
    scene.apply([row]);
    assert_eq!(scene.hit(Point { x: 35, y: 195 }, 1), Some(1));
    assert_eq!(scene.hit(Point { x: 35, y: 170 }, 1), None);
}
fn tip(height: u64) -> view::methods::Head {
    view::methods::Head {
        height,
        ..Default::default()
    }
}
#[test]
fn doubt_ends_once_the_head_passes_its_last_height_for_an_edit_and_for_a_new_board() {
    let (mut cx, editor) = open(false, true);
    cx.update(&editor, |v, _, cx| v.commit(rect(), cx));
    cx.run_until_parked();
    let heads = cx.host().stream::<ChainHeads>();
    heads.send(tip(1));
    cx.run_until_parked();
    cx.update(&editor, |v, _, _| {
        assert_eq!(v.editor.paper.pending.len(), 1);
        assert!(v.editor.rejected.is_empty());
    });
    heads.send(tip(2));
    cx.run_until_parked();
    cx.update(&editor, |v, _, cx| {
        assert!(v.editor.paper.pending.is_empty());
        assert_eq!(
            v.editor.rejected[0].1,
            say!(this_change_didnt_reach_network)
        );
        v.open(Route::default(), cx);
        v.create(cx);
        assert!(!v.can_create());
    });
    cx.run_until_parked();
    heads.send(tip(3));
    cx.run_until_parked();
    cx.update(&editor, |v, _, _| {
        assert!(v.can_create());
        assert!(matches!(&v.creating, Creating::Refused(why) if why == say!(this_change_didnt_reach_network)));
    });
    assert_eq!(cx.host().requests::<Submit<sketch::Sketch>>().len(), 2);
}
#[test]
fn an_edit_in_doubt_is_asked_after_at_a_change_of_the_boards_and_at_no_other_block() {
    let (mut cx, editor) = open(false, true);
    let heads = cx.host().stream::<ChainHeads>();
    let boards = cx.host().stream::<Changes<sketch::Sketch>>();
    cx.update(&editor, |v, _, cx| v.commit(rect(), cx));
    cx.run_until_parked();
    let receipts = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Asked<sketch::Sketch>>();
        let receipts = asked.iter().filter(|q| matches!(q, Read::Receipt { .. }));
        receipts.count()
    };
    let at_once = receipts(&cx);
    heads.send(tip(1));
    cx.run_until_parked();
    assert_eq!(receipts(&cx), at_once);
    boards.send(Some(view::methods::Change {
        height: 1,
        keys: Vec::new(),
    }));
    cx.run_until_parked();
    assert_eq!(receipts(&cx), at_once + 1);
    cx.update(&editor, |v, _, _| {
        assert_eq!(v.editor.paper.pending.len(), 1);
        assert!(v.editor.rejected.is_empty());
    });
}
#[test]
fn a_question_that_got_no_answer_leaves_the_edit_in_doubt_and_the_next_block_asks_again() {
    use view::methods::refusal;
    let (mut cx, editor) = open(false, true);
    let heads = cx.host().stream::<ChainHeads>();
    cx.update(&editor, |v, _, cx| v.commit(rect(), cx));
    cx.run_until_parked();
    let waits = |cx: &mut TestAppContext| {
        cx.update(&editor, |v, _, _| {
            assert!(v.editor.rejected.is_empty());
            v.editor.paper.pending.len()
        })
    };
    cx.host()
        .refuse::<Asked<sketch::Sketch>>(refusal::NODE_FAILED, "the connection went");
    for height in [2, 3] {
        heads.send(tip(height));
        cx.run_until_parked();
        assert_eq!(waits(&mut cx), 1, "nothing was heard of it at {height}");
    }
    cx.host()
        .refuse::<Asked<sketch::Sketch>>("unauthorized", "This board is closed.");
    heads.send(tip(4));
    cx.run_until_parked();
    cx.update(&editor, |v, _, _| {
        assert!(v.editor.paper.pending.is_empty());
        assert_eq!(v.editor.rejected[0].1, "This board is closed.");
    });
}
#[test]
fn a_board_is_a_place_of_the_windows_history_and_the_shelf_is_returned_to() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().fills(questions_trait::NAME, Some("talks"));
    cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"7".to_vec())));
    cx.host().stream::<HostReturn>().send(Vec::new());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
}
fn painted(id: u64, kind: Kind, values: Vec<Value>, ink: Vec<Point>) -> Snapshot {
    let cells = std::iter::once(Value::Life(true))
        .chain(values)
        .map(|value| Cell {
            value,
            version: 1,
            origin: 1,
        })
        .collect();
    Snapshot {
        object: Object {
            id,
            kind,
            points: ink.len() as u64,
            cells,
        },
        ink,
        detached: vec![],
    }
}
fn at(x: i32, y: i32, width: u32, height: u32) -> Value {
    Value::Area(Area {
        origin: Point { x, y },
        width,
        height,
    })
}
fn side(id: u64, side: sketch::Side) -> sketch::End {
    sketch::End::Bound {
        target: sketch::Target::Object(id),
        side,
    }
}
fn drawing() -> Vec<Snapshot> {
    use sketch::{Color, Side};
    let wave = (0..48)
        .map(|i| {
            let t = i as f32 / 47.;
            Point {
                x: (t * 260.) as i32,
                y: 35 + ((t * 11.).sin() * 30.) as i32 + i % 3,
            }
        })
        .collect();
    vec![
        painted(
            1,
            Kind::Rectangle,
            vec![at(0, 0, 220, 120), Value::Text("Request comes in".into())],
            vec![],
        ),
        painted(
            2,
            Kind::Ellipse,
            vec![
                at(380, 0, 220, 120),
                Value::Text("Agent reads the board".into()),
                Value::Fill(Some(Color::Green)),
            ],
            vec![],
        ),
        painted(
            3,
            Kind::Diamond,
            vec![
                at(390, 200, 200, 140),
                Value::Text("Approved?".into()),
                Value::Color(Color::Red),
            ],
            vec![],
        ),
        painted(
            4,
            Kind::Note,
            vec![
                at(0, 200, 220, 140),
                Value::Text("Ship the board\nto Pages".into()),
            ],
            vec![],
        ),
        painted(
            5,
            Kind::Arrow,
            vec![
                Value::Start(side(1, Side::Right)),
                Value::End(side(2, Side::Left)),
            ],
            vec![],
        ),
        painted(
            6,
            Kind::Line,
            vec![
                Value::Start(side(2, Side::Bottom)),
                Value::End(side(3, Side::Top)),
            ],
            vec![],
        ),
        painted(7, Kind::Stroke, vec![at(0, 400, 260, 70)], wave),
        painted(
            8,
            Kind::Text,
            vec![
                at(390, 420, 200, 40),
                Value::Text("Hand-written note".into()),
            ],
            vec![],
        ),
    ]
}
fn styled() -> Vec<Snapshot> {
    use sketch::{Color, Dash, Font, Shade};
    let shape = |id, kind, x, y, values: Vec<Value>| {
        let mut all = vec![at(x, y, 160, 100)];
        all.extend(values);
        painted(id, kind, all, vec![])
    };
    vec![
        shape(
            9,
            Kind::Rectangle,
            700,
            0,
            vec![
                Value::Dash(Dash::Dashed),
                Value::Color(Color::Blue),
                Value::Weight(2),
            ],
        ),
        shape(
            10,
            Kind::Ellipse,
            700,
            160,
            vec![
                Value::Dash(Dash::Dotted),
                Value::Fill(Some(Color::Orange)),
                Value::Shade(Shade::Pattern),
                Value::Color(Color::Orange),
            ],
        ),
        shape(
            11,
            Kind::Rectangle,
            700,
            320,
            vec![
                Value::Rotation(20_000),
                Value::Fill(Some(Color::LightViolet)),
                Value::Shade(Shade::Solid),
                Value::Color(Color::LightViolet),
                Value::Weight(3),
                Value::Text("Turned".into()),
            ],
        ),
        shape(
            12,
            Kind::Text,
            900,
            0,
            vec![
                Value::Font(Font::Mono),
                Value::Size(3),
                Value::Text("Mono, large".into()),
            ],
        ),
    ]
}
fn shown(state: &str) -> TestAppContext {
    let (device, what) = state.split_once('/').unwrap();
    let size = if device == "phone" {
        (390., 844.)
    } else {
        (1100., 760.)
    };
    let objects = if what == "empty" { vec![] } else { drawing() };
    let mut cx = TestAppContext::new();
    let _ = cx.host().stream::<FramingGiven>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<HostMethods>(move |_| {
        Ok(Hosted {
            level: view::wire::PRESS_CANCEL_LEVEL,
            kinds: vec![],
        })
    });
    cx.host().handle::<Asked<sketch::Sketch>>(move |query| {
        Ok(match query {
            Read::Board { board, .. } => Reply::Board(Some(Head {
                board: Board {
                    id: board,
                    title: "Delivery flow".into(),
                    titled: 0,
                    title_origin: 0,
                    last: 1,
                    change: 1,
                },
                cursor: Default::default(),
            })),
            Read::Receipt { .. } => Reply::Receipt(None),
            Read::Objects { .. } => Reply::Objects(PageResponse {
                items: objects.clone(),
                height: 1,
                next: None,
            }),
            Read::Mine { .. } => Reply::Boards(PageResponse {
                items: vec![],
                height: 1,
                next: None,
            }),
            other => panic!("unexpected query {other:?}"),
        })
    });
    cx.host().fills(questions_trait::NAME, Some("talks"));
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "example#0a1b2c3d".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.host().stream::<FramingGiven>().send(Framing {
        given: view::Given::default().to_bytes(),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
    cx.simulate_resize(size.0, size.1);
    cx.simulate_bounds("paper-bounds", (0., 0.), (size.0, size.1));
    cx.run_until_parked();
    cx.update(&entity, |v, _, cx| {
        match what {
            "selected" => v.editor.selected = Selection::from([1]),
            "properties" => {
                v.editor.selected = Selection::from([2]);
                v.editor.panel = Panel::Style(ui::Part::Color);
            }
            "text" => v.label(Label::Object(1), cx),
            "more" => v.editor.panel = Panel::More(ui::Menu::of(ui::Whose::Board)),
            "styled" => {
                v.editor.paper.scene.apply(styled());
                v.editor.selected = Selection::from([11]);
            }
            _ => {}
        }
        v.editor.fit_to(None);
        cx.notify();
    });
    cx.run_until_parked();
    if what == "more" && device == "desktop" {
        cx.simulate_bounds("control-ellipsis-anchor", (196., 718.), (28., 28.));
        cx.run_until_parked();
    }
    cx
}
#[test]
fn a_press_on_the_paper_while_the_looks_are_open_closes_them_and_still_draws() {
    let (mut cx, editor) = open(false, true);
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "r");
    cx.run_until_parked();
    cx.simulate_press_over("paper", "style-color");
    cx.run_until_parked();
    assert!(cx.find("choices").is_some());
    cx.simulate_mouse_down(
        "paper",
        MouseDownEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        },
    );
    cx.simulate_mouse_up(
        "paper",
        MouseUpEvent {
            button: MouseButton::Left,
            ..Default::default()
        },
    );
    cx.run_until_parked();
    assert!(cx.find("choices").is_none());
    cx.update(&editor, |v, _, _| {
        assert!(
            v.editor.panel.typing().is_some(),
            "what it drew is typed into"
        );
    });
    assert_eq!(cx.host().requests::<Submit<sketch::Sketch>>().len(), 1);
}
#[test]
fn undo_pressed_while_an_edit_saves_undoes_that_edit_or_falls_with_it() {
    let (mut cx, editor) = open(false, true);
    cx.update(&editor, |v, _, cx| {
        v.commit(rect(), cx);
        let first = v.editor.paper.pending[0].request.clone();
        v.reverse(false, cx);
        v.commit(rect(), cx);
        let settled = v.editor.paper.install(1, 0, vec![commit(1, &first, 1)]);
        v.editor.settled(&settled[0]);
        v.flush((1, 7), cx);
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<sketch::Sketch>>();
    let reversed: Vec<_> = sent
        .iter()
        .filter_map(|op| match op {
            sketch::Op::Reverse { action, .. } => Some(action.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(reversed, vec![sketch::Reversal::Specific(1)]);
    cx.update(&editor, |v, _, cx| {
        v.commit(rect(), cx);
        let last = v.editor.paper.pending.last().unwrap().request.clone();
        v.reverse(false, cx);
        let before = v.editor.paper.pending.len();
        v.refused(Some((1, 7)), &last, Error::new("invalid", "no"), cx);
        assert_eq!(v.editor.paper.pending.len(), before - 2);
    });
}
#[test]
fn a_hollow_shape_is_hit_on_its_outline_and_a_turned_one_in_its_own_frame() {
    let mut scene = scene::Scene::default();
    scene.apply([
        painted(1, Kind::Rectangle, vec![at(0, 0, 100, 100)], vec![]),
        painted(
            2,
            Kind::Rectangle,
            vec![at(300, 0, 100, 100), Value::Fill(Some(sketch::Color::Red))],
            vec![],
        ),
        painted(
            3,
            Kind::Rectangle,
            vec![at(600, 0, 200, 20), Value::Rotation(90_000)],
            vec![],
        ),
    ]);
    assert_eq!(scene.hit(Point { x: 50, y: 50 }, 4), None);
    assert_eq!(scene.hit(Point { x: 1, y: 50 }, 4), Some(1));
    assert_eq!(scene.hit(Point { x: 350, y: 50 }, 4), Some(2));
    assert_eq!(scene.hit(Point { x: 711, y: -85 }, 4), Some(3));
    assert_eq!(scene.hit(Point { x: 610, y: 1 }, 4), None);
}
#[test]
fn a_colour_recolours_the_fill_and_one_size_sets_stroke_and_text() {
    let (mut cx, editor) = open(false, true);
    cx.update(&editor, |v, _, cx| {
        v.editor.paper.scene.apply(drawing());
        v.editor.selected = Selection::from([2]);
        v.style(vec![Value::Color(sketch::Color::Blue)], cx);
        v.style(vec![Value::Weight(4), Value::Size(4)], cx);
        let sets: Vec<&Vec<Value>> = v
            .editor
            .paper
            .pending
            .iter()
            .flat_map(|d| &d.batch.actions)
            .filter_map(|a| match a {
                Action::Put { values, .. } => Some(values),
                _ => None,
            })
            .collect();
        assert!(sets[0].contains(&Value::Fill(Some(sketch::Color::Blue))));
        assert!(sets[1].contains(&Value::Weight(4)) && sets[1].contains(&Value::Size(4)));
        assert!(v.editor.style.contains(&Value::Size(4)));
        assert!(!Kind::Line.takes(&Value::Shade(sketch::Shade::Semi)));
    });
}
#[test]
fn screens_of_the_board_as_drawn_today() {
    use view::testing::{Screen, export_screens};
    let mut screens = vec![];
    for (device, width, height, touch) in [("desktop", 1100, 760, false), ("phone", 390, 844, true)]
    {
        for what in [
            "empty",
            "board",
            "selected",
            "properties",
            "text",
            "styled",
            "more",
        ] {
            let name: &'static str = Box::leak(format!("{device}-{what}").into_boxed_str());
            let state: &'static str = Box::leak(format!("{device}/{what}").into_boxed_str());
            screens.push(Screen {
                name,
                state,
                width,
                height,
                touch,
            });
        }
    }
    export_screens("sketch/screens", &screens, shown);
}
