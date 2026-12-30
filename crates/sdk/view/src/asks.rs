//! What a read asked, kept standing (`program.watch`): the read runs again when an answer moves, or
//! after each block its program wrote where none stands. The answers that what a slot shows was made of
//! (`Held::shown`, moved by `Landed` alone) go with the view's state (`Memory`): a read that begins
//! before a node has answered the instance started from it is answered as last heard, however many
//! asks deep, and one that begins later hears the node alone. What the host itself says that lasts
//! goes with them ([`of_the_host`]). What a read asks of the host itself stands nowhere: where it got to
//! no node, the read runs again as [`AskAgain`] says one may answer (`Asks::went_unanswered`).
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::task::{Poll, Waker};

use futures::StreamExt;

use crate::context::AppState;
use crate::feed::{AskAgain, Feed};
use crate::host::{Error, Host, malformed, unheard, unreached};
use crate::methods::{self, Call, MethodKind, NamedChanges, NamedQuery, PROGRAM_WATCH, Pushed};
use crate::seats::Addressed;
use crate::standing::Whence;
use crate::{App, Task};

type Answer = Result<Vec<u8>, Error>;

/// An answer, one copy for the question that has it and for what is shown of it.
type Said = Rc<Vec<u8>>;

pub(crate) const QUERY: MethodKind = MethodKind::of::<NamedQuery>();

/// Whether two answers to one question say the same. The node says one again when its bytes differ,
/// and an answer may name the block it was read at.
#[derive(Clone)]
pub(crate) enum Alike {
    ToTheByte,
    /// By the type they are read as ([`crate::standing::says_the_same`]).
    Typed(fn(&[u8], &[u8]) -> bool),
    /// By the interface they are read with ([`crate::schema::ask_listing`]).
    ButForTheBlock(ReadAt),
}

impl Alike {
    fn says_the_same(&self, before: &[u8], now: &[u8]) -> bool {
        match self {
            Alike::ToTheByte => before == now,
            Alike::Typed(says_the_same) => says_the_same(before, now),
            Alike::ButForTheBlock(read_at) => read_at.says_the_same(before, now),
        }
    }
}

/// Where the answers of one variant name the block they were read at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadAt {
    pub variant: Vec<u8>,
    pub block: Range<usize>,
}

impl ReadAt {
    fn says_the_same(&self, before: &[u8], now: &[u8]) -> bool {
        let around = self.around(before);
        before == now || (around.is_some() && around == self.around(now))
    }

    fn around<'a>(&self, said: &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
        let is_of_the_variant = said.starts_with(&self.variant);
        let (first, last) = (said.get(..self.block.start), said.get(self.block.end..));
        first.zip(last).filter(|_| is_of_the_variant)
    }
}

pub(crate) fn of_the_host(method: &str, asked: Vec<u8>) -> Asked {
    crate::wire::encode(&Call {
        target: method.to_owned(),
        body: asked,
    })
}

/// What a read asks through: every program query asked on its [`host`](Self::host) stands for as
/// long as the slot the read lands in, and the read runs again when the answer moves.
pub struct Reading {
    host: Host,
}

impl Reading {
    pub fn host(&self) -> Host {
        self.host.clone()
    }

    pub(crate) fn ask_raw(
        &self,
        asked: Addressed,
        alike: Alike,
    ) -> impl Future<Output = Answer> + 'static + use<> {
        self.host.answer_to(asked, alike)
    }
}

/// One question: the `Call` a query carries, or one [`of_the_host`].
pub(crate) type Asked = Vec<u8>;

/// The answers one part of a read was made of, a listing's page say, each by its question and
/// number: the part stands while each of them is still the newest ([`Asks::stands`]).
#[derive(Clone, Default)]
pub(crate) struct Given(Rc<RefCell<GivenSoFar>>);

#[derive(Default)]
struct GivenSoFar {
    answers: Vec<(Asked, u64)>,
    /// Something it heard may change, and no question stands that would say so.
    is_loose: bool,
}

impl Given {
    fn hears(&self, asked: Asked, number: Option<u64>) {
        match number {
            Some(number) => self.0.borrow_mut().answers.push((asked, number)),
            None => self.loosens(),
        }
    }

