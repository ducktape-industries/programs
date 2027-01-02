//! What a view follows is answers: a `Reread` slot and `cx.watch` hear every answer that moved,
//! wherever the program keeps it now, on a node that stands questions and on one that does not.
use crate::host::Error;
use crate::methods::{
    Capability, Change, Changes, HostRandom, HostSession, Query, Session, StoreGet, Watch, refusal,
};
use crate::testing::TestAppContext;
use crate::{
    Context, Entity, IntoElement, Paged, ParentElement, Reading, Render, Reread, Standing, View,
    Whence, Window,
};
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use store::{PageRequest, PageResponse};

mod away;
mod tried;

pub struct Tally;
impl program::Program for Tally {
    const NAME: &'static str = "tally";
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
#[ask(Tally)]
pub enum Asked {
    #[ask(Said::Count(u64))]
    Count { of: String },
    #[ask(Said::Kinds(PageResponse<String>))]
    Kinds { page: PageRequest },
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Said {
    Count(u64),
    Kinds(PageResponse<String>),
}

#[derive(Serialize, Deserialize)]
struct Counted {
    of: String,
    count: Reread<u64>,
    #[serde(skip)]
    heard: Vec<Result<u64, String>>,
    #[serde(skip)]
    watching: Option<Standing>,
}

impl Default for Counted {
    fn default() -> Self {
        Self {
            of: "tea".to_owned(),
            count: Reread::default(),
            heard: Vec::new(),
            watching: None,
        }
    }
}

impl View for Counted {
    const NAME: &'static str = "Counted";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Counted {
    fn read(&mut self, cx: &mut Context<Self>) {
        let of = self.of.clone();
        cx.reread(
            self,
            |view| &mut view.count,
            |_, reading| reading.host().query(ask::Count { of }),
            Self::read,
        );
    }

    fn ask_of(&mut self, of: &str, cx: &mut Context<Self>) {
        self.of = of.to_owned();
        self.read(cx);
        cx.notify();
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        let ask = ask::Count {
            of: self.of.clone(),
        };
        self.watching = Some(cx.watch(ask, |view, count, _| {
            view.heard.push(count.map_err(|refusal| refusal.message));
        }));
    }
}

impl Render for Counted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = match (self.count.ready(), self.count.failed()) {
            (Some(count), _) => count.to_string(),
            (None, Some(refusal)) => refusal.message.clone(),
            (None, None) => "…".to_owned(),
        };
        crate::div().child(shown)
    }
}

#[derive(Default)]
struct Counts {
    by_kind: RefCell<std::collections::BTreeMap<String, u64>>,
    refusing: RefCell<Option<String>>,
    height: Cell<u64>,
}

impl Counts {
    fn set(&self, of: &str, count: u64) {
        self.by_kind.borrow_mut().insert(of.to_owned(), count);
    }

    fn refuse(&self, of: Option<&str>) {
        *self.refusing.borrow_mut() = of.map(str::to_owned);
    }

    fn answer(&self, asked: Asked) -> Result<Said, Error> {
        let of = match asked {
            Asked::Count { of } => of,
            Asked::Kinds { .. } => {
                return Ok(Said::Kinds(PageResponse {
                    height: self.height.get(),
                    items: self.by_kind.borrow().keys().cloned().collect(),
                    next: None,
                }));
            }
        };
        let refused = self.refusing.borrow().as_deref() == Some(of.as_str());
        if refused {
            return Err(Error::new("not_found", format!("no {of} counted")));
        }
        let count = self.by_kind.borrow().get(&of).copied().unwrap_or_default();
        Ok(Said::Count(count))
    }
}

fn answers(cx: &TestAppContext, counts: &Rc<Counts>) {
    let answering = counts.clone();
    cx.host()
        .handle::<Query<Tally>>(move |asked| answering.answer(asked));
}

fn counted(counts: &Rc<Counts>) -> TestAppContext {
    let cx = TestAppContext::new();
    answers(&cx, counts);
    cx
}

#[derive(Default, Serialize, Deserialize)]
struct Tens {
    #[serde(skip)]
    count: Reread<u64>,
}

impl View for Tens {
    const NAME: &'static str = "Tens";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Tens {
    fn tens(&self) -> Option<u64> {
        self.count.ready().map(|count| count / 10)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_showing(
            self,
            |view| &mut view.count,
            Self::tens,
            |_, reading| reading.host().query(ask::Count { of: "tea".into() }),
            Self::read,
        );
    }
}

impl Render for Tens {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div().child(match self.tens() {
            Some(tens) => format!("{tens} tens"),
            None => "none".to_owned(),
        })
    }
}

fn counts(kinds: &[(&str, u64)]) -> Rc<Counts> {
    let counts = Rc::new(Counts::default());
    for (of, count) in kinds {
        counts.set(of, *count);
    }
    counts
}

fn asked(cx: &TestAppContext) -> (usize, usize) {
    let watches = cx.host().requests::<Watch<Tally>>().len();
    let both = cx.host().requests::<Query<Tally>>().len();
    (watches, both - watches)
}

fn wrote(key: &[u8]) -> Option<Change> {
    Some(Change {
        height: 9,
        keys: vec![key.to_vec()],
    })
}

fn left_by<V: View>(cx: &TestAppContext, view: &V) -> Vec<u8> {
    let state = cx.snapshot().unwrap();
    let remembered = crate::wire::decode::<crate::snapshot::Remembered>(&state).unwrap();
    let view = crate::wire::try_encode(view).unwrap();
    crate::snapshot::remembering(view, &remembered).unwrap()
}

fn unreached<V: View>(state: &[u8]) -> (TestAppContext, crate::Entity<V>) {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Tally>>();
    let view = cx.restore::<V>(state).unwrap();
    cx.run_until_parked();
    (cx, view)
}

fn reached(cx: &mut TestAppContext, counts: &Rc<Counts>) {
    answers(cx, counts);
    cx.host().answer_held::<Query<Tally>>();
    cx.run_until_parked();
}

