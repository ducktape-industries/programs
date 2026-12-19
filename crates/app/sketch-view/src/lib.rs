//! One network drawing per route, whether framed by a document or open on its own.
mod agent;
mod drawing;
mod gesture;
mod input;
mod pending;
mod read;
mod scene;
#[cfg(test)]
mod tests;
mod ui;
mod writes;

use gesture::{Batch, Drag, Gesture, Tool};
use pending::{Paper, Settlement, Status};
use scene::{Camera, Selection};
use serde::{Deserialize, Serialize};
use sketch::{Board, Change, Field, Head, Kind, PageRequest, Point, Value, ask};
use view::prelude::*;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct Route {
    board: Option<u64>,
    change: Option<u64>,
}
impl Route {
    fn parse(s: &str) -> Self {
        let mut parts = s.trim_matches('/').split('/');
        let board = parts.next().and_then(|v| v.parse().ok());
        let change = if parts.next() == Some("change") {
            parts.next().and_then(|v| v.parse().ok())
        } else {
            None
        };
        Self { board, change }
    }
}
#[derive(Default, PartialEq)]
enum Panel {
    #[default]
    None,
    More,
    Style,
    History,
    Ask,
    Text,
    Objects,
}
#[derive(Clone, Copy)]
enum Label {
    Title,
    Object(u64),
    New(Point),
}
struct Listing<T> {
    items: Vec<T>,
    next: Option<Vec<u8>>,
    reading: Option<Task<()>>,
}
impl<T> Default for Listing<T> {
    fn default() -> Self {
        Self {
            items: vec![],
            next: None,
            reading: None,
        }
    }
}
#[derive(Default)]
struct Editor {
    head: Option<Head>,
    paper: Paper,
    selected: Selection,
    camera: Camera,
    origin: [f32; 2],
    size: [f32; 2],
    fit: bool,
    watch: Option<Standing>,
    reading: Option<Task<()>>,
    again: bool,
    missing: bool,
    failed: Option<String>,
    tool: Tool,
    locked: bool,
    multi: bool,
    space: bool,
    gesture: Option<Gesture>,
    join: Option<Gesture>,
    style: Vec<Value>,
    copy: Option<Batch>,
    panel: Panel,
    history: Listing<Change>,
    jump: Option<Task<()>>,
    text: TextField,
    editing: Option<(Label, u64)>,
    question: agent::Question,
    rejected: Vec<(pending::Draft, String)>,
    notice: Option<String>,
    target: Option<sketch::Area>,
    through: u64,
    inline_edit: bool,
    hover: Option<u64>,
    grip: Option<view::CursorStyle>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sketches {
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    editor: Editor,
    #[serde(skip)]
    mine: Listing<Board>,
    #[serde(skip)]
    creating: Option<String>,
    #[serde(skip)]
    copied: Option<String>,
}
#[derive(Default)]
struct Session {
    account: Option<u64>,
    chain: String,
    route: Route,
    inline: bool,
    still: bool,
    framed: bool,
    seed: String,
    sequence: u64,
    cancel: bool,
    ready: bool,
    showing: Option<(String, String)>,
}
impl Session {
    fn request(&mut self) -> String {
        self.sequence += 1;
        format!("{}:{}", self.seed, self.sequence)
    }
    fn link(&self, board: u64) -> Option<String> {
        ducklink::mint(&self.chain, sketch::PROGRAM, &[&board.to_string()])
    }
    fn link_here(&self) -> Option<String> {
        self.link(self.route.board?)
    }
}
impl View for Sketches {
    const NAME: &'static str = "Sketch";
    const DESCRIPTION: &'static str =
        "Draw together on one board, ask an agent to edit a selection, or embed it in Pages.";
    const ICON: &'static str = "icons/pencil.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Op,
        Capability::Link,
        Capability::Clipboard,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |v, route, cx| match route {
            Ok(route) => {
                v.visits.routed();
                v.open(Route::parse(&route), cx);
                cx.notify();
            }
            Err(e) => v.failure(e, cx),
        })
        .detach();
        view::Visits::follow(cx, |v| &mut v.visits, |v, place, cx| v.return_to(place, cx));
        cx.follow::<WatchItemAsks>((), |_, asked, cx| {
            if let Ok(a) = asked {
                let item = Route::parse(&a.route)
                    .board
                    .map(|n| n.to_string())
                    .unwrap_or(a.route);
                cx.host().notify::<AnswerItem>(ItemIs { ask: a.ask, item });
            }
        })
        .detach();
        cx.follow::<HostSession>((), |v, session, cx| match session {
            Ok(s) => {
                let same = v.session.ready
                    && s.account == v.session.account
                    && s.chain_id == v.session.chain;
                if same {
                    return;
                }
                v.session.ready = true;
                v.session.account = s.account;
                v.session.chain = s.chain_id;
                v.mine = Listing::default();
                v.creating = None;
                v.enter(cx);
            }
            Err(e) => v.failure(e, cx),
        })
        .detach();
        cx.follow_framing(|v, frame, cx| {
            let given = frame.map(|f| view::Given::of(&f.given)).unwrap_or_default();
            v.session.framed = true;
            v.session.inline = given.inline;
            v.session.still = given.still;
            cx.notify();
        })
        .detach();
        let host = cx.host();
        cx.land(async move { Ok(host.hosted().await) }, |v, host, cx| {
            v.session.cancel = host
                .ok()
                .flatten()
                .is_some_and(|h| h.level >= view::wire::PRESS_CANCEL_LEVEL);
            cx.notify();
        })
        .detach();
        self.seed(cx);
        cx.follow::<Changes<sketch::Sketch>>((), |v, event, cx| {
            let Ok(change) = event else { return };
            if let Some(board) = v.session.route.board {
                let watching = v.editor.watch.as_ref().is_some_and(Standing::stands);
                let refresh = change.is_none_or(|c| !watching && sketch::written(&c.keys, board));
                if refresh {
                    v.refresh(cx);
                }
            } else if v.session.ready {
                v.list(true, cx);
            }
        })
        .detach();
    }
}
export_view!(Sketches);