    fn loosens(&self) {
        self.0.borrow_mut().is_loose = true;
    }
}

enum Latest {
    Waiting(Vec<Waker>),
    /// As the view last heard it: no node has answered this instance yet.
    Remembered(Said),
    Answered(Result<Said, Error>),
    /// Nothing stands for it: the next read asks the program itself.
    Unread,
    /// What the host said of what never changes: nothing need stand for it.
    Lasts(Said),
}

struct Question {
    /// As whoever asked it last reads its answers: new code may lay them out otherwise.
    alike: Alike,
    run: u64,
    latest: Latest,
    /// Which of the answers its reader was given `latest` is: another answer has another number.
    number: u64,
    /// What it said to the read under way, unless that was a refusal.
    read: Option<Said>,
    silent: bool,
    _heard: Option<Task<()>>,
}

impl Question {
    fn newest(&self) -> Option<&Said> {
        match &self.latest {
            Latest::Answered(Ok(said)) | Latest::Remembered(said) | Latest::Lasts(said) => {
                Some(said)
            }
            Latest::Answered(Err(_)) | Latest::Waiting(_) | Latest::Unread => None,
        }
    }

    fn waits_for_no_one(&self) -> bool {
        self.silent && matches!(self.latest, Latest::Waiting(_) | Latest::Remembered(_))
    }
}

/// What a read that is over did to what its slot shows.
pub(crate) enum Landed {
    /// The slot shows what it read, and nothing else.
    Anew,
    /// The slot shows what it read after what it showed.
    Further,
    /// The slot shows what each question it asked says, and of one that is refused what it said last.
    Each,
    /// The slot shows what it showed, and this was read beside it.
    Beside,
    /// It was refused: what the slot shows stays.
    Refused,
}

impl Landed {
    pub(crate) fn of<T>(read: &Result<T, Error>) -> Landed {
        match read {
            Ok(_) => Landed::Anew,
            Err(_) => Landed::Refused,
        }
    }
}

/// What a view's questions said, by the call each carries.
pub(crate) type Answers = BTreeMap<Vec<u8>, Vec<u8>>;

/// What the view last heard: the answers its state came with, which each read begun before a node
/// answers holds until it is over (`Asks::begin`), and every reader that stands questions now.
#[derive(Default)]
pub(crate) struct Memory {
    until_a_node_answers: RefCell<Option<Rc<Answers>>>,
    still_read: RefCell<Weak<Answers>>,
    standing: RefCell<BTreeMap<u64, Weak<RefCell<Held>>>>,
    named: Cell<u64>,
}

fn owned((asked, said): (&Asked, &Said)) -> (Vec<u8>, Vec<u8>) {
    (asked.clone(), said.to_vec())
}

impl Memory {
    pub(crate) fn start_from(&self, answers: Answers) {
        let answers = Rc::new(answers);
        *self.still_read.borrow_mut() = Rc::downgrade(&answers);
        *self.until_a_node_answers.borrow_mut() = Some(answers);
    }

    pub(crate) fn said_by(&self, program: &str) -> Vec<Vec<u8>> {
        let last_heard = self.until_a_node_answers.borrow().clone();
        let answers = last_heard.iter().flat_map(|answers| answers.iter());
        let its_own = answers.filter(|(asked, _)| {
            let asked = crate::wire::decode_asked::<Call>(asked);
            asked.is_ok_and(|call| call.target == program)
        });
        its_own.map(|(_, said)| said.clone()).collect()
    }

    /// All that was heard, what is shown over what came since.
    pub(crate) fn answers(&self) -> Answers {
        let still_read = self.still_read.borrow().upgrade();
        let mut answers = still_read.as_deref().cloned().unwrap_or_default();
        let slots = self.readers();
        for slot in &slots {
            answers.extend(slot.borrow().newest().map(owned));
        }
        for slot in &slots {
            answers.extend(slot.borrow().shown.iter().map(owned));
        }
        answers
    }

    fn holds(&self, held: &Rc<RefCell<Held>>) {
        let name = held.borrow().name;
        let held = Rc::downgrade(held);
        self.standing.borrow_mut().insert(name, held);
    }