#[test]
fn a_view_says_what_it_last_heard_until_a_node_answers() {
    let counts = counts(&[("tea", 50)]);
    let mut cx = counted(&counts);
    cx.open::<Tens>();
    cx.run_until_parked();
    let (away, _) = unreached::<Tens>(&cx.snapshot().unwrap());
    assert!(away.has_text("5 tens"), "{:?}", away.texts());
    let (mut still_away, _) = unreached::<Tens>(&away.snapshot().unwrap());
    assert!(still_away.has_text("5 tens"), "{:?}", still_away.texts());
    let renders = still_away.renders();
    reached(&mut still_away, &counts);
    assert_eq!(still_away.renders(), renders, "the node says the same");
    counts.set("tea", 70);
    let (mut away, _) = unreached::<Tens>(&cx.snapshot().unwrap());
    reached(&mut away, &counts);
    assert!(away.has_text("7 tens"), "{:?}", away.texts());
}

#[test]
fn a_refusal_no_node_gave_takes_nothing_last_heard_away() {
    let mut cx = counted(&counts(&[("tea", 5)]));
    cx.open::<Counted>();
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    let said = Err("no".to_owned());
    for (code, heard) in [
        (refusal::RPC_CLIENT, vec![Ok(5)]),
        (refusal::NOT_CONNECTED, vec![Ok(5)]),
        (refusal::STALE_CONNECTION, vec![Ok(5)]),
        (refusal::SESSION_LOCKED, vec![Ok(5)]),
        (refusal::NODE_FAILED, vec![Ok(5)]),
        ("not_yours", vec![Ok(5), said]),
    ] {
        let mut cx = TestAppContext::new();
        cx.host().refuse::<Query<Tally>>(code, "no");
        let view = cx.restore::<Counted>(&state).unwrap();
        cx.update(&view, |view, _, cx| view.watch(cx));
        cx.run_until_parked();
        view.read(|view| assert_eq!(view.heard, heard, "{code}"));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Told {
    #[serde(skip)]
    heard: Vec<(u64, Whence)>,
    #[serde(skip)]
    keeps: Option<crate::Task<()>>,
}

impl View for Told {
    const NAME: &'static str = "Told";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.keeps = Some(cx.keep_with_whence(
            |_, reading| {
                reading.host().query(ask::Count {
                    of: "tea".to_owned(),
                })
            },
            |view, count: Result<u64, Error>, whence, _| {
                view.heard.push((count.expect("a count"), whence));
            },
        ));
    }
}

impl Render for Told {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn a_read_told_whose_word_it_is_hears_a_node_give_what_was_remembered() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let view = cx.open::<Told>();
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.heard, [(5, Whence::Node)]));
    let (mut away, view) = unreached::<Told>(&cx.snapshot().unwrap());
    view.read(|view| assert_eq!(view.heard, [(5, Whence::Memory)]));
    reached(&mut away, &counts);
    view.read(|view| assert_eq!(view.heard, [(5, Whence::Memory), (5, Whence::Node)]));
    counts.set("tea", 7);
    away.host().landed();
    away.run_until_parked();
    view.read(|view| assert_eq!(view.heard.last(), Some(&(7, Whence::Node))));
}

#[test]
fn a_read_that_does_not_ask_whose_word_it_is_hears_the_same_answer_once() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    cx.open::<Counted>();
    cx.run_until_parked();
    let (mut away, view) = unreached::<Counted>(&cx.snapshot().unwrap());
    away.update(&view, |view, _, cx| view.watch(cx));
    away.run_until_parked();
    reached(&mut away, &counts);
    view.read(|view| assert_eq!(view.heard, [Ok(5)]));
}

#[test]
fn a_question_whose_connection_gave_way_shows_no_refusal_and_is_asked_again_as_the_person_acts() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = TestAppContext::new();
    let why = "view belongs to a previous network connection";
    cx.host()
        .refuse::<Query<Tally>>(refusal::STALE_CONNECTION, why);
    cx.open::<Counted>();
    cx.run_until_parked();
    assert!(cx.has_text("…"), "{:?}", cx.texts());
    answers(&cx, &counts);
    cx.run_until_parked();
    assert!(cx.has_text("…"), "nothing was told yet: {:?}", cx.texts());
    cx.simulate_event(crate::wire::Event::Message(u32::MAX));
    cx.run_until_parked();
    assert!(cx.has_text("5"), "{:?}", cx.texts());
}

fn unconnected<V: View>(state: &[u8]) -> (TestAppContext, crate::Entity<V>) {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Tally>>(refusal::NOT_CONNECTED, "no node");
    let view = cx.restore::<V>(state).unwrap();
    cx.run_until_parked();
    cx.host()
        .stream::<Changes<Tally>>()
        .end_refused(refusal::NOT_CONNECTED, "no node");
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_question_no_node_was_connected_for_is_asked_again_once_one_is() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    cx.open::<Counted>();
    cx.run_until_parked();
    let (mut cx, _) = unconnected::<Counted>(&cx.snapshot().unwrap());
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    let said = |connected| Session {
        connected,
        ..Session::default()
    };
    let sessions = cx.host().stream::<HostSession>();
    let (asked_before, _) = asked(&cx);
    sessions.send(said(false));
    cx.run_until_parked();
    assert_eq!(asked(&cx).0, asked_before);
    sessions.send(said(true));
    cx.run_until_parked();
    assert_eq!(asked(&cx).0, asked_before + 1, "refused still, and at rest");
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    cx.host()
        .stream::<Changes<Tally>>()
        .end_refused(refusal::NOT_CONNECTED, "no node");
    cx.run_until_parked();
    counts.set("tea", 6);
    answers(&cx, &counts);
    sessions.send(said(true));
    cx.run_until_parked();
    assert!(cx.has_text("6"), "{:?}", cx.texts());
}

#[test]
fn a_view_told_of_no_connection_asks_a_node_at_its_next_read() {
    let counts = counts(&[("tea", 50)]);
    let mut cx = counted(&counts);
    cx.open::<Tens>();
    cx.run_until_parked();
    let (mut cx, view) = unconnected::<Tens>(&cx.snapshot().unwrap());
    assert!(cx.has_text("5 tens"), "{:?}", cx.texts());
    counts.set("tea", 70);
    answers(&cx, &counts);
    cx.update(&view, |view, _, cx| view.read(cx));
    cx.run_until_parked();
    assert!(cx.has_text("7 tens"), "{:?}", cx.texts());
}

