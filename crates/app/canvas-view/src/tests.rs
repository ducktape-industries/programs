//! The view over a test host: the canvases files lists, one of them drawn from its file, and edited
//! by hand.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use canvas_document::testing::{canvas, container, rectangle, text};
use files_trait::{BlobId, EntryInfo, Held, Node, PageResponse, Piece, Reply};
use grida::cg::types::{BlendMode, LayerBlendMode};
use view::methods::{BlobGet, Framing, HostNavigate, HostRandom, Navigation, OpPut, Putting};
use view::testing::{StreamSender, TestAppContext};
use view::wire;

use super::*;

mod drew;
mod edits;
mod look;
mod saves;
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
    cx.host().handle::<Query<canvas_contract::Contract>>(|_| {
        Ok(canvas_contract::Reply::Edits(PageResponse {
            height: 1,
            items: Vec::new(),
            next: None,
        }))
    });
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

const OLDER: &str = "/home/eddy/a.grida";

const OLDEST: &str = "/shared/design/b.grida";

const NEWCOMER: &str = "/shared/design/c.grida";

const FIRST: PageRequest = PageRequest {
    after: None,
    limit: None,
};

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
    let mut cx = TestAppContext::new();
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

type Asked = Rc<RefCell<Vec<PageRequest>>>;

fn shelved(
    answer: impl Fn(&PageRequest) -> Result<Reply, Error> + 'static,
) -> (TestAppContext, Asked, StreamSender<HostRoute>) {
    let asked = Asked::default();
    let seen = asked.clone();
    let mut cx = TestAppContext::new();
    nothing_is_drawn(&cx);
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::List { which, page, .. } => {
                assert_eq!(which, Which::WithExtension(EXTENSION.to_owned()));
                seen.borrow_mut().push(page.clone());
                answer(&page)
            }
            other => Ok(answered(other, "", None)),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    (cx, asked, routes)
}

fn two_pages(page: &PageRequest) -> Result<Reply, Error> {
    match page.after {
        None => Ok(listing(&[PLAN, OLDER], Some(b"older".to_vec()))),
        Some(_) => Ok(listing(&[OLDEST], None)),
    }
}

fn row(path: &str) -> String {
    format!("canvas/at:{path}")
}

fn shown_before(cx: &TestAppContext, first: &str, then: &str) -> bool {
    let tree = format!("{:?}", cx.root());
    let at = |path: &str| tree.find(&row(path));
    matches!((at(first), at(then)), (Some(first), Some(then)) if first < then)
}

#[test]
fn with_no_canvas_opened_the_app_lists_the_canvases_files_holds_newest_first() {
    let (cx, asked, _routes) = shelved(two_pages);
    assert_eq!(*asked.borrow(), [FIRST]);
    assert!(cx.find("canvas/heading").is_some());
    assert!(
        cx.find("canvas/viewer").is_none(),
        "no canvas opens by itself"
    );
    assert!(shown_before(&cx, PLAN, OLDER), "rows keep files' order");
    assert!(cx.find(&row(OLDEST)).is_none());
}

#[test]
fn more_asks_for_the_page_after_the_last_and_shows_it_under_the_first() {
    let (mut cx, asked, _routes) = shelved(two_pages);
    cx.simulate_click("canvas/more");
    cx.run_until_parked();
    assert_eq!(
        asked.borrow().last().unwrap().after,
        Some(b"older".to_vec())
    );
    assert!(shown_before(&cx, OLDER, OLDEST));
    assert!(shown_before(&cx, PLAN, OLDER));
    assert!(
        cx.find("canvas/more").is_none(),
        "the last page asks no more"
    );
}

#[test]
fn a_row_opens_its_canvas_and_the_bar_goes_back_to_the_list() {
    let (mut cx, asked, _routes) = shelved(two_pages);
    cx.simulate_click(&row(PLAN));
    cx.run_until_parked();
    let over_the_list = Navigation::Visit(PLAN.as_bytes().to_vec());
    assert_eq!(cx.host().requests::<HostNavigate>(), [over_the_list]);
    assert!(cx.find("canvas/viewer").is_some());
    assert!(cx.find("canvas/heading").is_none());
    cx.simulate_click("canvas/list");
    cx.run_until_parked();
    assert!(cx.find("canvas/viewer").is_none());
    assert!(cx.find("canvas/heading").is_some());
    assert_eq!(asked.borrow().len(), 2, "the list is asked again");
    assert_eq!(asked.borrow()[1], FIRST);
}

#[test]
fn a_canvas_made_elsewhere_joins_the_list_and_an_opened_one_follows_none() {
    let made = Rc::new(Cell::new(false));
    let now = made.clone();
    let (mut cx, asked, routes) = shelved(move |page| match (&page.after, now.get()) {
        (None, true) => Ok(listing(&[OLDEST, PLAN, OLDER], None)),
        _ => two_pages(page),
    });
    made.set(true);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(shown_before(&cx, OLDEST, PLAN));
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    let before = asked.borrow().len();
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(
        asked.borrow().len(),
        before,
        "an opened canvas follows no list"
    );
}

#[test]
fn a_change_in_files_keeps_the_pages_more_loaded() {
    let made = Rc::new(Cell::new(false));
    let now = made.clone();
    let (mut cx, _asked, _routes) = shelved(move |page| match (&page.after, now.get()) {
        (Some(_), true) => Ok(listing(&[OLDEST, NEWCOMER], None)),
        _ => two_pages(page),
    });
    cx.simulate_click("canvas/more");
    cx.run_until_parked();
    made.set(true);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(shown_before(&cx, PLAN, OLDER));
    assert!(shown_before(&cx, OLDER, OLDEST));
    assert!(shown_before(&cx, OLDEST, NEWCOMER));
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

fn heard<'c>(cx: &'c TestAppContext, key: &str) -> &'c str {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.unwrap_or_else(|| panic!("{key} says nothing"))
}

