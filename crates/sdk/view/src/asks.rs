//! What a read asked, kept standing: each question a read asks its host goes to the node once
//! (`program.watch`), and the read runs again when an answer it was made of moves. A question the
//! node stands nothing for, or refused, is asked again after each block its program wrote.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::rc::{Rc, Weak};
use std::task::{Poll, Waker};

use futures::StreamExt;
use futures::stream::LocalBoxStream;

use crate::context::AppState;
use crate::host::{Error, Host, malformed};
use crate::methods::{self, Call, Change, NamedChanges, Pushed};
use crate::{App, Task};

type Answer = Result<Vec<u8>, Error>;

pub(crate) const QUERY: &str = "program.query";
const WATCH: &str = "program.watch";

/// What a read asks through: every program query asked on its [`host`](Self::host) stands for as
/// long as the slot the read lands in, and the read runs again when the answer moves.
pub struct Reading {
    host: Host,
}

impl Reading {
    pub fn host(&self) -> Host {
        self.host.clone()
    }

    pub(crate) fn ask_raw(&self, call: Vec<u8>) -> impl Future<Output = Answer> + 'static + use<> {
        self.host.answer(call)
    }
}

/// One question: the recipient it is asked for, if any, and the `Call` a query carries.
type Asked = (Option<u64>, Vec<u8>);

enum Latest {
    Waiting(Vec<Waker>),
    Answered(Answer),
    /// Nothing stands for it: the next read asks the program itself.
    Unread,
}

struct Question {
    run: u64,
    latest: Latest,
    _heard: Task<()>,
}

struct Held {
    app: Weak<AppState>,
    host: Host,
    run: u64,
    moves: u64,
    seen: u64,
    asked: BTreeMap<Asked, Question>,
    waiting: Option<Waker>,
}

#[derive(Clone)]
pub(crate) struct Asks(Rc<RefCell<Held>>);

impl Asks {
    pub(crate) fn new(app: &App) -> Asks {
        Asks(Rc::new(RefCell::new(Held {
            app: Rc::downgrade(&app.inner),
            host: app.host(),
            run: 0,
            moves: 0,
            seen: 0,
            asked: BTreeMap::new(),
            waiting: None,
        })))
    }

    pub(crate) fn reading(&self) -> Reading {
        Reading { host: self.host() }
    }

    pub(crate) fn host(&self) -> Host {
        self.0.borrow().host.standing(self.clone())
    }

    pub(crate) fn begin(&self) {
        let mut held = self.0.borrow_mut();
        held.run += 1;
        let asked_for = held.seen == held.moves;
        held.seen = held.moves;
        drop(held);
        if asked_for {
            self.let_go_refused();
        }
    }

    pub(crate) fn let_go_refused(&self) {
        let mut held = self.0.borrow_mut();
        let refused = (held.asked).extract_if(.., |_, question| {
            matches!(question.latest, Latest::Answered(Err(_)))
        });
        let refused: Vec<_> = refused.collect();
        drop(held);
        drop(refused);
    }

    pub(crate) fn landed(&self) {
        let mut held = self.0.borrow_mut();
        let run = held.run;
        let asked = std::mem::take(&mut held.asked);
        let (asked, let_go) = (asked.into_iter()).partition(|(_, question)| question.run == run);
        held.asked = asked;
        drop(held);
        let let_go: BTreeMap<Asked, Question> = let_go;
        drop(let_go);
    }

    pub(crate) fn let_go(&self) {
        let asked = std::mem::take(&mut self.0.borrow_mut().asked);
        drop(asked);
    }

    pub(crate) fn has_moved(&self) -> bool {
        let held = self.0.borrow();
        held.moves != held.seen
    }