#[test]
fn what_was_last_heard_answers_nothing_asked_once_a_node_has_answered() {
    let counts = counts(&[("tea", 5), ("milk", 8)]);
    let mut cx = counted(&counts);
    let view = cx.open::<Counted>();
    cx.update(&view, |view, _, cx| {
        view.watch(cx);
        view.ask_of("milk", cx);
    });
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    counts.set("tea", 6);
    for (node_answers, heard) in [(false, 5), (true, 6)] {
        let (mut cx, view) = unreached::<Counted>(&state);
        assert!(cx.has_text("8"), "{:?}", cx.texts());
        if node_answers {
            reached(&mut cx, &counts);
        }
        cx.update(&view, |view, _, cx| {
            view.of = "tea".to_owned();
            view.watch(cx);
            cx.notify();
        });
        cx.run_until_parked();
        view.read(|view| assert_eq!(view.heard, [Ok(heard)], "node answers: {node_answers}"));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Both {
    #[serde(skip)]
    count: Reread<u64>,
    #[serde(skip)]
    tea: Reread<u64>,
}

impl View for Both {
    const NAME: &'static str = "Both";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Store];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Both {
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.count,
            |_, reading| {
                let host = reading.host();
                async move {
                    let tea = host.query(ask::Count { of: "tea".into() }).await?;
                    host.ask::<StoreGet>("between".to_owned()).await?;
                    let milk = host.query(ask::Count { of: "milk".into() }).await?;
                    Ok(tea + milk)
                }
            },
            Self::read,
        );
    }

    fn read_tea(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.tea,
            |_, reading| {
                let host = reading.host();
                async move { host.query(ask::Count { of: "tea".into() }).await }
            },
            Self::read_tea,
        );
    }
}

impl Render for Both {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = self.count.ready().map(ToString::to_string);
        let tea = self.tea.ready().map(|tea| format!("tea {tea}"));
        crate::div()
            .child(shown.unwrap_or_else(|| "…".to_owned()))
            .children(tea)
    }
}

/// A node that says `tea` and is slow with everything else.
fn a_node_says_tea(cx: &TestAppContext, tea: u64) {
    cx.host()
        .handle_or_hold::<Query<Tally>>(move |asked| match asked {
            Asked::Count { of } if of == "tea" => Some(Ok(Said::Count(tea))),
            _ => None,
        });
    cx.host().answer_held::<Query<Tally>>();
}

#[test]
fn a_read_begun_before_a_node_answered_ends_as_the_view_last_heard_it() {
    let counts = counts(&[("tea", 5), ("milk", 8)]);
    let mut cx = counted(&counts);
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.open::<Both>();
    cx.run_until_parked();
    assert!(cx.has_text("13"), "{:?}", cx.texts());
    let state = cx.snapshot().unwrap();
    for tea in [5, 6] {
        let mut cx = TestAppContext::new();
        cx.host().never::<Query<Tally>>();
        cx.host().never::<StoreGet>();
        cx.restore::<Both>(&state).unwrap();
        cx.run_until_parked();
        a_node_says_tea(&cx, tea);
        cx.run_until_parked();
        assert!(cx.has_text("…"), "{:?}", cx.texts());
        cx.host().handle::<StoreGet>(|_| Ok(None));
        cx.host().answer_held::<StoreGet>();
        cx.run_until_parked();
        let shown = (tea + 8).to_string();
        assert!(cx.has_text(&shown), "tea is {tea}: {:?}", cx.texts());
        counts.set("tea", tea);
        counts.set("milk", 9);
        reached(&mut cx, &counts);
        let shown = (tea + 9).to_string();
        assert!(cx.has_text(&shown), "tea is {tea}: {:?}", cx.texts());
    }
}

#[test]
fn a_slow_read_opens_what_was_last_heard_to_none_begun_once_a_node_has_answered() {
    let mut cx = counted(&counts(&[("tea", 5), ("milk", 8)]));
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.open::<Both>();
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Tally>>();
    cx.host().never::<StoreGet>();
    let view = cx.restore::<Both>(&state).unwrap();
    cx.update(&view, |view, _, cx| view.read_tea(cx));
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["…", "tea 5"]);
    a_node_says_tea(&cx, 6);
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["…", "tea 6"]);
    cx.host().never::<Query<Tally>>();
    cx.update(&view, |view, _, cx| {
        view.tea = Reread::default();
        view.read_tea(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["…"]);
}

#[derive(Default, Serialize, Deserialize)]
struct First {
    #[serde(skip)]
    first: Reread<String>,
}

impl View for First {
    const NAME: &'static str = "First";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl First {
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.first,
            |_, reading| {
                let host = reading.host();
                async move {
                    let page = PageRequest::first(9);
                    let kinds = host.query(ask::Kinds { page }).await?;
                    let of = kinds.items.into_iter().next().unwrap_or_default();
                    let count = host.query(ask::Count { of: of.clone() }).await?;
                    Ok(format!("{of} {count}"))
                }
            },
            Self::read,
        );
    }
}

impl Render for First {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = self.first.ready().cloned();
        crate::div().child(shown.unwrap_or_else(|| "…".to_owned()))
    }
}

/// The kinds are listed on these pages, and five of each are counted, but the program says nothing of
/// how many `silent` ones there are.
fn lists<const N: usize>(cx: &TestAppContext, pages: [&'static [&'static str]; N], silent: &str) {
    let silent = silent.to_owned();
    cx.host()
        .handle_or_hold::<Query<Tally>>(move |asked| match asked {
            Asked::Kinds { page } => {
                let at = page.after.map_or(0, |after| usize::from(after[0]));
                let next = (at + 1 < N).then(|| vec![at as u8 + 1]);
                let items = pages[at].iter().map(ToString::to_string).collect();
                Some(Ok(Said::Kinds(PageResponse {
                    height: 9,
                    items,
                    next,
                })))
            }
            Asked::Count { of } => (of != silent).then_some(Ok(Said::Count(5))),
        });
}

