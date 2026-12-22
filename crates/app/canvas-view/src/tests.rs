//! The view over a test host: the canvases files lists, and the page's room socket accepted and
//! joined to the document files hold at the room's path.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use files::{BlobId, EntryInfo, Node, PageResponse, Reply};
use serde_json::{Value, json};
use view::methods::{BlobGet, Change as Changed, Framing};
use view::testing::{StreamSender, TestAppContext};
use view::wire::{self, Event, WebCommand};

use super::*;

const SNAPSHOT: BlobId = BlobId::Sha256([5; 32]);

const OBJECT: BlobId = BlobId::Sha256([6; 32]);

const CHUNK: BlobId = BlobId::Sha256([7; 32]);

fn holds(cx: &mut TestAppContext, text: &'static str) {
    let object = abi::encode(&files::FileObj {
        size: text.len() as u64,
        chunks: vec![CHUNK],
        meta: Default::default(),
    });
    let held = [
        (view::pictures::blob_get_id(&OBJECT), object),
        (
            view::pictures::blob_get_id(&CHUNK),
            text.as_bytes().to_vec(),
        ),
    ];
    cx.host().handle::<BlobGet>(move |id| {
        let found = held.iter().find(|(named, _)| *named == id);
        Ok(found.map(|(_, bytes)| bytes.clone()))
    });
}

const ROOM: &str = "main";

const EDITOR: &str = "grida-main";

const PLAN: &str = "/shared/grida/plan.grida";

const OLDER: &str = "/home/eddy/a.grida";

const OLDEST: &str = "/shared/design/b.grida";

const FIRST: PageRequest = PageRequest {
    after: None,
    limit: None,
};

fn listing(paths: &[&str], next: Option<Vec<u8>>) -> Reply {
    let items = (paths.iter())
        .map(|path| EntryInfo {
            path: (*path).to_owned(),
            node: Node::File {
                file: BlobId::Sha256([6; 32]),
                size: 2048,
                exec: false,
            },
            meta: Default::default(),
        })
        .collect();
    Reply::Listing {
        snapshot: Some(SNAPSHOT),
        entries: PageResponse {
            height: 1,
            items,
            next,
        },
    }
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
        seen.extend(commands(cx, key));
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
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { path, at: None } if path == path_of(ROOM) => {
                let entry = file.map(|text| EntryInfo {
                    path,
                    node: Node::File {
                        file: BlobId::Sha256([6; 32]),
                        size: text.len() as u64,
                        exec: false,
                    },
                    meta: Default::default(),
                });
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry,
                })
            }
            other => panic!("unexpected query: {other:?}"),
        });
    if let Some(text) = file {
        holds(&mut cx, text);
    }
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
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { extension, page } => {
                assert_eq!(extension, EXTENSION);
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
    assert!(cx.find("grida-viewer-plan").is_some());
    assert!(cx.find("canvas/heading").is_none());
    cx.simulate_click("canvas/list");
    cx.run_until_parked();
    assert!(cx.find("grida-viewer-plan").is_none());
    assert!(cx.find("canvas/heading").is_some());
    assert_eq!(asked.borrow().len(), 2, "the list is asked again");
    assert_eq!(asked.borrow()[1], FIRST);
}

#[test]
fn a_change_in_files_asks_the_list_again_only_while_it_shows() {
    let (mut cx, asked, routes) = shelved(two_pages);
    let changes = cx.host().stream::<Changes<files::Files>>();
    let changed = || {
        Some(Changed {
            height: 4,
            keys: vec![files::tables::HEAD.key()],
        })
    };
    changes.send(changed());
    cx.run_until_parked();
    assert_eq!(asked.borrow().len(), 2);
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    changes.send(changed());
    cx.run_until_parked();
    assert_eq!(asked.borrow().len(), 2, "an opened canvas asks for no list");
}

