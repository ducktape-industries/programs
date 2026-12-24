//! One network drawing per route, whether framed by a document or open on its own.
mod agent;
mod drawing;
mod gesture;
mod input;
mod keep;
mod pending;
mod read;
mod records;
mod scene;
#[cfg(test)]
mod tests;
mod ui;
mod writes;

use borsh::{BorshDeserialize, BorshSerialize};
use gesture::{Batch, Drag, Gesture, Tool};
use pending::{Paper, Settlement, Status};
use scene::{Camera, Selection};
use sketch_contract::{Board, Change, Field, Head, Kind, PageRequest, Point, Snapshot, Value, ask};
use std::collections::BTreeMap;
use view::Paged;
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
#[derive(Clone, Copy, BorshSerialize, BorshDeserialize)]
enum Label {
    Title,
    Object(u64),
    New(Point),
}
/// An account's paper on a board, by both their numbers; account 0 only reads.
type Place = (u64, u64);
/// What went unsaved away from what is shown, and the board it was for.
type Elsewhere = (Option<Place>, String);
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
    place: Option<Place>,
    visit: Option<u64>,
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
    target: Option<sketch_contract::Area>,
    through: u64,
    inline_edit: bool,
    hover: Option<u64>,
    grip: Option<view::CursorStyle>,
    is_recorded: bool,
}
#[derive(Default)]
pub struct Sketches {
    session: Session,
    visits: view::Visits,
    editor: Editor,
    left: BTreeMap<Place, Editor>,
    elsewhere: Option<Elsewhere>,
    mine: Option<Paged<Board, Sketches>>,
    creating: Option<String>,
    copied: Option<String>,
    quickchat: view::Running,
    slots: view::unsent::Slots,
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
        ducklink::mint(&self.chain, sketch_contract::PROGRAM, &[&board.to_string()])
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
        Capability::Store,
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
        cx.follow_running(
            self,
            quickchat_contract::PROGRAM,
            |v| &mut v.quickchat,
            |_, _| {},
        );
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
                v.mine = None;
                v.creating = None;
                v.enter(cx);
                v.follow_left(cx);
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
        self.put_by(cx);
        if let Some(mine) = &mut self.mine {
            mine.rest();
        }
        self.session.showing = None;
        cx.notify();
        if !self.session.ready {
            return;
        }
        let Some(board) = self.session.route.board else {
            return self.list(cx);
        };
        let account = self.session.account.unwrap_or_default();
        let place = (account, board);
        self.editor = self.take_up(place);
        self.editor.visit = self.session.route.change;
        self.follow(place, cx);
        self.refresh(place, cx);
    }
    fn follow_left(&mut self, cx: &mut Context<Self>) {
        let account = self.session.account;
        for (_, e) in self.left.iter_mut().filter(|(p, _)| Some(p.0) != account) {
            e.watch = None;
        }
        for place in self.left_here() {
            self.follow(place, cx);
            self.refresh(place, cx);
        }
    }
    fn follow(&mut self, place: Place, cx: &mut Context<Self>) {
        let followed = self.at(place).is_none_or(|e| e.watch.is_some());
        if followed {
            return;
        }
        let (account, board) = place;
        let watch = cx.watch(ask::Board { board, account }, move |v, head, cx| {
            let Some(e) = v.at(place) else { return };
            let held = e.head.as_ref().map(|h| h.board.change);
            match head {
                Ok(Some(head)) => {
                    let behind = held.is_none_or(|held| held < head.board.change);
                    if behind {
                        v.refresh(place, cx);
                    }
                }
                Ok(None) => v.refresh(place, cx),
                Err(refused) => {
                    e.failed = Some(refused.message);
                    cx.notify();
                }
            }
        });
        if let Some(e) = self.at(place) {
            e.watch = Some(watch);
        }
    }
    fn refresh_here(&mut self, cx: &mut Context<Self>) {
        if let Some(place) = self.editor.place {
            self.refresh(place, cx);
        }
    }
    fn refresh(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(e) = self.at(place) else {
            return;
        };
        if e.reading.is_some() {
            e.again = true;
            return;
        }
        let since = e.head.as_ref().map(|h| h.board.change);
        let host = cx.host();
        e.reading = Some(cx.spawn(async move |this, cx| {
            let result = read::refresh(host, place.1, place.0, since, |rows| {
                let _ = this.update(cx, |v, cx| v.drawn(place, rows, cx));
            });
            let result = result.await;
            let _ = this.update(cx, |v, cx| v.refreshed(place, result, cx));
        }));
        cx.notify();
    }
    fn drawn(&mut self, place: Place, rows: Vec<Snapshot>, cx: &mut Context<Self>) {
        if let Some(e) = self.at(place) {
            e.paper.scene.apply(rows);
            e.fit = true;
            cx.notify();
        }
    }
    fn refreshed(
        &mut self,
        place: Place,
        result: Result<Option<read::Refresh>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(e) = self.at(place) else {
            return;
        };
        e.reading = None;
        e.failed = None;
        let again = std::mem::take(&mut e.again);
        let mut visit = None;
        let read = matches!(result, Ok(Some(_)));
        match result {
            Ok(Some(read)) => {
                if read.opened {
                    e.fit = true;
                }
                let held = e.number();
                e.install(held, read.packets);
                e.missing = false;
                e.head = Some(read.head);
                if !again {
                    e.paper.read_again();
                }
                visit = e.visit.take();
            }
            Ok(None) => e.missing = true,
            Err(err) => {
                e.failed = Some(err.message);
                if e.head.is_none() {
                    e.paper.undrawn();
                }
            }
        }
        if let Some(n) = visit {
            self.locate(n, cx);
        }
        if read {
            self.flush(place, cx);
            self.send_when_ready(place, cx);
            self.look(place, cx);
        }
        if again {
            self.refresh(place, cx);
        }
        self.let_go(place);
        cx.notify();
    }
    fn list(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        match &mut self.mine {
            Some(mine) => mine.reread(cx),
            None => {
                let mine = move |reading: &Reading, after| {
                    let page = PageRequest { after, limit: None };
                    let mine = reading.host().query(ask::Mine { account, page });
                    async move { mine.await.map(|page| (page.items, page.next)) }
                };
                self.mine = Some(Paged::new(mine, |v: &mut Sketches| v.mine.as_mut(), cx));
            }
        }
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
    fn install(&mut self, held: u64, packets: Vec<sketch_contract::Packet>) {
        let Some((account, _)) = self.place else {
            return;
        };
        for settled in self.paper.install(account, held, packets) {
            self.settled(&settled);
        }
        let objects = &self.paper.scene.objects;
        self.selected.retain(|id| objects.contains_key(id));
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