fn waits_for_the_count_of(cx: &TestAppContext, kind: &str) {
    let last = cx.host().requests::<Query<Tally>>().pop();
    assert!(
        matches!(&last, Some(Asked::Count { of }) if of == kind),
        "{last:?}"
    );
}

#[test]
fn a_view_that_goes_while_it_reads_again_leaves_what_it_shows() {
    let mut cx = TestAppContext::new();
    lists(&cx, [&["tea"]], "");
    cx.open::<First>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["tea 5"]);
    lists(&cx, [&["milk", "tea"]], "milk");
    cx.host().landed();
    cx.run_until_parked();
    waits_for_the_count_of(&cx, "milk");
    assert_eq!(cx.texts(), ["tea 5"]);
    let (mut away, _) = unreached::<First>(&cx.snapshot().unwrap());
    assert_eq!(away.texts(), ["tea 5"]);
    reached(&mut away, &counts(&[("milk", 8), ("tea", 5)]));
    assert_eq!(away.texts(), ["milk 8"]);
}

#[test]
fn a_view_whose_read_was_refused_leaves_what_it_shows() {
    let mut cx = TestAppContext::new();
    lists(&cx, [&["tea"]], "");
    let view = cx.open::<First>();
    cx.run_until_parked();
    cx.host()
        .refuse::<Query<Tally>>("not_found", "no kinds are listed");
    cx.host().landed();
    cx.run_until_parked();
    view.read(|view| assert!(view.first.refused().is_some()));
    assert_eq!(cx.texts(), ["tea 5"]);
    let (away, _) = unreached::<First>(&cx.snapshot().unwrap());
    assert_eq!(away.texts(), ["tea 5"], "refused");
    lists(&cx, [&["milk", "tea"]], "milk");
    cx.host().landed();
    cx.run_until_parked();
    waits_for_the_count_of(&cx, "milk");
    assert_eq!(cx.texts(), ["tea 5"]);
    let (away, _) = unreached::<First>(&cx.snapshot().unwrap());
    assert_eq!(away.texts(), ["tea 5"], "read again after it was refused");
}

#[derive(Default, Serialize, Deserialize)]
struct Pages {
    #[serde(skip)]
    rows: Option<Paged<String, Pages>>,
}

impl View for Pages {
    const NAME: &'static str = "Pages";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let page = |reading: &Reading, after| {
            let host = reading.host();
            async move {
                let page = PageRequest::resume(after, 1);
                let kinds = host.query(ask::Kinds { page }).await?;
                let mut rows = Vec::new();
                for of in kinds.items {
                    let count = host.query(ask::Count { of: of.clone() }).await?;
                    rows.push(format!("{of} {count}"));
                }
                Ok((rows, kinds.next))
            }
        };
        self.rows = Some(Paged::new(page, |view: &mut Self| view.rows.as_mut(), cx));
    }
}

impl Pages {
    fn more(&mut self, cx: &mut Context<Self>) {
        self.rows.as_mut().expect("attach built it").more(cx);
    }
}

impl Render for Pages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.as_ref().map_or(&[][..], Paged::rows);
        crate::div().children(rows.iter().map(|row| crate::div().child(row.clone())))
    }
}

#[test]
fn a_page_read_on_to_is_left_as_it_is_shown_too() {
    let mut cx = TestAppContext::new();
    lists(&cx, [&["tea"], &["milk"]], "");
    let view = cx.open::<Pages>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["tea 5"]);
    cx.update(&view, |view, _, cx| view.more(cx));
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["tea 5", "milk 5"]);
    lists(&cx, [&["tea"], &["jam", "milk"]], "jam");
    cx.host().landed();
    cx.run_until_parked();
    waits_for_the_count_of(&cx, "jam");
    assert_eq!(cx.texts(), ["tea 5", "milk 5"]);
    let (mut away, view) = unreached::<Pages>(&cx.snapshot().unwrap());
    away.update(&view, |view, _, cx| view.more(cx));
    away.run_until_parked();
    assert_eq!(away.texts(), ["tea 5", "milk 5"]);
}

#[derive(Default, Serialize, Deserialize)]
struct Plenty {
    #[serde(skip)]
    count: Reread<u64>,
}

impl View for Plenty {
    const NAME: &'static str = "Plenty";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Plenty {
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.count,
            |_, reading| {
                let count = reading.host().query(ask::Count { of: "tea".into() });
                async move {
                    match count.await? {
                        few @ ..10 => Err(Error::new("too_few", format!("only {few}"))),
                        plenty => Ok(plenty),
                    }
                }
            },
            Self::read,
        );
    }
}

impl Render for Plenty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shown = match (self.count.ready(), self.count.failed()) {
            (Some(count), _) => count.to_string(),
            (None, Some(refusal)) => refusal.message.clone(),
            (None, None) => "…".to_owned(),
        };
        crate::div().child(shown)
    }
}

#[test]
fn a_read_that_fails_over_what_was_last_heard_waits_for_the_node() {
    let few = counts(&[("tea", 5)]);
    let mut cx = counted(&few);
    cx.open::<Tens>();
    cx.run_until_parked();
    let state = left_by(&cx, &Plenty::default());
    for (now, shown) in [(5, "only 5"), (50, "50")] {
        let (mut cx, _) = unreached::<Plenty>(&state);
        assert!(cx.has_text("…"), "no node said it: {:?}", cx.texts());
        reached(&mut cx, &counts(&[("tea", now)]));
        assert!(cx.has_text(shown), "{:?}", cx.texts());
    }
}

#[test]
fn code_that_knows_no_answers_opens_a_state_that_holds_some_and_the_other_way_round() {
    let mut cx = counted(&counts(&[("tea", 5)]));
    cx.open::<Counted>();
    cx.run_until_parked();
    let older_code: Counted = crate::wire::decode(&cx.snapshot().unwrap()).unwrap();
    assert_eq!(older_code.count.ready(), Some(&5));
    let older_state = crate::wire::try_encode(&Tens::default()).unwrap();
    let (cx, _) = unreached::<Tens>(&older_state);
    assert!(cx.has_text("none"), "{:?}", cx.texts());
}

