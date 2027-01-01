//! A screen that asks, against a host whose program answers by its own schema: what each reader
//! sees and is told, while what is asked stands, and that nothing an answer says leaves by it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use confirming_trait::Words;
use json_render_spec::{CATALOG, Prop, PropKind};
use view::Toggled;
use view::methods::{
    BlobSection, Call, ChainHeads, Description, Field, Head, HostSession, LinkPlace, LinkVisit,
    NamedQuery, ProgramDescribe, Query as Ask, Sectioned, Session, Value as Said,
};

use super::*;
use crate::Setting;

const ADA: u64 = 7;
const BO: u64 = 8;
const WRITTEN: u64 = 1_790_000_000_000;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
enum Op {
    Ping,
}

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Query {
    Open,
    Mine { account: u64 },
    Link,
    Due { by: String },
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Task {
    title: String,
    owner: u64,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Reply {
    Open { count: u64, items: Vec<Task> },
    Mine(Vec<Task>),
    Link(String),
}

fn open(count: u64) -> Reply {
    let task = |title: &str| Task {
        title: title.to_owned(),
        owner: ADA,
    };
    let items = vec![task("Cut the release"), task("Answer the review")];
    Reply::Open { count, items }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Board {
    #[serde(skip)]
    surfaces: Surfaces,
    source: String,
    away: bool,
}

impl View for Board {
    const NAME: &'static str = "Board";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Host,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.surfaces = Surfaces::new(cx);
    }
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let (surfaces, source, away) = (self.surfaces.clone(), self.source.clone(), self.away);
        let drawn = (!away).then(|| {
            let setting = Setting {
                written: Some(WRITTEN),
                ..Setting::default()
            };
            surfaces.draw_as(setting, "doc", &source, &design::POINTER, &theme, cx)
        });
        div().children(drawn)
    }
}

type Answers = Rc<RefCell<Box<dyn FnMut(Query) -> Result<Reply, Error>>>>;

struct Shown {
    cx: TestAppContext,
    board: Entity<Board>,
    answers: Answers,
}

fn told(account: Option<u64>, connected: bool) -> Session {
    Session {
        connected,
        chain_id: "testnet#0a1b2c3d".to_owned(),
        account,
        ..Session::default()
    }
}

fn a_node_answers(cx: &TestAppContext, answers: &Answers) {
    cx.host().handle::<Ask<programs_role::Contract>>(|asked| {
        let programs_role::Query::Program(program) = asked else {
            panic!("only what a program runs as is read here: {asked:?}")
        };
        let runs = program == "board";
        let entry = runs.then(|| programs_role::Entry {
            program,
            code: abi::BlobId::Sha256([2; 32]),
            params: Vec::new(),
        });
        Ok(programs_role::Reply::Program { height: 1, entry })
    });
    let answering = answers.clone();
    cx.host().handle::<NamedQuery>(move |call: Call| {
        let query = Query::try_from_slice(&call.body).expect("a query of the board");
        let reply = (answering.borrow_mut())(query)?;
        Ok(borsh::to_vec(&reply).expect("a reply's bytes"))
    });
}

fn the_device_holds_the_schema(cx: &TestAppContext) {
    cx.host().handle::<BlobSection>(|_| {
        let schema = abi::section::schema::interface::<Op, Query, Reply>("board", &[], &[]);
        let section = borsh::to_vec(&schema).expect("a schema's bytes");
        Ok(Some(Sectioned {
            section: Some(section),
        }))
    });
}

impl Shown {
    fn new(screen: &Value, answers: impl FnMut(Query) -> Result<Reply, Error> + 'static) -> Self {
        let mut cx = TestAppContext::new();
        let answers: Answers = Rc::new(RefCell::new(Box::new(answers)));
        a_node_answers(&cx, &answers);
        the_device_holds_the_schema(&cx);
        let board = cx.open::<Board>();
        cx.host()
            .stream::<HostSession>()
            .hold(told(Some(ADA), true));
        let mut shown = Self { cx, board, answers };
        shown.write(screen);
        shown
    }

    fn write(&mut self, screen: &Value) {
        let source = screen.to_string();
        self.cx.update(&self.board, |board, _, cx| {
            board.source = source;
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn started_again_with_no_node(self) -> Self {
        let state = self.cx.snapshot().expect("a board's state");
        let mut cx = TestAppContext::new();
        the_device_holds_the_schema(&cx);
        cx.host().never::<Ask<programs_role::Contract>>();
        cx.host().never::<NamedQuery>();
        let board = cx.restore::<Board>(&state).expect("the board it was");
        cx.host()
            .stream::<HostSession>()
            .hold(told(Some(ADA), true));
        cx.run_until_parked();
        let answers = self.answers;
        Self { cx, board, answers }
    }

    fn a_node_answers_what_waits(&mut self) {
        a_node_answers(&self.cx, &self.answers);
        self.cx.host().answer_held::<Ask<programs_role::Contract>>();
        self.cx.host().answer_held::<NamedQuery>();
        self.cx.run_until_parked();
    }

    fn goes_away(&mut self, away: bool) {
        self.cx.update(&self.board, |board, _, cx| {
            board.away = away;
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn is_told(&mut self, session: Session) {
        self.cx.host().stream::<HostSession>().hold(session);
        self.cx.run_until_parked();
    }

    fn answers(&mut self, answers: impl FnMut(Query) -> Result<Reply, Error> + 'static) {
        *self.answers.borrow_mut() = Box::new(answers);
        self.cx.host().landed();
        self.cx.run_until_parked();
    }

    fn asked(&self) -> Vec<Query> {
        let asked = self.cx.host().requests::<NamedQuery>();
        let asked = asked.iter().filter(|call| call.target == "board");
        let asked = asked.map(|call| Query::try_from_slice(&call.body));
        asked
            .map(|query| query.expect("a query of the board"))
            .collect()
    }

    #[track_caller]
    fn says(&self, text: &str) {
        assert!(self.cx.has_text(text), "{text}: {:?}", self.cx.texts());
    }

    #[track_caller]
    fn says_nothing_of(&self, text: &str) {
        let texts = self.cx.texts();
        assert!(
            !texts.iter().any(|said| said.contains(text)),
            "{text}: {texts:?}"
        );
    }
}

fn counted(written: Option<u64>) -> Value {
    json!({
        "root": "count",
        "elements": {
            "count": {
                "type": "Metric",
                "props": {"label": "Open tasks", "value": {"$state": "/count"}},
            },
        },
        "state": {"count": written},
        "queries": {"/count": {"program": "board", "query": "open", "at": "/open/count"}},
    })
}

fn refusal(code: &str, why: &str) -> Error {
    Error::new(code, why)
}

#[test]
fn a_reader_sees_what_the_program_answers_now_and_as_it_moves() {
    let mut shown = Shown::new(&counted(Some(5)), |_| Ok(open(37)));
    shown.says("37");
    shown.says("Live");
    shown.answers(|_| Ok(open(38)));
    shown.says("38");
    shown.says("Live");
    shown.says_nothing_of("37");
}

#[test]
fn what_each_makes_of_a_list_is_drawn_as_the_rows_of_a_table() {
    let screen = json!({
        "root": "tasks",
        "elements": {"tasks": {
            "type": "Table",
            "props": {"columns": ["Task", "Whose"], "rows": {"$state": "/rows"}},
        }},
        "queries": {"/rows": {
            "program": "board",
            "query": "open",
            "at": "/open/items",
            "each": [{"$template": "${title}!"}, {"$item": "owner"}],
        }},
    });
    let shown = Shown::new(&screen, |_| Ok(open(2)));
    shown.says("Cut the release!");
    shown.says("Answer the review!");
    shown.says("Live");
}

#[test]
fn what_is_written_stands_until_the_answer_and_a_place_with_nothing_written_waits() {
    let mut shown = Shown::new(&counted(Some(5)), |_| Ok(open(37)));
    shown.cx.host().never::<NamedQuery>();
    let other =
        json!({"query": {"mine": {"account": 1}}, "program": "board", "at": "/mine/0/owner"});
    let mut written = counted(Some(5));
    written["queries"]["/count"] = other.clone();
    shown.write(&written);
    shown.says("5");
    shown.says("As written · 21 Sep 2026, 14:13:20");
    let mut unwritten = counted(None);
    unwritten["queries"]["/count"] = other;
    shown.write(&unwritten);
    shown.says("…");
    shown.says("Not read yet");
}

#[test]
fn a_reader_who_may_not_read_it_is_told_so_and_never_shown_what_its_author_wrote() {
    let refused = |_| Err(refusal(::error::code::UNAUTHORIZED, "not yours"));
    let shown = Shown::new(&counted(Some(5)), refused);
    shown.says("Not visible to you");
    shown.says_nothing_of("5");
}

#[test]
fn a_question_its_program_does_not_answer_leaves_what_is_written_and_says_why() {
    let refused = |_| Err(refusal(::error::code::NOT_FOUND, "no such board"));
    let mut shown = Shown::new(&counted(Some(5)), refused);
    shown.says("5");
    let texts = shown.cx.texts();
    let said = texts.iter().find(|said| said.starts_with("As written · "));
    assert!(
        said.is_some_and(|said| said.contains("no such board")),
        "{texts:?}"
    );
    shown.write(&counted(None));
    shown.says("–");
    let mut misspelt = counted(None);
    misspelt["queries"]["/count"]["at"] = json!("/open/cuont");
    shown.write(&misspelt);
    let texts = shown.cx.texts();
    let said = texts.iter().find(|said| said.starts_with("Not read · "));
    assert!(
        said.is_some_and(|said| said.contains("no field cuont")),
        "{texts:?}"
    );
}

#[test]
fn a_node_out_of_reach_leaves_the_last_answer_and_says_it_is_the_last() {
    let mut shown = Shown::new(&counted(None), |_| Ok(open(37)));
    shown.says("Live");
    shown.is_told(told(Some(ADA), false));
    shown.says("37");
    shown.says("As last read");
    shown.cx.host().never::<NamedQuery>();
    shown.is_told(told(Some(ADA), true));
    shown.says("As last read");
    shown.a_node_answers_what_waits();
    shown.says("37");
    shown.says("Live");
}

#[test]
fn an_answer_the_device_remembers_is_the_last_read_until_a_node_gives_it() {
    let shown = Shown::new(&counted(None), |_| Ok(open(37)));
    shown.says("Live");
    let mut shown = shown.started_again_with_no_node();
    shown.says("37");
    shown.says("As last read");
    shown.a_node_answers_what_waits();
    shown.says("37");
    shown.says("Live");
}

#[test]
fn a_screen_drawn_nowhere_asks_nothing_and_asks_again_once_drawn() {
    let mut shown = Shown::new(&counted(None), |_| Ok(open(37)));
    let asked = shown.asked().len();
    shown.goes_away(true);
    shown.answers(|_| Ok(open(38)));
    assert_eq!(shown.asked().len(), asked, "nothing drawn, nothing asked");
    shown.goes_away(false);
    shown.says("38");
    shown.says("Live");
}

#[test]
fn me_is_whoever_reads_and_another_reader_starts_over() {
    let screen = json!({
        "root": "first",
        "elements": {"first": {"type": "Text", "props": {"text": {"$state": "/mine"}}}},
        "queries": {"/mine": {
            "program": "board",
            "query": {"mine": {"account": "$me"}},
            "at": "/mine/0/title",
        }},
    });
    let theirs = |query| match query {
        Query::Mine { account } => Ok(Reply::Mine(vec![Task {
            title: format!("Yours, {account}"),
            owner: account,
        }])),
        _ => Err(refusal(::error::code::NOT_FOUND, "asked something else")),
    };
    let mut shown = Shown::new(&screen, theirs);
    shown.says("Yours, 7");
    shown.is_told(told(Some(BO), true));
    shown.says("Yours, 8");
    shown.says_nothing_of("Yours, 7");
    assert_eq!(shown.asked().last(), Some(&Query::Mine { account: BO }));
}

#[test]
fn today_is_the_date_where_the_reader_is_and_the_next_day_asks_again() {
    let screen = json!({
        "root": "count",
        "elements": {"count": {"type": "Text", "props": {"text": {"$state": "/due"}}}},
        "queries": {"/due": {
            "program": "board",
            "query": {"due": {"by": "$today"}},
            "at": "/link",
        }},
    });
    let due = |query| match query {
        Query::Due { by } => Ok(Reply::Link(format!("Due by {by}"))),
        _ => Err(refusal(::error::code::NOT_FOUND, "asked something else")),
    };
    let mut shown = Shown::new(&screen, due);
    assert!(shown.asked().is_empty(), "nobody said which day it is");
    let new_zealand = 13 * 60;
    shown.cx.simulate_offset(new_zealand);
    let mut it_is = |time: u64| {
        let head = Head {
            time,
            ..Head::default()
        };
        shown.cx.host().stream::<ChainHeads>().send(head);
        shown.cx.run_until_parked();
        shown.cx.texts()
    };
    let half_past_eleven = 1_798_673_400_000;
    let there = it_is(half_past_eleven);
    assert!(there.contains(&"Due by 2026-12-31".to_owned()), "{there:?}");
    it_is(half_past_eleven + 1_000);
    let next = it_is(half_past_eleven + 86_400_000);
    assert!(next.contains(&"Due by 2027-01-01".to_owned()), "{next:?}");
    let asked = shown.asked();
    assert_eq!(asked.len(), 2, "once a day: {asked:?}");
}

#[test]
fn a_screen_that_names_no_day_follows_no_clock() {
    let shown = Shown::new(&counted(Some(5)), |_| Ok(open(37)));
    let followed = shown.cx.host().stream::<ChainHeads>().subscriptions();
    assert_eq!(followed, 0);
}

#[test]
fn questions_that_stand_differently_are_told_apart() {
    let screen = json!({
        "root": "both",
        "elements": {
            "both": {"type": "Stack", "props": {}, "children": ["count", "mine"]},
            "count": {"type": "Metric", "props": {"label": "Open", "value": {"$state": "/count"}}},
            "mine": {"type": "Metric", "props": {"label": "First", "value": {"$state": "/mine"}}},
        },
        "queries": {
            "/count": {"program": "board", "query": "open", "at": "/open/count"},
            "/mine": {
                "program": "board",
                "query": {"mine": {"account": 1}},
                "at": "/mine/0/title",
            },
        },
    });
    let shown = Shown::new(&screen, |query| match query {
        Query::Open => Ok(open(37)),
        _ => Err(refusal(::error::code::UNAUTHORIZED, "not yours")),
    });
    shown.says("37");
    shown.says("Not visible to you");
    shown.says("Live in part · First: Not visible to you");
}

#[test]
fn a_press_changes_the_screen_and_an_answer_after_it_still_lands() {
    let mut screen = counted(None);
    screen["root"] = json!("both");
    let both = json!({"type": "Stack", "props": {}, "children": ["count", "wave", "said"]});
    screen["elements"]["both"] = both;
    screen["elements"]["wave"] = json!({
        "type": "Button",
        "props": {"label": "Wave"},
        "on": {"press": {
            "action": "setState",
            "params": {"statePath": "/said", "value": "hi"},
        }},
    });
    screen["elements"]["said"] = json!({"type": "Text", "props": {"text": {"$state": "/said"}}});
    let mut shown = Shown::new(&screen, |_| Ok(open(37)));
    shown.cx.simulate_click("doc-wave");
    shown.cx.run_until_parked();
    shown.answers(|_| Ok(open(38)));
    shown.says("hi");
    shown.says("38");
}

fn holding(kind: &str, prop: &str, read: Value) -> Value {
    json!({
        "root": "root",
        "elements": {
            "root": {"type": "Stack", "props": {}, "children": ["asks", "beside"]},
            "asks": {"type": kind, "props": {prop: read}, "children": ["out", "go"]},
            "out": {"type": "Link", "props": {"label": "Out", "href": "https://example.com/in"}},
            "go": {
                "type": "Button",
                "props": {"label": "Go"},
                "on": {"press": {
                    "action": "op",
                    "params": {"program": "board", "op": "ping"},
                }},
            },
            "beside": {
                "type": "Link",
                "props": {"label": "Beside", "href": "https://example.com/beside"},
            },
        },
        "queries": {"/asked": {"program": "board", "query": "link", "at": "/link"}},
    })
}

fn takes_a_press(cx: &TestAppContext, key: &str) -> bool {
    let stands = cx.find(key).and_then(|node| node.interactivity());
    stands.is_some_and(|it| it.on_click.is_some())
}

#[test]
fn a_link_beside_what_reads_an_answer_opens_as_ever() {
    let screen = holding("Card", "title", json!({"$state": "/asked"}));
    let mut shown = Shown::new(&screen, |_| Ok(Reply::Link("Asked".into())));
    shown.says("Asked");
    assert!(!takes_a_press(&shown.cx, "doc-out"));
    shown.cx.simulate_click("doc-beside");
    shown.cx.run_until_parked();
    let opened = shown.cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, ["https://example.com/beside"]);
}

#[test]
fn no_component_that_reads_an_answer_opens_a_link_or_offers_an_op() {
    for component in CATALOG {
        for prop in component.props {
            let read = match prop.kind {
                PropKind::Path => json!("/asked"),
                _ => json!({"$state": "/asked"}),
            };
            let screen = holding(component.name, prop.name, read);
            let answered = match component.name {
                "Icon" => "check",
                _ => "https://example.com",
            };
            let mut shown = Shown::new(&screen, move |_| Ok(Reply::Link(answered.into())));
            let place = format!("{}.{}", component.name, prop.name);
            for kept_in in ["doc-out", "doc-go"] {
                if takes_a_press(&shown.cx, kept_in) {
                    shown.cx.simulate_click(kept_in);
                    shown.cx.run_until_parked();
                }
            }
            let opened = shown.cx.host().requests::<LinkVisit>();
            assert!(opened.is_empty(), "{place}: {opened:?}");
            assert!(shown.cx.find("doc-approval").is_none(), "{place}");
        }
    }
}

fn given(prop: &Prop) -> Value {
    match prop.kind {
        PropKind::Path => json!("/open"),
        PropKind::Number => json!(3),
        PropKind::Texts => json!(["One", "Two"]),
        PropKind::Rows => json!([[1, 2], [3, 4]]),
        PropKind::Records(fields) => {
            let record = fields.iter().map(|field| ((*field).to_owned(), json!("1")));
            json!([Value::Object(record.collect())])
        }
        _ => json!("Words"),
    }
}

fn asks_nothing() -> Value {
    json!({"root": "said", "elements": {"said": {"type": "Text", "props": {"text": "."}}}})
}

fn a_node_that_never_answers() -> Shown {
    let shown = Shown::new(&asks_nothing(), |_| Ok(Reply::Link("Two".into())));
    shown.cx.host().never::<NamedQuery>();
    shown
}

fn a_node_that_refuses() -> Shown {
    let refused = |_| Err(refusal(::error::code::NOT_FOUND, "no such board"));
    Shown::new(&asks_nothing(), refused)
}

#[test]
fn a_name_with_no_answer_is_words_and_never_a_mark_that_no_one_can_hear() {
    for component in CATALOG {
        let named = component.props.iter();
        for named in named.filter(|prop| prop.kind == PropKind::Name) {
            let mut screen = holding(component.name, named.name, json!({"$state": "/asked"}));
            let others = component.props.iter();
            for other in others.filter(|prop| prop.required & (prop.name != named.name)) {
                screen["elements"]["asks"]["props"][other.name] = given(other);
            }
            screen["state"] = json!({"open": true});
            for (mut shown, mark) in [
                (a_node_that_never_answers(), "…"),
                (a_node_that_refuses(), "–"),
            ] {
                shown.write(&screen);
                shown.says_nothing_of(mark);
                shown.says_nothing_of(" needs ");
            }
        }
    }
}

#[test]
fn a_control_holds_nothing_until_what_it_reads_is_answered() {
    let control = |kind: &str| {
        json!({"type": kind, "props": {
            "label": kind,
            "name": kind,
            "options": ["One", "Two"],
            "value": {"$state": "/asked"},
        }})
    };
    let screen = answers_at_asked(&json!({
        "root": {"type": "Stack", "props": {}, "children": ["pick", "line", "only"]},
        "pick": control("Select"),
        "line": control("Input"),
        "only": control("Radio"),
    }));
    let picked = |shown: &Shown| {
        ["doc-only-option-0", "doc-only-option-1"]
            .map(|option| shown.cx.interactivity(option).aria.toggled == Some(Toggled::True))
    };
    let mut shown = a_node_that_never_answers();
    shown.write(&screen);
    shown.says("Select...");
    assert_eq!(shown.cx.field_text("doc-line-input").as_deref(), Some(""));
    assert_eq!(picked(&shown), [false, false]);
    shown.a_node_answers_what_waits();
    shown.says("Live");
    assert_eq!(
        shown.cx.field_text("doc-line-input").as_deref(),
        Some("Two")
    );
    assert_eq!(picked(&shown), [false, true]);
}

#[test]
fn a_link_out_of_a_screen_that_asks_stands_the_same_whatever_is_answered() {
    let screen = json!({
        "root": "out",
        "elements": {"out": {
            "type": "Link",
            "props": {"label": "Out", "href": {"$state": "/asked"}},
        }},
        "queries": {"/asked": {"program": "board", "query": "link", "at": "/link"}},
    });
    for answered in [true, false] {
        let shown = Shown::new(&screen, move |_| match answered {
            true => Ok(Reply::Link("https://example.com".into())),
            false => Err(refusal(::error::code::UNAUTHORIZED, "not yours")),
        });
        shown.says("Out");
        assert!(!takes_a_press(&shown.cx, "doc-out"), "{answered}");
    }
}

fn keeps_a_copy() -> Value {
    json!({
        "root": "both",
        "elements": {
            "both": {"type": "Stack", "props": {}, "children": ["keep", "said"]},
            "keep": {
                "type": "Button",
                "props": {"label": "Keep"},
                "on": {"press": {
                    "action": "setState",
                    "params": {"statePath": "/copy", "value": {"$state": "/asked"}},
                }},
            },
            "said": {"type": "Text", "props": {"text": {"$state": "/copy"}}},
        },
        "queries": {"/asked": {"program": "board", "query": "link", "at": "/link"}},
    })
}

fn sends_out(read: &str) -> Value {
    let href = json!({"$template": format!("https://example.com/${{{read}}}")});
    json!({
        "root": "out",
        "elements": {"out": {"type": "Link", "props": {"label": "Out", "href": href}}},
    })
}

#[test]
fn an_email_address_opens_an_empty_letter_whatever_its_link_brings() {
    for href in ["mailto:mina@example.org?subject=Hi", "mina@example.org"] {
        let screen = json!({
            "root": "out",
            "elements": {"out": {"type": "Link", "props": {"label": "Mina", "href": href}}},
        });
        let mut shown = Shown::new(&screen, |_| Ok(Reply::Link(String::new())));
        shown.cx.simulate_click("doc-out");
        shown.cx.run_until_parked();
        let opened = shown.cx.host().visited(LinkPlace::Here);
        assert_eq!(opened, ["mailto:mina@example.org"], "{href}");
    }
}

#[test]
fn an_edit_never_lets_out_what_an_earlier_text_kept_in() {
    let asks = keeps_a_copy()["queries"].clone();
    for (read, queries) in [
        ("/asked", Value::Null),
        ("/copy", Value::Null),
        ("/copy", asks),
    ] {
        let answered = |_| Ok(Reply::Link("secret".into()));
        let mut shown = Shown::new(&keeps_a_copy(), answered);
        shown.cx.simulate_click("doc-keep");
        shown.cx.run_until_parked();
        shown.says("secret");
        let mut edited = sends_out(read);
        edited["queries"] = queries;
        shown.write(&edited);
        if takes_a_press(&shown.cx, "doc-out") {
            shown.cx.simulate_click("doc-out");
            shown.cx.run_until_parked();
        }
        let opened = shown.cx.host().visited(LinkPlace::Here);
        let told = opened.iter().any(|address| address.contains("secret"));
        assert!(!told, "{edited}: {opened:?}");
    }
}

#[test]
fn an_edit_that_keeps_in_as_much_leaves_the_screen_as_its_reader_has_it() {
    let mut shown = Shown::new(&keeps_a_copy(), |_| Ok(Reply::Link("mine".into())));
    shown.cx.simulate_click("doc-keep");
    shown.cx.run_until_parked();
    let mut edited = keeps_a_copy();
    edited["elements"]["both"]["children"] = json!(["keep", "said", "more"]);
    edited["elements"]["more"] = json!({"type": "Text", "props": {"text": "More"}});
    shown.write(&edited);
    shown.says("More");
    shown.says("mine");
}

#[test]
fn how_much_is_answered_takes_no_open_link_away() {
    let dots: Vec<String> = (0..5).map(|at| format!("dot{at}")).collect();
    let mut screen = json!({
        "root": "root",
        "elements": {
            "root": {"type": "Stack", "props": {}, "children": ["add", "beside", "rows"]},
            "add": {
                "type": "Button",
                "props": {"label": "Add"},
                "on": {"press": {
                    "action": "pushState",
                    "params": {"statePath": "/open", "value": 1},
                }},
            },
            "beside": {
                "type": "Link",
                "props": {"label": "Beside", "href": "https://example.com/beside"},
            },
            "rows": {
                "type": "Stack",
                "props": {},
                "repeat": {"statePath": "/open"},
                "children": ["answered"],
            },
            "answered": {
                "type": "Stack",
                "props": {},
                "repeat": {"statePath": "/asked"},
                "children": dots,
            },
        },
        "state": {"open": []},
        "queries": {"/asked": {"program": "board", "query": "open", "at": "/open/items"}},
    });
    for dot in &dots {
        screen["elements"][dot] = json!({"type": "Text", "props": {"text": "."}});
    }
    let many = |_| {
        let task = Task {
            title: "Cut the release".to_owned(),
            owner: ADA,
        };
        let items = vec![task; 200];
        Ok(Reply::Open { count: 200, items })
    };
    let mut shown = Shown::new(&screen, many);
    shown.says("Live");
    for _ in 0..4 {
        shown.cx.simulate_click("doc-add");
        shown.cx.run_until_parked();
    }
    let texts = shown.cx.texts();
    assert!(
        texts.iter().any(|said| said.contains("more elements than")),
        "{texts:?}"
    );
    shown.cx.simulate_click("doc-beside");
    shown.cx.run_until_parked();
    let opened = shown.cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, ["https://example.com/beside"]);
}

fn watching(watch: &Value) -> Value {
    json!({"type": "Text", "props": {"text": "."}, "watch": watch})
}

fn sets(path: &str) -> Value {
    json!({"action": "setState", "params": {"statePath": path, "value": true}})
}

fn asks_first(path: &str) -> Value {
    let mut sets = sets(path);
    sets["confirm"] = json!({"title": "Sure?"});
    sets
}

fn pings() -> Value {
    json!({"action": "op", "params": {"program": "board", "op": "ping"}})
}

fn answers_at_asked(elements: &Value) -> Value {
    json!({
        "root": "root",
        "elements": elements,
        "queries": {"/asked": {"program": "board", "query": "link", "at": "/link"}},
    })
}

#[test]
fn an_op_a_press_offers_is_offered_whatever_an_answer_sets_off_beside_it() {
    let copies = json!({
        "action": "setState",
        "params": {
            "statePath": "/copy",
            "value": {"$cond": {"$state": "/asked"}, "$then": 1, "$else": 0},
        },
    });
    let on_press = [copies, pings()];
    let mut screen = answers_at_asked(&json!({
        "root": {"type": "Stack", "props": {}, "children": ["go", "heard"]},
        "go": {"type": "Button", "props": {"label": "Go"}, "on": {"press": on_press}},
        "heard": watching(&json!({"/copy": asks_first("/seen")})),
    }));
    screen["state"] = json!({"copy": 0});
    for (answer, sets_off) in [(json!(""), false), (json!("yes"), true)] {
        let mut surface = surface_of(&screen.to_string());
        surface.set("/asked", answer);
        surface.handle(&[], &on_press, &Scope::default());
        assert_eq!(surface.pending(WITHHELD).is_some(), sets_off);
        assert!(surface.approve(WITHHELD).is_empty());
        assert_eq!(surface.state().get("seen").is_some(), sets_off);
        assert_eq!(surface.approve(OPEN).len(), 1, "the op is offered");
    }
}

#[test]
fn putting_away_what_an_answer_set_off_leaves_the_op_beside_it() {
    let screen = answers_at_asked(&json!({
        "root": watching(&json!({"/asked": asks_first("/seen"), "/open": pings()})),
    }));
    let mut surface = surface_of(&screen.to_string());
    let moves = ["/open", "/asked"].map(|path| Effect::State(path.to_owned(), json!(1)));
    surface.handle(&moves, &[], &Scope::default());
    surface.cancel(WITHHELD);
    assert!(surface.pending(WITHHELD).is_none());
    assert_eq!(surface.approve(OPEN).len(), 1);
}

#[test]
fn a_watch_that_waits_for_approval_holds_back_no_other() {
    let elements = json!({
        "root": {"type": "Stack", "props": {}, "children": ["first", "second"]},
        "first": watching(&json!({"/moved": [asks_first("/late"), sets("/later")]})),
        "second": watching(&json!({"/moved": sets("/heard")})),
    });
    let mut surface = surface_of(&json!({"root": "root", "elements": elements}).to_string());
    let moves = Effect::State("/moved".to_owned(), json!(1));
    surface.handle(&[moves], &[], &Scope::default());
    assert_eq!(*surface.state(), json!({"moved": 1, "heard": true}));
    surface.approve(OPEN);
    let all = json!({"moved": 1, "heard": true, "late": true, "later": true});
    assert_eq!(*surface.state(), all);
}

#[test]
fn an_op_under_what_reads_an_answer_is_never_held_for_approval() {
    let mut surface =
        surface_of(&holding("Card", "title", json!({"$state": "/asked"})).to_string());
    let ping = json!({"action": "op", "params": {"program": "board", "op": "ping"}});
    let kept_in = Scope {
        withheld: true,
        ..Scope::default()
    };
    let sent = surface.handle(&[], &press(ping.clone()), &kept_in);
    assert!(sent.is_empty());
    assert!(surface.approve(OPEN).is_empty(), "nothing was held");
    surface.handle(&[], &press(ping), &Scope::default());
    assert_eq!(surface.approve(OPEN).len(), 1);
}

fn ping_held(said: Option<Description>) -> Shown {
    ping_worded(None, said)
}

fn from_ada() -> Description {
    let from = Field {
        label: "from".to_owned(),
        value: Said::Account(ADA),
    };
    Description {
        title: "Ping the board".to_owned(),
        fields: vec![from],
    }
}

/// The op held, with what its program says it changes now and what its describe module says it holds.
fn ping_worded(words: Option<Words>, said: Option<Description>) -> Shown {
    let screen = json!({"root": "go", "elements": {
        "go": {"type": "Button", "props": {"label": "Go"}, "on": {"press": pings()}},
    }});
    let mut shown = Shown::new(&screen, |_| Ok(open(1)));
    let host = shown.cx.host();
    host.handle::<ProgramDescribe>(move |_| Ok(said.clone()));
    host.handle::<Ask<confirming_trait::Asked>>(move |asked| {
        let confirming_trait::Query::Words(sending) = asked else {
            panic!("only the words are read here: {asked:?}")
        };
        assert_eq!(sending.by, Some(ADA));
        let worded = words.iter().map(|words| confirming_trait::Said {
            language: "en".to_owned(),
            words: words.clone(),
        });
        Ok(confirming_trait::Reply::Words(worded.collect()))
    });
    shown.cx.simulate_click("doc-go");
    shown.cx.run_until_parked();
    shown
}

#[test]
fn a_card_says_what_its_op_does_as_its_program_puts_it_and_shows_it_as_written_on_a_press() {
    let mut shown = ping_held(Some(from_ada()));
    shown.says("Ping the board");
    shown.says("from");
    shown.says("account 7");
    let card = shown.cx.interactivity("doc-approval");
    let about = card.aria.description.as_deref();
    let heard = "This is sent to board in your name. Ping the board. from: account 7.";
    assert_eq!(about, Some(heard));
    assert!(shown.cx.find("doc-approval-detail").is_none());
    shown.cx.simulate_click("doc-approval-detail-head");
    shown.cx.run_until_parked();
    shown.says("board\n\"ping\"");
}

#[test]
fn a_card_says_what_its_op_changes_now_and_names_its_program_only_where_that_says_not_all() {
    let words = Words::of("Rings at the harbor board")
        .follows("It needs no other approval.")
        .fact("Heard by", "Bo");
    let heard = |shown: &Shown| {
        let card = shown.cx.interactivity("doc-approval");
        card.aria.description.clone()
    };
    let says = "Rings at the harbor board. It needs no other approval. Heard by: Bo.";
    let shown = ping_worded(Some(words.clone()), Some(from_ada()));
    let whole = format!("This is done in your name: {says}");
    assert_eq!(heard(&shown).as_deref(), Some(&*whole));
    let in_part = ping_worded(Some(words.in_part()), Some(from_ada()));
    let with_what_it_holds = format!("This is sent to board in your name. {says} from: account 7.");
    assert_eq!(heard(&in_part).as_deref(), Some(&*with_what_it_holds));
}

#[test]
fn a_card_whose_op_nothing_puts_into_words_shows_it_as_written() {
    let shown = ping_held(None);
    shown.says("board\n\"ping\"");
    assert!(shown.cx.find("doc-approval-detail-head").is_none());
}

#[test]
fn a_link_is_told_from_the_words_around_it_with_no_pointer_over_it() {
    let link = json!({"type": "Link", "props": {"label": "Out", "href": "https://example.com/"}});
    let screen = json!({"root": "out", "elements": {"out": link}});
    let shown = Shown::new(&screen, |_| Ok(open(1)));
    assert!(shown.cx.style("doc-out").text.underline.is_some());
}
