//! Driver-owned host requests and cancellable streams.
use crate::asks::{Alike, Asked, Asks, QUERY, of_the_host};
use crate::drawing::Drawing;
use futures::channel::oneshot;
use futures::future::Either;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use crate::methods::former::{self, Turned};
use crate::methods::{self, Haptic, LinkPlace, Method, MethodKind, Visit};
use ::store::PageRequest;
use futures::{Stream, StreamExt};
use std::rc::Rc;

use crate::seats::{Addressed, seat_of};
use crate::standing::{answered, says_the_same};
use crate::wire::Request;
use reads::Reads;

const LASTS_AND_IS_SMALL: [&str; 1] = [methods::BlobManifest::KIND];

const WRITES: [&str; 2] = [methods::NamedSubmit::KIND, methods::OpBulk::KIND];

/// What one answer carries; the host's refusal is the `Err`.
///
/// A refusal arrives already split into a stable `code` token and the
/// refusing program's own `message` ([`Error`]), so no view parses a
/// transport envelope to find out what happened. A screen shows the
/// `message`.
pub type Answer = Result<Vec<u8>, Error>;

pub use error::Error;

pub use ::store::{Rows as Page, all_pages};

/// The host answered and the bytes are not what this view expected — a decode
/// failure on OUR side, not a refusal anyone authored. One token in one place,
/// so `.map_err(host::malformed)` reads the same in every view.
pub fn malformed(error: String) -> Error {
    Error::new(::error::code::UNEXPECTED_REPLY, error)
}

/// Whether the request got to no node: none is connected, or none was reached. The network is away.
pub fn unreached(failed: &Error) -> bool {
    use methods::refusal;
    matches!(
        failed.code.as_str(),
        refusal::NOT_CONNECTED | refusal::RPC_CLIENT
    )
}

/// Whether a failure is of the way to the network and holds no node's word: [`unreached`], or cut short
/// on this device, on the way or at the node. What was last heard of the question still stands.
pub fn unheard(failed: &Error) -> bool {
    use methods::refusal;
    let cut_short = matches!(
        failed.code.as_str(),
        refusal::STALE_CONNECTION
            | refusal::SESSION_LOCKED
            | refusal::NODE_FAILED
            | refusal::HOST_FAULT
            | refusal::REQUEST_CLOSED
    );
    cut_short || unreached(failed)
}

/// Whether the same question asked later may be answered: [`unheard`], or the node said not yet, or that
/// the cursor it was asked from is behind.
pub fn unanswered(failed: &Error) -> bool {
    let later = matches!(
        failed.code.as_str(),
        ::error::code::STALE | ::error::code::NOT_YET
    );
    later || unheard(failed)
}

pub fn stands(refused: &Error) -> bool {
    matches!(
        refused.code.as_str(),
        methods::refusal::UNKNOWN_REQUEST
            | ::error::code::UNAUTHORIZED
            | ::error::code::UNSUPPORTED
    )
}

/// What a program answered, `None` where the one that runs is from before the question.
pub fn known<T>(answer: Result<T, Error>) -> Result<Option<T>, Error> {
    let answers_none = [::error::code::INVALID_INPUT, ::error::code::UNSUPPORTED];
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(refused) if answers_none.contains(&refused.code.as_str()) => Ok(None),
        Err(refused) => Err(refused),
    }
}

/// What a program answered, `None` where the one that runs leaves the question's feature out.
fn offered<T>(answer: Result<T, Error>) -> Result<Option<T>, Error> {
    match answer {
        Err(refused) if refused.code == ::error::code::UNSUPPORTED => Ok(None),
        answer => answer.map(Some),
    }
}

/// Whether a send that failed so may have left this device: nobody can say it did not.
pub(crate) fn may_have_left(failed: &Error) -> bool {
    use methods::refusal;
    matches!(
        failed.code.as_str(),
        refusal::NODE_FAILED | refusal::REQUEST_CLOSED
    )
}

/// Whether a refusal leaves what the person asked for undone: not one they declined on the card
/// themselves, nor one whose op may have left.
pub fn did_not_go(refusal: &Error) -> bool {
    !(is_declined(refusal) | may_have_left(refusal))
}

pub fn is_declined(refusal: &Error) -> bool {
    refusal.code == methods::refusal::CONSENT_REFUSED
}

pub fn needs_press(refusal: &Error) -> bool {
    refusal.code == methods::refusal::NEEDS_GESTURE
}

/// Whether an op was refused because what it was written over is not what stands: the view reads that
/// again and goes on from there ([`Host::past`]).
pub fn is_stale(refusal: &Error) -> bool {
    refusal.code == ::error::code::STALE
}

/// How an op that was sent ended ([`Host::ended`]): what a view goes by once nothing can change it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// It ran, and this is its output.
    Applied(Vec<u8>),
    /// The program refused it.
    Refused(Error),
    /// It never left this device.
    Unsent(Error),
    /// It left, no block took it, and none can now.
    Lost,
    /// Whether it ran cannot be told: sending it again may run it twice.
    Unknown,
}

impl Ended {
    /// Whether it was refused as [`is_stale`] says.
    pub fn is_stale(&self) -> bool {
        matches!(self, Self::Refused(refusal) if is_stale(refusal))
    }
    /// Whether the person declined it themselves, on the app's own card. They know that nothing came of
    /// it, so a view says nothing of it and leaves what they were doing as it stood.
    pub fn is_declined(&self) -> bool {
        matches!(self, Self::Unsent(refusal) if is_declined(refusal))
    }
    /// Whether what the person asked for was left undone: what a view that sends its op
    /// [`unfelt`](Host::unfelt) says [`Haptic::Failed`] by.
    pub fn did_not_go(&self) -> bool {
        match self {
            Self::Refused(refusal) | Self::Unsent(refusal) => did_not_go(refusal),
            Self::Lost => true,
            Self::Applied(_) | Self::Unknown => false,
        }
    }
}

/// One press of the person's, and whether the hand was told that something it asked for did not go.
/// What runs under it carries it on ([`Host::under`]): the task it starts, and who hears what it tells.
#[derive(Clone, Default)]
pub(crate) struct Press(Rc<Cell<bool>>);

