//! Opening a board and working on it costs what is drawn and touched, however much else lies on it,
//! and asking about it reads the agents shown, however many answer.
use super::kept::says;
use super::*;
use agents_trait::Whom;
use std::collections::BTreeSet;
use view::wire::{Event, Node};
use view::{Modifiers, ScrollDelta, ScrollEvent};

pub(super) const PAPER: (f32, f32) = (1100., 760.);
const GONE: &str = "the node is gone";

pub(super) fn boxes(count: u64) -> Vec<Snapshot> {
    let one = |id: u64| {
        let (column, row) = ((id - 1) as i32 % 40, (id - 1) as i32 / 40);
        let words = Value::Text(format!("Step {id} of the plan"));
        let area = at(column * 320, row * 260, 200, 120);
        painted(id, Kind::Rectangle, vec![area, words], vec![])
    };
    (1..=count).map(one).collect()
}

/// A pane the paper of which has its size, on an empty board; board 7 holds `objects`.
pub(super) fn beside(objects: Vec<Snapshot>) -> (TestAppContext, Entity<Sketches>) {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stream::<view::methods::FramingGiven>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<Asked<sketch::Sketch>>(move |query| {
        let here = |board: u64| if board == 7 { &objects[..] } else { &[] };
        Ok(match query {
            Read::Board { board, .. } => Reply::Board(Some(Head {
                board: Board {
                    id: board,
                    title: format!("Board {board}"),
                    titled: 0,
                    title_origin: 0,
                    last: here(board).len() as u64,
                    change: 1,
                },
                cursor: Default::default(),
            })),
            Read::Objects { board, page, .. } => {
                let after = page.after.as_ref();
                let from: usize = after.map_or(0, |after| abi::decode(after).unwrap());
                let to = (from + page.limit() as usize).min(here(board).len());
                let goes_on = to < here(board).len();
                Reply::Objects(PageResponse {
                    items: here(board)[from..to].to_vec(),
                    height: 1,
                    next: goes_on.then(|| abi::encode(&to)),
                })
            }
            other => panic!("unexpected query {other:?}"),
        })
    });
    cx.host().never::<Submit<sketch::Sketch>>();
    cx.host().runs(&[]);
    let entity = cx.open::<Sketches>();
    kept::go(&mut cx, "8");
    kept::seat(&mut cx, 1);
    kept::framed(&mut cx);
    cx.simulate_resize(PAPER.0, PAPER.1);
    cx.simulate_bounds("paper-bounds", (0., 0.), PAPER);
    cx.run_until_parked();
    (cx, entity)
}