impl Sketches {
    fn seed(&mut self, cx: &mut Context<Self>) {
        cx.land(
            cx.host().ask::<HostRandom>(16),
            |v, bytes, cx| match bytes {
                Ok(bytes) => {
                    v.session.seed = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    cx.notify();
                }
                Err(e) => v.failure(e, cx),
            },
        )
        .detach();
    }
    fn failure(&mut self, e: Error, cx: &mut Context<Self>) {
        self.editor.failed = Some(e.message);
        cx.notify();
    }
    fn editable(&self) -> bool {
        self.session.account.is_some()
            && !self.session.seed.is_empty()
            && self.editor.head.is_some()
            && self.session.framed
            && !self.session.still
            && (!self.session.inline || self.editor.inline_edit)
    }
    fn leave_board(&mut self, cx: &mut Context<Self>) {
        if self.visits.pops(1) {
            self.visits.replaces();
            self.open(Route::default(), cx);
        } else {
            self.visits.back(cx);
        }
    }
    fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        let place = String::from_utf8(place).unwrap_or_default();
        self.open(Route::parse(&place), cx);
        cx.notify();
    }
    fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.session.route == route {
            return;
        }
        let same = self.session.route.board == route.board;
        self.session.route = route;
        let jumping = same && self.editor.head.is_some();
        if jumping {
            if let Some(n) = route.change {
                self.locate(n, cx);
            }
        } else {
            self.enter(cx);
        }
        cx.notify();
    }
    fn enter(&mut self, cx: &mut Context<Self>) {
        self.editor = Editor::default();
        self.session.showing = None;
        cx.notify();
        if !self.session.ready {
            return;
        }
        let Some(board) = self.session.route.board else {
            return self.list(true, cx);
        };
        let account = self.session.account.unwrap_or_default();
        let watch = cx.watch(ask::Board { board, account }, |v, event, cx| {
            let held = v.editor.head.as_ref().map(|h| h.board.change);
            match event {
                Pushed::Answer(Some(head)) => {
                    let behind = held.is_none_or(|held| held < head.board.change);
                    if behind {
                        v.refresh(cx);
                    }
                }
                Pushed::Answer(None) | Pushed::Moved | Pushed::Ended(_) => v.refresh(cx),
                Pushed::Refused(refused) => v.failure(refused, cx),
            }
        });
        self.editor.watch = Some(watch);
        self.refresh(cx);
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        if self.editor.reading.is_some() {
            self.editor.again = true;
            return;
        }
        let account = self.session.account.unwrap_or_default();
        let since = self.editor.head.as_ref().map(|h| h.board.change);
        let read = read::refresh(cx.host(), board, account, since);
        self.editor.reading = Some(cx.land(read, move |v, result, cx| {
            let e = &mut v.editor;
            e.reading = None;
            e.failed = None;
            match result {
                Ok(Some(read)) => {
                    let first = read.initial.is_some();
                    if let Some(rows) = read.initial {
                        e.paper.scene.apply(rows);
                        e.fit = true;
                    }
                    for settled in e.paper.install(account, read.packets) {
                        e.settled(&settled);
                    }
                    e.selected
                        .retain(|id| e.paper.scene.objects.contains_key(id));
                    e.missing = false;
                    e.head = Some(read.head);
                    if let Some(n) = v.session.route.change.filter(|_| first) {
                        v.locate(n, cx);
                    }
                    v.flush(cx);
                    v.send_when_ready(cx);
                }
                Ok(None) => e.missing = true,
                Err(err) => e.failed = Some(err.message),
            }
            if std::mem::take(&mut v.editor.again) {
                v.refresh(cx);
            }
            cx.notify();
        }));
        cx.notify();
    }
    fn list(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let after = if reset { None } else { self.mine.next.clone() };
        let work = cx.host().query(ask::Mine {
            account,
            page: PageRequest { after, limit: None },
        });
        self.mine.reading = Some(cx.land(work, move |v, rows, cx| {
            v.mine.reading = None;
            match rows {
                Ok(page) => {
                    if reset {
                        v.mine.items.clear();
                    }
                    v.mine.items.extend(page.items);
                    v.mine.next = page.next;
                }
                Err(e) => v.failure(e, cx),
            }
            cx.notify();
        }));
        cx.notify();
    }
    fn showing(&mut self, cx: &mut Context<Self>) {
        let title = self
            .editor
            .head
            .as_ref()
            .map(|h| title(&h.board))
            .unwrap_or_else(|| Self::NAME.into());
        let id = self
            .session
            .route
            .board
            .map(|id| id.to_string())
            .unwrap_or_default();
        let depth = usize::from(self.session.route.board.is_some());
        self.visits.settle(depth, id.clone().into_bytes(), cx);
        let pair = (title, id);
        let moved = self.session.ready && self.session.showing.as_ref() != Some(&pair);
        if moved {
            cx.host().notify::<HostTitle>(pair.0.clone());
            cx.host().notify::<HostShowing>(pair.1.clone());
            self.session.showing = Some(pair);
        }
    }
}
fn title(board: &Board) -> String {
    if board.title.is_empty() {
        format!("Sketch {}", board.id)
    } else {
        board.title.clone()
    }
}
impl Editor {
    fn number(&self) -> u64 {
        self.head
            .as_ref()
            .map(|h| h.board.change)
            .unwrap_or_default()
    }
    fn settled(&mut self, s: &Settlement) {
        s.selection(&mut self.selected);
        for g in self.gesture.iter_mut().chain(self.join.iter_mut()) {
            match &mut g.drag {
                Drag::Move(ids) | Drag::Erase(ids) | Drag::Marquee(ids) => s.selection(ids),
                Drag::Resize(id, _) | Drag::Reconnect(id, _) => s.id(id),
                Drag::Join(_, end) => s.end(end),
                _ => {}
            }
        }
        if let Some((Label::Object(id), since)) = &mut self.editing {
            s.id(id);
            *since = s.version(*id, Field::Text, *since);
        }
        self.question.settle(s);
    }
}
