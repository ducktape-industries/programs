//! The view over a test host: the canvases files lists, and the page's room socket accepted and
//! joined to the document files hold at the room's path.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use files_trait::{BlobId, EntryInfo, Held, Node, PageResponse, Piece, Reply};
use serde_json::{Value, json};
use view::methods::{BlobGet, Framing, HostNavigate, Navigation};
use view::testing::{StreamSender, TestAppContext};
use view::wire::{self, Event, WebCommand};

use super::*;

mod saves;
mod two_writers;

const OBJECT: BlobId = BlobId::Sha256([6; 32]);

const CHUNK: BlobId = BlobId::Sha256([7; 32]);

fn stored(path: String, text: &str) -> EntryInfo {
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

fn answered(query: files_trait::Query, at: &str, text: Option<&str>) -> Reply {
    match query {
        files_trait::Query::List { .. } => listing(&[], None),
        files_trait::Query::Stands { path } => Reply::Stood(files_trait::Stood {
            snapshot: None,
            entry: text.filter(|_| path == at).map(|text| stored(path, text)),
        }),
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

fn holds(cx: &mut TestAppContext, room: &str, text: Option<&'static str>) {
    let at = path_of(room);
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| Ok(answered(query, &at, text)));
    cx.host().handle::<BlobGet>(move |id| {
        let chunk = id == view::pictures::blob_get_id(&CHUNK);
        Ok(text.filter(|_| chunk).map(|text| text.as_bytes().to_vec()))
    });
}

const ROOM: &str = "2f7368617265642f67726964612f6d61696e2e6772696461";

const EDITOR: &str = "grida-2f7368617265642f67726964612f6d61696e2e6772696461";

const PLAN_ROOM: &str = "2f7368617265642f67726964612f706c616e2e6772696461";

const PLAN_EDITOR: &str = "grida-2f7368617265642f67726964612f706c616e2e6772696461";

const PLAN_VIEWER: &str = "grida-viewer-2f7368617265642f67726964612f706c616e2e6772696461";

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
        .map(|path| stored((*path).to_owned(), "{}"))
        .collect();
    Reply::Listed(PageResponse {
        height: 1,
        items,
        next,
    })
}

fn handler(cx: &TestAppContext, key: &str) -> u32 {
    let wire::Node::Web {
        serves,
        on_socket: Some(handler),
        ..
    } = cx.node(key)
    else {
        panic!("no serving web piece: {:?}", cx.root());
    };
    let address = match key.starts_with("grida-viewer-") {
        true => viewer::VIEWS,
        false => ROOMS,
    };
    assert_eq!(serves, &[address.to_owned()]);
    *handler
}

fn commands(cx: &TestAppContext, key: &str) -> Vec<WebCommand> {
    let wire::Node::Web { commands, .. } = cx.node(key) else {
        panic!("no web piece: {:?}", cx.root());
    };
    commands.clone()
}

fn settle(cx: &mut TestAppContext, event: SocketEvent) -> Vec<WebCommand> {
    settle_at(cx, EDITOR, event)
}

fn settle_at(cx: &mut TestAppContext, key: &str, event: SocketEvent) -> Vec<WebCommand> {
    let handler = handler(cx, key);
    let mut report = cx.tick(vec![Event::WebSocket {
        handler,
        socket: 1,
        event,
        at_micros: 0,
    }]);
    let mut seen = commands(cx, key);
    while report.busy || report.requests > 0 {
        report = cx.tick(Vec::new());
        if report.rendered {
            seen.extend(commands(cx, key));
        }
    }
    seen
}

fn sent(commands: &[WebCommand]) -> Vec<Value> {
    commands
        .iter()
        .filter_map(|command| match command {
            WebCommand::SocketSend { socket: 1, text } => Some(serde_json::from_str(text).unwrap()),
            _ => None,
        })
        .collect()
}

fn edit(cx: &mut TestAppContext, routes: &StreamSender<HostRoute>, path: &str) {
    routes.send(path.to_owned());
    cx.run_until_parked();
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
}

fn opened(file: Option<&'static str>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    holds(&mut cx, ROOM, file);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    edit(&mut cx, &routes, &path_of(ROOM));
    let url = format!("{ROOMS}{ROOM}?schema=1");
    let accepted = settle(&mut cx, SocketEvent::Opened { url });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    cx
}

type Asked = Rc<RefCell<Vec<PageRequest>>>;

fn shelved(
    answer: impl Fn(&PageRequest) -> Result<Reply, Error> + 'static,
) -> (TestAppContext, Asked, StreamSender<HostRoute>) {
    let asked = Asked::default();
    let seen = asked.clone();
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::List { which, page, .. } => {
                assert_eq!(which, Which::WithExtension(EXTENSION.to_owned()));
                seen.borrow_mut().push(page.clone());
                answer(&page)
            }
            other => panic!("unexpected query: {other:?}"),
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
    assert!(cx.find(EDITOR).is_none(), "no canvas opens by itself");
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
    let over_the_list = Navigation::Visit(path_of(PLAN_ROOM).into_bytes());
    assert_eq!(cx.host().requests::<HostNavigate>(), [over_the_list]);
    assert!(cx.find(PLAN_VIEWER).is_some());
    assert!(cx.find("canvas/heading").is_none());
    cx.simulate_click("canvas/list");
    cx.run_until_parked();
    assert!(cx.find(PLAN_VIEWER).is_none());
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
fn no_canvases_and_a_refused_list_each_say_so() {
    let (cx, _asked, _routes) = shelved(|_| Ok(listing(&[], None)));
    assert!(cx.find("canvas/none").is_some());
    let (cx, _asked, _routes) = shelved(|_| Err(view::host::malformed("no files".to_owned())));
    assert!(cx.find("canvas/canvases-refused").is_some());
}

const FRAMED: &str = r#"{"clock":1,"nodes":{"__doc_meta__":{"links":{"s":["f1","f3"],"f1":["t1"]}},"f1":{"type":"container","name":"One","layout_target_width":400,"layout_target_height":200},"t1":{"type":"tspan","text":"Welcome back"},"f3":{"type":"container","name":"Three"}},"scenes":["s"]}"#;

fn in_a_page(route: &str) -> (TestAppContext, StreamSender<FramingGiven>) {
    let mut cx = TestAppContext::new();
    holds(&mut cx, PLAN_ROOM, Some(FRAMED));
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
    let wire::Node::Web {
        on_socket: Some(handler),
        ..
    } = cx.node(PLAN_VIEWER).clone()
    else {
        panic!("no viewer: {:?}", cx.root());
    };
    let url = format!("{VIEWS}{PLAN_ROOM}");
    let mut report = cx.tick(vec![Event::WebSocket {
        handler,
        socket: 1,
        event: SocketEvent::Opened { url },
        at_micros: 0,
    }]);
    while report.busy || report.requests > 0 {
        report = cx.tick(Vec::new());
    }
    (cx, framed)
}

#[test]
fn a_frame_link_names_its_file_and_the_frame_after_it() {
    let frame = |route| {
        let (path, frame) = file_and_frame(route);
        (path.to_owned(), frame)
    };
    let plan = "/shared/grida/plan.grida".to_owned();
    assert_eq!(frame("/shared/grida/plan.grida"), (plan.clone(), None));
    assert_eq!(frame("/shared/grida/plan.grida/"), (plan.clone(), None));
    assert_eq!(
        frame("/shared/grida/plan.grida/f1"),
        (plan, Some("f1".to_owned()))
    );
    assert_eq!(
        frame("/shared/a.grida.d/x.grida/f1"),
        (
            "/shared/a.grida.d/x.grida".to_owned(),
            Some("f1".to_owned())
        )
    );
}

#[test]
fn a_frame_drawn_in_a_page_that_hears_it_shows_that_frame_alone_at_its_shape() {
    let (mut cx, framed) = in_a_page("/shared/grida/plan.grida/f1");
    assert!(cx.find(PLAN_EDITOR).is_none(), "no editor in a page");
    assert!(
        cx.find("canvas/previous").is_none(),
        "no frame bar in a page"
    );
    assert_eq!(cx.style("canvas/in-place").aspect_ratio, Some(2.));
    assert!(
        cx.find("canvas/open").is_none(),
        "live in place, the canvas takes its own presses"
    );
    framed.send(Framing::default());
    cx.run_until_parked();
    assert!(
        cx.find("canvas/previous").is_some(),
        "a view nobody hears draws as it does in a pane"
    );
}

#[test]
fn a_frame_gone_from_its_canvas_says_so_in_its_place() {
    let (cx, _framed) = in_a_page("/shared/grida/plan.grida/f2");
    assert!(cx.find("canvas/gone").is_some());
    assert!(cx.find("canvas/in-place").is_none());
}

fn connect(cx: &mut TestAppContext) -> Vec<WebCommand> {
    let text = r#"{"type":"connect","lastClock":0}"#;
    settle(cx, SocketEvent::Text(text.into()))
}

#[test]
fn a_room_url_names_its_room_by_its_files_path() {
    let room = room_at("/home/eddy/a b.grida").unwrap();
    assert_eq!(path_of(&room), "/home/eddy/a b.grida");
    assert_eq!(room_of(&format!("{ROOMS}{room}?x=1")), Some(room.clone()));
    assert_eq!(room_of(&format!("{ROOMS}{room}/")), Some(room.clone()));
    assert_eq!(room_of(&format!("wss://elsewhere/room/{room}")), None);
    assert_eq!(room_of(ROOMS), None);
    for unnamed in ["main", "_2f", "2F", "2f", "..%2Fx", "é"] {
        assert_eq!(room_of(&format!("{ROOMS}{unnamed}")), None, "{unnamed}");
    }
}

#[test]
fn a_canvas_link_the_app_opens_shows_that_canvas() {
    let (mut cx, _asked, routes) = shelved(|_| Ok(listing(&[], None)));
    let page = |cx: &TestAppContext, key: &str| match cx.node(key) {
        wire::Node::Web { url, .. } => url.clone(),
        other => panic!("no web piece: {other:?}"),
    };
    assert!(cx.find(EDITOR).is_none(), "no editor runs with no canvas");
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    assert_eq!(
        page(&cx, PLAN_VIEWER),
        viewer::page(PLAN_ROOM, "plan.grida", false, &Theme::light())
    );
    assert!(
        cx.find(PLAN_EDITOR).is_none(),
        "a routed canvas opens in the viewer"
    );
    routes.send(OLDER.to_owned());
    cx.run_until_parked();
    assert!(
        cx.find(PLAN_VIEWER).is_none(),
        "the host opens a piece once by its key, so each room's viewer is its own piece"
    );
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    assert_eq!(
        page(&cx, PLAN_EDITOR),
        format!("https://grida.co/canvas?room={PLAN_ROOM}")
    );
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert!(
        cx.find(PLAN_EDITOR).is_none(),
        "Done goes back to the viewer"
    );
    assert!(cx.find(PLAN_VIEWER).is_some() & cx.find("canvas/edit").is_some());
}

#[test]
fn a_page_joining_a_room_gets_the_document_its_file_holds() {
    let file = r#"{"clock":3,"nodes":{"a":{"type":"rect"}},"scenes":["s"]}"#;
    let mut cx = opened(Some(file));
    let whole = json!({"type": "connect_ok", "clock": 3, "state": {"a": {"type": "rect"}}, "scenes": ["s"]});
    assert_eq!(sent(&connect(&mut cx)), [whole]);
}

#[test]
fn a_page_joining_a_room_with_no_file_gets_an_empty_document() {
    let mut cx = opened(None);
    let empty = json!({"type": "connect_ok", "clock": 0, "state": {}, "scenes": []});
    assert_eq!(sent(&connect(&mut cx)), [empty]);
}

#[test]
fn a_file_that_holds_no_document_turns_the_page_away() {
    let mut cx = opened(Some("not json"));
    let turned = connect(&mut cx);
    let said = sent(&turned);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0]["type"], "error");
    assert!(turned.contains(&WebCommand::SocketClose(1)));
}