fn sees_it_whole(cx: &mut TestAppContext) {
    kept::go(cx, "7");
    cx.simulate_click("control-maximize");
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> usize {
    cx.reports().iter().map(|tick| tick.bytes).sum()
}

pub(super) fn moves_to(cx: &mut TestAppContext, position: view::Point<Pixels>) {
    let event = MouseMoveEvent {
        position,
        ..Default::default()
    };
    cx.simulate_mouse_move("paper", event);
}

pub(super) fn presses_at(cx: &mut TestAppContext, position: view::Point<Pixels>) {
    presses_once_more_at(cx, position, 1);
}

/// One more press there, the `click_count`th in a row. What is typed hears of it before the paper does,
/// as the app tells a press outside a node.
pub(super) fn presses_once_more_at(
    cx: &mut TestAppContext,
    position: view::Point<Pixels>,
    click_count: usize,
) {
    let event = MouseDownEvent {
        button: MouseButton::Left,
        click_count,
        position,
        ..Default::default()
    };
    let typed = cx.find("text-editor").and_then(Node::interactivity);
    if let Some(handler) = typed.and_then(|typed| typed.on_mouse_down_out) {
        let event = (&event).into();
        cx.simulate_event(Event::MouseDownOut { handler, event });
    }
    cx.simulate_mouse_down("paper", event);
}

pub(super) fn on_the_paper(
    cx: &mut TestAppContext,
    of: &Entity<Sketches>,
    p: Point,
) -> view::Point<Pixels> {
    let [x, y] = cx.update(of, |v, _, _| v.editor.lens.camera.screen(p));
    view::Point { x: px(x), y: px(y) }
}

pub(super) fn at_the_start_of(
    cx: &mut TestAppContext,
    of: &Entity<Sketches>,
    id: u64,
) -> view::Point<Pixels> {
    let area = cx.update(of, |v, _, _| v.editor.paper.scene.area(id).unwrap());
    on_the_paper(cx, of, area.origin)
}

fn runs_drawn_anew(cx: &mut TestAppContext) -> BTreeSet<String> {
    let lowered = cx.memos_lowered().into_iter();
    let is_run = |id: &String| id.starts_with("shapes-") || id.starts_with("words-");
    lowered.filter(is_run).collect()
}

#[test]
fn opening_a_board_sends_a_few_times_what_it_shows_however_many_pages_it_takes() {
    let opens = |count| {
        let (mut cx, view) = beside(boxes(count));
        cx.memo_checks(false);
        kept::go(&mut cx, "7");
        let drawn = cx.update(&view, |v, _, _| v.editor.paper.scene.order.len());
        assert_eq!(drawn as u64, count);
        let asked = cx.host().requests::<Asked<sketch::Sketch>>();
        let pages = asked
            .iter()
            .filter(|q| matches!(q, Read::Objects { board: 7, .. }));
        (sent(&cx), pages.count())
    };
    let (small, _) = opens(400);
    let (large, pages) = opens(3_200);
    assert!(
        large < 12 * small,
        "{large} bytes against {small} for an eighth of it"
    );
    assert_eq!(pages, 7, "100, 100, 200, 400, 800, 1000 and what is left");
}

#[test]
fn a_large_board_opens_under_the_controls_over_its_top() {
    let (mut cx, view) = beside(boxes(400));
    kept::go(&mut cx, "7");
    let first = at_the_start_of(&mut cx, &view, 1);
    let island = 8. + f32::from(design::POINTER.hit.to_pixels(cx.rem_size())) + 10. + 4.;
    assert!(f32::from(first.y) >= island, "{first:?} under {island}");
    assert!(
        f32::from(first.y) < island + 24.,
        "{first:?} close to {island}"
    );
}

#[test]
fn a_hand_over_a_large_board_sends_what_it_touches() {
    let works = |count| {
        let (mut cx, view) = beside(boxes(count));
        cx.memo_checks(false);
        sees_it_whole(&mut cx);
        let held = at_the_start_of(&mut cx, &view, 221);
        moves_to(&mut cx, held);
        let passes = sent(&cx);
        presses_at(&mut cx, held);
        let picks = sent(&cx);
        let there = view::Point {
            x: held.x + px(9.),
            y: held.y,
        };
        moves_to(&mut cx, there);
        let drags = sent(&cx);
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: there,
            ..Default::default()
        };
        cx.simulate_mouse_up("paper", up);
        let drops = sent(&cx);
        let half_away = view::Point {
            x: px(PAPER.0 / 2.),
            y: px(PAPER.1 / 2.),
        };
        let wheel = ScrollEvent {
            delta: ScrollDelta::Pixels(half_away),
            modifiers: Modifiers::default(),
            ..Default::default()
        };
        cx.simulate_scroll_wheel("paper", wheel);
        let pans = sent(&cx);
        [passes, picks, drags, drops, pans]
    };
    let (small, large) = (works(400), works(3_200));
    for (small, large) in small.into_iter().zip(large) {
        assert!(
            large < 2 * small,
            "{large} bytes against {small} for an eighth of it"
        );
    }
}

#[test]
fn a_drag_draws_anew_the_runs_it_bends_and_a_pan_none() {
    let mut objects = boxes(120);
    let ends = vec![
        Value::Start(side(1, sketch::Side::Right)),
        Value::End(side(2, sketch::Side::Left)),
    ];
    objects[39] = painted(40, Kind::Arrow, ends, vec![]);
    let (mut cx, view) = beside(objects);
    sees_it_whole(&mut cx);
    let start = on_the_paper(&mut cx, &view, Point { x: 20, y: 110 });
    presses_at(&mut cx, start);
    let there = on_the_paper(&mut cx, &view, Point { x: 20, y: 250 });
    moves_to(&mut cx, there);
    let bent = ["shapes-0", "shapes-34", "words-0", "words-34"].map(String::from);
    assert_eq!(runs_drawn_anew(&mut cx), BTreeSet::from(bent));
    cx.simulate_mouse_up(
        "paper",
        MouseUpEvent {
            button: MouseButton::Left,
            position: there,
            ..Default::default()
        },
    );
    cx.update(&view, |v, _, _| {
        let area = v.editor.paper.scene.area(1).unwrap();
        assert_eq!(area.origin, Point { x: 0, y: 140 });
    });
    let wheel = ScrollEvent {
        delta: ScrollDelta::Pixels(view::Point {
            x: px(4.),
            y: px(3.),
        }),
        ..Default::default()
    };
    cx.simulate_scroll_wheel("paper", wheel);
    assert_eq!(runs_drawn_anew(&mut cx), BTreeSet::new());
}

