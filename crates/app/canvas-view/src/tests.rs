//! The view over a test host: the canvases files lists, one of them drawn from its file, and edited
//! by hand.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::Open;
use canvas_document::testing::{canvas, container, rectangle, text};
use files_trait::{BlobId, EntryInfo, Held, Node, PageResponse, Piece, Reply};
use grida::cg::types::{BlendMode, LayerBlendMode};
use view::methods::{
    BlobGet, Framing, HostMethods, HostNavigate, HostRandom, Hosted, Navigation, OpPut, Putting,
};
use view::testing::{StreamSender, TestAppContext};
use view::wire;

use super::*;

mod drew;
mod edits;
mod glass;
mod look;
mod pictures;
mod saves;
mod shelf;
mod talks;
mod two_writers;

const OBJECT: BlobId = BlobId::Sha256([6; 32]);

const CHUNK: BlobId = BlobId::Sha256([7; 32]);

/// The bytes files hold of a canvas.
fn file(document: &Document) -> &'static [u8] {
    document.write().unwrap().leak()
}

fn stored(path: String, text: &[u8]) -> EntryInfo {
    EntryInfo {
        path,
        node: Node::File {
            file: OBJECT,
            size: text.len() as u64,
            exec: false,
        },
        meta: Default::default(),
    }
}

fn nothing_stands() -> Reply {
    Reply::Stood(files_trait::Stood {
        snapshot: None,
        entry: None,
    })
}

fn answered(query: files_trait::Query, at: &str, text: Option<&[u8]>) -> Reply {
    match query {
        files_trait::Query::List { .. } => listing(&[], None),
        files_trait::Query::Records { paths } => {
            let nothing = Open::of(&files_trait::Record::default());
            Reply::Records(vec![nothing; paths.len()])
        }
        files_trait::Query::Stands { path } | files_trait::Query::Stat { path, .. } => {
            Reply::Stood(files_trait::Stood {
                snapshot: None,
                entry: text.filter(|_| path == at).map(|text| stored(path, text)),
            })
        }
        files_trait::Query::Held { file: OBJECT, .. } => {
            let size = text.unwrap().len() as u64;
            Reply::Held(Some(Held {
                size,
                meta: Default::default(),
                sealed: false,
                pieces: vec![Piece {
                    blob: CHUNK,
                    len: size,
                }],
            }))
        }
        other => panic!("unexpected query: {other:?}"),
    }
}

fn nothing_is_drawn(cx: &TestAppContext) {
    cx.host()
        .handle::<Query<canvas_contract::Contract>>(|query| match query {
            canvas_contract::Query::Cover { .. } => Ok(canvas_contract::Reply::Cover(None)),
            _ => Ok(no_edits()),
        });
}

fn no_edits() -> canvas_contract::Reply {
    canvas_contract::Reply::Edits(PageResponse {
        height: 1,
        items: Vec::new(),
        next: None,
    })
}

fn holds(cx: &mut TestAppContext, path: &str, text: Option<&'static [u8]>) {
    nothing_is_drawn(cx);
    let at = path.to_owned();
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| Ok(answered(query, &at, text)));
    cx.host().handle::<BlobGet>(move |id| {
        let chunk = id == view::pictures::blob_get_id(&CHUNK);
        Ok(text.filter(|_| chunk).map(|text| text.to_vec()))
    });
}

const MAIN: &str = "/shared/grida/main.grida";

const PAPER: &str = "canvas/paper";

const DESK: &str = "canvas/desk-paper";

const PLAN: &str = "/shared/grida/plan.grida";

fn listing(paths: &[&str], next: Option<Vec<u8>>) -> Reply {
    let items = (paths.iter())
        .map(|path| stored((*path).to_owned(), b"{}"))
        .collect();
    Reply::Listed(PageResponse {
        height: 1,
        items,
        next,
    })
}

