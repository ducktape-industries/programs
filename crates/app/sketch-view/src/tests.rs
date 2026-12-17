//! Cross the two orderings of an answer and a replay with changes from a second author.
use super::*;
use sketch::{Area, Cell, Object, Packet, Reason, Snapshot};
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
            change: Some(6)
        }
    );
    assert_eq!(Route::parse("7").board, Some(7));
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
    editor.gesture = Some(gesture());
    editor.cancel();
    assert!(editor.gesture.is_none());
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
        text.set(temp, 0, vec![Value::Text("hello".into())]);
        p.stage("b".into(), text, 0);
        assert_eq!(p.ready(8).len(), 1);
        if answer_first {
            p.pending[0].status = Status::Applied;
        }
        assert!(p.install(2, vec![commit(3, "a", 1)]).is_empty());
        assert_eq!(p.scene.objects.len(), 2);
        assert!(!question.waiting.is_empty());
        let settled = p.install(2, vec![commit(2, "a", 2)]);
        question.settle(&settled[0]);
        assert_eq!(p.scene.objects.len(), 2);
        assert_eq!(p.scene.objects[&2].text(), "hello");
        assert!(question.waiting.is_empty());
        assert_eq!(question.ids, Selection::from([2]));
        assert!(question.guards(&p.scene).iter().all(|g| g.since == 2));
        let sends = p.ready(8);
        let sketch::Op::Edit { edit, .. } = &sends[0].1 else {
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
    assert_eq!(p.ready(8).len(), 2);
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
        ChainHeads, FrameGiven, Framed, HostMethods, HostRandom, HostRoute, HostSession,
        Query as Asked, Session as Identity,
    },
    testing::TestAppContext,
};

fn open(inline: bool, cancel: bool) -> (TestAppContext, Entity<Sketches>) {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<HostMethods>(move |_| {
        Ok(Hosted {
            level: if cancel {
                view::wire::PRESS_CANCEL_LEVEL
            } else {
                view::wire::PRESS_CANCEL_LEVEL - 1
            },
            kinds: vec![],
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
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "duckpond-725bcad1".into(),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.host().stream::<FrameGiven>().send(Framed {
        given: view::Given {
            inline,
            still: false,
        }
        .to_bytes(),
        hears: true,
        flows: false,
    });
    cx.run_until_parked();
    (cx, entity)
}
#[test]
fn touch_lifting_at_start_and_cancelling_at_start_are_different() {
    let (mut cx, _) = open(false, true);
    cx.simulate_touch(true);
    cx.simulate_click("Pen (P)");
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
        assert!(v.editor.tool == Tool::Draw(Kind::Rectangle));
        assert!(!v.session.cancel);
    });
    cx.simulate_click("paper");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<sketch::Sketch>>().len(), 1);
}
#[test]
fn asking_about_an_unresolved_shape_never_sends_a_board_wide_request() {
    let (mut cx, editor) = open(false, true);
    cx.host().handle::<Asked<harness::Harness>>(|_| {
        Ok(harness::Reply::Askable(harness::PageResponse {
            height: 1,
            next: None,
            items: vec![harness::AskableAgent {
                agent: 2,
                name: "helper".into(),
            }],
        }))
    });
    cx.host().handle::<Submit<quickchat::Quickchat>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 1,
        })
    });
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
            .requests::<Submit<quickchat::Quickchat>>()
            .is_empty()
    );
    cx.update(&editor, |v, _, cx| {
        let request = v.editor.paper.pending[0].request.clone();
        let settled = v.editor.paper.install(1, vec![commit(1, &request, 1)]);
        v.editor.settled(&settled[0]);
        v.send_when_ready(cx);
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<quickchat::Quickchat>>();
    assert_eq!(sent.len(), 1);
    let quickchat::Op::Ask { agent, blocks, .. } = &sent[0] else {
        panic!()
    };
    assert_eq!(*agent, 2);
    assert!(format!("{blocks:?}").contains("objects [1]"));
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
    let entity = cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(1),
        chain_id: "duckpond-725bcad1".into(),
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
    let mut c = Camera::default();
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
        assert_eq!(v.editor.rejected[0].1, writes::NEVER_LANDED);
        v.open(Route::default(), cx);
        v.create(cx);
        assert!(!v.can_create());
    });
    cx.run_until_parked();
    heads.send(tip(3));
    cx.run_until_parked();
    cx.update(&editor, |v, _, _| {
        assert!(v.can_create());
        assert_eq!(v.editor.failed.as_deref(), Some(writes::NEVER_LANDED));
    });
    assert_eq!(cx.host().requests::<Submit<sketch::Sketch>>().len(), 2);
}
#[test]
fn a_board_is_a_place_of_the_windows_history_and_the_shelf_is_returned_to() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.open::<Sketches>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"7".to_vec())));
    cx.host().stream::<HostReturn>().send(Vec::new());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
}