#[test]
fn a_change_in_files_keeps_the_pages_more_loaded() {
    let (mut cx, asked, _routes) = shelved(two_pages);
    cx.simulate_click("canvas/more");
    cx.run_until_parked();
    let changes = cx.host().stream::<Changes<files::Files>>();
    changes.send(Some(Changed {
        height: 4,
        keys: vec![files::tables::HEAD.key()],
    }));
    cx.run_until_parked();
    let older = PageRequest {
        after: Some(b"older".to_vec()),
        limit: None,
    };
    assert_eq!(
        *asked.borrow(),
        [FIRST, older.clone(), FIRST, older],
        "the change reads again both pages shown"
    );
    assert!(shown_before(&cx, PLAN, OLDER));
    assert!(shown_before(&cx, OLDER, OLDEST));
}

#[test]
fn no_canvases_and_a_refused_list_each_say_so() {
    let (cx, _asked, _routes) = shelved(|_| Ok(listing(&[], None)));
    assert!(cx.find("canvas/none").is_some());
    let (cx, _asked, _routes) = shelved(|_| Err(view::host::malformed("no files".to_owned())));
    assert!(cx.find("canvas/canvases-refused").is_some());
}

const FRAMED: &str = r#"{"clock":1,"nodes":{"__doc_meta__":{"links":{"s":["f1"]}},"f1":{"type":"container","name":"One","layout_target_width":400,"layout_target_height":200}},"scenes":["s"]}"#;

fn in_a_page(route: &str) -> (TestAppContext, StreamSender<FramingGiven>) {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { path, at: None } if path == path_of("plan") => {
                let node = Node::File {
                    file: BlobId::Sha256([6; 32]),
                    size: FRAMED.len() as u64,
                    exec: false,
                };
                let entry = EntryInfo {
                    path,
                    node,
                    meta: Default::default(),
                };
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry: Some(entry),
                })
            }
            other => panic!("unexpected query: {other:?}"),
        });
    holds(&mut cx, FRAMED);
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
    } = cx.node("grida-viewer-plan").clone()
    else {
        panic!("no viewer: {:?}", cx.root());
    };
    let url = format!("{VIEWS}plan");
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
    assert!(cx.find("grida-plan").is_none(), "no editor in a page");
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
fn a_room_url_names_its_room_by_a_file_name() {
    assert_eq!(
        room_of(&format!("{ROOMS}main?x=1")).as_deref(),
        Some("main")
    );
    assert_eq!(room_of(&format!("{ROOMS}a-1/")).as_deref(), Some("a-1"));
    assert_eq!(room_of(ROOMS), None);
    assert_eq!(room_of(&format!("{ROOMS}..%2Fx")), None);
    assert_eq!(room_of("wss://elsewhere/room/main"), None);
    assert_eq!(path_of("main"), "/shared/grida/main.grida");
}

#[test]
fn a_files_path_opens_as_the_room_whose_file_it_is() {
    assert_eq!(room_at("/shared/grida/plan.grida").as_deref(), Some("plan"));
    let elsewhere = room_at("/home/eddy/a b.grida").unwrap();
    assert_eq!(path_of(&elsewhere), "/home/eddy/a b.grida");
    assert_eq!(room_of(&format!("{ROOMS}{elsewhere}")), Some(elsewhere));
    let underscored = room_at("/shared/grida/_x.grida").unwrap();
    assert_eq!(path_of(&underscored), "/shared/grida/_x.grida");
    assert_eq!(room_at("/shared/grida/plan.json"), None);
    assert_eq!(room_at("shared/grida/plan.grida"), None);
    let main: String = "/shared/grida/main.grida"
        .bytes()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(room_of(&format!("{ROOMS}_{main}")), None);
    assert_eq!(room_of(&format!("{ROOMS}_2F")), None);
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
        page(&cx, "grida-viewer-plan"),
        viewer::page("plan", "plan.grida", false, &Theme::light())
    );
    assert!(
        cx.find("grida-plan").is_none(),
        "a routed canvas opens in the viewer"
    );
    routes.send(OLDER.to_owned());
    cx.run_until_parked();
    assert!(
        cx.find("grida-viewer-plan").is_none(),
        "the host opens a piece once by its key, so each room's viewer is its own piece"
    );
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    assert_eq!(page(&cx, "grida-plan"), "https://grida.co/canvas?room=plan");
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
fn the_page_reaches_a_canvas_outside_the_folder_only_while_it_is_the_one_opened() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    edit(&mut cx, &routes, &path_of(ROOM));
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
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { path, at: None } if path == path_of(ROOM) => {
                let node = Node::File {
                    file: BlobId::Sha256([6; 32]),
                    size: file.len() as u64,
                    exec: false,
                };
                let entry = EntryInfo {
                    path,
                    node,
                    meta: Default::default(),
                };
                Ok(Reply::Stat {
                    snapshot: Some(SNAPSHOT),
                    entry: Some(entry),
                })
            }
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    holds(&mut cx, file);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    edit(&mut cx, &routes, &path_of(ROOM));
    let main = format!("{ROOMS}{ROOM}");
    let accepted = settle(&mut cx, SocketEvent::Opened { url: main });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    connect(&mut cx);
    edit(&mut cx, &routes, PLAN);
    let plan = format!("{ROOMS}plan");
    let accepted = settle_at(&mut cx, "grida-plan", SocketEvent::Opened { url: plan });
    assert_eq!(accepted, [WebCommand::SocketAccept(1)]);
    let text = r#"{"type":"connect","lastClock":0}"#;
    let joined = settle_at(&mut cx, "grida-plan", SocketEvent::Text(text.into()));
    let empty = json!({"type": "connect_ok", "clock": 0, "state": {}, "scenes": []});
    assert_eq!(sent(&joined), [empty], "plan's page joins plan, not main");
}