/// The paper laid out where a pane has it.
fn laid_out(cx: &mut TestAppContext) {
    cx.simulate_bounds("canvas/paper-bounds", (0., 0.), (800., 600.));
    cx.run_until_parked();
}

/// The canvas at `MAIN` on the screen, whose file is `file`.
fn opened(file: Option<&'static [u8]>) -> TestAppContext {
    opened_in(TestAppContext::new(), file)
}

fn opened_in(mut cx: TestAppContext, file: Option<&'static [u8]>) -> TestAppContext {
    holds(&mut cx, MAIN, file);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(MAIN.to_owned());
    cx.run_until_parked();
    if cx.find("canvas/paper-bounds").is_some() {
        laid_out(&mut cx);
    }
    cx
}

fn frames_drawn(cx: &TestAppContext) -> Vec<String> {
    let tree = format!("{:?}", cx.root());
    let mut found: Vec<String> = Vec::new();
    for part in tree.split("canvas/frame:").skip(1) {
        let id: String = part
            .chars()
            .take_while(|one| one.is_alphanumeric())
            .collect();
        if !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

fn heard<'c>(cx: &'c TestAppContext, key: &str) -> &'c str {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.unwrap_or_else(|| panic!("{key} says nothing"))
}

#[test]
fn a_drawing_says_the_words_on_its_frame_and_the_arrows_step_to_the_next_which_is_told() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    let first = "1 of 2, One. Welcome back";
    assert_eq!(heard(&cx, "canvas/in-place"), first);
    framed.send(Framing::default());
    cx.run_until_parked();
    assert_eq!(heard(&cx, aloud::DRAWN), first);
    cx.simulate_focus(aloud::DRAWN);
    cx.simulate_key_down(aloud::DRAWN, "right");
    cx.run_until_parked();
    assert_eq!(heard(&cx, aloud::DRAWN), "2 of 2, Three");
    let told = cx.node("canvas/frame-told").children()[0].interactivity();
    let told = told.and_then(|told| told.aria.label.as_deref());
    assert_eq!(told, Some("2 of 2, Three"));
    cx.simulate_click("canvas/whole");
    cx.run_until_parked();
    assert_eq!(heard(&cx, aloud::DRAWN), "plan.grida. 2 frames. One. Three");
}

#[test]
fn a_link_to_a_canvas_gives_its_path_without_the_first_slash() {
    let at = |route: &str| canvas_at(route);
    let plan =
        |frame: Option<&str>| Some((PLAN.to_owned(), frame.map(str::to_owned).map(At::Frame)));
    assert_eq!(at("shared/grida/plan.grida"), plan(None));
    assert_eq!(at("shared/grida/plan.grida/one"), plan(Some("one")));
    assert_eq!(at(PLAN), plan(None));
    assert_eq!(at("shared/grida/plan.json"), None);
}

/// Two frames, one of which says something.
fn frames() -> Document {
    let one = container("f1", [0., 0., 400., 200.], |_| {}).called("One");
    let says = text("t1", [0., 0.], "Welcome back", |_| {});
    let three = container("f3", [500., 0., 100., 100.], |_| {}).called("Three");
    canvas([("s", vec![one.with([says]), three])])
}

fn framed() -> &'static [u8] {
    file(&frames())
}

