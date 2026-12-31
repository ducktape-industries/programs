use crate::{
    host::{Error, Shape, malformed},
    methods::{self, Method},
    wire::{ElementIdWire, Event, Frame, MediaState, Node, Request, TrackState},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    marker::PhantomData,
    rc::{Rc, Weak},
};

const FOUNDED: u64 = 1_500_000_000_000;

type Key = (String, Option<String>);
type Handler = Box<dyn FnMut(&Request) -> Option<Event>>;
type Stream = Rc<RefCell<StreamState>>;
type Hook = Box<dyn FnMut(&FakeHost, &Frame, Option<&Node>)>;

#[derive(Default)]
struct State {
    asks: HashMap<Key, Handler>,
    refusals: HashMap<Key, Handler>,
    streams: HashMap<Key, Stream>,
    requests: Vec<Request>,
    // the asks a handler left out (`never`), until `answer_held` answers them or the view
    // cancels them
    held: Vec<Request>,
    events: Vec<Event>,
    // what the node answered since the last `round`, where it stands `far_away`
    on_the_way: Option<Vec<Event>>,
    after_frame: Vec<Hook>,
    declared: Option<Vec<methods::Capability>>,
    pieces: Vec<Piece>,
    store: Rc<RefCell<Store>>,
    standing: HashMap<String, Vec<Watcher>>,
    stands_none: bool,
    press_is_spent: bool,
    fills: BTreeMap<String, Option<String>>,
    answers_who_fills: bool,
    /// What the code of each program holds in a section, by the section's name.
    carried: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}

/// The program's store on this device, which hosts sharing it read and write as one.
#[derive(Default)]
struct Store {
    kept: BTreeMap<String, Vec<u8>>,
    secrets: BTreeMap<String, Vec<u8>>,
    turns: BTreeMap<String, Turns>,
}

/// One turn: who holds it, and who waits for it in order.
#[derive(Default)]
struct Turns {
    holder: Option<Holder>,
    waiting: VecDeque<Holder>,
}

/// A turn's subscription, by its host and id.
struct Holder {
    host: Weak<RefCell<State>>,
    id: u64,
}

struct Piece {
    path: Vec<ElementIdWire>,
    opens: Opens,
    handler: Option<u32>,
    state: Option<MediaState>,
}

#[derive(PartialEq)]
enum Opens {
    Camera(Option<String>),
    Microphone(Option<String>),
    Remote(methods::LiveTrack),
    Screen,
    Video(crate::wire::VideoFile),
    Sound(crate::wire::VideoFile),
    Picture(u64),
}

/// A typed host, by the shape of each request:
/// - an ask waits for its answer, so the test says what comes back
///   ([`handle`](Self::handle), [`refuse`](Self::refuse) or
///   [`never`](Self::never)); an ask nothing answers fails the test;
/// - a subscription stays open, quiet until the test feeds it through
///   [`stream`](Self::stream), before or after the view subscribes, but for what a host says to
///   every view that asks: one a test has not taken the feed of before the view opens hears that it
///   stands in a pane, and that its window holds a visit before the one it shows; and where the view
///   subscribes to its session again, it hears the one it was last sent;
/// - what a view asks of a role, by its own crate or its trait, comes to the handler of that, each to one
///   of its own where both are called the same. The role is filled by a program of its own name until a
///   test says who [`fills`](Self::fills) it, or that its own handler of `programs` answers that
///   ([`answers_who_fills`](Self::answers_who_fills));
/// - no program was renamed, unless a handler of `programs` says so, and the code of none carries what
///   a view asks of every one, until a test says what it [`carries`](Self::carries);
/// - a notify waits for nothing.
///
/// Every request is recorded: [`requests`](Self::requests).
#[derive(Clone, Default)]
pub struct FakeHost(Rc<RefCell<State>>);
pub struct WeakHost(Weak<RefCell<State>>);
impl WeakHost {
    pub fn upgrade(&self) -> Option<FakeHost> {
        self.0.upgrade().map(FakeHost)
    }
}

fn key<C: Method>() -> Key {
    let target = C::TARGET.map(|target| match C::BY_TRAIT {
        true => by_the_trait(target),
        false => target.to_owned(),
    });
    (C::KIND.to_owned(), target)
}

const BY_ITS_TRAIT: &str = " by its trait";

/// Where a test handles what is asked by the trait `of`, apart from what a role called the same is
/// asked by its own crate.
fn by_the_trait(of: &str) -> String {
    format!("{of}{BY_ITS_TRAIT}")
}

fn find<'a, T>(
    map: &'a mut HashMap<Key, T>,
    kind: &str,
    target: Option<&str>,
) -> Option<&'a mut T> {
    let exact = (kind.to_owned(), target.map(str::to_owned));
    if map.contains_key(&exact) {
        return map.get_mut(&exact);
    }
    map.get_mut(&(kind.to_owned(), None))
}

impl FakeHost {
    /// Answers each ask of `C` with what `handler` returns.
    pub fn handle<C: Method>(
        &self,
        mut handler: impl FnMut(C::Request) -> Result<C::Reply, Error> + 'static,
    ) {
        self.handle_or_hold::<C>(move |request| Some(handler(request)));
    }

    pub fn handle_or_hold<C: Method>(
        &self,
        handler: impl FnMut(C::Request) -> Option<Result<C::Reply, Error>> + 'static,
    ) {
        let mut state = self.0.borrow_mut();
        state.asks.insert(key::<C>(), answer::<C>(handler));
        tells_who_fills(&mut state);
    }

    pub fn ends<C: Method>(
        &self,
        mut handler: impl FnMut(C::Request) -> Result<C::Reply, Error> + 'static,
    ) {
        self.0.borrow_mut().refusals.insert(
            key::<C>(),
            answer::<C>(move |request| Some(handler(request))),
        );
    }

    /// The host never answers an ask of `C`: it stays pending.
    pub fn never<C: Method>(&self) {
        self.handle_or_hold::<C>(|_| None);
    }

    pub fn mints(&self, run: u64) {
        let mut drawn = 0u64;
        self.handle::<methods::HostRandom>(move |length| {
            if length != methods::ID_BYTES {
                return Ok(vec![7; length as usize]);
            }
            drawn += 1;
            Ok([run.to_be_bytes(), drawn.to_be_bytes()].concat())
        });
    }

    // Answers now, with what answers `C` by then, every ask of `C` the host held out (`never`)
    // and the view still waits for: a host slow to answer, not one that never does. Each lands
    // on the view's next tick.
    pub fn answer_held<C: Method>(&self) {
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        let (kind, target) = key::<C>();
        let (asked, kept): (Vec<Request>, Vec<Request>) = std::mem::take(&mut state.held)
            .into_iter()
            .partition(|request| matches::<C>(state, request));
        state.held = kept;
        for request in asked {
            if request.kind == WATCH {
                let target = target_of(state, &request);
                let answer = stood(state, &request, target.as_deref()).flatten();
                state.events.extend(answer);
                continue;
            }
            let answer = find(&mut state.asks, &kind, target.as_deref())
                .expect("answer_held answers with the handler `C` has: give it one first");
            match answer(&request) {
                Some(event) => state.events.push(event),
                None => state.held.push(request),
            }
        }
        if writes(kind.as_str()) {
            moved(state, |_| true);
        }
    }

    /// The node stands far away from now on: what it answers waits for the next
    /// [`round`](Self::round), so a test counts how often in a row a view has to ask it.
    pub fn far_away(&self) {
        self.0.borrow_mut().on_the_way = Some(Vec::new());
    }

    /// All that the node was asked until now is answered at once.
    pub fn round(&self) {
        let mut state = self.0.borrow_mut();
        let answers = state.on_the_way.as_mut().map(std::mem::take);
        let answers = answers.expect("a node that is not `far_away` answers by itself");
        assert!(!answers.is_empty(), "the node has nothing to answer");
        state.events.extend(answers);
    }

    pub fn measure_text(&self) {
        self.handle::<methods::MeasureText>(|runs| {
            let sizes = runs.iter().map(|run| methods::TextSize {
                width: run.text.chars().count() as f32 * run.size * 0.6,
                height: run.size * 1.6,
            });
            Ok(sizes.collect())
        });
    }

    /// The chain stands at `status.height`, whose block came at `time`. `chain.status` says when the
    /// network was founded, as a node does, so a view that takes that for now reads wrong here too.
    pub fn at_tip(&self, status: methods::NodeStatus, time: u64) {
        let tip = methods::Facts {
            height: status.height,
            time,
            ..methods::Facts::default()
        };
        let status = methods::NodeStatus {
            time: FOUNDED,
            ..status
        };
        self.handle::<methods::ChainStatus>(move |()| Ok(status.clone()));
        self.handle::<methods::ChainFacts>(move |_| {
            Ok(methods::FactsPage {
                blocks: vec![tip.clone()],
                listed_from: None,
            })
        });
    }