#[test]
fn words_too_small_to_read_are_marks_until_the_paper_comes_closer() {
    let says = |cx: &TestAppContext| cx.texts().iter().any(|text| text.starts_with("Step "));
    for (count, is_said) in [(3_200, true), (6_400, false)] {
        let (mut cx, _) = beside(boxes(count));
        cx.memo_checks(false);
        sees_it_whole(&mut cx);
        assert_eq!(says(&cx), is_said, "{count}");
        cx.simulate_click("scale");
        cx.run_until_parked();
        assert!(says(&cx), "{count}");
    }
}

#[test]
fn the_open_list_of_objects_stands_as_a_hand_passes_over_the_paper() {
    let (mut cx, view) = beside(boxes(400));
    sees_it_whole(&mut cx);
    cx.simulate_enter("paper");
    cx.run_until_parked();
    cx.simulate_viewport(10);
    for id in [221, 222] {
        let there = at_the_start_of(&mut cx, &view, id);
        moves_to(&mut cx, there);
        let is_drawn = cx.reports().iter().any(|tick| tick.rendered);
        assert!(is_drawn, "the hand came over {id}");
    }
    let (kept, anew) = (cx.memos_kept(), cx.memos_lowered_for());
    assert!(kept.contains(&"objects".to_owned()), "{anew:?}");
}

fn laid_out(scene: &scene::Scene) -> Vec<(scene::Rank, Vec<u64>)> {
    let runs = scene.laid.runs();
    runs.map(|(first, _)| (first, scene.laid.run(first).collect()))
        .collect()
}

#[test]
fn a_change_is_laid_out_in_its_run_alone_and_as_a_board_laid_out_anew_has_it() {
    let view = Area {
        origin: Point { x: 100, y: 100 },
        width: 6_000,
        height: 1_500,
    };
    let mut scene = scene::Scene::default();
    scene.apply(boxes(400));
    scene.show(view, 1.);
    let write = |mut row: Snapshot, value| {
        row.object.write(Cell {
            value,
            version: 2,
            origin: 2,
        });
        row
    };
    let rows = boxes(400);
    let runs: Vec<_> = scene.laid.runs().map(|((_, id), _)| id).collect();
    assert_eq!(runs, [0, 89, 178]);
    for (id, value, changed) in [
        (60, Value::Text("Read it again".into()), 1),
        (89, Value::Layer(2), 3),
        (90, at(50_000, 0, 10, 10), 1),
        (178, Value::Life(false), 1),
        (39, at(400, 400, 200, 120), 1),
    ] {
        let before: Vec<_> = scene.laid.runs().collect();
        let row = write(rows[id as usize - 1].clone(), value);
        scene.apply([row]);
        let after: Vec<_> = scene.laid.runs().collect();
        let moved = after.iter().filter(|run| !before.contains(run)).count();
        assert_eq!(moved, changed, "{id}");
    }
    let mut anew = scene::Scene::default();
    let standing = scene.objects.values().map(|object| Snapshot {
        object: object.clone(),
        ink: vec![],
        detached: vec![],
    });
    anew.apply(standing);
    anew.show(view, 1.);
    assert_eq!(laid_out(&scene), laid_out(&anew));
}