#[test]
fn a_reader_hears_an_answer_that_moved_wherever_the_program_keeps_it_now() {
    for stands in [true, false] {
        let counts = counts(&[("tea", 5)]);
        let mut cx = counted(&counts);
        if !stands {
            cx.host().stands_none();
        }
        let blocks = cx.host().stream::<Changes<Tally>>();
        cx.open::<Counted>();
        cx.run_until_parked();
        assert!(cx.has_text("5"), "{:?}", cx.texts());
        counts.set("tea", 6);
        blocks.send(wrote(b"counts/tea"));
        cx.run_until_parked();
        assert!(cx.has_text("6"), "{:?}", cx.texts());
        counts.set("tea", 7);
        blocks.send(wrote(b"counts-by-shelf/3/tea"));
        cx.run_until_parked();
        assert!(cx.has_text("7"), "stands: {stands}, {:?}", cx.texts());
    }
}

#[test]
fn an_answer_a_block_left_as_it_was_asks_nothing_and_draws_nothing() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    cx.open::<Counted>();
    cx.run_until_parked();
    let renders = cx.renders();
    node.moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders);
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("6"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), renders + 1, "a moved answer draws once");
    assert_eq!(asked(&cx), (1, 0), "asked once, never read");
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    #[serde(skip)]
    both: Reread<(u64, u64)>,
    #[serde(skip)]
    reads: u32,
}

impl View for Shelf {
    const NAME: &'static str = "Shelf";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Shelf {
    fn read(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        cx.reread(
            self,
            |view| &mut view.both,
            |_, reading| {
                let host = reading.host();
                async move {
                    let tea = host.query(ask::Count { of: "tea".into() });
                    let milk = host.query(ask::Count { of: "milk".into() });
                    futures::try_join!(tea, milk)
                }
            },
            Self::read,
        );
    }
}

impl Render for Shelf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let both = self.both.ready();
        crate::div().child(both.map_or(String::new(), |(tea, milk)| format!("{tea} {milk}")))
    }
}

#[test]
fn answers_that_move_in_one_wake_are_read_once_together() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Shelf>();
    cx.run_until_parked();
    assert!(cx.has_text("5 7"), "{:?}", cx.texts());
    let reads = view.read(|view| view.reads);
    counts.set("tea", 6);
    counts.set("milk", 8);
    assert_eq!(node.moved().len(), 2);
    cx.run_until_parked();
    assert!(cx.has_text("6 8"), "{:?}", cx.texts());
    assert_eq!(view.read(|view| view.reads), reads + 1);
}

/// Both counts as each read of them landed, and whether a newer answer was on its way by then.
#[derive(Default, Serialize, Deserialize)]
struct Landings {
    #[serde(skip)]
    both: Reread<(u64, u64)>,
    #[serde(skip)]
    landed: Vec<((u64, u64), bool)>,
}

impl View for Landings {
    const NAME: &'static str = "Landings";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

impl Landings {
    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.both,
            |_, reading| {
                let host = reading.host();
                async move {
                    let tea = host.query(ask::Count { of: "tea".into() });
                    let milk = host.query(ask::Count { of: "milk".into() });
                    futures::try_join!(tea, milk)
                }
            },
            Self::read,
            |view, _| {
                let is_behind = view.both.is_behind();
                view.landed
                    .extend(view.both.ready().map(|both| (*both, is_behind)));
            },
        );
    }
}

impl Render for Landings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn a_landing_whose_answers_moved_while_it_was_read_says_that_a_newer_one_comes() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = TestAppContext::new();
    let answering = counts.clone();
    cx.host()
        .handle_or_hold::<Query<Tally>>(move |asked| match &asked {
            Asked::Count { of } if of == "milk" => None,
            _ => Some(answering.answer(asked)),
        });
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Landings>();
    cx.run_until_parked();
    view.read(|view| assert_eq!((view.landed.len(), view.both.is_behind()), (0, true)));
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    answers(&cx, &counts);
    cx.host().answer_held::<Query<Tally>>();
    cx.run_until_parked();
    view.read(|view| {
        assert_eq!(view.landed, [((5, 7), true), ((6, 7), false)]);
        assert!(!view.both.is_behind());
    });
}

#[test]
fn a_host_that_stands_no_question_is_asked_again_after_each_block() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    cx.host().stands_none();
    let blocks = cx.host().stream::<Changes<Tally>>();
    let view = cx.open::<Counted>();
    cx.run_until_parked();
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), (1, 1), "asked to stand, refused, read");
    let renders = cx.renders();
    blocks.send(None);
    cx.run_until_parked();
    assert_eq!(asked(&cx), (1, 2));
    assert_eq!(cx.renders(), renders, "the same answer drew nothing");
    cx.update(&view, |view, _, cx| view.ask_of("milk", cx));
    cx.run_until_parked();
    assert!(cx.has_text("7"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), (1, 3), "the host is not asked to stand again");
}

#[test]
fn a_refused_question_is_shown_and_asked_again_at_the_programs_next_block() {
    let counts = counts(&[("tea", 5)]);
    counts.refuse(Some("tea"));
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    cx.open::<Counted>();
    cx.run_until_parked();
    assert!(cx.has_text("no tea counted"), "{:?}", cx.texts());
    counts.refuse(None);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), (3, 0), "as it was refused, and at the block");
    assert_eq!(node.standing(), 1);
}

#[test]
fn a_write_between_a_refusal_and_the_blocks_that_follow_it_is_heard() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = TestAppContext::new();
    let (answering, asks) = (counts.clone(), Cell::new(0));
    cx.host().handle::<Query<Tally>>(move |asked| {
        let first = asks.replace(asks.get() + 1) == 0;
        match first {
            true => Err(Error::new("not_found", "no tea counted")),
            false => answering.answer(asked),
        }
    });
    let node = cx.host().stand::<Tally>();
    cx.open::<Counted>();
    cx.run_until_parked();
    assert!(cx.has_text("5"), "no block came since: {:?}", cx.texts());
    assert_eq!(node.standing(), 1);
}