    /// The app is one from before `C`: `host.methods` lists every other method.
    pub fn is_older_than<C: Method>(&self) {
        let kinds = methods::ALL.iter().filter(|kind| **kind != C::KIND);
        let hosted = methods::Hosted {
            level: crate::wire::WIRE_LEVEL,
            kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
        };
        self.handle::<methods::HostMethods>(move |()| Ok(hosted.clone()));
    }

    /// Refuses every ask of and subscription to `C`.
    pub fn refuse<C: Method>(&self, code: &str, message: &str) {
        let refusal = Error::new(code, message);
        let mut state = self.0.borrow_mut();
        let ask = refusal.clone();
        state
            .asks
            .insert(key::<C>(), answer::<C>(move |_| Some(Err(ask.clone()))));
        state
            .refusals
            .insert(key::<C>(), answer::<C>(move |_| Some(Err(refusal.clone()))));
    }

    pub fn spends_the_press(&self) {
        self.0.borrow_mut().press_is_spent = true;
    }

    pub fn refuse_unlisted(&self, hosted: &methods::Hosted) {
        let refused = |request: &Request| {
            let message = format!("unknown request `{}`", request.kind);
            Some(Event::Response {
                id: request.id,
                result: Err(Error::new(methods::refusal::UNKNOWN_REQUEST, message)),
                done: true,
            })
        };
        let mut state = self.0.borrow_mut();
        for kind in methods::ALL.iter().filter(|kind| !hosted.has(kind)) {
            let key = ((*kind).to_owned(), None);
            state.asks.insert(key.clone(), Box::new(refused));
            state.refusals.insert(key, Box::new(refused));
        }
    }

    pub fn runs_no_bulk(&self) -> String {
        let refused = Error::new(::error::code::UNKNOWN_PROGRAM, abi::bulk::PROGRAM);
        self.refuse::<methods::OpBulk>(&refused.code, &refused.message);
        crate::design::sentence(&refused)
    }