fn in_a_page(route: &str) -> (TestAppContext, StreamSender<FramingGiven>) {
    let mut cx = TestAppContext::new();
    holds(&mut cx, PLAN, Some(framed()));
    let routes = cx.host().stream::<HostRoute>();
    let framed = cx.host().stream::<FramingGiven>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(route.to_owned());
    framed.send(Framing {
        given: Vec::new(),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
    if cx.find("canvas/paper-bounds").is_some() {
        // As a page draws it, at its frame's own shape.
        cx.simulate_bounds("canvas/paper-bounds", (0., 0.), (800., 400.));
        cx.run_until_parked();
    }
    (cx, framed)
}

#[test]
fn a_frame_drawn_in_a_page_that_hears_it_shows_that_frame_alone_at_its_shape() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    assert!(
        cx.find("canvas/edit").is_none(),
        "nothing is edited in a page"
    );
    assert_eq!(frames_drawn(&cx), ["f1"]);
    assert!(
        cx.find("canvas/previous").is_none(),
        "no frame bar in a page"
    );
    assert_eq!(cx.style("canvas/in-place").aspect_ratio, Some(2.));
    // The page sizes it: a root as tall as its body would take all the height the page allows.
    let root = cx.root().style().and_then(|id| cx.styles().get(id));
    assert_eq!(root.and_then(|style| style.size.height), None);
    assert!(
        cx.find("canvas/open").is_none(),
        "the canvas is live in place"
    );
    framed.send(Framing::default());
    cx.run_until_parked();
    assert!(
        cx.find("canvas/previous").is_some(),
        "a view nobody hears draws as it does in a pane"
    );
}

#[test]
fn a_canvas_in_a_card_leaves_its_name_and_the_way_back_to_the_card() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    for (inline, page) in [(false, true), (true, false)] {
        let given = view::Given {
            inline,
            ..view::Given::default()
        };
        framed.send(Framing {
            given: given.to_bytes(),
            ..Framing::default()
        });
        cx.run_until_parked();
        assert_eq!(cx.find("canvas/page").is_some(), page);
        assert!(
            cx.find("canvas/next").is_some(),
            "its frames are stepped through"
        );
    }
}

#[test]
fn a_new_version_of_the_canvas_goes_on_with_the_frame_a_page_shows() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    let state = cx.snapshot().unwrap();
    cx.restore::<Canvas>(&state).unwrap();
    framed.send(Framing {
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
    cx.simulate_bounds("canvas/paper-bounds", (0., 0.), (800., 400.));
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), ["f1"]);
}

#[test]
fn a_frame_gone_from_its_canvas_says_so_in_its_place() {
    let (cx, _framed) = in_a_page("/shared/grida/plan.grida/f2");
    assert!(cx.find("canvas/gone").is_some());
    assert!(cx.find("canvas/in-place").is_none());
}

#[test]
fn a_canvas_link_the_app_opens_shows_that_canvas_and_only_one_who_may_draw_edits_it() {
    let mut cx = TestAppContext::new();
    holds(&mut cx, PLAN, Some(framed()));
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![7; len as usize]));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    laid_out(&mut cx);
    assert!(frames_drawn(&cx).contains(&"f1".to_owned()));
    assert!(cx.find(DESK).is_none(), "a routed canvas is looked at");
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    assert!(cx.find(DESK).is_some() && cx.find(PAPER).is_none());
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert!(cx.find(DESK).is_none() && cx.find(PAPER).is_some());
    routes.send("/home/river/a.grida".to_owned());
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), Vec::<String>::new(), "another file");
}

/// The app's Copy link and its tab go by what the view says it shows, and every screen of a canvas
/// is that canvas's tab.
#[test]
fn the_app_hears_which_canvas_and_screen_are_on_it() {
    use view::methods::{AnswerItem, HostShowing, HostTitle, ItemAsk, ItemIs, WatchItemAsks};
    let mut cx = opened(Some(framed()));
    let title = |cx: &TestAppContext| cx.host().requests::<HostTitle>().pop();
    let showing = |cx: &TestAppContext| cx.host().requests::<HostShowing>().pop();
    assert_eq!(title(&cx).as_deref(), Some("main.grida"));
    assert_eq!(showing(&cx).as_deref(), Some("shared/grida/main.grida"));
    cx.simulate_click("canvas/next");
    cx.run_until_parked();
    let screen = "shared/grida/main.grida/f1";
    assert_eq!(showing(&cx).as_deref(), Some(screen));
    let asks = cx.host().stream::<WatchItemAsks>();
    asks.send(ItemAsk {
        ask: 4,
        route: screen.to_owned(),
    });
    cx.run_until_parked();
    let canvas = ItemIs {
        ask: 4,
        item: "shared/grida/main.grida".to_owned(),
    };
    assert_eq!(cx.host().requests::<AnswerItem>(), [canvas]);
    cx.simulate_click("canvas/list");
    cx.run_until_parked();
    assert_eq!(title(&cx).as_deref(), Some(""));
    assert_eq!(showing(&cx).as_deref(), Some(""), "the view's root");
}