#[test]
fn a_reader_the_node_lets_hear_nothing_of_the_program_stops_asking() {
    for stands in [true, false] {
        let mut cx = TestAppContext::new();
        if !stands {
            cx.host().stands_none();
        }
        let refusal = ("forbidden", "this account may not read tally");
        cx.host().refuse::<Query<Tally>>(refusal.0, refusal.1);
        cx.host().refuse::<Changes<Tally>>(refusal.0, refusal.1);
        cx.open::<Counted>();
        cx.run_until_parked();
        assert!(cx.has_text(refusal.1), "{:?}", cx.texts());
        let expected = match stands {
            true => (2, 0),
            false => (1, 1),
        };
        assert_eq!(asked(&cx), expected, "stands: {stands}");
    }
}

#[test]
fn a_standing_answer_that_turns_into_a_refusal_lands_and_the_next_answer_over_it() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Counted>();
    cx.run_until_parked();
    counts.refuse(Some("tea"));
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("5"), "the count shown stays: {:?}", cx.texts());
    view.read(|view| assert!(view.count.refused().is_some()));
    counts.refuse(None);
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("6"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), (1, 0));
}

#[test]
fn an_answer_the_node_could_not_run_is_read_once_and_the_question_stands() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    cx.open::<Counted>();
    cx.run_until_parked();
    counts.set("tea", 6);
    node.could_not_answer();
    cx.run_until_parked();
    assert!(cx.has_text("6"), "{:?}", cx.texts());
    assert_eq!(asked(&cx), (1, 1), "read once");
    assert_eq!(node.standing(), 1);
}

#[test]
fn a_question_no_longer_asked_is_let_go_and_so_is_every_one_of_a_dropped_slot() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Counted>();
    cx.run_until_parked();
    cx.update(&view, |view, _, cx| view.read(cx));
    cx.run_until_parked();
    assert_eq!(asked(&cx), (1, 0), "the same question stands as it is");
    cx.update(&view, |view, _, cx| view.ask_of("milk", cx));
    cx.run_until_parked();
    assert!(cx.has_text("7"), "{:?}", cx.texts());
    assert_eq!(node.standing(), 1, "the old question was let go");
    cx.update(&view, |view, _, cx| {
        view.count = Reread::default();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(node.standing(), 0);
}

#[test]
fn an_answer_pushed_while_an_older_read_is_out_stands_over_it() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    cx.open::<Counted>();
    cx.run_until_parked();
    cx.host().never::<Query<Tally>>();
    node.could_not_answer();
    cx.run_until_parked();
    assert_eq!(asked(&cx), (1, 1), "a read is out");
    answers(&cx, &counts);
    counts.set("tea", 7);
    node.moved();
    cx.run_until_parked();
    counts.set("tea", 6);
    cx.host().answer_held::<Query<Tally>>();
    cx.run_until_parked();
    assert!(cx.has_text("7"), "{:?}", cx.texts());
}

#[test]
fn an_answer_that_moves_nothing_shown_is_kept_and_draws_nothing() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Tens>();
    cx.run_until_parked();
    assert!(cx.has_text("0 tens"), "{:?}", cx.texts());
    let renders = cx.renders();
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.count.ready(), Some(&6), "pushed and kept"));
    counts.set("tea", 7);
    node.could_not_answer();
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.count.ready(), Some(&7), "read and kept"));
    assert_eq!(cx.renders(), renders, "neither moved the tens");
    counts.set("tea", 12);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("1 tens"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), renders + 1, "moved tens draw once");
    counts.refuse(Some("tea"));
    node.moved();
    cx.run_until_parked();
    view.read(|view| assert!(view.count.refused().is_some(), "the refusal is held"));
    assert!(cx.has_text("1 tens"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), renders + 1, "and moves nothing shown");
}

#[test]
fn a_watch_hands_over_each_answer_that_moved_until_it_is_dropped() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Counted>();
    cx.update(&view, |view, _, cx| view.watch(cx));
    cx.run_until_parked();
    node.moved();
    cx.run_until_parked();
    counts.refuse(Some("tea"));
    node.moved();
    cx.run_until_parked();
    counts.refuse(None);
    node.moved();
    cx.run_until_parked();
    let heard = [Ok(5), Err("no tea counted".to_owned()), Ok(5)];
    view.read(|view| assert_eq!(view.heard, heard));
    cx.update(&view, |view, _, _| view.watching = None);
    cx.run_until_parked();
    assert_eq!(node.standing(), 1, "the slot's question alone");
}

impl Counted {
    fn stand(&mut self, cx: &mut Context<Self>) {
        let ask = ask::Count {
            of: self.of.clone(),
        };
        cx.stand(
            self,
            |view| &mut view.count,
            ask,
            |count| count,
            |view, cx| {
                view.heard
                    .push(Ok(view.count.ready().copied().unwrap_or_default()));
                view.stand(cx);
            },
        );
    }
}

#[test]
fn a_slot_on_one_question_is_read_once_until_the_question_or_its_answer_moves() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Counted>();
    cx.run_until_parked();
    cx.update(&view, |view, _, cx| {
        view.stand(cx);
        view.stand(cx);
    });
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.heard, [Ok(5)], "settled twice, landed once"));
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.heard, [Ok(5), Ok(6)]));
    cx.host().never::<Query<Tally>>();
    cx.update(&view, |view, _, cx| {
        view.of = "milk".to_owned();
        view.stand(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.has_text("6"),
        "shown until the other answer lands: {:?}",
        cx.texts()
    );
    let answering = counts.clone();
    cx.host()
        .handle::<Query<Tally>>(move |asked| answering.answer(asked));
    cx.update(&view, |view, _, cx| {
        view.of = "tea".to_owned();
        view.stand(cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|view| {
        assert_eq!(
            view.heard,
            [Ok(5), Ok(6), Ok(6)],
            "what was asked last lands"
        )
    });
    assert_eq!(node.standing(), 1);
}

#[test]
fn a_standing_question_asked_anew_is_read_again_and_lands_though_its_answer_did_not_move() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Counted>();
    cx.run_until_parked();
    cx.update(&view, |view, _, cx| view.stand(cx));
    cx.run_until_parked();
    let (watches, reads) = asked(&cx);
    cx.update(&view, |view, _, cx| {
        view.count.ask_anew();
        view.stand(cx);
        view.stand(cx);
    });
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.heard, [Ok(5), Ok(5)], "once for each time it is asked"));
    assert_eq!(asked(&cx), (watches, reads + 1), "read, and not kept again");
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.heard, [Ok(5), Ok(5), Ok(6)], "and it still stands"));
    assert_eq!(node.standing(), 1);
}