    pub fn runs(&self, programs: &[&str]) {
        let runs: Vec<String> = programs.iter().map(|&program| program.to_owned()).collect();
        self.handle::<methods::Query<programs_role::Contract>>(move |asked| {
            let program = match asked {
                programs_role::Query::Program(program) => program,
                programs_role::Query::Names { names, .. } => {
                    return Ok(programs_role::mock::held(names, None));
                }
                programs_role::Query::Renames(_) => {
                    return Ok(programs_role::Reply::Renames(Vec::new()));
                }
                _ => panic!("only whether a program runs is known here: {asked:?}"),
            };
            let entry = runs.contains(&program).then(|| programs_role::Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            });
            Ok(programs_role::Reply::Program { height: 1, entry })
        });
        moved(&mut self.0.borrow_mut(), |program| {
            program == abi::role::PROGRAMS
        });
    }

    pub fn answers_who_fills(&self) {
        self.0.borrow_mut().answers_who_fills = true;
    }

    /// The program that fills `role` from now on, or that none does.
    pub fn fills(&self, role: &str, program: Option<&str>) {
        let mut state = self.0.borrow_mut();
        let program = program.map(str::to_owned);
        state.fills.insert(role.to_owned(), program);
        tells_who_fills(&mut state);
    }

    /// What the code of each program carries in `section`, by the program's name.
    pub fn carries(&self, section: &str, by: &[(&str, &[u8])]) {
        let carried = by.iter();
        let carried = carried.map(|(program, bytes)| ((*program).to_owned(), bytes.to_vec()));
        let mut state = self.0.borrow_mut();
        state.carried.insert(section.to_owned(), carried.collect());
    }

    /// The feed of `C`'s subscriptions: every one the view opens, before or
    /// after this call, hears what it sends. One feed per method: a second
    /// call hands out the same one.
    pub fn stream<C: Method>(&self) -> StreamSender<C> {
        let state = self
            .0
            .borrow_mut()
            .streams
            .entry(key::<C>())
            .or_default()
            .clone();
        StreamSender {
            state,
            host: self.clone(),
            marker: PhantomData,
        }
    }

    /// The feed of `C`'s next subscriptions, in place of what `ends`, `refuse` or a feed closed before
    /// answers them.
    pub fn feeds<C: Method>(&self) -> StreamSender<C> {
        self.0.borrow_mut().refusals.remove(&key::<C>());
        let feed = self.stream();
        feed.state.borrow_mut().closed = false;
        feed
    }

    pub fn stand<P: methods::Interface>(&self) -> Standings<P> {
        Standings {
            host: self.clone(),
            marker: PhantomData,
        }
    }

    pub fn landed(&self) {
        moved(&mut self.0.borrow_mut(), |_| true);
    }

    pub fn stands_none(&self) {
        self.0.borrow_mut().stands_none = true;
    }

    /// Every `C` the view asked, subscribed to or notified, in order.
    pub fn requests<C: Method>(&self) -> Vec<C::Request> {
        let state = self.0.borrow();
        (state.requests.iter())
            .filter(|request| matches::<C>(&state, request))
            .map(|r| C::decode_request(&r.payload).expect("valid capability request"))
            .collect()
    }

    pub fn visited(&self, place: methods::LinkPlace) -> Vec<String> {
        let visits = self.requests::<methods::LinkVisit>().into_iter();
        let there = visits.filter(|visit| visit.place == place);
        there.map(|visit| visit.link).collect()
    }

    // Seeds the host's own store: `value` kept under `key`, borsh-encoded
    // as a view's `store.set` keeps it.
    pub fn keep<T: borsh::BorshSerialize>(&self, key: &str, value: &T) {
        let bytes = methods::encode(value);
        let store = self.0.borrow().store.clone();
        store.borrow_mut().kept.insert(key.to_owned(), bytes);
    }

    // What the host's own store keeps under `key`, read as `T`; `None`
    // where it keeps nothing.
    pub fn kept<T: borsh::BorshDeserialize>(&self, key: &str) -> Option<T> {
        let store = self.0.borrow().store.clone();
        let bytes = store.borrow().kept.get(key).cloned()?;
        Some(methods::decode(&bytes).expect("a kept value reads as the type asked"))
    }

    // The keys the host's own store keeps under `prefix`, in byte order.
    pub fn keys_kept(&self, prefix: &str) -> Vec<String> {
        let store = self.0.borrow().store.clone();
        let keys: Vec<String> = store.borrow().kept.keys().cloned().collect();
        (keys.into_iter())
            .filter(|key| key.starts_with(prefix))
            .collect()
    }

    pub fn share_store(&self, with: &FakeHost) {
        let store = with.0.borrow().store.clone();
        self.0.borrow_mut().store = store;
    }

    pub fn keep_secret<T: borsh::BorshSerialize>(&self, key: &str, value: &T) {
        let bytes = methods::encode(value);
        let store = self.0.borrow().store.clone();
        store.borrow_mut().secrets.insert(key.to_owned(), bytes);
    }

    pub fn secret<T: borsh::BorshDeserialize>(&self, key: &str) -> Option<T> {
        let store = self.0.borrow().store.clone();
        let bytes = store.borrow().secrets.get(key).cloned()?;
        Some(methods::decode(&bytes).expect("a secret reads as the type asked"))
    }
    pub fn answer_with(
        &self,
        kind: &str,
        target: Option<&str>,
        mut handler: impl FnMut(&[u8]) -> Result<Vec<u8>, Error> + 'static,
    ) {
        let key = (kind.to_owned(), target.map(str::to_owned));
        let handler = Rc::new(RefCell::new(move |request: &Request| {
            Some(Event::Response {
                id: request.id,
                result: handler(&request.payload),
                done: true,
            })
        }));
        let ends = handler.clone();
        let mut state = self.0.borrow_mut();
        state.asks.insert(
            key.clone(),
            Box::new(move |request| (handler.borrow_mut())(request)),
        );
        state
            .refusals
            .insert(key, Box::new(move |request| (ends.borrow_mut())(request)));
    }
    pub fn send_raw(&self, kind: &str, target: Option<&str>, payload: Vec<u8>) -> bool {
        let mut state = self.0.borrow_mut();
        if kind == "program.changes" {
            moved(&mut state, |_| true);
        }
        let Some(stream) = find(&mut state.streams, kind, target).cloned() else {
            return false;
        };
        let stream = stream.borrow();
        if stream.closed || stream.ids.is_empty() {
            return false;
        }
        state
            .events
            .extend(stream.ids.iter().map(|id| Event::Response {
                id: *id,
                result: Ok(payload.clone()),
                done: false,
            }));
        true
    }

    #[cfg(feature = "scenario")]
    pub(crate) fn sent(&self) -> Vec<Request> {
        self.0.borrow().requests.clone()
    }
    pub fn downgrade(&self) -> WeakHost {
        WeakHost(Rc::downgrade(&self.0))
    }

    pub fn after_frame(&self, hook: impl FnMut(&FakeHost, &Frame, Option<&Node>) + 'static) {
        self.0.borrow_mut().after_frame.push(Box::new(hook));
    }

    pub(crate) fn media(&self, path: &[ElementIdWire], update: impl FnOnce(&mut MediaState)) {
        let mut state = self.0.borrow_mut();
        let Some(piece) = state.pieces.iter_mut().find(|piece| piece.path == path) else {
            return;
        };
        let mut next = piece.state.clone().unwrap_or_default();
        update(&mut next);
        if piece.state.as_ref() == Some(&next) {
            return;
        }
        piece.state = Some(next.clone());
        let told = piece.handler.map(|handler| Event::Media {
            handler,
            state: next,
        });
        state.events.extend(told);
    }

    pub(crate) fn told_track(&self, path: &[ElementIdWire]) -> Option<TrackState> {
        let state = self.0.borrow();
        let piece = state.pieces.iter().find(|piece| piece.path == path)?;
        Some(piece.state.as_ref()?.track.clone())
    }

    pub(super) fn reset_connection(&self) {
        let mut state = self.0.borrow_mut();
        state.events.clear();
        release(&state.store, &self.0, |_| true);
        for watchers in state.standing.values_mut() {
            watchers.clear();
        }
        for stream in state.streams.values() {
            let mut stream = stream.borrow_mut();
            stream.session = None;
            if let Some(host) = stream.host.take() {
                for id in stream.ids.drain(..) {
                    host.close_stream(id);
                }
            }
        }
    }
    pub(super) fn declare(&self, capabilities: Vec<methods::Capability>) {
        self.0.borrow_mut().declared = Some(capabilities);
    }
    pub(super) fn same(&self, other: &FakeHost) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    pub(super) fn owe(&self, events: Vec<Event>) {
        self.0.borrow_mut().events.extend(events);
    }
    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut self.0.borrow_mut().events)
    }
    pub(super) fn only_heads(&self, events: &[Event]) -> bool {
        let mut state = self.0.borrow_mut();
        let heads = find(&mut state.streams, crate::methods::ChainHeads::KIND, None);
        let ids = heads.map_or_else(Vec::new, |stream| stream.borrow().ids.clone());
        let head = |event: &Event| match event {
            Event::Response { id, result, .. } => result.is_ok() && ids.contains(id),
            _ => false,
        };
        !events.is_empty() && events.iter().all(head)
    }
    pub(super) fn owes_events(&self) -> bool {
        !self.0.borrow().events.is_empty()
    }

    pub fn accept(&self, frame: &Frame, host: &crate::host::Host, tree: Option<&Node>) {
        let new_tree = tree.filter(|_| moves_the_tree(frame));
        if let Some(icon) = new_tree.and_then(super::unbundled_icon) {
            panic!(
                "{icon}: the app bundles no such icon (gpui-kit's AllAssets), so it draws nothing"
            );
        }
        let mut state = self.0.borrow_mut();
        if let Some(tree) = new_tree {
            let mut held = std::mem::take(&mut state.pieces);
            state.pieces = super::pieces(tree)
                .into_iter()
                .map(|(path, node)| {
                    let (opens, handler) = match node {
                        Node::Camera {
                            device, on_state, ..
                        } => (Opens::Camera(device.clone()), *on_state),
                        Node::Microphone {
                            device, on_state, ..
                        } => (Opens::Microphone(device.clone()), *on_state),
                        Node::Remote {
                            track, on_state, ..
                        } => (Opens::Remote(track.clone()), *on_state),
                        Node::Screen { on_state, .. } => (Opens::Screen, *on_state),
                        Node::Video { file, on_state, .. } => {
                            (Opens::Video(file.clone()), *on_state)
                        }
                        Node::Sound { file, on_state, .. } => {
                            (Opens::Sound(file.clone()), *on_state)
                        }
                        Node::Image {
                            hash,
                            plays: Some(plays),
                            ..
                        } => (Opens::Picture(*hash), plays.on_state),
                        _ => unreachable!("a piece"),
                    };
                    let state = held
                        .iter()
                        .position(|piece| piece.path == path && piece.opens == opens)
                        .and_then(|at| held.swap_remove(at).state);
                    Piece {
                        path,
                        opens,
                        handler,
                        state,
                    }
                })
                .collect();
        }
        if let Some(capability) = state
            .declared
            .as_deref()
            .and_then(|declared| frame.undeclared(declared))
        {
            let name = capability.as_str();
            panic!(
                "{}: a {name} piece needs the `{name}` capability, \
                 which this view's CAPABILITIES does not declare",
                methods::refusal::UNDECLARED_CAPABILITY,
            );
        }
        for stream in state.streams.values() {
            let mut stream = stream.borrow_mut();
            stream.host = Some(host.clone());
            stream.ids.retain(|id| !frame.cancels.contains(id));
        }
        state
            .held
            .retain(|request| !frame.cancels.contains(&request.id));
        let granted = release(&state.store, &self.0, |id| frame.cancels.contains(&id));
        state.events.extend(granted);
        for watchers in state.standing.values_mut() {
            watchers.retain(|watcher| !frame.cancels.contains(&watcher.id));
        }
        let mut submitted = false;
        for request in &frame.requests {
            state.requests.push(request.clone());
            let unread = opened_link(request).filter(|link| !the_app_reads(link));
            assert!(
                unread.is_none(),
                "the view hands `{}` a link the app cannot read: {}. `ducklink::mint` writes one \
                 from the session's `chain_id`",
                request.kind,
                unread.unwrap_or_default(),
            );
            let by_role = opened_link(request).filter(|link| names_a_role(&state, link));
            assert!(
                by_role.is_none(),
                "the view hands `{}` a link by a role's name: {}. `Seat::mint` writes one at the \
                 program that fills the role",
                request.kind,
                by_role.unwrap_or_default(),
            );
            if let (Some(declared), Some((capability, _)), false) = (
                &state.declared,
                methods::Capability::of_kind(&request.kind),
                request.kind == methods::HostMethods::KIND,
            ) {
                assert!(
                    declared.contains(&capability),
                    "{}: `{}` needs the `{}` capability, \
                     which this view's CAPABILITIES does not declare",
                    methods::refusal::UNDECLARED_CAPABILITY,
                    request.kind,
                    capability.as_str()
                );
            }
            let target = target_of(&state, request);
            let (kind, target) = (request.kind.as_str(), target.as_deref());
            let shown = || {
                host.diagnostic(request.id)
                    .unwrap_or_else(|| String::from_utf8_lossy(&request.payload).into_owned())
            };
            let mut held = false;
            let event = match host.shape(request.id) {
                Shape::Notify => match find(&mut state.asks, kind, target) {
                    Some(answer) => answer(request),
                    None => kept(&mut state, request),
                },
                Shape::Ask => {
                    let sends = matches!(
                        kind,
                        "op.submit" | methods::OpBulk::KIND | methods::OpSubmitEach::KIND
                    );
                    let is_refused = sends && std::mem::take(&mut state.press_is_spent);
                    if is_refused {
                        Some(Event::Response {
                            id: request.id,
                            result: Err(Error::new(
                                methods::refusal::NEEDS_GESTURE,
                                "this op asks the person and needs a press or key",
                            )),
                            done: true,
                        })
                    } else if asks_for_its_networks_words(&state, target, request) {
                        Some(says_nothing_itself(request.id))
                    } else if let Some(answer) = said_of_programs(&state, target, request) {
                        Some(Event::Response {
                            id: request.id,
                            result: Ok(answer),
                            done: true,
                        })
                    } else if let Some(answer) = find(&mut state.asks, kind, target) {
                        let answered = answer(request);
                        held = answered.is_none();
                        answered
                    } else if kind == methods::OpBulk::KIND {
                        let answered = bulk(&mut state, request);
                        held = answered.is_none();
                        answered
                    } else if let Some(answer) = kept(&mut state, request) {
                        Some(answer)
                    } else if methods::former::ALL.contains(&kind) {
                        Some(Event::Response {
                            id: request.id,
                            result: Err(Error::new(
                                methods::refusal::UNKNOWN_REQUEST,
                                "only an older app answers this name",
                            )),
                            done: true,
                        })
                    } else if find(&mut state.streams, kind, target).is_some() {
                        panic!(
                            "the view asks `{kind}` {}, and `stream` feeds only subscriptions: \
                             answer the ask with `handle`, `refuse` or `never`",
                            shown()
                        )
                    } else {
                        panic!(
                            "unhandled ask `{kind}` {}: the view waits for its answer, so say \
                             what comes back with `handle`, `refuse` or `never`",
                            shown()
                        )
                    }
                }
                Shape::Subscription => {
                    if let Some(refuse) = find(&mut state.refusals, kind, target) {
                        refuse(request)
                    } else if let Some(answer) = turned(&mut state, &self.0, request, target) {
                        answer
                    } else if let Some(answer) = stood(&mut state, request, target) {
                        answer
                    } else {
                        if find(&mut state.streams, kind, target).is_none() {
                            assert!(
                                find(&mut state.asks, kind, target).is_none(),
                                "the view subscribes to `{kind}` {}, and `handle` and `never` \
                                 answer only asks: a subscription stays open by itself, and \
                                 `stream` feeds it",
                                shown()
                            );
                        }
                        let stream = match find(&mut state.streams, kind, target) {
                            Some(stream) => stream.clone(),
                            None => state
                                .streams
                                .entry((kind.to_owned(), target.map(str::to_owned)))
                                .or_insert_with(|| unfed(kind))
                                .clone(),
                        };
                        let mut stream = stream.borrow_mut();
                        stream.host = Some(host.clone());
                        stream.ids.push(request.id);
                        if stream.closed {
                            host.close_stream(request.id);
                        }
                        let stands = (stream.session.clone()).or_else(|| stream.held.clone());
                        stands.map(|payload| Event::Response {
                            id: request.id,
                            result: Ok(payload),
                            done: false,
                        })
                    }
                }
            };
            submitted |= event.is_some() && writes(kind);
            if held {
                state.held.push(request.clone());
            }
            let State {
                on_the_way, events, ..
            } = &mut *state;
            match on_the_way {
                Some(on_the_way) if asks_the_node(kind) => on_the_way.extend(event),
                _ => events.extend(event),
            }
        }
        if submitted {
            moved(&mut state, |_| true);
        }
        drop(state);
        let mut hooks = std::mem::take(&mut self.0.borrow_mut().after_frame);
        for hook in &mut hooks {
            hook(self, frame, tree);
        }
        let mut state = self.0.borrow_mut();
        hooks.append(&mut state.after_frame);
        state.after_frame = hooks;
    }
}