    fn answered_by_a_node(&self) {
        self.until_a_node_answers.take();
    }

    fn readers(&self) -> Vec<Rc<RefCell<Held>>> {
        let standing = self.standing.borrow();
        standing.values().filter_map(Weak::upgrade).collect()
    }

    /// Has every reader read again, and the node itself say each answer of it.
    pub(crate) fn asks_anew(&self) {
        for reader in self.readers() {
            let mut held = reader.borrow_mut();
            held.forget();
            held.moves += 1;
            held.wake_its_reader();
        }
    }

    pub(crate) fn is_being_read(&self) -> bool {
        let readers = self.readers();
        (readers.iter()).any(|held| held.borrow().under_way.strong_count() > 0)
    }
}

struct Held {
    name: u64,
    app: Weak<AppState>,
    host: Host,
    run: u64,
    moves: u64,
    seen: u64,
    numbered: u64,
    asked: BTreeMap<Asked, Question>,
    /// The answers that what the slot shows was made of. One stays as its question is let go, or
    /// says something else, for as long as it is shown.
    shown: BTreeMap<Asked, Said>,
    from_memory: bool,
    waiting: Option<Waker>,
    got_to_no_node: bool,
    goes_on: Option<Task<()>>,
    /// Held by each read of it until that is over or let go of ([`Asks::starting`]).
    under_way: Weak<()>,
}

impl Held {
    fn newest(&self) -> impl Iterator<Item = (&Asked, &Said)> {
        let newest = |(asked, question)| Some((asked, Question::newest(question)?));
        self.asked.iter().filter_map(newest)
    }

    fn whence(&self) -> Whence {
        let mut latest = self.asked.values().map(|question| &question.latest);
        match latest.any(|latest| matches!(latest, Latest::Remembered(_))) {
            true => Whence::Memory,
            false => Whence::Node,
        }
    }

    fn forget(&mut self) {
        for question in self.asked.values_mut() {
            if let Latest::Answered(_) | Latest::Remembered(_) = question.latest {
                question.latest = Latest::Unread;
            }
        }
    }

    fn next_number(&mut self) -> u64 {
        self.numbered += 1;
        self.numbered
    }

    fn wake_its_reader(&mut self) {
        if let (Some(reader), Some(app)) = (self.waiting.take(), self.app.upgrade()) {
            app.readers_of_moved_answers.borrow_mut().push(reader);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(app) = self.app.upgrade() {
            app.memory.standing.borrow_mut().remove(&self.name);
        }
    }
}

/// The questions a reader holds, where a read notes what a part of it is given, and what the view had
/// last heard as that read began.
#[derive(Clone)]
pub(crate) struct Asks {
    held: Rc<RefCell<Held>>,
    given: Option<Given>,
    last_heard: Option<Rc<Answers>>,
    _under_way: Option<Rc<()>>,
}

impl Asks {
    pub(crate) fn new(app: &App) -> Asks {
        let memory = &app.inner.memory;
        let name = memory.named.get();
        memory.named.set(name + 1);
        let held = Rc::new(RefCell::new(Held {
            name,
            app: Rc::downgrade(&app.inner),
            host: app.host(),
            run: 0,
            moves: 0,
            seen: 0,
            numbered: 0,
            asked: BTreeMap::new(),
            shown: BTreeMap::new(),
            from_memory: false,
            waiting: None,
            got_to_no_node: false,
            goes_on: None,
            under_way: Weak::new(),
        }));
        memory.holds(&held);
        Asks {
            held,
            given: None,
            last_heard: None,
            _under_way: None,
        }
    }

    pub(crate) fn reading(&self) -> Reading {
        Reading { host: self.host() }
    }

    pub(crate) fn reading_into(&self, given: &Given) -> Reading {
        let given = Some(given.clone());
        Asks {
            given,
            ..self.clone()
        }
        .reading()
    }