#[derive(Default, Serialize, Deserialize)]
struct Turned {
    of: String,
    count: Reread<u64>,
    #[serde(skip)]
    left: BTreeMap<String, Reread<u64>>,
}

impl View for Turned {
    const NAME: &'static str = "Turned";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
}

impl Turned {
    fn turn(&mut self, of: &str, cx: &mut Context<Self>) {
        let left = std::mem::replace(&mut self.of, of.to_owned());
        let back = self.left.remove(of).unwrap_or_default();
        let count = std::mem::replace(&mut self.count, back);
        self.left.insert(left, count);
        let of = of.to_owned();
        cx.stand(
            self,
            |view| &mut view.count,
            ask::Count { of },
            |count| count,
            |_, _| {},
        );
        cx.notify();
    }
}

impl Render for Turned {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.count.ready().map(u64::to_string);
        crate::div().child(count.unwrap_or_default())
    }
}

fn turns(cx: &mut TestAppContext, view: &Entity<Turned>, of: &str) {
    cx.update(view, |view, _, cx| view.turn(of, cx));
    cx.run_until_parked();
}

#[test]
fn a_slot_put_away_whole_is_told_nothing_in_the_place_of_the_next_and_is_current_once_back() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Turned>();
    turns(&mut cx, &view, "tea");
    assert!(cx.has_text("5"), "{:?}", cx.texts());
    turns(&mut cx, &view, "milk");
    counts.set("tea", 6);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("7"), "{:?}", cx.texts());
    turns(&mut cx, &view, "tea");
    assert!(cx.has_text("6"), "{:?}", cx.texts());
}

#[test]
fn a_standing_slot_put_away_as_it_reads_is_read_again_once_back() {
    let counts = counts(&[("tea", 5), ("milk", 7)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Turned>();
    let lands = |cx: &mut TestAppContext| {
        answers(cx, &counts);
        cx.host().answer_held::<Query<Tally>>();
        cx.run_until_parked();
    };
    cx.host().never::<Query<Tally>>();
    turns(&mut cx, &view, "tea");
    turns(&mut cx, &view, "milk");
    lands(&mut cx);
    assert!(cx.has_text("7"), "{:?}", cx.texts());
    turns(&mut cx, &view, "tea");
    assert!(cx.has_text("5"), "its first read: {:?}", cx.texts());
    cx.host().never::<Query<Tally>>();
    counts.set("tea", 6);
    node.could_not_answer();
    cx.run_until_parked();
    turns(&mut cx, &view, "milk");
    lands(&mut cx);
    assert!(cx.has_text("7"), "{:?}", cx.texts());
    turns(&mut cx, &view, "tea");
    assert!(cx.has_text("6"), "a read after a move: {:?}", cx.texts());
}

#[derive(Default, Serialize, Deserialize)]
struct Listed {
    kinds: Reread<PageResponse<String>>,
}

impl View for Listed {
    const NAME: &'static str = "Listed";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let page = PageRequest::first(9);
        cx.stand(
            self,
            |view| &mut view.kinds,
            ask::Kinds { page },
            |page| page,
            |_, _| {},
        );
    }
}

impl Render for Listed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let kinds = self.kinds.ready().map(|page| page.items.join(", "));
        crate::div().child(kinds.unwrap_or_default())
    }
}

#[test]
fn a_listing_read_at_another_block_draws_again_only_when_its_rows_moved() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    cx.open::<Listed>();
    cx.run_until_parked();
    assert!(cx.has_text("tea"), "{:?}", cx.texts());
    let renders = cx.renders();
    counts.height.set(9);
    node.moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders, "the same rows, read a block later");
    counts.height.set(10);
    counts.set("milk", 1);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("milk, tea"), "{:?}", cx.texts());
    assert_eq!(cx.renders(), renders + 1);
}

#[derive(Default, Serialize, Deserialize)]
struct Named {
    #[serde(skip)]
    all: Reread<Vec<String>>,
    #[serde(skip)]
    reads: u32,
    #[serde(skip)]
    told: Vec<Vec<String>>,
    #[serde(skip)]
    follows: Option<(Standing, crate::Task<()>)>,
}

impl View for Named {
    const NAME: &'static str = "Named";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
        let page = PageRequest::first(9);
        let watched = cx.watch(ask::Kinds { page }, |view, kinds, _| {
            view.told.push(kinds.expect("the kinds").items);
        });
        let kept = cx.keep(
            |view, reading| {
                view.reads += 1;
                let kinds = reading.host().query(ask::Kinds {
                    page: PageRequest::first(8),
                });
                async move { Ok(kinds.await?.items) }
            },
            |view, kinds: Result<Vec<String>, Error>, _| {
                view.told.push(kinds.expect("the kinds"));
            },
        );
        self.follows = Some((watched, kept));
    }
}

impl Named {
    fn read(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        cx.reread(
            self,
            |view| &mut view.all,
            |_, reading| {
                let host = reading.host();
                async move { host.query_all(|page| ask::Kinds { page }).await }
            },
            Self::read,
        );
    }
}

impl Render for Named {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let all = self.all.ready().map(|kinds| kinds.join(", "));
        crate::div().child(all.unwrap_or_default())
    }
}