fn asks_the_node(kind: &str) -> bool {
    use methods::Capability::{Blob, Chain, Op, Program};
    methods::Capability::of_kind(kind)
        .is_some_and(|(capability, _)| matches!(capability, Blob | Chain | Op | Program))
}

/// Whether the tree the host shows is another one after this frame.
pub(super) fn moves_the_tree(frame: &Frame) -> bool {
    frame.root.is_some() | !frame.patches.is_empty()
}

/// What a subscription hears whose feed no test took.
fn unfed(kind: &str) -> Stream {
    let held = match kind {
        methods::FramingGiven::KIND => {
            let in_a_pane = methods::Framing::default();
            Some(methods::FramingGiven::encode_reply(&in_a_pane))
        }
        methods::HostBefore::KIND => Some(methods::HostBefore::encode_reply(&true)),
        _ => None,
    };
    Rc::new(RefCell::new(StreamState {
        held,
        ..StreamState::default()
    }))
}

fn opened_link(request: &Request) -> Option<String> {
    let link = match request.kind.as_str() {
        methods::LinkVisit::KIND => {
            methods::LinkVisit::decode_request(&request.payload).map(|visit| visit.link)
        }
        _ => return None,
    };
    link.ok()
}

pub(super) fn the_app_reads(link: &str) -> bool {
    if link.starts_with("mailto:") {
        return methods::mail_address(link).is_some();
    }
    let Some(rest) = link.strip_prefix("duck://") else {
        return true;
    };
    let (view, route) = match rest.split_once('/') {
        Some((view, route)) => (view, Some(route)),
        None => (rest, None),
    };
    let names_a_view = !view.is_empty()
        && (view.bytes()).all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        });
    let opens_a_view = names_a_view && route.is_none_or(|route| ducklink::tail(route).is_ok());
    opens_a_view || ducklink::Link::parse(link).is_ok()
}

/// Whether a link names as its program a role that a test says a program of another name fills.
fn names_a_role(state: &State, link: &str) -> bool {
    let Ok(link) = ducklink::Link::parse(link) else {
        return false;
    };
    let filled = state.fills.get(link.program.as_str());
    filled.is_some_and(|program| program.as_ref() != Some(&link.program))
}

fn answer<C: Method>(
    mut reply: impl FnMut(C::Request) -> Option<Result<C::Reply, Error>> + 'static,
) -> Handler {
    Box::new(move |request| {
        let reply = match C::decode_request(&request.payload) {
            Ok(decoded) => reply(decoded)?,
            Err(error) => Err(malformed(error)),
        };
        Some(Event::Response {
            id: request.id,
            result: reply.map(|reply| C::encode_reply(&reply)),
            done: true,
        })
    })
}

// An `op.bulk` no test answers itself: each step asked as its own `op.submit` of the same id,
// recorded with the rest so `requests::<Submit<P>>` lists it, its fills taken from the steps
// before it, until one is refused or answers in doubt.
fn bulk(state: &mut State, request: &Request) -> Option<Event> {
    let steps = match methods::OpBulk::decode_request(&request.payload) {
        Ok(steps) => steps,
        Err(error) => {
            return Some(Event::Response {
                id: request.id,
                result: Err(malformed(error)),
                done: true,
            });
        }
    };
    let (mut frame, mut until) = ([0; 32], 0);
    let mut outputs: Vec<Vec<u8>> = Vec::new();
    let mut reply = None;
    for (index, step) in steps.into_iter().enumerate() {
        let mut body = step.body;
        for fill in step.fills {
            let output = outputs
                .get(fill.step as usize)
                .expect("a fill names a step before its own");
            let at = fill.at as usize;
            body.get_mut(at..at + output.len())
                .expect("a fill lands inside its step's body")
                .copy_from_slice(output);
        }
        let call = methods::Call {
            target: step.target.clone(),
            body,
        };
        let sent = Request {
            id: request.id,
            kind: "op.submit".into(),
            payload: crate::wire::encode(&call),
        };
        state.requests.push(sent.clone());
        let target = target_of(state, &sent);
        let answer = find(&mut state.asks, "op.submit", target.as_deref()).unwrap_or_else(|| {
            panic!(
                "unhandled step {index} of `op.bulk` to `{}`: say what its `op.submit` answers \
                 with `handle` or `refuse`",
                step.target
            )
        });
        let Event::Response { result, .. } = answer(&sent)? else {
            panic!("an `op.submit` handler answers with a response");
        };
        let submitted = match result {
            Ok(bytes) => crate::wire::decode::<methods::Submitted>(&bytes).map_err(malformed),
            Err(error) => Err(error),
        };
        let step = index as u32;
        match submitted {
            Ok(methods::Submitted::Applied {
                frame: id,
                until: last,
                output,
            }) => {
                (frame, until) = (id, last);
                outputs.push(output);
            }
            Ok(methods::Submitted::Refused {
                frame,
                until,
                refusal,
            }) => {
                reply = Some(methods::Bulked::Refused {
                    frame,
                    until,
                    step,
                    refusal,
                });
                break;
            }
            Ok(methods::Submitted::InDoubt { frame, until }) => {
                reply = Some(methods::Bulked::InDoubt { frame, until });
                break;
            }
            Err(refusal) => {
                reply = Some(methods::Bulked::Refused {
                    frame,
                    until,
                    step,
                    refusal,
                });
                break;
            }
        }
    }
    let reply = reply.unwrap_or(methods::Bulked::Applied {
        frame,
        until,
        outputs,
    });
    Some(Event::Response {
        id: request.id,
        result: Ok(methods::OpBulk::encode_reply(&reply)),
        done: true,
    })
}

fn kept(state: &mut State, request: &Request) -> Option<Event> {
    use methods::{StoreGet, StoreList, StoreSecretGet, StoreSecretSet, StoreSet};
    let store = state.store.clone();
    let mut store = store.borrow_mut();
    let Store { kept, secrets, .. } = &mut *store;
    let named = |key: &str| match key.is_empty() {
        true => Err(Error::new(
            methods::refusal::MALFORMED_REQUEST,
            "a store key is not empty",
        )),
        false => Ok(()),
    };
    let payload = &request.payload;
    let result = if request.kind == methods::HostMethods::KIND {
        let kinds = methods::ALL.iter().chain(methods::former::ALL);
        let kinds = kinds.map(|kind| (*kind).to_owned());
        let nodes = crate::wire::NodeKind::ALL.iter().map(|node| node.listed());
        use crate::wire::WebCommandKind::{self, RetiredPrint, RetiredStopFinding};
        let went = |command: &&WebCommandKind| matches!(command, RetiredStopFinding | RetiredPrint);
        let commands = WebCommandKind::ALL.iter().filter(|command| !went(command));
        Ok(methods::HostMethods::encode_reply(&methods::Hosted {
            level: crate::wire::WIRE_LEVEL,
            kinds: kinds
                .chain(nodes)
                .chain(commands.map(|command| command.listed()))
                .chain([crate::wire::TAKES, methods::PUTS_OFFERED].map(str::to_owned))
                .collect(),
        }))
    } else if request.kind == methods::OpOut::KIND {
        Ok(methods::OpOut::encode_reply(&true))
    } else if request.kind == StoreGet::KIND {
        StoreGet::decode_request(payload)
            .map_err(malformed)
            .and_then(|key| {
                named(&key)?;
                Ok(StoreGet::encode_reply(&kept.get(&key).cloned()))
            })
    } else if request.kind == StoreSet::KIND {
        StoreSet::decode_request(payload)
            .map_err(malformed)
            .and_then(|(key, value)| {
                named(&key)?;
                match value {
                    Some(value) => kept.insert(key, value),
                    None => kept.remove(&key),
                };
                Ok(StoreSet::encode_reply(&()))
            })
    } else if request.kind == StoreList::KIND {
        StoreList::decode_request(payload)
            .map_err(malformed)
            .map(|prefix| {
                let keys: Vec<String> = kept
                    .keys()
                    .filter(|key| key.starts_with(&prefix))
                    .cloned()
                    .collect();
                StoreList::encode_reply(&keys)
            })
    } else if request.kind == StoreSecretGet::KIND {
        StoreSecretGet::decode_request(payload)
            .map_err(malformed)
            .and_then(|key| {
                named(&key)?;
                Ok(StoreSecretGet::encode_reply(&secrets.get(&key).cloned()))
            })
    } else if request.kind == StoreSecretSet::KIND {
        StoreSecretSet::decode_request(payload)
            .map_err(malformed)
            .and_then(|(key, value)| {
                named(&key)?;
                match value {
                    Some(value) => secrets.insert(key, value),
                    None => secrets.remove(&key),
                };
                Ok(StoreSecretSet::encode_reply(&()))
            })
    } else {
        return None;
    };
    Some(Event::Response {
        id: request.id,
        result,
        done: true,
    })
}