    /// Whether every answer `given` still stands, as the read under way then has them too.
    pub(crate) fn stands(&self, given: &Given) -> bool {
        let given = given.0.borrow();
        let mut held = self.held.borrow_mut();
        let stands = given.answers.iter().all(|(asked, number)| {
            let question = held.asked.get(asked);
            question.is_some_and(|question| {
                let is_the_newest =
                    matches!(question.latest, Latest::Answered(_) | Latest::Lasts(_));
                is_the_newest & (question.number == *number)
            })
        });
        let stands = stands & !given.is_loose;
        if stands {
            let run = held.run;
            for (asked, _) in &given.answers {
                if let Some(question) = held.asked.get_mut(asked) {
                    question.run = run;
                    question.read = question.newest().cloned();
                }
            }
        }
        stands
    }

    /// What was heard beside the questions may change, and nothing will say so.
    pub(crate) fn hears_what_may_change(&self) {
        if let Some(given) = &self.given {
            given.loosens();
        }
    }

    pub(crate) fn went_unanswered(&self, refusal: &Error) {
        let mut held = self.held.borrow_mut();
        let is_told_of_blocks = held.host.has(methods::Capability::Chain);
        if !(unreached(refusal) & is_told_of_blocks) {
            return;
        }
        held.got_to_no_node = true;
        let Some(app) = held.app.upgrade().filter(|_| held.goes_on.is_none()) else {
            return;
        };
        let again = AskAgain::new(held.host.standing_nothing());
        let going_on = goes_on(Rc::downgrade(&self.held), again);
        held.goes_on = Some(App::from_state(app).spawn(async move |_| going_on.await));
    }

    pub(crate) fn host(&self) -> Host {
        self.held.borrow().host.standing(self.clone())
    }

    /// What a read that starts now asks through, dropped as it is over: until a node has answered,
    /// it hears what the view last heard.
    pub(crate) fn starting(&self) -> Asks {
        let mut held = self.held.borrow_mut();
        let app = held.app.upgrade();
        let last_heard = app.and_then(|app| app.memory.until_a_node_answers.borrow().clone());
        let under_way = held.under_way.upgrade().unwrap_or_default();
        held.under_way = Rc::downgrade(&under_way);
        drop(held);
        Asks {
            last_heard,
            _under_way: Some(under_way),
            ..self.clone()
        }
    }

    /// Begins to read the whole anew, through what it answers ([`Asks::starting`]).
    #[must_use]
    pub(crate) fn begin(&self) -> Asks {
        let mut held = self.held.borrow_mut();
        held.run += 1;
        held.from_memory = false;
        held.got_to_no_node = false;
        let asked_for = held.seen == held.moves;
        held.seen = held.moves;
        drop(held);
        if asked_for {
            self.let_go_refused();
        }
        self.starting()
    }

    /// Begins to read a part of the whole beside what the slot shows, over as [`Landed::Beside`]: what
    /// moved until now is seen, and every question the slot was read by goes on standing.
    #[must_use]
    pub(crate) fn begin_beside(&self) -> Asks {
        let mut held = self.held.borrow_mut();
        held.seen = held.moves;
        drop(held);
        self.starting()
    }

    pub(crate) fn let_go_refused(&self) {
        let mut held = self.held.borrow_mut();
        let refused = (held.asked).extract_if(.., |_, question| {
            matches!(question.latest, Latest::Answered(Err(_)))
        });
        let refused: Vec<_> = refused.collect();
        drop(held);
        drop(refused);
    }

    pub(crate) fn landed(&self, landed: Landed) {
        let mut held = self.held.borrow_mut();
        let run = held.run;
        let let_go = (held.asked).extract_if(.., |_, question| question.run != run);
        let let_go: BTreeMap<Asked, Question> = let_go.collect();
        let read = (held.asked.iter_mut())
            .filter_map(|(asked, question)| Some((asked.clone(), question.read.take()?)));
        let read: BTreeMap<Asked, Said> = read.collect();
        match landed {
            Landed::Anew => held.shown = read,
            Landed::Further => held.shown.extend(read),
            Landed::Each => {
                let is_refused = |asked: &Asked| {
                    let question = held.asked.get(asked);
                    question.is_some_and(|question| question.newest().is_none())
                };
                let said_last = held.shown.iter().filter(|(asked, _)| is_refused(asked));
                let said_last = said_last.map(|(asked, said)| (asked.clone(), said.clone()));
                held.shown = said_last.chain(read).collect();
            }
            Landed::Beside | Landed::Refused => {}
        }
        let went_on = match held.got_to_no_node {
            true => None,
            false => held.goes_on.take(),
        };
        drop(held);
        drop(let_go);
        drop(went_on);
    }

