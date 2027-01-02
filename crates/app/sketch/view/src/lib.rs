//! One network drawing per route, whether framed by a document or open on its own. A board's
//! `Editor` holds its paper (`pending`), its reads (`read`), what is shown of it (`lens`), the hand
//! over it (`gesture`), the panel open on it and the question asked about it (`agent`).

#[macro_use(say)]
extern crate view as _;

mod agent;
mod drawing;
mod gesture;
mod input;
mod keep;
mod keys;
mod lens;
mod next;
mod pending;
mod read;
mod records;
mod said;
mod scene;
mod shortcuts;
#[cfg(test)]
mod tests;
mod ui;
mod writes;

use borsh::{BorshDeserialize, BorshSerialize};
use gesture::{Batch, Drag, Gesture, Hand, Tool};
use lens::{Lens, Sheet};
use pending::{Paper, Settlement, Status};
use read::{BoardRead, History, Settling};
use said::Notice;
use scene::Selection;
use sketch_contract::{
    Address, Board, Field, Head, Kind, PageRequest, Point, Snapshot, Value, ask,
};
use std::collections::BTreeMap;
use view::Paged;
use view::accounts::Accounts;
use view::methods::{KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

/// The board shown, and what of it the link that led there names.
#[derive(Default, Clone, PartialEq, Debug)]
struct Route {
    board: Option<u64>,
    names: Option<Address>,
}
impl Route {
    fn board(board: u64) -> Self {
        Self {
            board: Some(board),
            names: None,
        }
    }
    fn parse(s: &str) -> Self {
        let parts: Vec<&str> = s.trim_matches('/').split('/').collect();
        let board = parts.first().and_then(|v| v.parse().ok());
        let names = Address::parse(&parts).filter(|at| !matches!(at, Address::Board(_)));
        Self { board, names }
    }
}
#[derive(Default)]
enum Panel {
    #[default]
    None,
    More(ui::Menu),
    Style(ui::Part),
    History(Box<History>),
    Ask,
    Text(Typing),
    Objects,
    /// The objects a connection drawn by keys may end at.
    Ends,
}
/// Words being typed on the board, and the change they were read at.
struct Typing {
    label: Label,
    since: u64,
    /// What the field opened with, or nothing where the words in it are already the person's own.
    was: Option<String>,
    words: TextField,
    /// How high its words are on the board with the room around them, once they are drawn.
    high: Option<u32>,
}
impl Typing {
    fn is_changed(&self) -> bool {
        self.was.as_deref() != Some(&*self.words.text())
    }
    fn is_a_name_as_it_stands(&self) -> bool {
        matches!(self.label, Label::Title) && !self.is_changed()
    }
}
impl Panel {
    fn is_none(&self) -> bool {
        matches!(self, Panel::None)
    }
    fn history(&mut self) -> Option<&mut History> {
        match self {
            Panel::History(history) => Some(history),
            _ => None,
        }
    }
    fn typing(&self) -> Option<&Typing> {
        match self {
            Panel::Text(typing) => Some(typing),
            _ => None,
        }
    }
    fn menu(&self) -> Option<&ui::Menu> {
        match self {
            Panel::More(menu) => Some(menu),
            _ => None,
        }
    }
    fn menu_mut(&mut self) -> Option<&mut ui::Menu> {
        match self {
            Panel::More(menu) => Some(menu),
            _ => None,
        }
    }
    fn part(&self) -> Option<ui::Part> {
        match self {
            Panel::Style(part) => Some(*part),
            _ => None,
        }
    }
    fn name(&self) -> Option<&Typing> {
        self.typing()
            .filter(|typing| matches!(typing.label, Label::Title))
    }
    fn typing_mut(&mut self) -> Option<&mut Typing> {
        match self {
            Panel::Text(typing) => Some(typing),
            _ => None,
        }
    }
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
#[derive(Default)]
struct Editor {
    place: Option<Place>,
    visit: Option<Address>,
    head: Option<Head>,
    watch: Option<Standing>,
    board: BoardRead,
    settling: BTreeMap<u64, Settling>,
    paper: Paper,
    selected: Selection,
    lens: Lens,
    hand: Hand,
    style: Vec<Value>,
    copy: Option<Batch>,
    panel: Panel,
    jump: Option<Task<()>>,
    question: agent::Question,
    rejected: Vec<(pending::Draft, String)>,
    notice: Option<Notice>,
    inline_edit: bool,
    is_recorded: bool,
}
/// The board asked for: on its way under its request, or why it was not made.
#[derive(Default)]
enum Creating {
    #[default]
    No,
    Sent(String),
    Refused(String),
}
/// What the board shown still wants of the network and could not read.
#[derive(Clone, Copy)]
enum Unread {
    Board,
    Seed,
    Change(u64),
}
#[derive(Default)]
pub struct Sketches {
    session: Session,
    visits: view::Visits,
    editor: Editor,
    left: BTreeMap<Place, Editor>,
    elsewhere: Option<Elsewhere>,
    mine: Option<Paged<Board, Sketches>>,
    creating: Creating,
    answers: design::Answers,
    accounts: Accounts,
    keys_owed: design::KeysOwed<()>,
    /// Whether the paper was pressed or heard a key since it got the keys.
    is_worked_on: bool,
    walks: ui::Walks,
    told: ui::Aloud,
    /// What opens a conversation for a question to an agent.
    questions: view::Seat,
    slots: view::unsent::Slots,
}
#[derive(Default)]
struct Session {
    account: Option<u64>,
    key: Option<KeyState>,
    chain: String,
    route: Route,
    inline: bool,
    still: bool,
    framed: bool,
    seed: Loadable<String>,
    sequence: u64,
    cancel: bool,
    ready: bool,
}
impl Session {
    fn request(&mut self) -> String {
        self.sequence += 1;
        let seed = self.seed.ready().map(String::as_str).unwrap_or_default();
        format!("{seed}:{}", self.sequence)
    }
    fn link(&self, to: &Address) -> Option<String> {
        let path = to.path();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, sketch_contract::PROGRAM, &path)
    }
    fn link_here(&self) -> Option<String> {
        self.link(&Address::Board(self.route.board?))
    }
}
impl View for Sketches {
    const NAME: &'static str = crate::sentences::sketch.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/pencil.svg";
    const SHORTCUTS: &'static [view::Shortcut] = shortcuts::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Op,
        Capability::Link,
        Capability::Clipboard,
        Capability::Store,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        view::Visits::follow_links(
            cx,
            |v| &mut v.visits,
            |route| Some(Route::parse(route)).filter(|route| route.board.is_some()),
            |v, route, cx| {
                v.open(route, cx);
                cx.notify();
            },
        );
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |v| &mut v.visits,
            |v, place, cx| v.return_to(place, cx),
        );
        cx.follow_seat(self, questions_trait::NAME, |v| &mut v.questions, |_, _| {});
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
                v.accounts = Accounts::follow(cx, |v| &mut v.accounts);
                v.session.chain = s.chain_id;
                v.mine = None;
                v.creating = Creating::No;
                v.enter(cx);
                v.follow_left(cx);
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<WatchKey>((), |v, key, cx| match key {
            Ok(key) => {
                v.session.key = Some(key);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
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
        view::unsent::Slots::follow(cx);
        cx.observe_self(|v, w, cx| {
            v.settle_keys(w);
            v.showing(cx)
        })
        .detach();
    }
}
export_view!(Sketches);

impl Sketches {
    fn seed(&mut self, cx: &mut Context<Self>) {
        let random = cx.host().ask::<HostRandom>(16);
        let seed = async move { random.await.map(|bytes| abi::hex(&bytes)) };
        cx.load(self, seed, |v| &mut v.session.seed);
    }
    fn unread(&self) -> Option<(Unread, String)> {
        let e = &self.editor;
        let board = e.board.failed().map(|why| (Unread::Board, why.to_owned()));
        let draws = self.session.account.is_some() && !self.session.still;
        let seed = self.session.seed.failed().filter(|_| draws);
        let seed = seed.map(|refusal| (Unread::Seed, design::sentence(refusal)));
        let change = e.settling.iter().find_map(|(change, settling)| {
            let why = settling.failed()?;
            Some((Unread::Change(*change), why.to_owned()))
        });
        board.or(seed).or(change)
    }
    fn read_again(&mut self, what: Unread, cx: &mut Context<Self>) {
        let Some(place) = self.editor.place else {
            return;
        };
        match what {
            Unread::Board => self.refresh(place, cx),
            Unread::Seed => self.seed(cx),
            Unread::Change(change) => self.settle(place, change, cx),
        }
        cx.notify();
    }
    fn has_an_account(&self) -> bool {
        self.session.account.is_some()
    }
    fn nobody(&self) -> Option<Nobody> {
        let session = &self.session;
        Nobody::of(&session.chain, session.account, session.key.as_ref())
    }
    fn editable(&self) -> bool {
        self.has_an_account()
            && self.session.seed.ready().is_some()
            && self.editor.head.is_some()
            && self.session.framed
            && !self.session.still
            && (!self.session.inline || self.editor.inline_edit)
    }
    fn offers_editing(&self) -> bool {
        let session = &self.session;
        let is_read = session.still | self.editable();
        let can_send = session.account.is_some() & session.seed.ready().is_some();
        session.inline & can_send & !is_read
    }
    fn leave_board(&mut self, cx: &mut Context<Self>) {
        if self.visits.pops(1) {
            self.visits.replaces();
            self.open(Route::default(), cx);
        } else {
            self.visits.back(cx);
        }
    }
    fn show_my_boards(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.visits.replaces(),
            false => self.visits.steps_under(),
        }
        self.open(Route::default(), cx);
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
        let names = route.names.clone();
        self.session.route = route;
        let jumping = same && self.editor.head.is_some();
        if jumping {
            if let Some(names) = names {
                self.shows(names, cx);
            }
        } else {
            self.enter(cx);
        }
        cx.notify();
    }
    fn enter(&mut self, cx: &mut Context<Self>) {
        let sheet = self.editor.lens.sheet;
        self.put_by(cx);
        if let Creating::Refused(_) = self.creating {
            self.creating = Creating::No;
        }
        cx.notify();
        if !self.session.ready {
            return self.editor.goes_on(sheet);
        }
        let Some(board) = self.session.route.board else {
            return self.list(cx);
        };
        let account = self.session.account.unwrap_or_default();
        let place = (account, board);
        self.editor = self.take_up(place);
        self.editor.visit = self.session.route.names.clone();
        self.editor.goes_on(sheet);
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
                    let is_behind = held.is_none_or(|held| held < head.board.change);
                    let is_heard_again = e.board.failed().is_some();
                    if is_behind || is_heard_again {
                        v.refresh(place, cx);
                    }
                }
                Ok(None) => v.refresh(place, cx),
                Err(refused) => {
                    e.board.refused(refused);
                    cx.notify();
                }
            }
        });
        if let Some(e) = self.at(place) {
            e.watch = Some(watch);
        }
    }
    fn refresh(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(e) = self.at(place) else {
            return;
        };
        if let BoardRead::Reading { again, .. } = &mut e.board {
            *again = true;
            return;
        }
        let since = e.head.as_ref().map(|h| h.board.change);
        let host = cx.host();
        let read = cx.spawn(async move |this, cx| {
            let result = read::refresh(host, place.1, place.0, since, |rows, is_all| {
                let _ = this.update(cx, |v, cx| v.drawn(place, rows, is_all, cx));
            });
            let result = result.await;
            let _ = this.update(cx, |v, cx| v.refreshed(place, result, cx));
        });
        e.board = BoardRead::Reading {
            again: false,
            _read: read,
        };
        cx.notify();
    }
    fn drawn(&mut self, place: Place, rows: Vec<Snapshot>, is_all: bool, cx: &mut Context<Self>) {
        let is_embedded = self.session.inline;
        if let Some(e) = self.at(place) {
            e.paper.scene.apply(rows);
            e.opens(is_embedded, is_all);
            cx.notify();
        }
    }
    fn refreshed(
        &mut self,
        place: Place,
        result: Result<Option<read::Refresh>, Error>,
        cx: &mut Context<Self>,
    ) {
        let is_embedded = self.session.inline;
        let Some(e) = self.at(place) else {
            return;
        };
        let read_on = std::mem::take(&mut e.board);
        let again = matches!(read_on, BoardRead::Reading { again: true, .. });
        let mut visit = None;
        let read = matches!(result, Ok(Some(_)));
        match result {
            Ok(Some(read)) => {
                let held = e.number();
                e.install(held, read.packets);
                if read.opened {
                    e.opens(is_embedded, true);
                }
                e.head = Some(read.head);
                if !again {
                    for stood in e.paper.read_again() {
                        e.settled(&stood);
                    }
                    e.chooses_what_stands();
                }
                visit = e.visit.take();
            }
            Ok(None) => e.board = BoardRead::Missing,
            Err(err) => {
                e.board = BoardRead::Failed(design::sentence(&err));
                if e.head.is_none() {
                    e.paper.undrawn();
                }
            }
        }
        if let Some(names) = visit {
            self.shows(names, cx);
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
    fn where_it_stands(&self) -> view::Stands {
        let board = self.session.route.board;
        let id = board.map(|id| id.to_string()).unwrap_or_default();
        view::Stands::page(usize::from(board.is_some()), id)
    }
    fn showing(&mut self, cx: &mut Context<Self>) {
        self.editor.show();
        let board = self.session.route.board;
        let id = board.map(|id| id.to_string()).unwrap_or_default();
        self.visits.settle(self.where_it_stands(), cx);
        if self.session.ready {
            let read = self.editor.head.as_ref().map(|head| title(&head.board));
            let title = match board {
                Some(_) => read.unwrap_or_default(),
                None => say!(sketch).to_owned(),
            };
            cx.set_title(title);
            cx.set_showing(id);
        }
    }
}
fn title(board: &Board) -> String {
    if board.title.is_empty() {
        say!(sketch_id, id = board.id)
    } else {
        board.title.clone()
    }
}
impl Editor {
    fn opens(&mut self, is_embedded: bool, is_all: bool) {
        if !is_embedded {
            self.lens.open(&self.paper.scene, is_all);
        } else if is_all {
            self.fit_to(None);
        }
    }
    fn fit_to(&mut self, area: Option<sketch_contract::Area>) {
        self.lens.fit(area, &self.paper.scene);
    }
    fn show(&mut self) {
        let (view, scale) = (self.lens.view(), self.lens.camera.scale);
        self.paper.scene.show(view, scale);
    }
    /// Draws on `sheet`, the paper another board leaves behind it: the pane is told where its paper
    /// lies only as that moves.
    fn goes_on(&mut self, sheet: Sheet) {
        if sheet.is_sized() {
            self.lens.placed(sheet, &self.paper.scene);
        }
    }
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
        self.chooses_what_stands();
    }
    fn chooses_what_stands(&mut self) {
        let objects = &self.paper.scene.objects;
        self.selected.retain(|id| objects.contains_key(id));
    }
    fn settled(&mut self, s: &Settlement) {
        s.selection(&mut self.selected);
        for g in self.hand.gestures() {
            match &mut g.drag {
                Drag::Move(ids) | Drag::Erase(ids) | Drag::Marquee(ids) => s.selection(ids),
                Drag::Resize(id, _) | Drag::Rotate(id, _) | Drag::Reconnect(id, _) => s.id(id),
                Drag::Next((id, _)) => s.id(id),
                Drag::Join(_, end) => s.end(end),
                Drag::Pan(_) | Drag::Ink(_) | Drag::Box(_) => {}
            }
        }
        let hand = &mut self.hand;
        let dot = hand.dot.as_mut().map(|(id, _)| id);
        for id in hand.hover.iter_mut().chain(&mut hand.near).chain(dot) {
            s.id(id);
        }
        if let Some(Typing {
            label: Label::Object(id),
            since,
            ..
        }) = self.panel.typing_mut()
        {
            s.id(id);
            *since = s.version(*id, Field::Text, *since);
        }
        self.question.settle(s);
    }
}

view::sentences!();