/// Whether an ask puts an op on the chain, after which what stands on it is read again.
fn writes(kind: &str) -> bool {
    matches!(
        kind,
        "op.submit"
            | methods::OpBulk::KIND
            | methods::OpSubmitEach::KIND
            | methods::KeepDevice::KIND
            | methods::SignForProgram::KIND
    )
}

/// Whom a request is for: the trait it is asked by, whichever program fills that trait's role, or the
/// program it names, or the role a test says that program fills.
fn target_of(state: &State, request: &Request) -> Option<String> {
    match request.kind.as_str() {
        "program.changes" => crate::wire::decode_asked::<String>(&request.payload).ok(),
        "program.query" | "op.submit" | "chain.ask" | WATCH => {
            let call = crate::wire::decode_asked::<methods::Call>(&request.payload).ok()?;
            let by_trait = program::implements::Called::read(&call.body);
            Some(match by_trait {
                Some(called) => by_the_trait(&called.of),
                None => asked_at(state, call.target),
            })
        }
        _ => None,
    }
}

/// Where a test handles what `program` is asked: under its own name, or else under a role it fills.
fn asked_at(state: &State, program: String) -> String {
    let is_handled =
        |name: &str| (state.asks.keys()).any(|(_, target)| target.as_deref() == Some(name));
    if is_handled(&program) {
        return program;
    }
    let fills = state.fills.iter();
    let its = fills.filter(|(_, filled)| filled.as_ref() == Some(&program));
    let mut its = its.map(|(role, _)| role).filter(|role| is_handled(role));
    its.next().cloned().unwrap_or(program)
}

fn matches<C: Method>(state: &State, request: &Request) -> bool {
    let stands = request.kind == WATCH && C::KIND == "program.query";
    let (_, target) = key::<C>();
    (stands || request.kind == C::KIND) && (target.is_none() || target_of(state, request) == target)
}

const WATCH: &str = "program.watch";

struct Watcher {
    id: u64,
    question: Request,
    last: Option<Vec<u8>>,
}

/// Whether one view has it at a time: a store key, and the member of sealed groups where the test
/// keeps one, which is where it answers `key.mls`.
fn is_turn(state: &State, kind: &str) -> bool {
    match kind {
        methods::StoreTurn::KIND => true,
        methods::KeyMlsTurn::KIND => state.asks.contains_key(&key::<methods::KeyMls>()),
        _ => false,
    }
}

fn turned(
    state: &mut State,
    me: &Rc<RefCell<State>>,
    request: &Request,
    target: Option<&str>,
) -> Option<Option<Event>> {
    let fed = find(&mut state.streams, &request.kind, target).is_some();
    let held_here = is_turn(state, &request.kind) && !fed;
    if !held_here {
        return None;
    }
    let asked = methods::StoreTurn::decode_request(&request.payload)
        .map_err(malformed)
        .and_then(|key| match key.is_empty() {
            true => Err(Error::new(
                methods::refusal::MALFORMED_REQUEST,
                "a store key is not empty",
            )),
            false => Ok(key),
        });
    let key = match asked {
        Ok(key) => key,
        Err(refused) => {
            return Some(Some(Event::Response {
                id: request.id,
                result: Err(refused),
                done: true,
            }));
        }
    };
    let holder = Holder {
        host: Rc::downgrade(me),
        id: request.id,
    };
    let mut store = state.store.borrow_mut();
    let turn = format!("{} {key}", request.kind);
    let turns = store.turns.entry(turn).or_default();
    let holder_stands = (turns.holder.as_ref()).is_some_and(|held| held.host.strong_count() > 0);
    if holder_stands {
        turns.waiting.push_back(holder);
        return Some(None);
    }
    turns.holder = Some(holder);
    Some(Some(held(request.id)))
}

fn held(id: u64) -> Event {
    Event::Response {
        id,
        result: Ok(methods::StoreTurn::encode_reply(&())),
        done: false,
    }
}

fn release(
    store: &Rc<RefCell<Store>>,
    me: &Rc<RefCell<State>>,
    lets_go: impl Fn(u64) -> bool,
) -> Vec<Event> {
    let mine = |holder: &Holder| {
        let this_host = std::ptr::eq(holder.host.as_ptr(), Rc::as_ptr(me));
        this_host && lets_go(holder.id)
    };
    let mut here = Vec::new();
    let mut store = store.borrow_mut();
    for turns in store.turns.values_mut() {
        turns.waiting.retain(|holder| !mine(holder));
        let let_go = turns.holder.as_ref().is_some_and(mine);
        if !let_go {
            continue;
        }
        turns.holder = None;
        while let Some(next) = turns.waiting.pop_front() {
            let next_here = std::ptr::eq(next.host.as_ptr(), Rc::as_ptr(me));
            if next_here {
                here.push(held(next.id));
            } else if let Some(other) = next.host.upgrade() {
                other.borrow_mut().events.push(held(next.id));
            } else {
                continue;
            }
            turns.holder = Some(next);
            break;
        }
    }
    here
}

fn stood(state: &mut State, request: &Request, target: Option<&str>) -> Option<Option<Event>> {
    let fed = find(&mut state.streams, &request.kind, target).is_some();
    let stands_here = request.kind == WATCH && !fed;
    if !stands_here {
        return None;
    }
    let target = target.unwrap_or_default().to_owned();
    if state.stands_none {
        return Some(Some(Event::Response {
            id: request.id,
            result: Err(Error::new(
                methods::refusal::UNKNOWN_REQUEST,
                "this host stands no question: the view reads it",
            )),
            done: true,
        }));
    }
    if asks_for_its_networks_words(state, Some(&target), request) {
        return Some(Some(says_nothing_itself(request.id)));
    }
    let question = Request {
        id: request.id,
        kind: "program.query".to_owned(),
        payload: request.payload.clone(),
    };
    let Some(answered) = answered(state, &target, &question) else {
        state.held.push(request.clone());
        return Some(None);
    };
    Some(Some(match answered {
        Ok(answer) => {
            let watcher = Watcher {
                id: request.id,
                question,
                last: Some(answer.clone()),
            };
            state.standing.entry(target).or_default().push(watcher);
            Event::Response {
                id: request.id,
                result: Ok(pushed_answer(answer)),
                done: false,
            }
        }
        Err(refusal) => Event::Response {
            id: request.id,
            result: Err(refusal),
            done: true,
        },
    }))
}

/// The question the kit asks for itself, once a test says what its reader reads. A handler that
/// takes every program's questions is not asked it: only one given for the profile alone is.
fn asks_for_its_networks_words(state: &State, target: Option<&str>, request: &Request) -> bool {
    use profile_trait::{Asked, NAME, Query};
    let given = ("program.query".to_owned(), Some(NAME.to_owned()));
    if target != Some(NAME) || state.asks.contains_key(&given) {
        return false;
    }
    let is_question = matches!(request.kind.as_str(), "program.query" | WATCH);
    let asked = || methods::Query::<Asked>::decode_request(&request.payload);
    is_question && matches!(asked(), Ok(Query::Said { .. }))
}

fn asks_who_fills_a_role(state: &State, target: Option<&str>, request: &Request) -> bool {
    use programs_role::{Contract, Query};
    if target != Some(abi::role::PROGRAMS) || state.answers_who_fills {
        return false;
    }
    let is_question = matches!(request.kind.as_str(), "program.query" | WATCH);
    let asked = || methods::Query::<Contract>::decode_request(&request.payload);
    is_question && matches!(asked(), Ok(Query::Filled))
}