    pub(crate) fn waits_for_a_node(&self) -> bool {
        let mut held = self.held.borrow_mut();
        let from_memory = std::mem::take(&mut held.from_memory);
        if from_memory {
            for question in held.asked.values_mut() {
                if let Latest::Remembered(_) = question.latest {
                    question.latest = Latest::Waiting(Vec::new());
                }
            }
        }
        from_memory
    }

    pub(crate) fn let_go(&self) {
        let mut held = self.held.borrow_mut();
        held.shown.clear();
        let asked = std::mem::take(&mut held.asked);
        let went_on = held.goes_on.take();
        drop(held);
        drop(asked);
        drop(went_on);
    }

    pub(crate) fn has_moved(&self) -> bool {
        let held = self.held.borrow();
        held.moves != held.seen
    }

    pub(crate) fn whence(&self) -> Whence {
        self.held.borrow().whence()
    }

    pub(crate) fn moved(&self) -> impl Future<Output = ()> + 'static + use<> {
        self.once(|held| held.moves != held.seen)
    }

    pub(crate) fn moved_or_given(
        &self,
        whence: Whence,
    ) -> impl Future<Output = ()> + 'static + use<> {
        self.once(move |held| (held.moves != held.seen) | (held.whence() != whence))
    }

    fn once<F: Fn(&Held) -> bool + 'static>(
        &self,
        is_so: F,
    ) -> impl Future<Output = ()> + 'static + use<F> {
        let asks = Rc::downgrade(&self.held);
        poll_fn(move |cx| {
            let Some(asks) = asks.upgrade() else {
                return Poll::Pending;
            };
            let mut held = asks.borrow_mut();
            if is_so(&held) {
                return Poll::Ready(());
            }
            held.waiting = Some(cx.waker().clone());
            Poll::Pending
        })
    }

    pub(crate) fn answer(
        &self,
        host: &Host,
        asked: Asked,
        alike: Alike,
    ) -> impl Future<Output = Answer> + 'static + use<> {
        let host = host.standing_nothing();
        self.stand(&host, &asked, alike);
        let asks = self.clone();
        async move {
            let standing = poll_fn(|cx| asks.poll_latest(&asked, cx.waker())).await;
            let (answer, number) = match standing {
                Some((answer, number)) => (answer, Some(number)),
                None => {
                    let moves = asks.held.borrow().moves;
                    let answer = host.request(QUERY, &asked).await;
                    let number = asks.read(&asked, &answer, moves);
                    (answer, number)
                }
            };
            if let Some(given) = &asks.given {
                given.hears(asked, number);
            }
            let stale = answer.as_ref().is_err_and(is_stale);
            if stale {
                asks.forget();
            }
            answer
        }
    }

    pub(crate) fn forget(&self) {
        self.held.borrow_mut().forget();
    }

    fn stand(&self, host: &Host, asked: &Asked, alike: Alike) {
        let mut held = self.held.borrow_mut();
        let run = held.run;
        if let Some(question) = held.asked.get_mut(asked) {
            question.run = run;
            question.alike = alike.clone();
            if !question.waits_for_no_one() {
                return;
            }
        }
        let Some(app) = held.app.upgrade() else {
            return;
        };
        let latest = match held.asked.remove(asked) {
            Some(question) => question.latest,
            None => self.as_last_heard(asked),
        };
        let hearing = heard(Rc::downgrade(&self.held), host.clone(), asked.clone());
        let number = held.next_number();
        let question = Question {
            alike,
            run,
            latest,
            number,
            read: None,
            silent: false,
            _heard: Some(App::from_state(app).spawn(async move |_| hearing.await)),
        };
        held.asked.insert(asked.clone(), question);
    }

    pub(crate) fn known(&self, asked: &Asked) -> Option<Vec<u8>> {
        let held = self.held.borrow();
        let said = held.asked.get(asked).and_then(Question::newest).cloned();
        drop(held);
        let last_heard = || self.last_heard.as_ref()?.get(asked).cloned().map(Rc::new);
        let said = said.or_else(last_heard)?;
        self.learns(asked.clone(), said.clone());
        Some(said.to_vec())
    }

    pub(crate) fn learns(&self, asked: Asked, said: Said) {
        let mut held = self.held.borrow_mut();
        let run = held.run;
        let known = held.asked.get_mut(&asked).map(|question| {
            question.run = run;
            question.read = question.newest().cloned();
            question.number
        });
        let number = known.unwrap_or_else(|| {
            let number = held.next_number();
            let question = Question {
                alike: Alike::ToTheByte,
                run,
                latest: Latest::Lasts(said.clone()),
                number,
                read: Some(said),
                silent: false,
                _heard: None,
            };
            held.asked.insert(asked.clone(), question);
            number
        });
        drop(held);
        if let Some(given) = &self.given {
            given.hears(asked, Some(number));
        }
    }

    fn as_last_heard(&self, asked: &Asked) -> Latest {
        match (self.last_heard.as_ref()).and_then(|answers| answers.get(asked)) {
            Some(answer) => Latest::Remembered(Rc::new(answer.clone())),
            None => Latest::Waiting(Vec::new()),
        }
    }

    fn poll_latest(&self, asked: &Asked, waker: &Waker) -> Poll<Option<(Answer, u64)>> {
        let mut held = self.held.borrow_mut();
        let held = &mut *held;
        let Some(question) = held.asked.get_mut(asked) else {
            return Poll::Ready(None);
        };
        let number = question.number;
        question.read = question.newest().cloned();
        match &mut question.latest {
            Latest::Answered(said) => {
                Poll::Ready(Some((said.clone().map(|said| said.to_vec()), number)))
            }
            Latest::Remembered(said) => {
                held.from_memory = true;
                Poll::Ready(Some((Ok(said.to_vec()), number)))
            }
            Latest::Lasts(said) => Poll::Ready(Some((Ok(said.to_vec()), number))),
            Latest::Unread => Poll::Ready(None),
            Latest::Waiting(wakers) => {
                wakers.push(waker.clone());
                Poll::Pending
            }
        }
    }

    /// Keeps what the program itself answered, and says its number, unless something moved meanwhile.
    fn read(&self, asked: &Asked, answer: &Answer, moves: u64) -> Option<u64> {
        let mut held = self.held.borrow_mut();
        if let (Ok(_), Some(app)) = (answer, held.app.upgrade()) {
            app.memory.answered_by_a_node();
        }
        let said = answer.clone().map(Rc::new);
        held.asked.get_mut(asked)?.read = said.as_ref().ok().cloned();
        let moved_meanwhile = held.moves != moves;
        if moved_meanwhile {
            return None;
        }
        let number = held.next_number();
        let question = held.asked.get_mut(asked)?;
        (question.latest, question.number) = (Latest::Answered(said), number);
        Some(number)
    }
}