#[test]
fn a_closed_socket_forgets_its_room_and_a_stray_message_closes_its_socket() {
    let mut cx = opened(None);
    settle(&mut cx, SocketEvent::Closed);
    let stray = settle(&mut cx, SocketEvent::Text(r#"{"type":"ping"}"#.into()));
    assert_eq!(stray, [WebCommand::SocketClose(1)]);
}

#[test]
fn a_page_reaches_no_canvas_but_the_one_on_screen() {
    let mut cx = TestAppContext::new();
    holds(&mut cx, ROOM, None);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    edit(&mut cx, &routes, &path_of(ROOM));
    let beside = format!("{ROOMS}{PLAN_ROOM}");
    let refused = settle(&mut cx, SocketEvent::Opened { url: beside });
    assert_eq!(refused, [WebCommand::SocketClose(1)]);
    let elsewhere = room_at(OLDER).unwrap();
    let url = format!("{ROOMS}{elsewhere}");
    let refused = settle(&mut cx, SocketEvent::Opened { url: url.clone() });
    assert_eq!(refused, [WebCommand::SocketClose(1)]);
    edit(&mut cx, &routes, OLDER);
    let accepted = settle_at(
        &mut cx,
        &format!("grida-{elsewhere}"),
        SocketEvent::Opened { url },
    );
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
}

#[test]
fn a_page_of_the_room_routed_to_never_speaks_for_the_room_before() {
    let file = r#"{"clock":3,"nodes":{"a":{"type":"rect"}},"scenes":["s"]}"#;
    let mut cx = TestAppContext::new();
    holds(&mut cx, ROOM, Some(file));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    edit(&mut cx, &routes, &path_of(ROOM));
    let main = format!("{ROOMS}{ROOM}");
    let accepted = settle(&mut cx, SocketEvent::Opened { url: main });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    connect(&mut cx);
    edit(&mut cx, &routes, PLAN);
    let plan = format!("{ROOMS}{PLAN_ROOM}");
    let accepted = settle_at(&mut cx, PLAN_EDITOR, SocketEvent::Opened { url: plan });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    let text = r#"{"type":"connect","lastClock":0}"#;
    let joined = settle_at(&mut cx, PLAN_EDITOR, SocketEvent::Text(text.into()));
    let empty = json!({"type": "connect_ok", "clock": 0, "state": {}, "scenes": []});
    assert_eq!(sent(&joined), [empty], "plan's page joins plan, not main");
}

#[test]
fn a_canvas_is_a_place_of_the_windows_history_and_the_shelf_is_returned_to() {
    use view::methods::HostReturn;
    let mut cx = TestAppContext::new();
    holds(&mut cx, ROOM, None);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let canvas = path_of(ROOM).into_bytes();
    routes.send(path_of(ROOM));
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
fn a_canvas_link_to_a_file_that_is_not_there_says_so_in_the_look_of_the_app() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::List { .. } => Ok(listing(&[], None)),
            files_trait::Query::Stands { .. } => Ok(nothing_stands()),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    let url = format!("{VIEWS}{PLAN_ROOM}");
    let opened = SocketEvent::Opened { url };
    let told = settle_at(&mut cx, PLAN_VIEWER, opened);
    assert_eq!(told[0], WebCommand::SocketAccept(1));
    let why = "It was moved, renamed or removed.";
    let head = "plan.grida is not in files";
    let refused = json!({"type": "refused", "head": head, "why": why, "again": false});
    assert!(sent(&told).contains(&refused), "{told:?}");
    let look = |theme: &Theme| serde_json::from_str(&viewer::Told::look(theme).text()).unwrap();
    let light: Value = look(&Theme::light());
    assert_eq!(sent(&told)[0], light, "a page that joins hears the look");
    let dark: Value = look(&Theme::dark());
    cx.tick(vec![Event::Theme {
        dark: true,
        colours: Vec::new(),
        strong: None,
    }]);
    let told = commands(&cx, PLAN_VIEWER);
    assert_eq!(sent(&told), [dark], "a changed look reaches the open page");
}

fn plan_read_by(read: impl Fn() -> Result<Reply, Error> + 'static) -> TestAppContext {
    let mut cx = TestAppContext::new();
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

fn view_plan(cx: &mut TestAppContext) -> Vec<Value> {
    let url = format!("{VIEWS}{PLAN_ROOM}");
    let opened = SocketEvent::Opened { url };
    sent(&settle_at(cx, PLAN_VIEWER, opened))
}

#[test]
fn a_canvas_never_read_says_so_once_in_its_pane_and_a_press_there_reads_it_again() {
    let reads = Rc::new(Cell::new(0));
    let counted = reads.clone();
    let mut cx = plan_read_by(move || {
        counted.set(counted.get() + 1);
        Err(view::host::malformed("no node answers".to_owned()))
    });
    let unread = |told: &[Value]| {
        let head = json!("plan.grida could not be read");
        let said = |one: &&Value| one["head"] == head && one["again"] == true;
        told.iter().filter(said).count()
    };
    assert_eq!(unread(&view_plan(&mut cx)), 1);
    let before = reads.get();
    let asks = SocketEvent::Text(r#"{"type":"again"}"#.into());
    let told = sent(&settle_at(&mut cx, PLAN_VIEWER, asks));
    assert!(reads.get() > before);
    assert_eq!(unread(&told), 1, "a press that finds no node is answered");
    assert!(
        cx.find("canvas/kept-refused").is_none(),
        "the page says it, so the bar does not"
    );
}

#[test]
fn a_canvas_read_before_says_under_it_that_the_next_read_failed() {
    let fails = Rc::new(Cell::new(false));
    let failing = fails.clone();
    let mut cx = plan_read_by(move || match failing.get() {
        true => Err(view::host::malformed("no node answers".to_owned())),
        false => Ok(nothing_stands()),
    });
    view_plan(&mut cx);
    assert!(cx.find("canvas/kept-refused").is_none());
    fails.set(true);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(
        cx.find("canvas/kept-refused").is_some(),
        "it is drawn as it fails"
    );
    fails.set(false);
    cx.simulate_click("canvas/kept-retry");
    cx.run_until_parked();
    assert!(cx.find("canvas/kept-refused").is_none());
}

#[test]
fn under_a_finger_the_viewer_page_draws_the_frames_itself() {
    let (mut cx, _asked, routes) = shelved(|_| Ok(listing(&[], None)));
    cx.simulate_touch(true);
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    let url = match cx.node(PLAN_VIEWER) {
        wire::Node::Web { url, .. } => url.clone(),
        other => panic!("no web piece: {other:?}"),
    };
    assert_eq!(
        url,
        viewer::page(PLAN_ROOM, "plan.grida", true, &Theme::light())
    );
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

/// Whether the app leaves a finger dragged across the canvas to the page there: it slides a screen
/// from anywhere but a node that hears the wheel, and either way from none that `pans` one way.
fn keeps_a_drag(cx: &TestAppContext) -> bool {
    let canvas = cx.interactivity("canvas/viewer");
    canvas.on_scroll_wheel.is_some() && canvas.pans.is_none()
}

#[test]
fn a_finger_dragged_across_a_canvas_moves_the_drawing_and_no_screen() {
    let (mut cx, _asked, routes) = shelved(|_| Ok(listing(&[], None)));
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    assert!(!keeps_a_drag(&cx), "no finger drags where a pointer does");
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(keeps_a_drag(&cx), "in a pane");
    let (mut cx, _framed) = in_a_page("/shared/grida/plan.grida/f1");
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("canvas/in-place").is_some());
    assert!(keeps_a_drag(&cx), "in a page");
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
    assert_eq!(acts, ["canvas/previous", "canvas/next", "canvas/whole"]);
    let slides = cx.style("canvas/acts").overflow.x;
    assert_eq!(slides, Some(wire::gpui::Overflow::Scroll));
}