/// What `programs` is asked that a test need not answer: who fills the roles, what the code of each
/// program carries, and which programs were renamed.
fn said_of_programs(state: &State, target: Option<&str>, request: &Request) -> Option<Vec<u8>> {
    match asks_who_fills_a_role(state, target, request) {
        true => Some(filled(state)),
        false => carried_by_each(state, target, request)
            .or_else(|| no_program_was_renamed(state, target, request)),
    }
}

fn carried_by_each(state: &State, target: Option<&str>, request: &Request) -> Option<Vec<u8>> {
    use programs_role::{CarriedSections, Contract, PageRows, Query, Reply, Section};
    let is_question = matches!(request.kind.as_str(), "program.query" | WATCH);
    let asked = (is_question & (target == Some(abi::role::PROGRAMS)))
        .then(|| methods::Query::<Contract>::decode_request(&request.payload));
    let Query::Carries {
        programs, sections, ..
    } = asked?.ok()?
    else {
        return None;
    };
    let every = state.carried.values().flat_map(BTreeMap::keys);
    let asked_of = every.filter(|program| programs.is_empty() | programs.contains(program));
    let held = |program: &String, section: &String| {
        let bytes = state.carried.get(section)?.get(program)?;
        Some(Section::Read(bytes.clone()))
    };
    let carried = asked_of
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|program| {
            let sections = sections.iter();
            CarriedSections {
                program: program.clone(),
                sections: sections
                    .map(|section| held(program, section).unwrap_or(Section::Absent))
                    .collect(),
            }
        });
    Some(methods::encode(&Reply::Carries(PageRows {
        items: carried.collect(),
        next: None,
    })))
}

/// Tells each read that asked who fills the roles, where a test changed that.
fn tells_who_fills(state: &mut State) {
    let of = abi::role::PROGRAMS;
    let mut watchers = state.standing.remove(of).unwrap_or_default();
    let answer = filled(state);
    for watcher in &mut watchers {
        let is_told = asks_who_fills_a_role(state, Some(of), &watcher.question)
            & (watcher.last.as_ref() != Some(&answer));
        if is_told {
            watcher.last = Some(answer.clone());
            state.events.push(Event::Response {
                id: watcher.id,
                result: Ok(pushed_answer(answer.clone())),
                done: false,
            });
        }
    }
    state.standing.insert(of.to_owned(), watchers);
}

/// What `view::renamed::Renames` reads, for a test that answers no question to `programs`.
fn no_program_was_renamed(
    state: &State,
    target: Option<&str>,
    request: &Request,
) -> Option<Vec<u8>> {
    use programs_role::{Contract, Query, Reply};
    const PROGRAM: &str = abi::role::PROGRAMS;
    let given = ("program.query".to_owned(), Some(PROGRAM.to_owned()));
    let is_question = matches!(request.kind.as_str(), "program.query" | WATCH);
    let is_unanswered = is_question & (target == Some(PROGRAM)) & !state.asks.contains_key(&given);
    let asked = is_unanswered.then(|| methods::Query::<Contract>::decode_request(&request.payload));
    let reply = match asked?.ok()? {
        Query::Program(program) if program == PROGRAM => Reply::Program {
            height: 1,
            entry: None,
        },
        Query::Renames(_) => Reply::Renames(Vec::new()),
        _ => return None,
    };
    Some(methods::encode(&reply))
}

/// Each role a test says a program fills, and each name it handles, as a role filled by the program so
/// called: no namespaced name is a role's. The one that says who fills them fills a role itself.
fn filled(state: &State) -> Vec<u8> {
    let named = state
        .asks
        .keys()
        .filter_map(|(_, target)| target.as_deref());
    let named = named.map(|name| name.strip_suffix(BY_ITS_TRAIT).unwrap_or(name).to_owned());
    let named = named.chain([abi::role::PROGRAMS.to_owned()]);
    let named = named.filter(|name| !name.contains('/'));
    let mut fills: BTreeMap<String, Option<String>> =
        named.map(|name| (name.clone(), Some(name))).collect();
    fills.extend(state.fills.clone());
    let filled = fills.into_iter().filter_map(|(role, program)| {
        Some(programs_role::Filled {
            role,
            program: program?,
            office: false,
        })
    });
    methods::encode(&programs_role::Reply::Filled(filled.collect()))
}

/// A network that puts no line of its own.
fn says_nothing_itself(id: u64) -> Event {
    Event::Response {
        id,
        result: Err(Error::new(
            ::error::code::UNKNOWN_PROGRAM,
            "no program here keeps a network's own words",
        )),
        done: true,
    }
}

fn answered(state: &mut State, target: &str, question: &Request) -> Option<Result<Vec<u8>, Error>> {
    if let Some(said) = said_of_programs(state, Some(target), question) {
        return Some(Ok(said));
    }
    let answer = find(&mut state.asks, "program.query", Some(target)).unwrap_or_else(|| {
        panic!(
            "{target} is asked a standing question, which its `Query` handler answers: give it \
             one with `handle`, or `never` for a node that does not answer"
        )
    });
    match answer(question)? {
        Event::Response { result, .. } => Some(result),
        _ => panic!("a query's handler answers with a response"),
    }
}

fn moved(state: &mut State, told: impl Fn(&str) -> bool) -> Vec<Vec<u8>> {
    let mut said = Vec::new();
    for (program, mut watchers) in std::mem::take(&mut state.standing) {
        for watcher in watchers.iter_mut().filter(|_| told(&program)) {
            let (result, last) = match answered(state, &program, &watcher.question) {
                None => continue,
                Some(Ok(answer)) if watcher.last.as_ref() == Some(&answer) => continue,
                Some(Ok(answer)) => (Ok(pushed_answer(answer.clone())), Some(answer)),
                Some(Err(refusal)) => (Err(refusal), None),
            };
            watcher.last = last;
            said.push(watcher.question.payload.clone());
            state.events.push(Event::Response {
                id: watcher.id,
                result,
                done: false,
            });
        }
        state.standing.insert(program, watchers);
    }
    said
}

fn pushed_answer(answer: Vec<u8>) -> Vec<u8> {
    crate::wire::encode(&methods::Pushed(Some(answer)))
}

/// The node's side of a program's standing questions in a test: each is answered at once by the program's `Query` handler, and again when the test says a block moved it.
#[must_use = "the node's side is how a test moves the answers: keep it"]
pub struct Standings<P> {
    host: FakeHost,
    marker: PhantomData<P>,
}

impl<P: methods::Interface> Standings<P> {
    fn asked() -> Option<String> {
        key::<methods::Query<P>>().1
    }

    /// What the program was asked moves, and what was asked by a trait whose role a test says it
    /// [`fills`](FakeHost::fills).
    pub fn moved(&self) -> Vec<<methods::Query<P> as Method>::Request> {
        let mut state = self.host.0.borrow_mut();
        let its = Self::asked();
        let said = moved(&mut state, |asked| Some(asked) == its.as_deref());
        let roles = state.fills.clone().into_iter();
        let its = roles.filter(|(_, program)| *program == its);
        let its = its.flat_map(|(role, _)| [by_the_trait(&role), role]);
        let its: Vec<String> = its.collect();
        moved(&mut state, |asked| its.iter().any(|role| role == asked));
        let named = <methods::Query<P> as Method>::TARGET;
        let blocks = find(&mut state.streams, "program.changes", named).cloned();
        let ids = blocks.map_or(Vec::new(), |stream| stream.borrow().ids.clone());
        let nothing_named = methods::Changes::<P>::encode_reply(&None);
        state
            .events
            .extend(ids.into_iter().map(|id| Event::Response {
                id,
                result: Ok(nothing_named.clone()),
                done: false,
            }));
        said.iter()
            .map(|asked| methods::Query::<P>::decode_request(asked).expect("a query's own bytes"))
            .collect()
    }

    pub fn could_not_answer(&self) {
        let mut state = self.host.0.borrow_mut();
        let state = &mut *state;
        let watchers = Self::asked().and_then(|asked| state.standing.get(&asked));
        let watchers = watchers.into_iter().flatten();
        let moved = watchers.map(|watcher| Event::Response {
            id: watcher.id,
            result: Ok(crate::wire::encode(&methods::Pushed(None))),
            done: false,
        });
        state.events.extend(moved.collect::<Vec<_>>());
    }

    pub fn standing(&self) -> usize {
        let state = self.host.0.borrow();
        let standing = Self::asked().and_then(|asked| state.standing.get(&asked));
        standing.map_or(0, Vec::len)
    }
}

#[derive(Default)]
struct StreamState {
    ids: Vec<u64>,
    closed: bool,
    host: Option<crate::host::Host>,
    held: Option<Vec<u8>>,
    /// The session last sent to the code that runs now: new code hears it once its test sends it.
    session: Option<Vec<u8>>,
}