fn hear(asks: &Weak<RefCell<Held>>, asked: &Asked, latest: Latest) {
    let Some(asks) = asks.upgrade() else {
        return;
    };
    let mut held = asks.borrow_mut();
    if let (Latest::Answered(Ok(_)), Some(app)) = (&latest, held.app.upgrade()) {
        app.memory.answered_by_a_node();
    }
    let Some(question) = held.asked.get_mut(asked) else {
        return;
    };
    let no_node_said_it = match (&question.latest, &latest) {
        (Latest::Remembered(_), Latest::Answered(Err(refusal))) => unheard(refusal),
        _ => false,
    };
    if no_node_said_it {
        return;
    }
    let same = match (&question.latest, &latest) {
        (Latest::Answered(Ok(before)) | Latest::Remembered(before), Latest::Answered(Ok(now))) => {
            question.alike.says_the_same(before, now)
        }
        (Latest::Answered(Err(before)), Latest::Answered(Err(now))) => before == now,
        _ => false,
    };
    if same {
        let given = std::mem::replace(&mut question.latest, latest);
        if let Latest::Remembered(_) = given {
            held.wake_its_reader();
        }
        return;
    }
    let given = std::mem::replace(&mut question.latest, latest);
    let number = held.next_number();
    if let Some(question) = held.asked.get_mut(asked) {
        question.number = number;
    }
    match given {
        Latest::Waiting(waiting) => {
            drop(held);
            for waker in waiting {
                waker.wake();
            }
        }
        Latest::Answered(_) | Latest::Remembered(_) | Latest::Unread | Latest::Lasts(_) => {
            held.moves += 1;
            held.wake_its_reader();
        }
    }
}