#[test]
fn the_arrows_walk_the_canvases_enter_opens_one_and_escape_comes_back_to_it() {
    let (mut cx, _asked, _routes) = shelved(two_pages);
    cx.simulate_tab(true);
    assert_eq!(focused(&cx), Some(aloud::LIST));
    assert_eq!(heard(&cx, &row(OLDER)), "a.grida. /home/eddy. 2 bytes");
    for key in ["down", "enter"] {
        cx.simulate_key_down(aloud::LIST, key);
        cx.run_until_parked();
    }
    assert_eq!(focused(&cx), Some(aloud::DRAWN));
    assert_eq!(heard(&cx, aloud::DRAWN), "a.grida");
    cx.simulate_key_down(aloud::DRAWN, "escape");
    cx.run_until_parked();
    assert_eq!(focused(&cx), Some(aloud::LIST));
    assert!(cx.interactivity(&row(OLDER)).aria.active_descendant);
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
fn a_link_that_names_no_canvas_says_so_over_the_list_until_one_is_opened() {
    for touch in [false, true] {
        let (mut cx, _asked, routes) = shelved(two_pages);
        cx.simulate_touch(touch);
        routes.send(PLAN.to_owned());
        cx.simulate_link_to_nothing("nowhere");
        assert!(cx.find(&row(PLAN)).is_some(), "not the canvas open before");
        cx.simulate_click(&row(PLAN));
        cx.run_until_parked();
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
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

#[test]
fn no_canvases_and_a_refused_list_each_say_so() {
    let (cx, _asked, _routes) = shelved(|_| Ok(listing(&[], None)));
    assert!(cx.find("canvas/none").is_some());
    let (cx, _asked, _routes) = shelved(|_| Err(view::host::malformed("no files".to_owned())));
    assert!(cx.find("canvas/canvases-refused").is_some());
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
    routes.send(OLDER.to_owned());
    cx.run_until_parked();
    assert_eq!(frames_drawn(&cx), Vec::<String>::new(), "another file");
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

#[test]
fn a_finger_only_looks_and_the_title_row_leads_back() {
    let (mut cx, _asked, routes) = shelved(|_| Ok(listing(&[], None)));
    cx.simulate_touch(true);
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    assert!(cx.find("canvas/edit").is_none(), "a finger only views");
    let next = cx.interactivity("canvas/next");
    assert_eq!(next.aria.disabled, Some(true), "it holds no frame yet");
    assert!(
        cx.find("canvas/list").is_none(),
        "the title row leads to them"
    );
    assert!(cx.has_text("plan.grida"), "{:?}", cx.texts());
    assert!(cx.find("canvas/page-title").is_some());
    cx.simulate_click("canvas/page-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Back),
        "the canvas a link landed on is the phone's to leave"
    );
    cx.simulate_click("canvas/page-list");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Visit(Vec::new())),
        "and the canvases are one press away"
    );
    assert!(cx.has_text("Canvases"), "{:?}", cx.texts());
}

fn point(x: f32, y: f32) -> view::Point<view::Pixels> {
    view::Point { x: px(x), y: px(y) }
}

fn scale_and_place(cx: &TestAppContext) -> String {
    format!("{:?}", cx.styles())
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
/// what was drawn is shown larger, and drawn anew as they leave, wherever that is heard. A wheel with
/// notches never says that it is done.
#[test]
fn a_canvas_is_drawn_anew_once_the_fingers_that_zoomed_it_leave() {
    use view::TouchPhase::{Ended, Moved, Started};
    let mut cx = opened(Some(framed()));
    let drawn = |cx: &TestAppContext| format!("{:?}", cx.style("canvas/frame:f1").size);
    let is_stretched = |cx: &TestAppContext| cx.interactivity("canvas/shown").motion.is_some();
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
    let wheeled = |cx: &mut TestAppContext, touch_phase| {
        let wheel = view::ScrollEvent {
            position: point(200., 100.),
            delta: view::ScrollDelta::Pixels(point(0., 40.)),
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
    for by_wheel in [false, true] {
        let turned = |cx: &mut TestAppContext, phase, delta| match by_wheel {
            true => wheeled(cx, phase),
            false => pinched(cx, phase, delta),
        };
        let before = drawn(&cx);
        turned(&mut cx, Started, 0.);
        turned(&mut cx, Moved, 0.5);
        assert_eq!(drawn(&cx), before);
        assert!(is_stretched(&cx) && hears_the_end(&cx));
        turned(&mut cx, Ended, 0.);
        assert_ne!(drawn(&cx), before);
        assert!(!is_stretched(&cx) && !hears_the_end(&cx));
    }
    let before = drawn(&cx);
    wheeled(&mut cx, Moved);
    assert_ne!(drawn(&cx), before);
    assert!(!is_stretched(&cx));
}

#[test]
fn a_canvas_says_what_it_is_shown_without() {
    let cx = opened(Some(framed()));
    assert!(cx.find("canvas/left-out").is_none());
    let blends = container("f1", [0., 0., 400., 200.], |blends| {
        blends.blend_mode = LayerBlendMode::Blend(BlendMode::Multiply);
    });
    let cx = opened(Some(file(&canvas([("s", vec![blends])]))));
    assert!(
        cx.has_text("Shown without: blend modes"),
        "{:?}",
        cx.texts()
    );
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