#[test]
fn a_canvas_is_a_place_of_the_windows_history_and_the_shelf_is_returned_to() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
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
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { at: None, .. } => Ok(Reply::Stat {
                snapshot: Some(SNAPSHOT),
                entry: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.run_until_parked();
    routes.send(PLAN.to_owned());
    cx.run_until_parked();
    let url = format!("{}plan", viewer::VIEWS);
    let opened = SocketEvent::Opened { url };
    let told = settle_at(&mut cx, "grida-viewer-plan", opened);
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
    let told = commands(&cx, "grida-viewer-plan");
    assert_eq!(sent(&told), [dark], "a changed look reaches the open page");
}

fn plan_read_by(read: impl Fn() -> Result<Reply, Error> + 'static) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<files::Files>>(move |query| match query {
            files::Query::FindByExtension { .. } => Ok(listing(&[], None)),
            files::Query::Stat { at: None, .. } => read(),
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
    let url = format!("{}plan", viewer::VIEWS);
    let opened = SocketEvent::Opened { url };
    sent(&settle_at(cx, "grida-viewer-plan", opened))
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
    assert_eq!(reads.get(), 1);
    let asks = SocketEvent::Text(r#"{"type":"again"}"#.into());
    let told = sent(&settle_at(&mut cx, "grida-viewer-plan", asks));
    assert_eq!(reads.get(), 2);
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
        false => Ok(Reply::Stat {
            snapshot: Some(SNAPSHOT),
            entry: None,
        }),
    });
    view_plan(&mut cx);
    assert!(cx.find("canvas/kept-refused").is_none());
    fails.set(true);
    let changes = cx.host().stream::<Changes<files::Files>>();
    changes.send(Some(Changed {
        height: 4,
        keys: vec![files::tables::HEAD.key()],
    }));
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
    let url = match cx.node("grida-viewer-plan") {
        wire::Node::Web { url, .. } => url.clone(),
        other => panic!("no web piece: {other:?}"),
    };
    assert_eq!(
        url,
        viewer::page("plan", "plan.grida", true, &Theme::light())
    );
    assert!(cx.find("canvas/edit").is_none(), "a finger only views");
}

#[test]
fn a_block_that_leaves_the_file_as_it_is_draws_nothing() {
    let (mut cx, _framed) = in_a_page("/shared/grida/plan.grida/f1");
    let renders = cx.renders();
    for height in 2..5 {
        cx.host().stream::<ChainHeads>().send(view::methods::Head {
            height,
            ..view::methods::Head::default()
        });
        let changes = cx.host().stream::<Changes<files::Files>>();
        changes.send(Some(Changed {
            height,
            keys: Vec::new(),
        }));
        cx.run_until_parked();
    }
    assert_eq!(cx.renders(), renders);
}