/// A program's blocks while a question to it waits for one. The first is reached at once: the program may have written before its blocks were followed.
#[derive(Default)]
pub(crate) struct Blocks(Option<Feed<NamedChanges>>);

impl Blocks {
    pub(crate) async fn reached(&mut self, host: &Host, program: &str) -> bool {
        let Some(blocks) = &mut self.0 else {
            self.0 = Some(Feed::open(program.to_owned(), host));
            return true;
        };
        blocks.next(host).await.is_some()
    }
}

enum Over {
    /// The program refused the question itself: a later block may answer it.
    Refused,
    /// It goes on from a cursor a write has outrun: only the read from its start answers.
    Stale,
    /// This host or node stands no question.
    Unsupported,
}

async fn goes_on(asks: Weak<RefCell<Held>>, mut again: AskAgain) {
    while again.due().await {
        let Some(asks) = asks.upgrade() else {
            return;
        };
        let mut held = asks.borrow_mut();
        if std::mem::take(&mut held.got_to_no_node) {
            held.moves += 1;
            held.wake_its_reader();
        }
    }
}

async fn heard(asks: Weak<RefCell<Held>>, host: Host, asked: Asked) {
    listen(&asks, &host, &asked).await;
    let Some(asks) = asks.upgrade() else {
        return;
    };
    let mut held = asks.borrow_mut();
    if let Some(question) = held.asked.get_mut(&asked) {
        question.silent = true;
    }
}

async fn listen(asks: &Weak<RefCell<Held>>, host: &Host, asked: &Asked) {
    let Ok(call) = crate::wire::decode_asked::<Call>(asked) else {
        return hear(asks, asked, Latest::Unread);
    };
    let mut blocks = Blocks::default();
    while !host.stands_no_question() {
        match stood(asks, host, asked, &mut blocks).await {
            Over::Refused => {}
            Over::Stale => return,
            Over::Unsupported => break,
        }
        let reached = blocks.reached(host, &call.target).await;
        if !reached {
            return;
        }
    }
    let mut blocks = Blocks::default();
    while blocks.reached(host, &call.target).await {
        hear(asks, asked, Latest::Unread);
    }
}

async fn stood(
    asks: &Weak<RefCell<Held>>,
    host: &Host,
    asked: &Asked,
    blocks: &mut Blocks,
) -> Over {
    let mut answers = host.raw_subscribe(PROGRAM_WATCH, asked);
    while let Some(item) = answers.next().await {
        let over = answers.ended();
        let unstood = |refusal: &_| over && stands_none(refusal);
        match item {
            Err(refusal) if unstood(&refusal) => {
                if refusal.code == methods::refusal::UNKNOWN_REQUEST {
                    host.stood_no_question();
                }
                return Over::Unsupported;
            }
            Err(refusal) => {
                let stale = over && is_stale(&refusal);
                hear(asks, asked, Latest::Answered(Err(refusal)));
                if stale {
                    return Over::Stale;
                }
            }
            Ok(pushed) => {
                *blocks = Blocks::default();
                hear(asks, asked, pushed_answer(&pushed));
            }
        }
        if over {
            return Over::Refused;
        }
    }
    Over::Unsupported
}

fn pushed_answer(pushed: &[u8]) -> Latest {
    match crate::wire::decode::<Pushed>(pushed) {
        Ok(Pushed(Some(answer))) => Latest::Answered(Ok(Rc::new(answer))),
        Ok(Pushed(None)) => Latest::Unread,
        Err(error) => Latest::Answered(Err(malformed(error))),
    }
}

pub(crate) fn is_stale(refusal: &Error) -> bool {
    refusal.code == ::error::code::STALE
}

fn stands_none(refusal: &Error) -> bool {
    matches!(
        refusal.code.as_str(),
        ::error::code::UNSUPPORTED | methods::refusal::UNKNOWN_REQUEST
    )
}