    pub(crate) fn moved(&self) -> impl Future<Output = ()> + 'static + use<> {
        let asks = Rc::downgrade(&self.0);
        poll_fn(move |cx| {
            let Some(asks) = asks.upgrade() else {
                return Poll::Pending;
            };
            let mut held = asks.borrow_mut();
            if held.moves != held.seen {
                return Poll::Ready(());
            }
            held.waiting = Some(cx.waker().clone());
            Poll::Pending
        })
    }

    pub(crate) fn answer(
        &self,
        host: &Host,
        payload: Vec<u8>,
    ) -> impl Future<Output = Answer> + 'static + use<> {
        let asked: Asked = (host.recipient(), payload);
        let host = host.standing_nothing();
        self.stand(&host, &asked);
        let asks = self.clone();
        async move {
            let standing = poll_fn(|cx| asks.poll_latest(&asked, cx.waker())).await;
            let answer = match standing {
                Some(answer) => answer,
                None => {
                    let moves = asks.0.borrow().moves;
                    let answer = host.request(QUERY, &asked.1).await;
                    asks.read(&asked, &answer, moves);
                    answer
                }
            };
            let stale = answer.as_ref().is_err_and(is_stale);
            if stale {
                asks.forget();
            }
            answer
        }
    }

    pub(crate) fn forget(&self) {
        for question in self.0.borrow_mut().asked.values_mut() {
            if let Latest::Answered(_) = question.latest {
                question.latest = Latest::Unread;
            }
        }
    }

    fn stand(&self, host: &Host, asked: &Asked) {
        let mut held = self.0.borrow_mut();
        let run = held.run;
        if let Some(question) = held.asked.get_mut(asked) {
            question.run = run;
            return;
        }
        let Some(app) = held.app.upgrade() else {
            return;
        };
        let hearing = heard(Rc::downgrade(&self.0), host.clone(), asked.clone());
        let question = Question {
            run,
            latest: Latest::Waiting(Vec::new()),
            _heard: App::from_state(app).spawn(async move |_| hearing.await),
        };
        held.asked.insert(asked.clone(), question);
    }

    fn poll_latest(&self, asked: &Asked, waker: &Waker) -> Poll<Option<Answer>> {
        let mut held = self.0.borrow_mut();
        let Some(question) = held.asked.get_mut(asked) else {
            return Poll::Ready(None);
        };
        match &mut question.latest {
            Latest::Answered(answer) => Poll::Ready(Some(answer.clone())),
            Latest::Unread => Poll::Ready(None),
            Latest::Waiting(wakers) => {
                wakers.push(waker.clone());
                Poll::Pending
            }
        }
    }

    fn read(&self, asked: &Asked, answer: &Answer, moves: u64) {
        let mut held = self.0.borrow_mut();
        let moved_meanwhile = held.moves != moves;
        if moved_meanwhile {
            return;
        }
        if let Some(question) = held.asked.get_mut(asked) {
            question.latest = Latest::Answered(answer.clone());
        }
    }
}

fn hear(asks: &Weak<RefCell<Held>>, asked: &Asked, latest: Latest) {
    let Some(asks) = asks.upgrade() else {
        return;
    };
    let mut held = asks.borrow_mut();
    let Some(question) = held.asked.get_mut(asked) else {
        return;
    };
    let same = matches!(
        (&question.latest, &latest),
        (Latest::Answered(before), Latest::Answered(now)) if before == now
    );
    if same {
        return;
    }
    match std::mem::replace(&mut question.latest, latest) {
        Latest::Waiting(waiting) => {
            drop(held);
            for waker in waiting {
                waker.wake();
            }
        }
        Latest::Answered(_) | Latest::Unread => {
            held.moves += 1;
            if let (Some(reader), Some(app)) = (held.waiting.take(), held.app.upgrade()) {
                app.readers_of_moved_answers.borrow_mut().push(reader);
            }
        }
    }
}

/// A program's blocks while a question to it waits for one. The first is reached at once: the program may have written before its blocks were followed.
#[derive(Default)]
pub(crate) struct Blocks(Option<LocalBoxStream<'static, Result<Option<Change>, Error>>>);

impl Blocks {
    pub(crate) async fn reached(&mut self, host: &Host, program: &str) -> bool {
        let Some(blocks) = &mut self.0 else {
            let blocks = host.subscribe::<NamedChanges>(program.to_owned());
            self.0 = Some(blocks.boxed_local());
            return true;
        };
        while let Some(change) = blocks.next().await {
            if change.is_ok() {
                return true;
            }
        }
        false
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

async fn heard(asks: Weak<RefCell<Held>>, host: Host, asked: Asked) {
    let Ok(call) = crate::wire::decode_asked::<Call>(&asked.1) else {
        return hear(&asks, &asked, Latest::Unread);
    };
    let mut blocks = Blocks::default();
    while !host.stands_no_question() {
        match stood(&asks, &host, &asked, &mut blocks).await {
            Over::Refused => {}
            Over::Stale => return,
            Over::Unsupported => break,
        }
        let reached = blocks.reached(&host, &call.target).await;
        if !reached {
            return;
        }
    }
    let mut blocks = Blocks::default();
    while blocks.reached(&host, &call.target).await {
        hear(&asks, &asked, Latest::Unread);
    }
}

async fn stood(
    asks: &Weak<RefCell<Held>>,
    host: &Host,
    asked: &Asked,
    blocks: &mut Blocks,
) -> Over {
    let mut answers = host.raw_subscribe(WATCH, &asked.1);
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
        Ok(Pushed(Some(answer))) => Latest::Answered(Ok(answer)),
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