pub(crate) fn unexpected_reply_variant() -> Error {
    malformed("the program answered another question".into())
}

struct Slot {
    stream: bool,
    kind: MethodKind,
    answers: VecDeque<Answer>,
    is_answered: bool,
    closed: bool,
    waker: Option<Waker>,
}

impl Slot {
    /// Whether an answer is still to come to what it asked. Of the streams only a question that stands
    /// has one: any other tells what happens, which may be nothing.
    fn waits_for_an_answer(&self) -> bool {
        let has_one = !self.stream || self.kind == methods::PROGRAM_WATCH;
        has_one && !self.is_answered
    }
}

/// What a request asks a host that knows it by its former name ([`methods::former`]) alone.
struct Former {
    turned: Turned,
    asked: bool,
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    outbox: Vec<Request>,
    pending: HashMap<u64, Rc<RefCell<Slot>>>,
    former: HashMap<u64, Former>,
    reads: Reads,
    cancels: Vec<u64>,
    diagnostics: HashMap<u64, String>,
    hosted: Option<methods::Hosted>,
    schemas: crate::schema::Schemas,
    asked_hosted: bool,
    asks_level: bool,
    level_came: bool,
    unknown: std::collections::BTreeSet<MethodKind>,
    misread: std::collections::BTreeSet<MethodKind>,
    /// What was asked for in words a kind took on after it came, each with the level it did at.
    grown: std::collections::BTreeMap<&'static str, u32>,
    stands_no_question: bool,
    refused_at_heads: HashMap<Refused, Error>,
    declares: &'static [methods::Capability],
    felt: u64,
    press: Option<Press>,
    drawing: Rc<Drawing>,
}

impl Registry {
    #[track_caller]
    fn ask(&mut self, kind: &str, payload: &[u8]) -> u64 {
        self.drawing.refuses(kind);
        let id = self.next_id;
        self.next_id += 1;
        self.outbox.push(Request {
            id,
            kind: kind.to_string(),
            payload: payload.to_vec(),
        });
        id
    }

    fn heard(&mut self, id: u64, answer: Answer, done: bool) -> Option<Answer> {
        let Some(mut former) = self.former.remove(&id) else {
            return Some(answer);
        };
        let is_unknown =
            matches!(&answer, Err(refusal) if refusal.code == methods::refusal::UNKNOWN_REQUEST);
        let answer = match (former.asked, is_unknown) {
            (false, false) => return Some(answer),
            (false, true) => {
                former.asked = true;
                if let Some(slot) = self.pending.get(&id) {
                    slot.borrow_mut().kind = kind_of(&former.turned);
                }
                let request = Request {
                    id,
                    kind: former.turned.kind.to_owned(),
                    payload: std::mem::take(&mut former.turned.payload),
                };
                self.reads.goes_by(&request);
                self.outbox.push(request);
                self.former.insert(id, former);
                return None;
            }
            (true, _) => answer.and_then(|body| read_before(&former.turned, &body)),
        };
        if !done {
            self.former.insert(id, former);
        }
        Some(answer)
    }

    /// Whether the app tells the view something of itself, whatever that is but the time.
    fn is_told_by(&self, id: u64) -> bool {
        let Some(slot) = self.pending.get(&id) else {
            return false;
        };
        let slot = slot.borrow();
        slot.stream && slot.kind.name != methods::ClockTicks::KIND
    }

    /// Whether the view hears nothing of `answer` ([`Reads::holds_back`]).
    fn holds_back(&mut self, id: u64, answer: &Answer) -> bool {
        if self.reads.holds_back(id, answer, &mut self.outbox) {
            return true;
        }
        if answer.is_ok() && self.is_told_by(id) {
            self.reads.asks_what_waits(&mut self.outbox);
        }
        false
    }
}

fn kind_of(turned: &Turned) -> MethodKind {
    MethodKind {
        name: turned.kind,
        since: turned.since,
    }
}

fn read_before(turned: &Turned, body: &[u8]) -> Answer {
    let answer = turned.answer(body).map_err(malformed)?;
    answer.ok_or_else(unexpected_reply_variant)
}

/// The request channel owned by one driver; clones share only that driver. One a read is handed
/// ([`Reading::host`](crate::Reading::host)) keeps every program query asked on it standing.
#[derive(Clone, Default)]
pub struct Host {
    registry: Rc<RefCell<Registry>>,
    asks: Option<Asks>,
    unfelt: bool,
    past: Option<fn(&Error) -> bool>,
    tells_its_write: Option<TellsItsWrite>,
    at_heads: bool,
}