/// Each canvas is shown from its own beginning, whatever a hand moved the one before it to.
#[test]
fn a_canvas_opened_after_another_is_in_sight() {
    let mut cx = opened(Some(framed()));
    cx.host()
        .handle::<Query<files_trait::Asked>>(|query| Ok(answered(query, PLAN, Some(framed()))));
    let side = stage::ROOM * 2.;
    for down in [0., -5_000.] {
        let at = (-stage::ROOM, down - stage::ROOM);
        cx.simulate_bounds("canvas/ground-bounds", at, (side, side));
        cx.run_until_parked();
    }
    assert!(frames_drawn(&cx).is_empty(), "moved out of sight");
    cx.host().stream::<HostRoute>().send(PLAN.to_owned());
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), ["f1", "f3"]);
}

/// A frame and another of its size, `at` from it.
fn beside([x, y]: [f32; 2]) -> Document {
    let one = container("f1", [0., 0., 400., 200.], |_| {}).called("One");
    let two = container("f2", [x, y, 400., 200.], |_| {}).called("Two");
    canvas([("s", vec![one, two])])
}

#[test]
fn only_the_frames_in_sight_are_drawn() {
    let far = file(&beside([90000., 0.]));
    let mut cx = opened(Some(far));
    assert_eq!(
        frames_drawn(&cx),
        ["f1", "f2"],
        "the whole canvas is in sight"
    );
    cx.simulate_click("canvas/next");
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), ["f1"]);
    cx.simulate_click("canvas/next");
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), ["f2"]);
}

/// A pan and a zoom take frames into sight and out of it at many of their steps.
#[test]
fn a_frame_that_leaves_sight_has_no_other_sent_again() {
    const TEXTS: usize = 200;
    let frame = |at: usize| {
        let says = (0..TEXTS).map(|text_at| {
            let place = [(text_at % 20) as f32 * 20., (text_at / 20) as f32 * 20.];
            text(&format!("t{at}x{text_at}"), place, "Welcome", |_| {})
        });
        let area = [at as f32 * 500., 0., 400., 200.];
        container(&format!("f{at}"), area, |_| {}).with(says)
    };
    let three = canvas([("s", (0..3).map(frame).collect())]);
    let mut cx = opened(Some(file(&three)));
    let lies = |cx: &mut TestAppContext, x: f32| {
        let side = stage::ROOM * 2.;
        let at = (x - stage::ROOM, -stage::ROOM);
        cx.simulate_bounds("canvas/ground-bounds", at, (side, side));
        cx.run_until_parked();
    };
    lies(&mut cx, stage::ROOM);
    lies(&mut cx, 0.);
    assert_eq!(frames_drawn(&cx), ["f0", "f1", "f2"]);
    lies(&mut cx, -250.);
    let sent: usize = cx.reports().iter().map(|tick| tick.bytes).sum();
    assert_eq!(frames_drawn(&cx), ["f1", "f2"]);
    assert!(sent < TEXTS * 10, "{sent} bytes");
}

/// Under a finger a canvas is read as its screens, so the one a press asks for stands by itself,
/// though a pointer's paper would show the screen under it too.
#[test]
fn a_finger_is_shown_a_frame_without_its_neighbours() {
    let near = file(&beside([0., 210.]));
    for touch in [false, true] {
        let mut cx = opened(Some(near));
        cx.simulate_touch(touch);
        cx.simulate_click("canvas/whole");
        cx.run_until_parked();
        laid_out(&mut cx);
        assert_eq!(frames_drawn(&cx), ["f1", "f2"], "touch {touch}");
        cx.simulate_click("canvas/next");
        cx.run_until_parked();
        let shown: &[&str] = match touch {
            true => &["f1"],
            false => &["f1", "f2"],
        };
        assert_eq!(frames_drawn(&cx), shown, "touch {touch}");
    }
}