#[test]
fn an_answer_that_says_only_another_block_is_read_again_by_nothing() {
    let counts = counts(&[("tea", 5)]);
    let mut cx = counted(&counts);
    let node = cx.host().stand::<Tally>();
    let view = cx.open::<Named>();
    cx.run_until_parked();
    let tea = vec!["tea".to_owned()];
    view.read(|view| assert_eq!(view.told, [tea.clone(), tea.clone()]));
    let (reads, renders, before) = (view.read(|view| view.reads), cx.renders(), asked(&cx));
    for height in 9..12 {
        counts.height.set(height);
        let told = node.moved();
        assert_eq!(told.len(), 3, "each question is told of the block");
        cx.run_until_parked();
    }
    view.read(|view| assert_eq!((view.reads, view.told.len()), (reads, 2)));
    assert_eq!((cx.renders(), asked(&cx)), (renders, before));
    counts.set("milk", 1);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("milk, tea"), "{:?}", cx.texts());
    view.read(|view| assert_eq!((view.reads, view.told.len()), (reads + 2, 4)));
}

/// A read an answer started is waited for as the first ones are, one let go of is not, and neither
/// is a stream that says what happens.
#[test]
fn all_is_answered_once_nothing_the_view_asked_is_out() {
    for is_let_go in [false, true] {
        let counts = counts(&[("tea", 3), ("rice", 5)]);
        let mut cx = counted(&counts);
        cx.host().never::<Query<Tally>>();
        let view = cx.open::<Counted>();
        let told = Rc::new(Cell::new(0));
        let tells = told.clone();
        cx.update(&view, |_, _, cx| {
            cx.follow::<Changes<Tally>>((), |_, _, _| {}).detach();
            let first = cx.host().query(ask::Count { of: "tea".into() });
            cx.land(first, |view, _, cx| view.ask_of("rice", cx))
                .detach();
            cx.once_all_answered(move |_, _| tells.set(tells.get() + 1))
                .detach();
        });
        cx.run_until_parked();
        assert_eq!(told.get(), 0, "both questions are out");

        let answering = counts.clone();
        cx.host()
            .handle_or_hold::<Query<Tally>>(move |asked| match asked {
                Asked::Count { of } if of == "rice" => None,
                asked => Some(answering.answer(asked)),
            });
        cx.host().answer_held::<Query<Tally>>();
        cx.run_until_parked();
        view.read(|view| assert_eq!(view.of, "rice"));
        assert_eq!(told.get(), 0, "what an answer made it ask is out");

        match is_let_go {
            true => cx.update(&view, |view, _, cx| {
                view.count = Reread::default();
                cx.notify();
            }),
            false => {
                answers(&cx, &counts);
                cx.host().answer_held::<Query<Tally>>();
            }
        }
        cx.run_until_parked();
        assert_eq!(told.get(), 1, "nothing is out, let go of: {is_let_go}");
        view.read(|view| assert_eq!(view.count.ready(), (!is_let_go).then_some(&5)));
    }
}

/// A press goes on until what the view shows is what the node says since, and no longer: neither for an
/// ask that reads nothing, nor where the read is refused or was let go of.
#[test]
fn a_press_is_let_go_of_once_what_it_did_is_shown() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Read {
        Answered,
        Refused,
        LetGo,
    }
    for read in [Read::Answered, Read::Refused, Read::LetGo] {
        let counts = counts(&[("tea", 3)]);
        let mut cx = counted(&counts);
        cx.host().never::<HostRandom>();
        let view = cx.open::<Counted>();
        cx.run_until_parked();
        assert!(cx.has_text("3"), "{:?}", cx.texts());

        counts.set("tea", 4);
        cx.host().never::<Query<Tally>>();
        let let_go = Rc::new(RefCell::new(None));
        let lets_go = let_go.clone();
        cx.update(&view, |_, _, cx| {
            let beside = cx.host().ask::<HostRandom>(8);
            cx.land(beside, |_, _, _| {}).detach();
            cx.once_read_anew(move |view, _| {
                *lets_go.borrow_mut() = Some(view.count.ready().copied());
            })
            .detach();
        });
        cx.run_until_parked();
        assert_eq!(*let_go.borrow(), None, "the node is asked still: {read:?}");
        assert!(cx.has_text("3"), "{:?}", cx.texts());

        match read {
            Read::Answered => answers(&cx, &counts),
            Read::Refused => {
                counts.refuse(Some("tea"));
                answers(&cx, &counts);
            }
            Read::LetGo => cx.update(&view, |view, _, cx| {
                view.count = Reread::default();
                cx.notify();
            }),
        }
        if read != Read::LetGo {
            cx.host().answer_held::<Query<Tally>>();
        }
        cx.run_until_parked();
        let shown = match read {
            Read::Answered => Some(4),
            Read::Refused => Some(3),
            Read::LetGo => None,
        };
        assert_eq!(*let_go.borrow(), Some(shown), "{read:?}");
    }
}

#[test]
fn a_press_goes_on_for_what_an_answer_makes_the_view_read() {
    let counts = counts(&[("tea", 3), ("rice", 5)]);
    let mut cx = counted(&counts);
    let view = cx.open::<Counted>();
    let let_go = Rc::new(RefCell::new(None));
    let lets_go = let_go.clone();
    cx.update(&view, |view, _, cx| {
        let tea = ask::Count { of: "tea".into() };
        view.watching = Some(cx.watch(tea, |view, count, cx| {
            if let Ok(4) = count {
                view.ask_of("rice", cx);
            }
        }));
    });
    cx.run_until_parked();

    counts.set("tea", 4);
    let answering = counts.clone();
    cx.host()
        .handle_or_hold::<Query<Tally>>(move |asked| match asked {
            Asked::Count { of } if of == "rice" => None,
            asked => Some(answering.answer(asked)),
        });
    cx.update(&view, |_, _, cx| {
        cx.once_read_anew(move |view, _| {
            *lets_go.borrow_mut() = view.count.ready().copied();
        })
        .detach();
    });
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.of, "rice"));
    assert_eq!(
        *let_go.borrow(),
        None,
        "what the answer made it read is out"
    );

    answers(&cx, &counts);
    cx.host().answer_held::<Query<Tally>>();
    cx.run_until_parked();
    assert_eq!(*let_go.borrow(), Some(5));
}