/// What a test sends down a method's subscriptions.
#[must_use = "the feed is how a test speaks for the host: keep it to send"]
pub struct StreamSender<C: Method> {
    state: Stream,
    host: FakeHost,
    marker: PhantomData<C>,
}
impl<C: Method> StreamSender<C> {
    fn encoded(item: &C::Reply) -> Vec<u8> {
        let payload = C::encode_reply(item);
        if C::KIND == methods::HostSession::KIND {
            let session = methods::HostSession::decode_reply(&payload).expect("a session");
            let chain = session.chain_id.parse::<ducklink::ChainId>().ok();
            let spelled = chain.map_or(session.chain_id.clone(), |chain| chain.to_string());
            assert_eq!(
                session.chain_id, spelled,
                "the app hands a session its network as `<label>#<salt>`; `<label>-<salt>` is how \
                 a link writes it"
            );
        }
        payload
    }
    /// One item to every open subscription; with none open, the item would
    /// reach nobody, and the test fails instead.
    pub fn send(&self, item: C::Reply) {
        let state = self.state.borrow();
        assert!(!state.closed, "cannot send to a closed stream");
        let block = C::KIND == "program.changes";
        let standing = block
            && self
                .host
                .0
                .borrow()
                .standing
                .values()
                .any(|w| !w.is_empty());
        assert!(
            standing || !state.ids.is_empty(),
            "no subscription to `{}` is open: the view has not subscribed (open it \
             first) or it dropped the stream, and the item would reach nobody",
            C::KIND
        );
        let payload = Self::encoded(&item);
        let mut host = self.host.0.borrow_mut();
        host.events
            .extend(state.ids.iter().map(|id| Event::Response {
                id: *id,
                result: Ok(payload.clone()),
                done: false,
            }));
        if block {
            moved(&mut host, |_| true);
        }
        drop((state, host));
        if C::KIND == methods::HostSession::KIND {
            self.state.borrow_mut().session = Some(payload);
        }
    }
    /// `item` to every open subscription and to each one opened later as its first item, as a
    /// host's watch answers whoever subscribes with what stands.
    pub fn hold(&self, item: C::Reply) {
        let payload = Self::encoded(&item);
        let mut state = self.state.borrow_mut();
        state.session = None;
        state.held = Some(payload.clone());
        self.host
            .0
            .borrow_mut()
            .events
            .extend(state.ids.iter().map(|id| Event::Response {
                id: *id,
                result: Ok(payload.clone()),
                done: false,
            }));
    }
    /// Nothing held any longer: a subscription opened from now on waits for what is sent.
    pub fn unhold(&self) {
        self.state.borrow_mut().held = None;
    }
    /// Whether the view holds a subscription this feed reaches.
    pub fn subscribed(&self) -> bool {
        !self.state.borrow().ids.is_empty()
    }
    pub fn subscriptions(&self) -> usize {
        self.state.borrow().ids.len()
    }
    pub fn refuse(&self, code: &str, message: &str) {
        let refusal = Error::new(code, message);
        let state = self.state.borrow();
        assert!(
            !state.ids.is_empty(),
            "no subscription to `{}` is open: nothing hears the refusal",
            C::KIND
        );
        self.host
            .0
            .borrow_mut()
            .events
            .extend(state.ids.iter().map(|id| Event::Response {
                id: *id,
                result: Err(refusal.clone()),
                done: false,
            }));
    }
    pub fn end_refused(&self, code: &str, message: &str) {
        let refusal = Error::new(code, message);
        let ids: Vec<u64> = self.state.borrow_mut().ids.drain(..).collect();
        assert!(
            !ids.is_empty(),
            "no subscription to `{}` is open: nothing hears the refusal",
            C::KIND
        );
        self.host
            .0
            .borrow_mut()
            .events
            .extend(ids.into_iter().map(|id| Event::Response {
                id,
                result: Err(refusal.clone()),
                done: true,
            }));
    }
    pub fn close(&self) {
        let mut state = self.state.borrow_mut();
        state.closed = true;
        let host = state.host.clone();
        for id in state.ids.drain(..) {
            host.as_ref().expect("active stream host").close_stream(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::methods::{Changes, Framing, FramingGiven, Program, Query};

    struct First;
    struct Second;
    macro_rules! program {
        ($name:ident, $target:literal) => {
            impl Program for $name {
                const NAME: &'static str = $target;
                type Op = ();
                type Query = String;
                type Reply = String;

                fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
                    unreachable!()
                }

                fn query(
                    _: &program::QueryCtx,
                    _: Self::Query,
                ) -> Result<Self::Reply, program::Error> {
                    unreachable!()
                }
            }
        };
    }
    program!(First, "first");
    program!(Second, "second");

    fn request<C: Method>(id: u64, value: C::Request) -> Request {
        Request {
            id,
            kind: C::KIND.into(),
            payload: C::encode_request(&value),
        }
    }

    #[test]
    fn handlers_and_request_history_distinguish_envelope_targets() {
        let host = FakeHost::default();
        host.handle::<Query<First>>(|query| Ok(format!("first:{query}")));
        host.handle::<Query<Second>>(|query| Ok(format!("second:{query}")));
        host.accept(
            &Frame {
                requests: vec![
                    request::<Query<First>>(1, "one".into()),
                    request::<Query<Second>>(2, "two".into()),
                ],
                ..Frame::default()
            },
            &crate::host::Host::default(),
            None,
        );
        assert_eq!(host.requests::<Query<First>>(), ["one"]);
        assert_eq!(host.requests::<Query<Second>>(), ["two"]);
        let events = host.take_events();
        assert!(
            matches!(&events[0], Event::Response { id: 1, result: Ok(bytes), done: true } if Query::<First>::decode_reply(bytes).unwrap() == "first:one")
        );
        assert!(
            matches!(&events[1], Event::Response { id: 2, result: Ok(bytes), done: true } if Query::<Second>::decode_reply(bytes).unwrap() == "second:two")
        );
    }

    struct ByTheTrait;
    impl methods::Interface for ByTheTrait {
        const NAME: &'static str = "first";
        const TRAIT: Option<&'static str> = Some("first");
        type Op = ();
        type Query = u64;
        type Reply = u64;
    }

    #[test]
    fn what_is_asked_by_a_trait_has_a_handler_beside_that_of_a_role_called_the_same() {
        let host = FakeHost::default();
        host.handle::<Query<First>>(|query| Ok(format!("first:{query}")));
        host.handle::<Query<ByTheTrait>>(|query| Ok(query + 1));
        host.accept(
            &Frame {
                requests: vec![
                    request::<Query<ByTheTrait>>(1, 6),
                    request::<Query<First>>(2, "one".into()),
                ],
                ..Frame::default()
            },
            &crate::host::Host::default(),
            None,
        );
        assert_eq!(host.requests::<Query<ByTheTrait>>(), [6]);
        assert_eq!(host.requests::<Query<First>>(), ["one"]);
        let events = host.take_events();
        assert!(
            matches!(&events[0], Event::Response { id: 1, result: Ok(bytes), done: true } if Query::<ByTheTrait>::decode_reply(bytes).unwrap() == 7)
        );
        assert!(
            matches!(&events[1], Event::Response { id: 2, result: Ok(bytes), done: true } if Query::<First>::decode_reply(bytes).unwrap() == "first:one")
        );
    }

    fn flush(host: &FakeHost, channel: &crate::host::Host) {
        host.accept(
            &Frame {
                requests: channel.drain_outbox(),
                cancels: channel.drain_cancels(),
                ..Frame::default()
            },
            channel,
            None,
        );
    }

    #[test]
    fn streams_stop_delivering_to_cancelled_subscriptions() {
        let host = FakeHost::default();
        let feed = host.stream::<Changes<First>>();
        let channel = crate::host::Host::default();
        let stream = channel.subscribe::<Changes<First>>(());
        flush(&host, &channel);
        feed.send(None);
        assert_eq!(host.take_events().len(), 1);
        drop(stream);
        flush(&host, &channel);
        assert!(!feed.subscribed());
    }

    #[test]
    fn a_subscription_nothing_feeds_stays_open_and_a_later_feed_reaches_it() {
        use futures::StreamExt;
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        let mut stream = channel.subscribe::<Changes<First>>(());
        flush(&host, &channel);
        assert_eq!(host.requests::<Changes<First>>().len(), 1);
        assert!(host.take_events().is_empty());
        let feed = host.stream::<Changes<First>>();
        feed.send(None);
        for event in host.take_events() {
            let crate::wire::Event::Response { id, result, done } = event else {
                panic!("an answer")
            };
            channel.fulfill(id, result, done);
        }
        assert!(futures::executor::block_on(stream.next()).is_some());
    }

    #[test]
    fn a_view_hears_that_it_stands_in_a_pane_unless_its_test_took_that_feed_before() {
        let subscribes = |host: &FakeHost| {
            let channel = crate::host::Host::default();
            let stream = channel.subscribe::<FramingGiven>(());
            flush(host, &channel);
            (channel, stream)
        };
        let untaken = FakeHost::default();
        for _ in ["opened", "opened again"] {
            let _heard = subscribes(&untaken);
            let events = untaken.take_events();
            let [Event::Response { result, .. }] = &events[..] else {
                panic!("one answer: {events:?}")
            };
            let said = result.as_ref().expect("an answer");
            let said = FramingGiven::decode_reply(said).expect("a framing");
            assert_eq!(said, Framing::default());
        }
        let taken = FakeHost::default();
        let _ = taken.stream::<FramingGiven>();
        let _heard = subscribes(&taken);
        assert!(taken.take_events().is_empty());
    }

    #[test]
    fn a_second_feed_of_one_method_is_the_first() {
        let host = FakeHost::default();
        let first = host.stream::<Changes<First>>();
        let channel = crate::host::Host::default();
        let _stream = channel.subscribe::<Changes<First>>(());
        flush(&host, &channel);
        let second = host.stream::<Changes<First>>();
        second.send(None);
        assert_eq!(host.take_events().len(), 1);
        first.send(None);
        assert_eq!(host.take_events().len(), 1);
    }

    #[test]
    #[should_panic(expected = "no subscription to `program.changes` is open")]
    fn a_feed_nobody_hears_fails_the_test() {
        FakeHost::default().stream::<Changes<First>>().send(None);
    }

    #[test]
    #[should_panic(expected = "the view asks `program.query`")]
    fn a_feed_for_an_ask_names_the_mismatch() {
        let host = FakeHost::default();
        let _feed = host.stream::<Query<First>>();
        let channel = crate::host::Host::default();
        let _ask = channel.ask::<Query<First>>("one".into());
        flush(&host, &channel);
    }

    #[test]
    #[should_panic(expected = "the view subscribes to `program.changes`")]
    fn an_answer_for_a_subscription_names_the_mismatch() {
        let host = FakeHost::default();
        host.never::<Changes<First>>();
        let channel = crate::host::Host::default();
        let _stream = channel.subscribe::<Changes<First>>(());
        flush(&host, &channel);
    }

    #[test]
    fn a_notify_is_recorded() {
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        channel.log("hello");
        flush(&host, &channel);
        assert_eq!(host.requests::<crate::methods::HostLog>(), ["hello"]);
        assert!(host.take_events().is_empty());
    }

    fn opens(link: &str) {
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        channel.open_link_beside(link);
        flush(&host, &channel);
        assert_eq!(host.visited(methods::LinkPlace::Beside), [link]);
    }

    #[test]
    fn a_link_the_app_reads_is_opened() {
        for link in [
            "duck://example-0a1b2c3d/@owner/requests/59",
            "duck://example-0a1b2c3d/chat/forge%3Aweb%3A3",
            "duck://explorer",
            "duck://explorer/block/7",
            "https://example.com/a?b#c",
        ] {
            opens(link);
        }
        opens(&typed_link::address("a.b_c+d-e'f@mail.example.org"));
    }

    #[test]
    #[should_panic(expected = "hands `link.visit` a link the app cannot read")]
    fn a_letter_that_is_not_empty_fails_the_test() {
        opens("mailto:mina@example.org?body=hello");
    }

    #[test]
    #[should_panic(expected = "hands `link.visit` a link the app cannot read")]
    fn a_link_with_the_sessions_spelling_of_its_network_fails_the_test() {
        opens("duck://example#0a1b2c3d/@owner/requests/59");
    }

    #[test]
    #[should_panic(expected = "hands `link.visit` a link the app cannot read")]
    fn a_link_to_an_owned_program_with_no_network_fails_the_test() {
        opens("duck://@owner/requests/59");
    }

    #[test]
    #[should_panic(expected = "the app hands a session its network as `<label>#<salt>`")]
    fn a_session_with_a_links_spelling_of_its_network_fails_the_test() {
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        let sessions = host.stream::<methods::HostSession>();
        let _stream = channel.subscribe::<methods::HostSession>(());
        flush(&host, &channel);
        sessions.send(methods::Session {
            chain_id: "example-0a1b2c3d".into(),
            ..methods::Session::default()
        });
    }

    #[test]
    fn one_capability_can_handle_asks_and_subscriptions_independently() {
        let host = FakeHost::default();
        host.handle::<Query<First>>(|query| Ok(format!("answer:{query}")));
        let feed = host.stream::<Query<First>>();
        let channel = crate::host::Host::default();
        let _ask = channel.ask::<Query<First>>("ask".into());
        let _stream = channel.subscribe::<Query<First>>("subscribe".into());
        flush(&host, &channel);
        let replies = host.take_events();
        assert!(matches!(
            &replies[..],
            [Event::Response {
                id: 0,
                done: true,
                ..
            }]
        ));
        feed.send("item".into());
        assert!(matches!(
            &host.take_events()[..],
            [Event::Response {
                id: 1,
                done: false,
                ..
            }]
        ));
    }

    #[test]
    fn closing_a_feed_finishes_without_fabricating_an_item_or_refusal() {
        use futures::StreamExt;
        let host = FakeHost::default();
        let feed = host.stream::<Changes<First>>();
        let channel = crate::host::Host::default();
        let mut stream = channel.subscribe::<Changes<First>>(());
        flush(&host, &channel);
        feed.close();
        assert!(futures::executor::block_on(stream.next()).is_none());
    }

    fn answered(host: &FakeHost, channel: &crate::host::Host) {
        flush(host, channel);
        for event in host.take_events() {
            if let Event::Response { id, result, done } = event {
                channel.fulfill(id, result, done);
            }
        }
    }

    #[test]
    fn a_store_nothing_handles_is_the_hosts_own() {
        use crate::store;
        use futures::executor::block_on;
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        host.keep("rooms/seen", &3u64);
        store::set(&channel, "rooms/collapsed", Some(&vec!["work".to_owned()]));
        store::set(&channel, "emoji", Some(&1u8));
        store::remove(&channel, "emoji");
        let collapsed = store::get::<Vec<String>>(&channel, "rooms/collapsed");
        let rooms = store::list(&channel, "rooms/");
        let every = store::list(&channel, "");
        let unnamed = store::get::<u8>(&channel, "");
        answered(&host, &channel);
        assert_eq!(block_on(collapsed), Ok(Some(vec!["work".to_owned()])));
        let listed = ["rooms/collapsed", "rooms/seen"].map(str::to_owned);
        assert_eq!(block_on(rooms), Ok(listed.to_vec()));
        assert_eq!(block_on(every), Ok(listed.to_vec()));
        let refused = block_on(unnamed).unwrap_err();
        assert_eq!(refused.code, methods::refusal::MALFORMED_REQUEST);
        assert_eq!(host.kept::<u8>("emoji"), None);
        assert_eq!(host.kept::<u64>("rooms/seen"), Some(3));
        assert_eq!(host.requests::<methods::StoreSet>().len(), 3);
    }

    #[test]
    fn a_secret_nothing_handles_is_kept_apart_from_the_store() {
        use crate::store;
        use futures::executor::block_on;
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        host.keep("dc/2", &1u8);
        host.keep_secret("dc/4", &4u8);
        let kept = store::secret_set(&channel, "dc/2", Some(&7u8));
        let read = store::secret_get::<u8>(&channel, "dc/2");
        let stored = store::get::<u8>(&channel, "dc/2");
        let dropped = store::secret_set::<u8>(&channel, "dc/4", None);
        let unnamed = store::secret_get::<u8>(&channel, "");
        answered(&host, &channel);
        assert_eq!(block_on(kept), Ok(()));
        assert_eq!(block_on(read), Ok(Some(7)));
        assert_eq!(block_on(stored), Ok(Some(1)));
        assert_eq!(block_on(dropped), Ok(()));
        let refused = block_on(unnamed).unwrap_err();
        assert_eq!(refused.code, methods::refusal::MALFORMED_REQUEST);
        assert_eq!(host.secret::<u8>("dc/2"), Some(7));
        assert_eq!(host.secret::<u8>("dc/4"), None);
        assert_eq!(host.kept::<u8>("dc/2"), Some(1));
    }

    #[test]
    fn a_store_handler_wins_over_the_hosts_own() {
        use futures::executor::block_on;
        let host = FakeHost::default();
        host.keep("a", &1u8);
        host.handle::<methods::StoreGet>(|_| Ok(None));
        let channel = crate::host::Host::default();
        let read = crate::store::get::<u8>(&channel, "a");
        answered(&host, &channel);
        assert_eq!(block_on(read), Ok(None));
    }

    #[test]
    fn an_old_host_refuses_a_list() {
        use futures::executor::block_on;
        let host = FakeHost::default();
        host.refuse::<methods::StoreList>(methods::refusal::UNKNOWN_REQUEST, "no such method");
        let channel = crate::host::Host::default();
        let listed = crate::store::list(&channel, "");
        answered(&host, &channel);
        let refused = block_on(listed).unwrap_err();
        assert_eq!(refused.code, methods::refusal::UNKNOWN_REQUEST);
    }

    #[test]
    #[should_panic(expected = "unhandled ask `program.query`")]
    fn an_ask_nothing_answers_fails_at_the_host_boundary() {
        let host = FakeHost::default();
        let channel = crate::host::Host::default();
        let _ask = channel.ask::<Query<First>>("unexpected".into());
        flush(&host, &channel);
    }
}