#[test]
fn a_canvas_is_a_place_of_the_windows_history_and_the_shelf_is_returned_to() {
    use view::methods::HostReturn;
    let mut cx = TestAppContext::new();
    holds(&mut cx, MAIN, None);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let canvas = MAIN.as_bytes().to_vec();
    routes.send(MAIN.to_owned());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(canvas.clone())));
    cx.host().stream::<HostReturn>().send(Vec::new());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    cx.host().stream::<HostReturn>().send(canvas.clone());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(canvas)));
}

#[test]
fn a_canvas_link_to_a_file_that_is_not_there_or_no_canvas_says_so() {
    let cx = opened(None);
    assert!(
        cx.has_text("main.grida is not in files"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("It was moved, renamed or removed."));
    assert!(cx.interactivity("canvas/edit").aria.disabled == Some(true));
    let cx = opened(Some(b"no canvas"));
    assert!(
        cx.has_text("main.grida holds no canvas"),
        "{:?}",
        cx.texts()
    );
}

fn plan_read_by(read: impl Fn() -> Result<Reply, Error> + 'static) -> TestAppContext {
    let mut cx = TestAppContext::new();
    nothing_is_drawn(&cx);
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::List { .. } => Ok(listing(&[], None)),
            files_trait::Query::Stands { .. } => read(),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    cx
}

#[test]
fn a_canvas_never_read_says_so_once_in_its_pane_and_a_press_there_reads_it_again() {
    let reads = Rc::new(Cell::new(0));
    let counted = reads.clone();
    let mut cx = plan_read_by(move || {
        counted.set(counted.get() + 1);
        Err(view::host::malformed("no node answers".to_owned()))
    });
    let unread = |cx: &TestAppContext| {
        let said = |one: &&String| one.contains("no node answers");
        cx.texts().iter().filter(said).count()
    };
    assert_eq!(unread(&cx), 1, "{:?}", cx.texts());
    let before = reads.get();
    cx.simulate_click("canvas/kept-retry");
    cx.run_until_parked();
    assert!(reads.get() > before);
    assert_eq!(unread(&cx), 1, "a press that finds no node is answered");
}

#[test]
fn a_canvas_read_before_says_under_it_that_the_next_read_failed() {
    let mut cx = opened(Some(framed()));
    assert!(cx.find("canvas/kept-refused").is_none());
    let fails = |cx: &TestAppContext| {
        cx.host().handle::<Query<files_trait::Asked>>(|_| {
            Err(view::host::malformed("no node answers".to_owned()))
        });
    };
    fails(&cx);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.find("canvas/kept-refused").is_some(), "it says so");
    assert!(cx.find(PAPER).is_some(), "and the canvas stays");
    holds(&mut cx, MAIN, Some(framed()));
    cx.simulate_click("canvas/kept-retry");
    cx.run_until_parked();
    assert!(cx.find("canvas/kept-refused").is_none());
}

fn point(x: f32, y: f32) -> view::Point<view::Pixels> {
    view::Point { x: px(x), y: px(y) }
}

/// How many times as large as it is laid out all that is seen is shown, and how far from there.
fn shown_as(cx: &TestAppContext) -> (Option<f32>, Option<[f32; 2]>) {
    let motion = cx.interactivity("canvas/shown").motion.as_ref();
    let follows = motion.and_then(|motion| motion.follows.as_ref());
    let pose = &follows.expect("it is posed at rest too").pose;
    (pose.scale, pose.translate)
}

fn scale_and_place(cx: &TestAppContext) -> String {
    format!("{:?} {:?}", shown_as(cx), cx.styles())
}