/// What a refusal that stands is of: a program's question whole, and of what the node tells of itself
/// the name alone, since the range asked for moves with the heads.
type Refused = (&'static str, Vec<u8>);

fn refused_as<D: Method>(payload: &[u8]) -> Refused {
    let asked = match D::KIND == QUERY.name {
        true => payload,
        false => D::TARGET.unwrap_or_default().as_bytes(),
    };
    (D::KIND, asked.to_vec())
}

/// Who waits to know which request the first write asked on a host is ([`Host::under_way`]).
type TellsItsWrite = Rc<Cell<Option<oneshot::Sender<u64>>>>;

impl Host {
    pub(crate) fn answer(
        &self,
        payload: Vec<u8>,
        alike: Alike,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + 'static + use<> {
        match &self.asks {
            Some(asks) => Either::Left(asks.answer(self, payload, alike)),
            None => Either::Right(self.request(QUERY, &payload)),
        }
    }
    pub(crate) fn standing(&self, asks: Asks) -> Host {
        Host {
            asks: Some(asks),
            ..self.clone()
        }
    }
    pub(crate) fn standing_nothing(&self) -> Host {
        Host {
            asks: None,
            ..self.clone()
        }
    }
    /// What a read asked on this host may change, and no question stands that would say so.
    pub(crate) fn heard_what_may_change(&self) {
        if let Some(asks) = &self.asks {
            asks.hears_what_may_change();
        }
    }
    pub(crate) fn went_unanswered(&self, refusal: &Error) {
        if let Some(asks) = &self.asks {
            asks.went_unanswered(refusal);
        }
    }

    pub(crate) fn known(&self, asked: &Asked) -> Option<Vec<u8>> {
        self.asks.as_ref()?.known(asked)
    }
    pub(crate) fn learns(&self, asked: Asked, said: Vec<u8>) {
        if let Some(asks) = &self.asks {
            asks.learns(asked, Rc::new(said));
        }
    }
    /// The same host for an op the view answers for itself, or that a press sent on the side (a place
    /// marked read): one refused is not felt as [`Haptic::Failed`].
    pub fn unfelt(&self) -> Host {
        Host {
            unfelt: true,
            ..self.clone()
        }
    }
    /// The same host for an op some refusal of which the view goes on from: the one `past` tells is not
    /// felt, and any other is.
    pub fn past(&self, past: fn(&Error) -> bool) -> Host {
        Host {
            past: Some(past),
            ..self.clone()
        }
    }
    pub fn at_heads(&self) -> Host {
        Host {
            at_heads: true,
            ..self.clone()
        }
    }
    pub fn ask_refused_anew(&self) {
        self.registry.borrow_mut().refused_at_heads.clear();
    }
    /// The same host for an op a view says in words is being done ("Suspending Scout"), and whether it
    /// is: `true` once the first op asked on that host has nothing left to ask the person, `false` where
    /// it ended before that, as one they decline does. An app that cannot tell (`op.out`) is taken to
    /// have asked nothing.
    pub fn under_way(&self) -> (Host, impl Future<Output = bool> + 'static + use<>) {
        let (tells, asked) = oneshot::channel();
        let telling = Host {
            tells_its_write: Some(Rc::new(Cell::new(Some(tells)))),
            ..self.clone()
        };
        let host = self.clone();
        let is_out = async move {
            let Ok(write) = asked.await else {
                return false;
            };
            let hosted = host.hosted().await;
            match hosted.is_some_and(|hosted| hosted.has(methods::OpOut::KIND)) {
                true => host.ask::<methods::OpOut>(write).await.unwrap_or(false),
                false => true,
            }
        };
        (telling, is_out)
    }
    pub(crate) fn haptic(&self, haptic: Haptic) {
        self.registry.borrow_mut().felt += 1;
        self.notify::<methods::HostHaptic>(haptic);
    }
    /// How many haptics this view has said.
    pub(crate) fn felt(&self) -> u64 {
        self.registry.borrow().felt
    }
    /// A haptic the kit says for a view, where the view hears the app at all.
    pub(crate) fn feel_for_the_view(&self, haptic: Haptic) {
        if self.has(methods::Capability::Host) {
            self.haptic(haptic);
        }
    }
    /// What the press asked for did not go, though its op ran: a vote passed whose change was refused.
    /// Felt as a refused op is, once a press.
    pub fn failed(&self) {
        self.tell_failed(self.asked_by());
    }
    /// The press what runs now was started by, `None` where no press was.
    pub(crate) fn press(&self) -> Option<Press> {
        self.registry.borrow().press.clone()
    }
    /// Runs `run` as started by `press`: an op it asks is that press's.
    pub(crate) fn under<R>(&self, press: Option<Press>, run: impl FnOnce() -> R) -> R {
        let around = std::mem::replace(&mut self.registry.borrow_mut().press, press);
        let ran = run();
        self.registry.borrow_mut().press = around;
        ran
    }
    fn asked_by(&self) -> Option<Press> {
        self.press().filter(|_| !self.unfelt)
    }
    fn refused(&self, press: Option<Press>, refusal: &Error) {
        let goes_on = self.past.is_some_and(|past| past(refusal));
        if did_not_go(refusal) && !goes_on {
            self.tell_failed(press);
        }
    }
    fn tell_failed(&self, press: Option<Press>) {
        if press.is_some_and(|Press(is_told)| !is_told.replace(true)) {
            self.feel_for_the_view(Haptic::Failed);
        }
    }
    pub(crate) fn drawing(&self) -> Rc<Drawing> {
        self.registry.borrow().drawing.clone()
    }
    pub(crate) fn schemas(&self) -> crate::schema::Schemas {
        self.registry.borrow().schemas.clone()
    }
    #[track_caller]
    fn open(&self, kind: MethodKind, payload: &[u8]) -> (u64, Rc<RefCell<Slot>>) {
        let slot = Rc::new(RefCell::new(Slot {
            stream: false,
            kind,
            answers: VecDeque::new(),
            is_answered: false,
            closed: false,
            waker: None,
        }));
        let mut registry = self.registry.borrow_mut();
        let id = registry.ask(kind.name, payload);
        let Registry { outbox, reads, .. } = &mut *registry;
        if let Some(request) = outbox.last() {
            reads.asks(request);
        }
        registry.pending.insert(id, slot.clone());
        let waits_for_it = self.tells_its_write.as_ref();
        let tells = waits_for_it.filter(|_| WRITES.contains(&kind.name));
        if let Some(tells) = tells.and_then(|tells| tells.take()) {
            let _ = tells.send(id);
        }
        (id, slot)
    }
    fn close(&self, id: u64) {
        let mut registry = self.registry.borrow_mut();
        let open = registry.pending.remove(&id).is_some() && !registry.reads.waits(id);
        registry.former.remove(&id);
        registry.reads.let_go(id);
        let unsent = registry.outbox.iter().position(|request| request.id == id);
        match unsent {
            Some(at) => {
                registry.outbox.remove(at);
            }
            None if open => registry.cancels.push(id),
            None => {}
        }
        registry.diagnostics.remove(&id);
    }
    #[track_caller]
    pub(crate) fn request(&self, kind: MethodKind, payload: &[u8]) -> Response {
        let (id, slot) = self.open(kind, payload);
        Response {
            id,
            slot,
            host: self.clone(),
        }
    }
    #[track_caller]
    pub(crate) fn raw_subscribe(&self, kind: MethodKind, payload: &[u8]) -> Subscription {
        let (id, slot) = self.open(kind, payload);
        slot.borrow_mut().stream = true;
        Subscription {
            id,
            slot,
            host: self.clone(),
        }
    }
    /// One request, answered once. The method names the kind and both codecs;
    /// there is no other way to ask, so there is no other codec. An op refused is
    /// felt here, whatever the view then says of it ([`Host::unfelt`] for one that is not).
    #[track_caller]
    pub fn ask<D: Method>(
        &self,
        request: D::Request,
    ) -> impl Future<Output = Result<D::Reply, Error>> + 'static + use<D> {
        D::leave_mark();
        self.ask_alike::<D>(request, Alike::ToTheByte)
    }
    #[track_caller]
    pub(crate) fn ask_alike<D: Method>(
        &self,
        request: D::Request,
        alike: Alike,
    ) -> impl Future<Output = Result<D::Reply, Error>> + 'static + use<D> {
        let payload = D::encode_request(&request);
        let is_a_question = D::KIND == QUERY.name;
        let standing = self.asks.as_ref().filter(|_| is_a_question);
        let goes_with_the_state = LASTS_AND_IS_SMALL.contains(&D::KIND);
        let kept_as = goes_with_the_state.then(|| of_the_host(D::KIND, payload.clone()));
        let known = kept_as.as_ref().and_then(|asked| self.known(asked));
        let at_heads = self.at_heads.then(|| refused_as::<D>(&payload));
        let refused = (at_heads.as_ref())
            .and_then(|asked| self.registry.borrow().refused_at_heads.get(asked).cloned());
        let answer = match (refused.map(Err).or(known.map(Ok)), standing) {
            (Some(said), _) => Either::Left(Either::Left(std::future::ready(said))),
            (None, Some(asks)) => Either::Left(Either::Right(asks.answer(self, payload, alike))),
            (None, None) => {
                let response = self.request(MethodKind::of::<D>(), &payload);
                self.remember::<D>(response.id, &request, &payload);
                Either::Right(response)
            }
        };
        let (host, press) = (self.clone(), self.asked_by());
        async move {
            let said = answer.await;
            let kept = kept_as.zip(said.as_ref().ok().cloned());
            let answer = said.and_then(|bytes| {
                D::decode_reply(&bytes).map_err(|error| host.misread::<D>(error))
            });
            let lasts = answer.as_ref().is_ok_and(D::lasts);
            if !(is_a_question | lasts) {
                host.heard_what_may_change();
                if let Err(refusal) = &answer {
                    host.went_unanswered(refusal);
                }
            }
            if let Some((asked, said)) = kept.filter(|_| lasts) {
                host.learns(asked, said);
            }
            let stands = answer.as_ref().err().filter(|refusal| stands(refusal));
            if let Some((asked, refusal)) = at_heads.zip(stands.cloned()) {
                let mut registry = host.registry.borrow_mut();
                registry.refused_at_heads.insert(asked, refusal);
            }
            if let Some(refusal) = D::refused(&answer) {
                host.refused(press, refusal);
            }
            answer
        }
    }
    fn misread<D: Method>(&self, error: String) -> Error {
        if D::TARGET.is_none() {
            self.registry
                .borrow_mut()
                .misread
                .insert(MethodKind::of::<D>());
        }
        malformed(error)
    }
    /// One question to a program, typed alone ([`program::Ask`]): the
    /// program's `program.query`, with the same bytes, answered with the
    /// reply that answers it, or refused as an unexpected reply when the
    /// program answered another question.
    /// `host.query(identity_role::ask::Profile { account })` is an account as its own record has it.
    ///
    /// The view's code says that it asks this (`program::asks`), and a network that takes updates by
    /// itself brings no view whose question the program there cannot read before that program's own
    /// update: a question the view does without is [`Self::query_where_known`]'s.
    pub fn query<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>> + 'static + use<A> {
        program::asks::query::<A>();
        self.query_unmarked(ask)
    }
    /// [`Self::query`] of a question the view does without where the program that runs is from before
    /// it: `None` there. The view's code does not say that it asks it, so no update waits for it.
    pub fn query_where_known<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<Option<A::Reply>, Error>> + 'static + use<A> {
        let answer = self.query_unmarked(ask);
        async move { known(answer.await) }
    }
    /// [`Self::query`] of what a program that fills the role may leave out (`Interface::OPTIONAL`):
    /// `None` where it does, or where no program fills the role.
    pub fn query_where_offered<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<Option<A::Reply>, Error>> + 'static + use<A> {
        let answer = self.query(ask);
        async move { offered(answer.await) }
    }
    /// What is asked of a role waits for two answers in turn, so it is boxed: a question by name takes no
    /// more room in what asks it than its own.
    fn query_unmarked<A: program::Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>> + 'static + use<A> {
        let alike = Alike::Typed(says_the_same::<A>);
        if seat_of::<A::Program>().is_some() {
            let answer = self.answer_to(Addressed::of(ask), alike);
            return Either::Left(Box::pin(async move { answered::<A>(&answer.await?) }));
        }
        let reply = self.ask_alike::<methods::Query<A::Program>>(ask.into(), alike);
        Either::Right(async move { A::answer(reply.await?).ok_or_else(unexpected_reply_variant) })
    }
    pub fn query_all<A>(
        &self,
        ask: impl FnMut(PageRequest) -> A,
    ) -> impl Future<Output = Result<Vec<<A::Reply as ::store::Page>::Row>, Error>>
    where
        A: program::Ask<Reply: ::store::Page> + 'static,
    {
        self.query_all_by(u64::MAX, ask)
    }
    pub fn query_all_by<A>(
        &self,
        limit: u64,
        ask: impl FnMut(PageRequest) -> A,
    ) -> impl Future<Output = Result<Vec<<A::Reply as ::store::Page>::Row>, Error>>
    where
        A: program::Ask<Reply: ::store::Page> + 'static,
    {
        program::asks::query::<A>();
        self.pages_unmarked(limit, ask)
    }
    /// Every page of a question the view does without, as [`Self::query_where_known`] has it.
    pub fn query_all_where_known<A>(
        &self,
        ask: impl FnMut(PageRequest) -> A,
    ) -> impl Future<Output = Result<Option<Vec<<A::Reply as ::store::Page>::Row>>, Error>>
    where
        A: program::Ask<Reply: ::store::Page> + 'static,
    {
        let pages = self.pages_unmarked(u64::MAX, ask);
        async move { known(pages.await) }
    }
    /// Every page of a question of a feature, as [`Self::query_where_offered`] has it.
    pub fn query_all_where_offered<A>(
        &self,
        ask: impl FnMut(PageRequest) -> A,
    ) -> impl Future<Output = Result<Option<Vec<<A::Reply as ::store::Page>::Row>>, Error>>
    where
        A: program::Ask<Reply: ::store::Page> + 'static,
    {
        let pages = self.query_all(ask);
        async move { offered(pages.await) }
    }
    fn pages_unmarked<A>(
        &self,
        limit: u64,
        mut ask: impl FnMut(PageRequest) -> A,
    ) -> impl Future<Output = Result<Vec<<A::Reply as ::store::Page>::Row>, Error>>
    where
        A: program::Ask<Reply: ::store::Page> + 'static,
    {
        all_pages(move |after| {
            let reply = self.query_unmarked(ask(PageRequest::resume(after, limit)));
            async move { reply.await.map(::store::Page::into_parts) }
        })
    }
    pub fn subscribe<D: Method>(
        &self,
        request: D::Request,
    ) -> impl Stream<Item = Result<D::Reply, Error>> + Unpin + 'static + use<D>
    where
        D::Reply: 'static,
    {
        self.heard_what_may_change();
        let payload = D::encode_request(&request);
        let subscription = self.raw_subscribe(MethodKind::of::<D>(), &payload);
        self.remember::<D>(subscription.id, &request, &payload);
        let host = self.clone();
        subscription.filter_map(move |answer| {
            let read = answer
                .and_then(|bytes| D::decode_item(&bytes).map_err(|error| host.misread::<D>(error)));
            std::future::ready(read.transpose())
        })
    }
    /// How an op `program` was sent ended, told once: as the host answered it, and one in doubt as
    /// the block that carried it says, once one did or none can.
    pub async fn ended(&self, program: &str, answer: Result<methods::Submitted, Error>) -> Ended {
        let press = self.asked_by();
        let (frame, until) = match answer {
            Ok(methods::Submitted::Applied { output, .. }) => return Ended::Applied(output),
            Ok(methods::Submitted::Refused { refusal, .. }) => return Ended::Refused(refusal),
            Ok(methods::Submitted::InDoubt { until: 0, .. }) => return Ended::Unknown,
            Ok(methods::Submitted::InDoubt { frame, until }) => (frame, until),
            Err(failed) if may_have_left(&failed) => return Ended::Unknown,
            Err(refusal) => return Ended::Unsent(refusal),
        };
        let tx = || methods::TxRef::Hash(frame);
        let carried = async || {
            let asked = methods::TxAsk { tx: tx(), most: 0 };
            self.ask::<methods::ChainTx>(asked).await
        };
        let found = match self.landed_by(program, until, carried).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                self.tell_failed(press);
                return Ended::Lost;
            }
            Err(_) => return Ended::Unknown,
        };
        match found.tx.receipt.map(|receipt| receipt.outcome) {
            Some(methods::Outcome::Applied { output }) => Ended::Applied(output),
            Some(methods::Outcome::Rejected(refusal)) => {
                self.refused(press, &refusal);
                Ended::Refused(refusal)
            }
            None => Ended::Unknown,
        }
    }
    pub async fn landed<P: methods::Interface, T>(
        &self,
        op: P::Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        let until = match self.ask::<methods::Submit<P>>(op).await? {
            methods::Submitted::Applied { until, .. }
            | methods::Submitted::InDoubt { until, .. } => until,
            methods::Submitted::Refused { refusal, .. } => return Err(refusal),
        };
        let program = const { methods::by_name::<P>() };
        self.landed_by(program, until, shown).await
    }
    /// What a frame sent already left on the network, `until` the last height a block may carry it:
    /// asked at once, then at each block that wrote to `program`, and once more past that height. A
    /// question that got no answer says nothing of the frame, so it is asked again at the next
    /// block, whatever that wrote.
    pub async fn landed_by<T>(
        &self,
        program: &str,
        until: u64,
        mut shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        let wrote = self.subscribe::<methods::NamedChanges>(program.to_owned());
        let wrote = wrote.map(|change| Some(change.map(|c| (true, c.map_or(0, |c| c.height)))));
        let heads = self.subscribe::<methods::ChainHeads>(());
        let heads = heads.map(|head| Some(head.map(|head| (false, head.height))));
        let ended = || futures::stream::once(std::future::ready(None));
        let mut heard = futures::stream::select(wrote.chain(ended()), heads.chain(ended()));
        let mut past = false;
        loop {
            let lost = match shown().await {
                Ok(None) if !past => false,
                Err(failed) if unanswered(&failed) => true,
                told => return told,
            };
            loop {
                let Some(heard) = heard.next().await.flatten() else {
                    return Err(Error::new(
                        methods::refusal::REQUEST_CLOSED,
                        "the host stopped telling what the network wrote",
                    ));
                };
                let Ok((wrote, height)) = heard else {
                    continue;
                };
                past |= height > until;
                if wrote || past || lost {
                    break;
                }
            }
        }
    }
    pub fn put(
        &self,
        blobs: methods::PutBlobs,
    ) -> impl Future<Output = Result<Vec<[u8; 32]>, Error>> + 'static + use<> {
        match blobs.offered() {
            false => Either::Left(self.putting(blobs)),
            true => Either::Right(self.put_offered(blobs)),
        }
    }
    fn putting(
        &self,
        blobs: methods::PutBlobs,
    ) -> impl Future<Output = Result<Vec<[u8; 32]>, Error>> + 'static + use<> {
        let mut putting = self.subscribe::<methods::OpPut>(blobs);
        async move {
            while let Some(item) = putting.next().await {
                if let methods::Putting::Held(digests) = item? {
                    return Ok(digests);
                }
            }
            Err(Error::new(
                methods::refusal::REQUEST_CLOSED,
                "the host closed the put before the network held it",
            ))
        }
    }
    fn put_offered(
        &self,
        blobs: methods::PutBlobs,
    ) -> impl Future<Output = Result<Vec<[u8; 32]>, Error>> + 'static + use<> {
        let (host, hosted) = (self.clone(), self.hosted());
        async move {
            let puts = hosted.await.is_some_and(|hosted| hosted.puts_offered());
            let Some(turned) = former::before_offered(&blobs).filter(|_| !puts) else {
                return host.putting(blobs).await;
            };
            let answer = host.request(kind_of(&turned), &turned.payload).await?;
            let held = <methods::OpPut as Method>::decode_reply(&read_before(&turned, &answer)?);
            match held.map_err(malformed)? {
                methods::Putting::Held(digests) => Ok(digests),
                methods::Putting::Sent(_) => Err(unexpected_reply_variant()),
            }
        }
    }
    /// A request whose answer nobody waits for.
    #[track_caller]
    pub fn notify<D: Method>(&self, request: D::Request) {
        let payload = D::encode_request(&request);
        let id = self.registry.borrow_mut().ask(D::KIND, &payload);
        self.remember::<D>(id, &request, &payload);
    }
    /// Leaves the host `op`, sent as this view goes, or by the app's next run where it crashed first,
    /// in place of the one left before; `None` takes it back (`op.farewell`). New code in this view's
    /// place takes it over. A host older than it refuses it, and the view then goes without a word.
    pub fn farewell<P: methods::Interface>(&self, op: Option<&P::Op>) {
        let program = const { methods::by_name::<P>() };
        let left = op.map(|op| methods::Call::op::<P>(program, op));
        self.notify::<methods::OpFarewell>(left);
    }
    fn remember<D: Method>(&self, id: u64, request: &D::Request, payload: &[u8]) {
        let mut registry = self.registry.borrow_mut();
        if cfg!(not(target_arch = "wasm32")) {
            registry.diagnostics.insert(id, format!("{request:?}"));
        }
        if let Some(turned) = D::former(payload) {
            let asked = false;
            registry.former.insert(id, Former { turned, asked });
        }
    }
    // What this host answers ([`methods::Hosted`]), asked once: a view
    // keeps it and asks [`methods::Hosted::has`] before it offers what
    // needs a kind. `None` from a host before J-085, which says nothing of
    // it: ask the kind, and fall back on `unknown_request`.
    pub fn hosted(&self) -> impl Future<Output = Option<methods::Hosted>> + 'static + use<> {
        let asked = self.ask::<methods::HostMethods>(());
        let host = self.clone();
        async move {
            let hosted = asked.await.ok()?;
            if host.hosted_level().is_none() {
                host.learn(hosted.clone());
            }
            Some(hosted)
        }
    }
    pub fn fresh_id(
        &self,
        prefix: &str,
    ) -> impl Future<Output = Result<String, Error>> + 'static + use<> {
        let (prefix, drawn) = (
            prefix.to_owned(),
            self.ask::<methods::HostRandom>(methods::ID_BYTES),
        );
        async move { Ok(methods::id_from(&prefix, &drawn.await?)) }
    }
    pub fn is_at_level(&self, level: u32) -> bool {
        let mut registry = self.registry.borrow_mut();
        registry.asks_level = true;
        let hosted = registry.hosted.as_ref();
        hosted.is_some_and(|hosted| hosted.level >= level)
    }
    pub(crate) fn learn(&self, hosted: methods::Hosted) {
        let mut registry = self.registry.borrow_mut();
        registry.hosted = Some(hosted);
        registry.level_came = registry.asks_level;
    }
    pub(crate) fn level_came(&self) -> bool {
        std::mem::take(&mut self.registry.borrow_mut().level_came)
    }
    pub(crate) fn wants_hosted(&self) -> bool {
        let mut registry = self.registry.borrow_mut();
        let refused = registry
            .unknown
            .contains(&MethodKind::of::<methods::HostMethods>());
        let refused_some = !registry.unknown.is_empty() || !registry.misread.is_empty();
        let lacking = refused_some || !registry.grown.is_empty();
        let has_a_use = lacking || registry.asks_level;
        let wanted = has_a_use && registry.hosted.is_none() && !registry.asked_hosted && !refused;
        registry.asked_hosted |= wanted;
        wanted
    }
    pub(crate) fn lacked(&self) -> Vec<String> {
        let registry = self.registry.borrow();
        let unlisted = |kind: &&MethodKind| match &registry.hosted {
            Some(hosted) => hosted.is_older_than(**kind),
            None => **kind == MethodKind::of::<methods::HostMethods>(),
        };
        let reads_other_bodies = registry
            .hosted
            .as_ref()
            .is_some_and(|hosted| hosted.level < crate::wire::BODIES_LEVEL);
        let misread = registry.misread.iter().filter(|_| reads_other_bodies);
        let hosted = registry.hosted.as_ref();
        let grown = registry.grown.iter();
        let grown = grown.filter(|(_, since)| hosted.is_some_and(|hosted| hosted.level < **since));
        registry
            .unknown
            .iter()
            .filter(unlisted)
            .chain(misread)
            .map(|kind| kind.name)
            .chain(grown.map(|(kind, _)| *kind))
            .map(str::to_owned)
            .collect()
    }
    pub(crate) fn hosted_level(&self) -> Option<u32> {
        self.registry
            .borrow()
            .hosted
            .as_ref()
            .map(|hosted| hosted.level)
    }
    #[track_caller]
    pub fn log(&self, message: impl AsRef<str>) {
        self.notify::<methods::HostLog>(message.as_ref().to_owned());
    }
    pub fn open_link(&self, link: &str) {
        self.visit(Visit::to(link, LinkPlace::Here));
    }
    pub fn open_link_beside(&self, link: &str) {
        self.visit(Visit::to(link, LinkPlace::Beside));
    }
    pub fn visit(&self, mut visit: Visit) {
        let card_unavailable =
            visit.place == LinkPlace::Card && !self.is_at_level(crate::wire::CARD_LEVEL);
        if card_unavailable {
            visit.place = LinkPlace::Here;
        }
        if methods::mail_address(&visit.link).is_some() {
            let mut registry = self.registry.borrow_mut();
            (registry.grown).insert(methods::LinkVisit::KIND, crate::wire::MAIL_LEVEL);
        }
        self.notify::<methods::LinkVisit>(visit);
    }
    pub(crate) fn diagnostic(&self, id: u64) -> Option<String> {
        self.registry.borrow().diagnostics.get(&id).cloned()
    }
    pub(crate) fn shape(&self, id: u64) -> Shape {
        match self.registry.borrow().pending.get(&id) {
            Some(slot) if slot.borrow().stream => Shape::Subscription,
            Some(_) => Shape::Ask,
            None => Shape::Notify,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Ask,
    Subscription,
    Notify,
}

pub(crate) struct Response {
    id: u64,
    slot: Rc<RefCell<Slot>>,
    host: Host,
}

impl Drop for Response {
    fn drop(&mut self) {
        self.host.close(self.id);
    }
}

impl Future for Response {
    type Output = Answer;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        let mut slot = self.slot.borrow_mut();
        match slot.answers.pop_front() {
            Some(answer) => Poll::Ready(answer),
            None if slot.closed => Poll::Ready(Err(Error::new(
                methods::refusal::REQUEST_CLOSED,
                "the host closed the request",
            ))),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

pub(crate) struct Subscription {
    id: u64,
    slot: Rc<RefCell<Slot>>,
    host: Host,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.host.close(self.id);
    }
}

impl Stream for Subscription {
    type Item = Answer;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Answer>> {
        let mut slot = self.slot.borrow_mut();
        match slot.answers.pop_front() {
            Some(answer) => {
                slot.waker = None;
                Poll::Ready(Some(answer))
            }
            None if slot.closed => Poll::Ready(None),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl Subscription {
    pub(crate) fn ended(&self) -> bool {
        let slot = self.slot.borrow();
        slot.closed && slot.answers.is_empty()
    }
}

impl Host {
    pub(crate) fn stands_no_question(&self) -> bool {
        self.registry.borrow().stands_no_question
    }

    pub(crate) fn stood_no_question(&self) {
        self.registry.borrow_mut().stands_no_question = true;
    }

    pub(crate) fn declares(&self, capabilities: &'static [methods::Capability]) {
        self.registry.borrow_mut().declares = capabilities;
    }

    pub(crate) fn has(&self, capability: methods::Capability) -> bool {
        self.registry.borrow().declares.contains(&capability)
    }

    pub(crate) fn sessions(
        &self,
    ) -> Option<impl Stream<Item = Result<methods::Session, Error>> + 'static + use<>> {
        let hears = self.has(methods::Capability::Host);
        let host = self.standing_nothing();
        hears.then(|| host.subscribe::<methods::HostSession>(()))
    }

    pub fn drain_outbox(&self) -> Vec<Request> {
        let mut registry = self.registry.borrow_mut();
        let keep: std::collections::HashSet<_> = registry
            .pending
            .keys()
            .copied()
            .chain(registry.outbox.iter().map(|request| request.id))
            .collect();
        registry.diagnostics.retain(|id, _| keep.contains(id));
        registry.outbox.drain(..).collect()
    }

    pub(crate) fn drain_cancels(&self) -> Vec<u64> {
        let mut registry = self.registry.borrow_mut();
        registry.cancels.drain(..).collect()
    }

    /// Whether an answer is still to come to anything the view asked and has not let go of.
    pub(crate) fn waits_for_an_answer(&self) -> bool {
        let registry = self.registry.borrow();
        let mut slots = registry.pending.iter();
        slots.any(|(id, slot)| !registry.reads.waits(*id) && slot.borrow().waits_for_an_answer())
    }

    /// The person did something: a read that waits for the new connection may be answered by now.
    pub(crate) fn asks_what_waits(&self) {
        let mut registry = self.registry.borrow_mut();
        let Registry { outbox, reads, .. } = &mut *registry;
        reads.asks_what_waits(outbox);
    }

    pub(crate) fn close_stream(&self, id: u64) {
        let slot = {
            let mut registry = self.registry.borrow_mut();
            registry.former.remove(&id);
            registry.reads.let_go(id);
            registry.pending.remove(&id)
        };
        if let Some(slot) = slot {
            let mut slot = slot.borrow_mut();
            slot.closed = true;
            if let Some(waker) = slot.waker.take() {
                waker.wake();
            }
        }
    }

    pub fn fulfill(&self, id: u64, answer: Answer, done: bool) {
        let (slot, answer) = {
            let mut registry = self.registry.borrow_mut();
            if registry.holds_back(id, &answer) {
                return;
            }
            let Some(answer) = registry.heard(id, answer, done) else {
                return;
            };
            let slot = if done {
                registry.pending.remove(&id)
            } else {
                registry.pending.get(&id).cloned()
            };
            (slot, answer)
        };
        if let Some(slot) = slot {
            let mut slot = slot.borrow_mut();
            let refused = answer.as_ref().err().map(|refusal| refusal.code.as_str());
            match refused {
                Some(methods::refusal::UNKNOWN_REQUEST) => {
                    self.registry.borrow_mut().unknown.insert(slot.kind);
                }
                Some(methods::refusal::MALFORMED_REQUEST) => {
                    self.registry.borrow_mut().misread.insert(slot.kind);
                }
                _ => {}
            }
            slot.answers.push_back(answer);
            slot.is_answered = true;
            slot.closed |= done;
            if let Some(waker) = slot.waker.take() {
                waker.wake();
            }
        }
    }
}

#[cfg(test)]
mod ended_tests;
#[cfg(test)]
mod former_tests;
mod reads;
#[cfg(test)]
mod reads_tests;
#[cfg(test)]
mod refused_tests;
#[cfg(test)]
mod under_way_tests;

#[cfg(test)]
mod ask_tests {
    use super::{Host, PageRequest};
    use crate::methods::{Method, Query};
    use borsh::{BorshDeserialize, BorshSerialize};

    pub struct Shop;
    impl program::Program for Shop {
        const NAME: &'static str = "shop";
        type Op = ();
        type Query = Asked;
        type Reply = Said;

        fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
            unreachable!()
        }

        fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
            unreachable!()
        }
    }

    #[derive(Clone, Debug, BorshSerialize, BorshDeserialize, ::program::Ask)]
    #[ask(Shop)]
    pub enum Asked {
        #[ask(Said::Price(u64))]
        Price { item: String },
        #[ask(Said::Stock { count: u32, at: u64 })]
        Stock(String),
        #[ask(Said::Open(bool))]
        Open,
        /// Every item's number, a page at a time.
        #[ask(Said::Items(::store::PageResponse<u8>))]
        Items { page: ::store::PageRequest },
    }

    #[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
    pub enum Said {
        Price(u64),
        Stock { count: u32, at: u64 },
        Open(bool),
        Items(::store::PageResponse<u8>),
    }

    fn items(
        mut answers: impl FnMut(&PageRequest) -> Result<::store::PageResponse<u8>, super::Error>,
    ) -> (Result<Vec<u8>, super::Error>, Vec<Option<u8>>) {
        use std::task::{Context, Poll};
        let host = Host::default();
        let mut asked = Vec::new();
        let mut all = Box::pin(host.query_all(|page| ask::Items { page }));
        let mut cx = Context::from_waker(futures::task::noop_waker_ref());
        for _ in 0..32 {
            if let Poll::Ready(rows) = all.as_mut().poll(&mut cx) {
                return (rows, asked);
            }
            for request in host.drain_outbox() {
                let Ok(Asked::Items { page }) = Query::<Shop>::decode_request(&request.payload)
                else {
                    panic!("query_all asks the listing and nothing else");
                };
                asked.push(page.after.as_ref().map(|cursor| cursor[0]));
                let said = answers(&page).map(|page| borsh::to_vec(&Said::Items(page)).unwrap());
                host.fulfill(request.id, said, true);
            }
        }
        panic!("the listing never ended: asked {asked:?}");
    }

    fn listing(
        rows: u8,
        most: u64,
    ) -> impl Fn(&PageRequest) -> Result<::store::PageResponse<u8>, super::Error> {
        move |page| {
            let start = page.after.as_ref().map_or(0, |cursor| cursor[0]);
            let many = page.limit().min(most).min(u64::from(rows - start)) as u8;
            let end = start + many;
            Ok(::store::PageResponse {
                height: 1,
                items: (start..end).collect(),
                next: (end < rows).then(|| vec![end]),
            })
        }
    }

    #[test]
    fn query_all_is_one_question_however_many_rows_there_are() {
        for rows in [10, 250] {
            let (all, asked) = items(listing(rows, u64::MAX));
            assert_eq!(all, Ok((0..rows).collect::<Vec<_>>()));
            assert_eq!(asked, [None], "{rows} rows");
        }
    }

    #[test]
    fn query_all_follows_the_cursor_of_a_program_that_cuts_its_pages() {
        let (all, asked) = items(listing(10, 3));
        assert_eq!(all, Ok((0..10).collect::<Vec<_>>()));
        assert_eq!(asked, [None, Some(3), Some(6), Some(9)]);
    }

    #[test]
    fn a_write_between_two_pages_starts_query_all_over() {
        let mut written = false;
        let (all, asked) = items(|page| {
            let is_first_written = page.after.is_some() && !std::mem::replace(&mut written, true);
            if is_first_written {
                return Err(super::Error::new(
                    ::error::code::STALE,
                    "the listing changed; restart it",
                ));
            }
            listing(10, 3)(page)
        });
        assert_eq!(all, Ok((0..10).collect::<Vec<_>>()));
        assert_eq!(asked, [None, Some(3), None, Some(3), Some(6), Some(9)]);
    }

    fn asked<A: program::Ask + 'static>(
        ask: A,
        said: Said,
    ) -> (Vec<u8>, Result<A::Reply, super::Error>) {
        let host = Host::default();
        let answer = host.query(ask);
        let [request] = host.drain_outbox().try_into().unwrap();
        assert_eq!(request.kind, "program.query");
        host.fulfill(request.id, Ok(borsh::to_vec(&said).unwrap()), true);
        (request.payload, futures::executor::block_on(answer))
    }

    #[test]
    fn a_typed_ask_sends_the_query_and_reads_its_own_reply() {
        let (sent, price) = asked(ask::Price { item: "tea".into() }, Said::Price(3));
        let query = Asked::Price { item: "tea".into() };
        assert_eq!(sent, Query::<Shop>::encode_request(&query));
        assert_eq!(price.unwrap(), 3);
        let stock = asked(ask::Stock("tea".into()), Said::Stock { count: 2, at: 9 });
        assert_eq!(stock.1.unwrap(), (2, 9));
        assert!(asked(ask::Open, Said::Open(true)).1.unwrap());
        let wrong = asked(ask::Open, Said::Price(3)).1.unwrap_err();
        assert_eq!(wrong.code, ::error::code::UNEXPECTED_REPLY);
    }

    #[test]
    fn a_put_waits_past_its_progress_for_held() {
        use crate::methods::{OpPut, PutBlobs, Putting};
        let item = |putting: &Putting| Ok(OpPut::encode_reply(putting));
        let host = Host::default();
        let held = host.put(PutBlobs { blobs: Vec::new() });
        let [request] = host.drain_outbox().try_into().unwrap();
        assert_eq!(request.kind, "op.put");
        host.fulfill(request.id, item(&Putting::Sent(3)), false);
        host.fulfill(request.id, item(&Putting::Held(vec![[7; 32]])), true);
        assert_eq!(futures::executor::block_on(held), Ok(vec![[7; 32]]));
        let closed = host.put(PutBlobs { blobs: Vec::new() });
        let [request] = host.drain_outbox().try_into().unwrap();
        host.fulfill(request.id, item(&Putting::Sent(3)), false);
        host.close_stream(request.id);
        let refused = futures::executor::block_on(closed).unwrap_err();
        assert_eq!(refused.code, crate::methods::refusal::REQUEST_CLOSED);
    }
}