#[test]
fn what_stands_in_a_part_of_a_board_is_found_whatever_its_size() {
    let mut seed = 7_u64;
    let mut any = |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    let mut objects: Vec<Snapshot> = (1..=600)
        .map(|id| {
            let (x, y) = (any(40_000) as i32 - 20_000, any(40_000) as i32 - 20_000);
            let longest = 1 << any(14);
            let area = at(x, y, any(longest) as u32, any(longest) as u32);
            painted(id, Kind::Rectangle, vec![area], vec![])
        })
        .collect();
    let everywhere = at(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
    objects.push(painted(601, Kind::Note, vec![everywhere], vec![]));
    let mut scene = scene::Scene::default();
    scene.apply(objects);
    let touches = |a: Area, b: Area| {
        let (high, other) = (a.corner(), b.corner());
        let across = a.origin.x <= other.x && b.origin.x <= high.x;
        across && a.origin.y <= other.y && b.origin.y <= high.y
    };
    for wide in [0, 90, 3_000, 90_000] {
        let origin = Point {
            x: any(30_000) as i32 - 15_000,
            y: any(30_000) as i32 - 15_000,
        };
        let area = Area {
            origin,
            width: wide,
            height: wide,
        };
        let there = scene.order.iter().copied();
        let there: Vec<u64> = there
            .filter(|id| touches(scene.area(*id).unwrap(), area))
            .collect();
        assert_eq!(scene.within(area), there, "{wide}");
    }
}

#[test]
fn a_link_to_objects_chooses_those_that_stand_and_says_how_many_are_gone() {
    let (mut cx, view) = beside(boxes(3));
    kept::go(&mut cx, "7/change/1/objects/2/9");
    cx.update(&view, |v, _, _| {
        assert_eq!(v.editor.selected, BTreeSet::from([2]));
    });
    assert!(says(&cx, "Deleted since: 1 of these 2"), "{:?}", cx.texts());
    kept::go(&mut cx, "7/change/1/objects/1/3");
    cx.update(&view, |v, _, _| {
        assert_eq!(v.editor.selected, BTreeSet::from([1, 3]));
    });
}

fn agent(agent: u64, name: &str) -> agents_trait::AskableAgent {
    agents_trait::AskableAgent {
        agent,
        name: name.to_owned(),
    }
}

fn opens_the_agents(cx: &mut TestAppContext) {
    cx.simulate_click("agent");
    cx.simulate_bounds("agent-anchor", (24., 120.), (280., 28.));
    cx.run_until_parked();
}

#[test]
fn whom_to_ask_is_read_a_page_and_one_further_on_is_found_by_name() {
    let (mut cx, editor) = open(false, true);
    cx.host().handle::<Asked<agents_trait::Asked>>(|query| {
        let page = |items, next| agents_trait::PageRows { items, next };
        let first = || vec![agent(2, "Ada"), agent(3, "Bo")];
        let agents_trait::Query::Askable {
            of, page: asked, ..
        } = query
        else {
            panic!("unexpected query {query:?}");
        };
        Ok(agents_trait::Reply::Askable(match of {
            Whom::Named(starts) if starts == "zz" => {
                return Err(Error::new("unavailable", GONE));
            }
            Whom::Anyone => {
                assert_eq!(asked.after, None, "no further page is read");
                page(first(), Some(vec![1]))
            }
            Whom::Named(starts) if starts == "ze" => page(vec![agent(900, "Zed")], None),
            Whom::Named(_) => page(vec![], None),
            Whom::These(agents) => panic!("not asked here: {agents:?}"),
        }))
    });
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.update(&editor, |v, _, cx| v.compose(cx));
    cx.run_until_parked();
    cx.simulate_input("question", "Name this box");
    cx.simulate_focus("question");
    cx.simulate_tab(true);
    let next = cx.focused().and_then(|node| node.key().map(str::to_owned));
    assert_eq!(
        next.as_deref(),
        Some("agent"),
        "its list opens under the words"
    );
    opens_the_agents(&mut cx);
    assert!(cx.find("agent-2").is_some() && cx.find("agent-900").is_none());
    assert_eq!(cx.field_text("question").as_deref(), Some("Name this box"));
    assert!(cx.find("send").is_some(), "the form stays under the list");
    cx.simulate_input("agent-search", "zz");
    cx.run_until_parked();
    assert!(says(&cx, GONE), "{:?}", cx.texts());
    assert!(!cx.has_text("Nothing matches"), "nobody looked");
    cx.simulate_input("agent-search", "zy");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches"), "{:?}", cx.texts());
    assert!(!says(&cx, GONE), "{:?}", cx.texts());
    cx.simulate_input("agent-search", "ze");
    cx.run_until_parked();
    cx.simulate_click("agent-900");
    cx.run_until_parked();
    assert!(cx.has_text("Zed"), "{:?}", cx.texts());
    cx.update(&editor, |v, _, cx| v.compose(cx));
    cx.run_until_parked();
    assert!(cx.has_text("Zed"), "asked again, the one chosen stays");
    cx.simulate_click("Send");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<questions_trait::Asked>>();
    let asked = sent.iter().map(|op| match op {
        questions_trait::Op::Ask { agent, .. } => Some(*agent),
        _ => None,
    });
    assert_eq!(asked.collect::<Vec<_>>(), [Some(900)]);
}