/// What a gesture that begins on a canvas moves is the canvas and nothing it stands in: the ground
/// under it takes the gesture as any scroller does, both ways, and has room on every side for it.
#[test]
fn a_gesture_on_a_canvas_moves_the_canvas_in_a_pane_and_in_a_page() {
    let wheel = |by: f32, control| view::ScrollEvent {
        position: point(200., 100.),
        delta: view::ScrollDelta::Pixels(point(0., by)),
        modifiers: view::Modifiers {
            control,
            ..Default::default()
        },
        ..Default::default()
    };
    for (mut cx, _framed) in [(opened(Some(framed())), None), {
        let (cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
        (cx, Some(framed))
    }] {
        assert!(cx.interactivity(PAPER).on_pinch.is_some());
        let ground = cx.style("canvas/ground");
        let scrolls = Some(wire::gpui::Overflow::Scroll);
        assert_eq!([ground.overflow.x, ground.overflow.y], [scrolls; 2]);
        assert_eq!(ground.allow_concurrent_scroll, Some(true));
        let lies = |cx: &mut TestAppContext, y: f32| {
            let side = stage::ROOM * 2.;
            let at = (-stage::ROOM, y - stage::ROOM);
            cx.simulate_bounds("canvas/ground-bounds", at, (side, side));
            cx.run_until_parked();
        };
        lies(&mut cx, stage::ROOM);
        lies(&mut cx, 0.);
        let before = scale_and_place(&cx);
        cx.simulate_scroll_wheel(PAPER, wheel(-40., false));
        cx.run_until_parked();
        assert_eq!(scale_and_place(&cx), before, "it is the ground's to take");
        lies(&mut cx, -40.);
        let moved = scale_and_place(&cx);
        assert_ne!(moved, before);
        cx.simulate_scroll_wheel(PAPER, wheel(-40., true));
        cx.run_until_parked();
        let zoomed = scale_and_place(&cx);
        assert_ne!(zoomed, moved);
        lies(&mut cx, -80.);
        assert_eq!(
            scale_and_place(&cx),
            zoomed,
            "a wheel that zooms moves nothing"
        );
    }
}

/// Every size of a text is set and drawn anew, which is what a zoom costs. So while fingers zoom,
/// what was drawn is shown larger or smaller, and drawn anew as they leave, wherever that is heard. A
/// wheel with notches never says that it is done, so it is once it stands still.
#[test]
fn a_canvas_is_drawn_anew_once_the_hand_that_zoomed_it_is_done() {
    use view::TouchPhase::{Ended, Moved, Started};
    let mut cx = opened(Some(framed()));
    let clock = cx.host().stream::<view::methods::ClockTicks>();
    let drawn = |cx: &TestAppContext| format!("{:?}", cx.style("canvas/frame:f1").size);
    let is_stretched = |cx: &TestAppContext| shown_as(cx).0 != Some(1.);
    let hears_the_end = |cx: &TestAppContext| cx.interactivity(PAPER).capture_pinch.is_some();
    let pinched = |cx: &mut TestAppContext, phase, delta| {
        let pinch = view::PinchEvent {
            position: point(200., 100.),
            delta,
            phase,
            ..Default::default()
        };
        cx.simulate_pinch(PAPER, pinch);
        cx.run_until_parked();
    };
    let wheeled = |cx: &mut TestAppContext, touch_phase, delta| {
        let wheel = view::ScrollEvent {
            position: point(200., 100.),
            delta: view::ScrollDelta::Pixels(point(0., delta * 80.)),
            modifiers: view::Modifiers {
                control: true,
                ..Default::default()
            },
            touch_phase,
            ..Default::default()
        };
        cx.simulate_scroll_wheel(PAPER, wheel);
        cx.run_until_parked();
    };
    for (by_wheel, by) in [(false, 0.5), (true, 0.5), (false, -0.25), (true, -0.25)] {
        let turned = |cx: &mut TestAppContext, phase, delta| match by_wheel {
            true => wheeled(cx, phase, delta),
            false => pinched(cx, phase, delta),
        };
        let before = drawn(&cx);
        turned(&mut cx, Started, 0.);
        turned(&mut cx, Moved, by);
        assert_eq!(drawn(&cx), before);
        assert!(is_stretched(&cx) && hears_the_end(&cx));
        turned(&mut cx, Ended, 0.);
        assert_ne!(drawn(&cx), before);
        assert!(!is_stretched(&cx) && !hears_the_end(&cx));
        assert!(!clock.subscribed(), "fingers say when they are done");
    }
    let before = drawn(&cx);
    for _ in 0..2 {
        wheeled(&mut cx, Moved, 0.5);
        assert_eq!(drawn(&cx), before);
        assert!(is_stretched(&cx));
        assert_eq!(clock.subscriptions(), 1, "each turn is waited for anew");
    }
    clock.send(());
    cx.run_until_parked();
    assert_ne!(drawn(&cx), before);
    assert!(!is_stretched(&cx) && !clock.subscribed());
    wheeled(&mut cx, Moved, 0.5);
    clock.refuse("undeclared_capability", "this view follows no clock");
    cx.run_until_parked();
    assert!(
        !is_stretched(&cx),
        "it is not left as it was drawn for ever"
    );
}

#[test]
fn a_canvas_says_what_it_is_shown_without() {
    let cx = opened(Some(framed()));
    assert!(cx.find("canvas/left-out").is_none());
    // No face of the app has these letters, so no picture can be made of them.
    let words = text("t", [0., 0.], "שלום", |words| {
        words.blend_mode = LayerBlendMode::Blend(BlendMode::Multiply);
    });
    let blends = container("f1", [0., 0., 400., 200.], |_| {}).with([words]);
    let cx = opened(Some(file(&canvas([("s", vec![blends])]))));
    assert!(
        cx.has_text("Shown without: some blend modes"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn korean_words_blend_once_the_app_says_that_it_sets_the_letters_of_a_picture() {
    let words = text("t", [0., 0.], "안녕", |words| {
        words.blend_mode = LayerBlendMode::Blend(BlendMode::Multiply);
    });
    let blends = container("f1", [0., 0., 400., 200.], |_| {}).with([words]);
    let file = file(&canvas([("s", vec![blends])]));
    let is_left_out = |level: u32| {
        let cx = TestAppContext::new();
        cx.host().handle::<HostMethods>(move |()| {
            let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
            Ok(Hosted {
                level,
                kinds: kinds.collect(),
            })
        });
        let cx = opened_in(cx, Some(file));
        cx.find("canvas/left-out").is_some()
    };
    let level = wire::SVG_LETTERS_LEVEL;
    assert!(is_left_out(level - 1));
    assert!(!is_left_out(level));
}

#[test]
fn a_block_that_leaves_the_file_as_it_is_draws_nothing() {
    let (mut cx, _framed) = in_a_page("/shared/grida/plan.grida/f1");
    let renders = cx.renders();
    for _ in 2..5 {
        cx.host().stand::<files_trait::Asked>().moved();
        cx.run_until_parked();
    }
    assert_eq!(cx.renders(), renders);
}

#[test]
fn at_the_largest_letters_a_drawings_steps_slide_under_the_words_that_say_where_it_is() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    framed.send(Framing::default());
    cx.run_until_parked();
    assert!(cx.find("canvas/acts").is_none());
    cx.simulate_touch(true);
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert_eq!(cx.cut(), Vec::<String>::new());
    let acts = cx.node("canvas/acts").children().iter();
    let acts: Vec<_> = acts.filter_map(wire::Node::key).collect();
    assert_eq!(
        acts,
        [
            "canvas/previous",
            "canvas/next",
            "canvas/talk",
            "canvas/whole"
        ]
    );
    let slides = cx.style("canvas/acts").overflow.x;
    assert_eq!(slides, Some(wire::gpui::Overflow::Scroll));
}
