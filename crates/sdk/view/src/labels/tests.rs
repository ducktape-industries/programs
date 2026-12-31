//! Labels against a fake host whose programs answer by their own schemas: a program's own labels,
//! a program with no link_previews that names nothing, a read that fails, many links asked a page
//! to a question, what moves of them, and what a program's view calls itself and its screens.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::schema::SECTION;
use ::store::standings::{On, Stage, Standing};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use design::sentence::{Pack, Put, Rules, Speech};
use serde::{Deserialize, Serialize};

use super::{Labels, Led, Standings, place};
use crate::methods::{
    BlobSection, Call, Capability, NamedChanges, NamedQuery, Query as Ask, Sectioned, StoreGet,
};
use crate::testing::TestAppContext;
use crate::tests::speech::{IN_THE_MANIFEST, OURS, line};
use crate::wire::manifest::MANIFEST_SECTION;
use crate::{Context, Entity, IntoElement, Place, Render, View, Window};

const CHAIN: &str = "testnet#0a1b2c3d";
const PAGE: u64 = 2;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Op {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Asked {
    Other(u8),
    LinkPreviews(::store::labels::LinkPreviews),
    LinkStandings(::store::standings::LinkStandings),
    LinkGlances(::store::glance::LinkGlances),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Answered {
    Other(u8),
    LinkPreviews(::store::labels::Labels),
    LinkStandings(::store::standings::Standings),
    LinkGlances(::store::glance::Glances),
}

pub(crate) struct Titled;

impl ::program::Program for Titled {
    const NAME: &'static str = "titled";
    type Op = Op;
    type Query = Asked;
    type Reply = Answered;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &::program::QueryCtx, _: Asked) -> Result<Answered, ::program::Error> {
        Ok(Answered::Other(0))
    }
}

pub(crate) struct Plain;

impl ::program::Program for Plain {
    const NAME: &'static str = "plain";
    type Op = Op;
    type Query = u8;
    type Reply = u8;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &::program::QueryCtx, asked: u8) -> Result<u8, ::program::Error> {
        Ok(asked)
    }
}

pub(crate) fn schema_of<P: ::program::Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    borsh::to_vec(&::program::schema::interface::<P>()).unwrap()
}

fn link(program: &str, tail: &[&str]) -> String {
    ducklink::mint(CHAIN, program, tail).unwrap()
}

fn shown() -> Vec<String> {
    vec![
        link("titled", &["7"]),
        link("titled", &["8"]),
        link("plain", &["a", "b"]),
        link("gone", &["1"]),
        ducklink::mint("elsewhere#0a1b2c3e", "titled", &["7"]).unwrap(),
        "https://example.com/7".to_owned(),
    ]
}

#[derive(Default, Serialize, Deserialize)]
struct Linked {
    #[serde(skip)]
    labels: Labels,
    #[serde(skip)]
    standings: Standings,
}

impl View for Linked {
    const NAME: &'static str = "Linked";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Store,
        Capability::Blob,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.labels
            .show(CHAIN, shown(), PAGE, cx, |view: &mut Linked| {
                &mut view.labels
            });
        self.standings
            .show(CHAIN, shown(), PAGE, cx, |view: &mut Linked| {
                &mut view.standings
            });
    }
}

impl Render for Linked {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn held_by_a_person() -> Standing {
    Standing {
        stage: Stage::Waiting {
            on: On::Account(18),
        },
        since: 7,
    }
}

fn over() -> Standing {
    Standing {
        stage: Stage::Over {
            word: "Done".into(),
            tone: ::program::preview::Tone::Good,
        },
        since: 8,
    }
}

fn stood(ask: ::store::standings::LinkStandings) -> Answered {
    Answered::LinkStandings(::store::standings::Standings {
        height: 1,
        items: (ask.paths.into_iter())
            .map(|path| {
                let standing = match path[0].as_str() {
                    "7" => held_by_a_person(),
                    _ => over(),
                };
                (path, Some(standing))
            })
            .collect(),
        next: None,
    })
}

fn host_with_programs(cx: &mut TestAppContext, titled_answers: Rc<Cell<bool>>) {
    cx.host().handle::<Ask<programs_role::Contract>>(|query| {
        let name = match query {
            programs_role::Query::Program(name) => name,
            programs_role::Query::Names { names, .. } => {
                return Ok(programs_role::mock::held(names, None));
            }
            other => panic!("a program lookup: {other:?}"),
        };
        let code = match name.as_str() {
            "titled" => Some(1),
            "plain" => Some(2),
            _ => None,
        };
        Ok(programs_role::Reply::Program {
            height: 1,
            entry: code.map(|code| programs_role::Entry {
                code: abi::BlobId::Sha256([code; 32]),
                program: name,
                params: vec![],
            }),
        })
    });
    cx.host().handle::<BlobSection>(|ask| {
        let titled = ask.id.contains(&abi::hex(&[1u8; 32]));
        let schema = match titled {
            true => schema_of::<Titled>(),
            false => schema_of::<Plain>(),
        };
        let section = (ask.name == SECTION).then_some(schema);
        Ok(Some(Sectioned { section }))
    });
    cx.host().handle::<NamedQuery>(move |call: Call| {
        assert_eq!(call.target, "titled", "only titled answers link_previews");
        if !titled_answers.get() {
            return Err(crate::host::Error {
                code: ::error::code::UNSUPPORTED.into(),
                message: "the node is away".into(),
            });
        }
        let ask = match abi::decode(&call.body).unwrap() {
            Asked::LinkPreviews(ask) => ask,
            Asked::LinkStandings(ask) => return Ok(abi::encode(&stood(ask))),
            Asked::Other(_) | Asked::LinkGlances(_) => panic!("a question of links"),
        };
        let labels = ::store::labels::Labels {
            height: 1,
            items: ask
                .paths
                .iter()
                .map(|path| {
                    let known = path == &vec!["7".to_owned()];
                    (path.clone(), known.then(|| "Roadmap".to_owned()))
                })
                .collect(),
            next: None,
        };
        Ok(abi::encode(&Answered::LinkPreviews(labels)))
    });
}

#[test]
fn labelled_unlabelled_and_failed_reads() {
    let mut cx = TestAppContext::new();
    let titled_answers = Rc::new(Cell::new(true));
    host_with_programs(&mut cx, titled_answers.clone());
    let view = cx.open::<Linked>();
    cx.run_until_parked();
    view.read(|linked| {
        let labels = &linked.labels;
        assert_eq!(labels.label(&link("titled", &["7"])), Some("Roadmap"));
        assert_eq!(labels.label(&link("titled", &["8"])), None);
        let plain = link("plain", &["a", "b"]);
        assert_eq!(labels.label(&plain), None, "where it leads is no name");
        assert_eq!(labels.shown(&plain), "Plain · a/b");
        assert_eq!(labels.label(&link("gone", &["1"])), None);
        assert_eq!(
            card(labels, &link("titled", &["7"])),
            ["Roadmap", "Titled · 7"]
        );
        assert_eq!(card(labels, &link("titled", &["8"])), ["Titled", "8"]);
        assert_eq!(
            card(labels, &link("gone", &["1"])),
            ["Gone", "1"],
            "it runs no more"
        );
        let of_no_view = Labels::default();
        assert_eq!(of_no_view.title(&plain), None, "no link is asked of yet");
        let elsewhere = ducklink::mint("elsewhere#0a1b2c3e", "titled", &["7"]).unwrap();
        assert_eq!(labels.label(&elsewhere), None);
        assert_eq!(card(labels, &elsewhere), ["Titled", "elsewhere · 7"]);
        assert_eq!(labels.shown(&link("titled", &["7"])), "Roadmap");
        assert_eq!(labels.shown(&link("titled", &["8"])), "Titled · 8");
        assert_eq!(labels.shown(&elsewhere), "elsewhere · Titled · 7");
        let named_by_its_owner = link("ducktape-industries/titled", &[]);
        assert_eq!(labels.place(&named_by_its_owner), "Titled");
        assert_eq!(labels.place("https://a.example"), "https://a.example");
        let reads = labels.by_link();
        assert_eq!(reads.len(), shown().len());
        assert_eq!(reads[&plain], "Plain · a/b");
        assert_eq!(reads[&link("titled", &["7"])], "Roadmap");
        let standings = &linked.standings;
        let standing = |tail: &str| standings.answer(&link("titled", &[tail])).cloned();
        assert_eq!(standing("7"), Some(held_by_a_person()));
        assert_eq!(standing("8"), Some(over()));
        assert_eq!(standings.answer(&link("plain", &["a", "b"])), None);
        assert_eq!(standings.heard(&link("plain", &["a", "b"])), Some(None));
        assert_eq!(standings.heard(&link("gone", &["1"])), Some(None));
        assert_eq!(standings.heard(&link("titled", &["9"])), None, "not asked");
        for unasked in [elsewhere.as_str(), "titled/7"] {
            assert_eq!(standings.heard(unasked), Some(None), "{unasked}");
        }
    });

    let mut cx = TestAppContext::new();
    let titled_answers = Rc::new(Cell::new(false));
    host_with_programs(&mut cx, titled_answers);
    let view = cx.open::<Linked>();
    cx.run_until_parked();
    view.read(|linked| {
        assert_eq!(linked.labels.label(&link("titled", &["7"])), None);
        assert_eq!(linked.labels.shown(&link("titled", &["7"])), "Titled · 7");
    });
}

#[test]
fn where_a_link_leads_leaves_out_an_id_something_made_up() {
    let leads = |path: &[&str]| place(CHAIN, &link("ducktape-industries/huddle", path));
    let call = "call-9b771c04e2d85f3a9b771c04e2d85f3a";
    assert_eq!(leads(&["call", call]), "Huddle · call");
    assert_eq!(leads(&["1796724416"]), "Huddle");
    assert_eq!(
        leads(&["channel-18df9127f1a3eef4-1792310773949584", "5718"]),
        "Huddle · 5718"
    );
    assert_eq!(
        leads(&["programs", "change", "12"]),
        "Huddle · programs/change/12"
    );
    assert_eq!(
        leads(&["notes", "2026-12-26.md"]),
        "Huddle · notes/2026-12-26.md"
    );
}

/// Whichever program keeps the thing at an address, a card of it says where the address leads.
#[test]
fn a_link_whose_path_spells_an_address_reads_as_that_address() {
    let link = link(
        "a/shelf",
        &["https:", "github.com", "acme", "shop", "issues", "7"],
    );
    assert_eq!(place(CHAIN, &link), "github.com/acme/shop/issues/7");
    let labels = Labels {
        chain: CHAIN.to_owned(),
        ..Labels::default()
    };
    let unnamed = ["github.com/acme/shop/issues/7", "github.com"];
    assert_eq!(card(&labels, &link), unnamed);
    let led = Led::on(CHAIN, &link).expect("a link");
    assert_eq!(led.under("A wider shelf"), "github.com/acme/shop/issues/7");
    let hash = format!("#{}", "3f9a".repeat(16));
    let too_long = self::link("a/shelf", &["https:", "example.org", &hash]);
    assert_eq!(place(CHAIN, &too_long), "example.org");
}

/// A card's two lines, once what the link names is known.
fn card(labels: &Labels, link: &str) -> [String; 2] {
    let title = labels.title(link).expect("nothing of it is on its way");
    [title.into_owned(), labels.under(link)]
}

#[test]
fn what_nothing_names_is_called_by_its_app_or_by_the_file_its_path_ends_in() {
    let labels = Labels {
        chain: CHAIN.to_owned(),
        ..Labels::default()
    };
    let leads = |program: &str, path: &[&str]| card(&labels, &link(program, path));
    let call = "call-9b771c04e2d85f3a9b771c04e2d85f3a";
    assert_eq!(leads("a/huddle", &["call", call]), ["Huddle", "call"]);
    assert_eq!(leads("a/task", &["2234"]), ["Task", "2234"]);
    assert_eq!(
        leads("a/files", &["shared", "harbor.md"]),
        ["harbor.md", "Files · shared"]
    );
    assert_eq!(
        leads("a/forge", &["app", "lib.rs", "L7"]),
        ["Forge", "app/lib.rs/L7"]
    );
    for says_no_more in [&["1796724416"][..], &["pages"], &[]] {
        let said = leads("a/pages", says_no_more);
        assert_eq!(said, ["Pages", "Pages"], "drawn with an empty second line");
    }
    let page = "https://example.com/harbor";
    assert_eq!(card(&labels, page), [page, page]);
}

#[test]
fn a_view_started_from_its_state_reads_its_links_before_the_host_says_anything() {
    let mut cx = TestAppContext::new();
    host_with_programs(&mut cx, Rc::new(Cell::new(true)));
    cx.open::<Linked>();
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    cx.host().never::<Ask<programs_role::Contract>>();
    cx.host().never::<NamedQuery>();
    cx.host().never::<BlobSection>();
    cx.host().never::<StoreGet>();
    let view = cx.restore::<Linked>(&state).unwrap();
    view.read(|linked| {
        let titled = link("titled", &["7"]);
        assert_eq!(linked.labels.label(&titled), Some("Roadmap"));
        let standing = linked.standings.answer(&titled).cloned();
        assert_eq!(standing, Some(held_by_a_person()));
    });
}

#[test]
fn a_program_the_reader_may_hear_nothing_of_is_not_asked_without_end() {
    let mut cx = TestAppContext::new();
    host_with_programs(&mut cx, Rc::new(Cell::new(true)));
    let refusal = ("forbidden", "this account may not read titled");
    cx.host().refuse::<NamedQuery>(refusal.0, refusal.1);
    cx.host().refuse::<NamedChanges>(refusal.0, refusal.1);
    let view = cx.open::<Linked>();
    cx.run_until_parked();
    let titled = link("titled", &["7"]);
    view.read(|linked| {
        assert_eq!(linked.labels.label(&titled), None);
        assert_eq!(
            linked.standings.heard(&titled),
            Some(None),
            "it was refused"
        );
        assert_eq!(linked.standings.moved(), 3, "once for each program");
    });
    let asked = cx.host().requests::<NamedQuery>();
    let of_titled = asked.iter().filter(|call| call.target == "titled").count();
    assert_eq!(of_titled, 4, "both questions, each once more");
}

/// Five links of one program, which are three pages.
#[derive(Default, Serialize, Deserialize)]
struct Five {
    #[serde(skip)]
    labels: Labels,
}

impl View for Five {
    const NAME: &'static str = "Five";
    const CAPABILITIES: &'static [Capability] = Linked::CAPABILITIES;
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let links = ["5", "6", "7", "8", "9"].map(|tail| link("titled", &[tail]));
        self.labels
            .show(CHAIN, links, PAGE, cx, |view: &mut Five| &mut view.labels);
    }
}

impl Render for Five {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn many_links_are_asked_a_page_to_a_question_and_all_at_once() {
    let mut cx = TestAppContext::new();
    host_with_programs(&mut cx, Rc::new(Cell::new(true)));
    cx.host().never::<NamedQuery>();
    let view = cx.open::<Five>();
    cx.run_until_parked();
    let asked = cx.host().requests::<NamedQuery>();
    let of_titled = asked.iter().filter(|call| call.target == "titled");
    let paths = of_titled.map(|call| match abi::decode(&call.body) {
        Ok(Asked::LinkPreviews(ask)) => ask.paths.concat(),
        other => panic!("a question of labels: {other:?}"),
    });
    let paths: Vec<Vec<String>> = paths.collect();
    assert_eq!(paths, [vec!["5", "6"], vec!["7", "8"], vec!["9"]]);
    host_with_programs(&mut cx, Rc::new(Cell::new(true)));
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    view.read(|five| {
        assert_eq!(five.labels.label(&link("titled", &["7"])), Some("Roadmap"));
        assert_eq!(five.labels.heard(&link("titled", &["9"])), Some(None));
    });
}

#[test]
fn an_interface_that_cannot_be_fetched_is_not_asked_without_end() {
    let mut cx = TestAppContext::new();
    host_with_programs(&mut cx, Rc::new(Cell::new(true)));
    let refusal = ("unavailable", "no node holds the code");
    cx.host().refuse::<BlobSection>(refusal.0, refusal.1);
    cx.host().refuse::<NamedChanges>(refusal.0, refusal.1);
    let view = cx.open::<Linked>();
    cx.run_until_parked();
    let titled = link("titled", &["7"]);
    view.read(|linked| assert_eq!(linked.labels.label(&titled), None));
    let asked = cx.host().requests::<BlobSection>();
    let schemas = asked.iter().filter(|ask| ask.name == SECTION);
    let of_titled = schemas.filter(|ask| ask.id.contains(&abi::hex(&[1; 32])));
    assert_eq!(
        of_titled.count(),
        2,
        "once for both questions, and once more"
    );
}

/// How the things of titled stand by what its node has applied, and which it is refused.
#[derive(Default)]
struct Node {
    height: u64,
    stands: BTreeMap<String, Stage>,
    refuses: Option<&'static str>,
}

impl Node {
    fn answers(
        &self,
        ask: ::store::standings::LinkStandings,
    ) -> Result<Answered, crate::host::Error> {
        let is_refused = |path: &Vec<String>| Some(path[0].as_str()) == self.refuses;
        if ask.paths.iter().any(is_refused) {
            return Err(crate::host::Error {
                code: "forbidden".into(),
                message: "this account may not read it".into(),
            });
        }
        let stands = |path: Vec<String>| {
            let stage = self.stands.get(&path[0]).cloned();
            let stage = stage.unwrap_or(Stage::UnderWay);
            (path, Some(Standing { stage, since: 1 }))
        };
        Ok(Answered::LinkStandings(::store::standings::Standings {
            height: self.height,
            items: ask.paths.into_iter().map(stands).collect(),
            next: None,
        }))
    }
}

fn host_of(cx: &mut TestAppContext) -> Rc<RefCell<Node>> {
    host_with_programs(cx, Rc::new(Cell::new(true)));
    let node = Rc::new(RefCell::new(Node::default()));
    let answers = node.clone();
    cx.host()
        .handle::<NamedQuery>(move |call: Call| match abi::decode(&call.body) {
            Ok(Asked::LinkStandings(ask)) => Ok(abi::encode(&answers.borrow().answers(ask)?)),
            other => panic!("a question of standings: {other:?}"),
        });
    node
}

fn asked_of(cx: &TestAppContext) -> Vec<Vec<String>> {
    let asked = cx.host().requests::<NamedQuery>().into_iter();
    let of_titled = asked.filter(|call| call.target == "titled");
    let paths = of_titled.map(|call| match abi::decode(&call.body) {
        Ok(Asked::LinkStandings(ask)) => ask.paths.concat(),
        other => panic!("a question of standings: {other:?}"),
    });
    paths.collect()
}

/// Five links and what it was told moved of them.
#[derive(Default, Serialize, Deserialize)]
struct Told {
    #[serde(skip)]
    standings: Standings,
    #[serde(skip)]
    told: Vec<Vec<String>>,
}

impl Told {
    fn follow(&mut self, tails: &[&str], cx: &mut Context<Self>) {
        let links = tails.iter().map(|tail| link("titled", &[tail]));
        self.standings.show_then(
            CHAIN,
            links,
            PAGE,
            cx,
            |view: &mut Told| &mut view.standings,
            |view, links, _| view.told.push(links),
        );
    }

    fn stage(&self, tail: &str) -> Option<Stage> {
        let standing = self.standings.answer(&link("titled", &[tail]))?;
        Some(standing.stage.clone())
    }
}

impl View for Told {
    const NAME: &'static str = "Told";
    const CAPABILITIES: &'static [Capability] = Linked::CAPABILITIES;
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.follow(&["5", "6", "7", "8", "9"], cx);
    }
}

impl Render for Told {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn a_view_is_told_the_links_that_read_otherwise_and_of_no_other() {
    let mut cx = TestAppContext::new();
    let node = host_of(&mut cx);
    let titled = cx.host().stand::<Titled>();
    let view = cx.open::<Told>();
    cx.run_until_parked();
    let renders = cx.renders();
    let every = ["5", "6", "7", "8", "9"].map(|tail| link("titled", &[tail]));
    view.read(|view| assert_eq!(view.told, [every.to_vec()], "all came at once"));

    node.borrow_mut().height += 1;
    assert_eq!(titled.moved().len(), 3, "the node says every page again");
    cx.run_until_parked();
    view.read(|view| assert_eq!(view.told.len(), 1, "none reads otherwise"));

    node.borrow_mut().stands.insert("7".into(), over().stage);
    titled.moved();
    cx.run_until_parked();
    view.read(|view| {
        assert_eq!(view.told[1..], [vec![link("titled", &["7"])]]);
        assert_eq!(view.stage("7"), Some(over().stage));
        assert_eq!(view.stage("8"), Some(Stage::UnderWay));
    });
    assert_eq!(cx.renders(), renders, "what it draws by them is its own");
}

#[test]
fn a_link_that_comes_or_goes_asks_its_own_page_and_the_last_one_alone() {
    let mut cx = TestAppContext::new();
    let _node = host_of(&mut cx);
    let _titled = cx.host().stand::<Titled>();
    let view = cx.open::<Told>();
    cx.run_until_parked();
    assert_eq!(asked_of(&cx), [vec!["5", "6"], vec!["7", "8"], vec!["9"]]);
    let follow = |cx: &mut TestAppContext, tails: &'static [&'static str]| {
        let before = asked_of(cx).len();
        cx.update(&view, |view, _, cx| view.follow(tails, cx));
        cx.run_until_parked();
        asked_of(cx).split_off(before)
    };
    let came = follow(&mut cx, &["4", "5", "6", "7", "8", "9"]);
    assert_eq!(came, [["4", "9"]]);
    let went = follow(&mut cx, &["4", "5", "7", "8", "9"]);
    assert_eq!(went, [["5"]]);
    view.read(|view| {
        for tail in ["4", "5", "7", "8", "9"] {
            assert_eq!(view.stage(tail), Some(Stage::UnderWay), "{tail}");
        }
        assert_eq!(view.standings.heard(&link("titled", &["6"])), None);
    });
}

#[test]
fn a_page_that_is_refused_leaves_every_link_as_it_was_heard() {
    let mut cx = TestAppContext::new();
    let node = host_of(&mut cx);
    node.borrow_mut().refuses = Some("9");
    let titled = cx.host().stand::<Titled>();
    let view = cx.open::<Told>();
    cx.run_until_parked();
    view.read(|view| {
        assert_eq!(view.stage("5"), Some(Stage::UnderWay));
        let refused = link("titled", &["9"]);
        assert_eq!(view.standings.heard(&refused), Some(None));
        assert_eq!(view.standings.said(&refused), None, "it said nothing yet");
    });
    let mut moves = node.borrow_mut();
    moves.refuses = Some("7");
    moves.stands.insert("5".into(), over().stage);
    drop(moves);
    titled.moved();
    cx.run_until_parked();
    view.read(|view| {
        assert_eq!(view.stage("5"), Some(over().stage), "its page was answered");
        assert_eq!(view.stage("7"), Some(Stage::UnderWay), "as before");
        let answered = link("titled", &["9"]);
        assert!(view.standings.said(&answered).is_some());
    });
}

#[test]
fn what_a_refused_page_said_last_goes_with_the_views_state_as_another_moves() {
    let mut cx = TestAppContext::new();
    let node = host_of(&mut cx);
    let titled = cx.host().stand::<Titled>();
    cx.open::<Told>();
    cx.run_until_parked();
    node.borrow_mut().refuses = Some("7");
    titled.moved();
    cx.run_until_parked();
    node.borrow_mut().stands.insert("5".into(), over().stage);
    titled.moved();
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    cx.host().never::<Ask<programs_role::Contract>>();
    cx.host().never::<NamedQuery>();
    cx.host().never::<BlobSection>();
    cx.host().never::<StoreGet>();
    let view = cx.restore::<Told>(&state).unwrap();
    view.read(|view| {
        assert_eq!(view.stage("5"), Some(over().stage));
        assert_eq!(view.stage("7"), Some(Stage::UnderWay), "as it last said");
    });
}

/// The view of a program that names itself, says what it is for and offers a screen by name.
#[derive(Default, Serialize, Deserialize)]
struct Now;

const NOW: Pack = Pack {
    manifest: &[
        line(&IN_THE_MANIFEST, "now", &["Now", "활동 현황"], true),
        line(
            &IN_THE_MANIFEST,
            "what_everyone_did",
            &["What everyone here did last.", "모두가 방금 한 일입니다."],
            true,
        ),
        line(&IN_THE_MANIFEST, "agents", &["Agents", "에이전트"], true),
    ],
    ..OURS
};

impl View for Now {
    const NAME: &'static str = "Now";
    const DESCRIPTION: &'static str = "What everyone here did last.";
    const PLACES: &'static [Place] = &[Place {
        route: "people/agents",
        icon: "icons/bot.svg",
        name: "Agents",
    }];
    const PACK: Option<&'static Pack> = Some(&NOW);
}

impl Render for Now {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

/// A view that no program stands behind.
#[derive(Default, Serialize, Deserialize)]
struct Atlas;

impl View for Atlas {
    const NAME: &'static str = "Maps";
}

impl Render for Atlas {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn manifest_of_now() -> Vec<u8> {
    const LEN: usize = crate::manifest_len::<Now>();
    crate::manifest_bytes::<Now, LEN>().to_vec()
}

fn manifest_of_atlas() -> Vec<u8> {
    const LEN: usize = crate::manifest_len::<Atlas>();
    crate::manifest_bytes::<Atlas, LEN>().to_vec()
}

const NOW_CODE: [u8; 32] = [3; 32];
const ATLAS_CODE: [u8; 32] = [4; 32];

/// A network that runs `guild/now`, which labels its things, and lists `guild/atlas` alone.
fn host_with_views(cx: &TestAppContext) {
    cx.host().handle::<Ask<programs_role::Contract>>(|query| {
        Ok(match query {
            programs_role::Query::Program(program) => programs_role::Reply::Program {
                height: 1,
                entry: (program == "guild/now").then(|| programs_role::Entry {
                    code: abi::BlobId::Sha256(NOW_CODE),
                    program,
                    params: vec![],
                }),
            },
            programs_role::Query::Names { names, .. } => {
                let atlas = programs_role::View {
                    name: "guild/atlas".into(),
                    view: abi::BlobId::Sha256(ATLAS_CODE),
                };
                let named = names.into_iter().map(|name| {
                    Open::of(&programs_role::UnderName {
                        view: (name == atlas.name).then(|| atlas.clone()),
                        ..programs_role::UnderName::unheld(name)
                    })
                });
                programs_role::Reply::Names(named.collect())
            }
            other => panic!("neither a program nor the views: {other:?}"),
        })
    });
    cx.host().handle::<BlobSection>(|ask| {
        let is_atlas = ask.id.contains(&abi::hex(&ATLAS_CODE));
        let section = match (ask.name.as_str(), is_atlas) {
            (SECTION, false) => Some(schema_of::<Titled>()),
            (MANIFEST_SECTION, false) => Some(manifest_of_now()),
            (MANIFEST_SECTION, true) => Some(manifest_of_atlas()),
            _ => None,
        };
        Ok(Some(Sectioned { section }))
    });
    cx.host().handle::<NamedQuery>(|call: Call| {
        let Ok(Asked::LinkPreviews(ask)) = abi::decode(&call.body) else {
            panic!("a question of labels")
        };
        let labelled = |path: Vec<String>| {
            let label = match path.join("/").as_str() {
                "7" => Some("Roadmap"),
                "9" => Some("9 · Harbor"),
                "" => Some("Now · 10 items"),
                _ => None,
            };
            (path, label.map(str::to_owned))
        };
        let labels = ::store::labels::Labels {
            height: 1,
            items: ask.paths.into_iter().map(labelled).collect(),
            next: None,
        };
        Ok(abi::encode(&Answered::LinkPreviews(labels)))
    });
}

/// Links to the screens and the things of `guild/now`, and to a view no program stands behind.
#[derive(Default, Serialize, Deserialize)]
struct Screened {
    #[serde(skip)]
    labels: Labels,
}

const PATHS: [&[&str]; 7] = [
    &[],
    &["now"],
    &["people", "agents"],
    &["7"],
    &["8"],
    &["9"],
    &["notes", "harbor.md"],
];

impl View for Screened {
    const NAME: &'static str = "Screened";
    const CAPABILITIES: &'static [Capability] = Linked::CAPABILITIES;
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let links = PATHS.map(|path| link("guild/now", path)).into_iter();
        let links = links.chain([link("guild/atlas", &["harbor"])]);
        self.labels
            .show(CHAIN, links, PAGE, cx, |view: &mut Screened| {
                &mut view.labels
            });
    }
}

impl Render for Screened {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn of_now(view: &Entity<Screened>, path: &[&str]) -> [String; 2] {
    view.read(|view| card(&view.labels, &link("guild/now", path)))
}

#[test]
fn a_link_to_a_screen_reads_by_the_names_the_programs_view_goes_by() {
    let mut cx = TestAppContext::new();
    host_with_views(&cx);
    let view = cx.open::<Screened>();
    cx.run_until_parked();
    let about = "What everyone here did last.";
    assert_eq!(
        of_now(&view, &["now"]),
        ["Now", about],
        "no path, no program's id"
    );
    assert_eq!(
        of_now(&view, &[]),
        ["Now", about],
        "the app is not a thing of its program"
    );
    assert_eq!(of_now(&view, &["people", "agents"]), ["Agents", "Now"]);
    assert_eq!(of_now(&view, &["7"]), ["Roadmap", "Now · 7"]);
    assert_eq!(of_now(&view, &["9"]), ["9 · Harbor", "Now"], "said once");
    assert_eq!(of_now(&view, &["8"]), ["Now", "8"]);
    assert_eq!(
        of_now(&view, &["notes", "harbor.md"]),
        ["harbor.md", "Now · notes"]
    );
    view.read(|view| {
        let labels = &view.labels;
        assert_eq!(
            card(labels, &link("guild/atlas", &["harbor"])),
            ["Maps", "harbor"]
        );
        let agents = link("guild/now", &["people", "agents"]);
        assert_eq!(
            labels.label(&agents),
            None,
            "a signer is shown no name but a program's"
        );
        assert_eq!(labels.shown(&agents), "Agents");
        assert_eq!(labels.shown(&link("guild/now", &["now"])), "Now");
        assert_eq!(labels.shown(&link("guild/now", &["8"])), "Now · 8");
        assert_eq!(labels.place(&link("guild/now", &["7"])), "Now · 7");
        let elsewhere = ducklink::mint("elsewhere#0a1b2c3e", "guild/now", &["people", "agents"]);
        let elsewhere = card(labels, &elsewhere.unwrap());
        assert_eq!(
            elsewhere,
            ["Now", "elsewhere · people/agents"],
            "its view is not read here"
        );
    });
}

#[test]
fn a_screen_is_named_in_the_language_the_view_speaks_and_as_the_network_words_it() {
    let mut cx = TestAppContext::new();
    host_with_views(&cx);
    let view = cx.open::<Screened>();
    cx.run_until_parked();
    let now = || of_now(&view, &["now"]);
    let agents = || of_now(&view, &["people", "agents"]);
    let korean = Speech::brought("ko");
    assert_eq!(
        korean.saying(now),
        ["활동 현황", "모두가 방금 한 일입니다."],
        "the path repeats the English name, which is no other in Korean"
    );
    assert_eq!(korean.saying(agents), ["에이전트", "활동 현황"]);
    let (_, rules) = OURS.languages[1];
    let put = Put {
        of: IN_THE_MANIFEST.of.into(),
        name: "agents".into(),
        english: "Agents".into(),
        line: "우리 에이전트".into(),
    };
    let worded = Speech::put("ko", Rules::read(rules).unwrap(), [put]);
    assert_eq!(worded.saying(agents), ["우리 에이전트", "활동 현황"]);
}

#[test]
fn a_view_started_from_its_state_names_the_screens_before_the_host_says_anything() {
    let mut cx = TestAppContext::new();
    host_with_views(&cx);
    cx.open::<Screened>();
    cx.run_until_parked();
    let state = cx.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    cx.host().never::<Ask<programs_role::Contract>>();
    cx.host().never::<NamedQuery>();
    cx.host().never::<BlobSection>();
    cx.host().never::<StoreGet>();
    let view = cx.restore::<Screened>(&state).unwrap();
    assert_eq!(of_now(&view, &["people", "agents"]), ["Agents", "Now"]);
}

#[test]
fn a_manifest_that_cannot_be_fetched_leaves_the_programs_own_name_and_the_labels_it_gives() {
    let mut cx = TestAppContext::new();
    host_with_views(&cx);
    cx.host()
        .handle::<BlobSection>(|ask| match ask.name.as_str() {
            SECTION => Ok(Some(Sectioned {
                section: Some(schema_of::<Titled>()),
            })),
            _ => Err(crate::host::Error::new(
                "unavailable",
                "no node holds the code",
            )),
        });
    cx.host()
        .refuse::<NamedChanges>("unavailable", "no node says a block");
    let view = cx.open::<Screened>();
    cx.run_until_parked();
    assert_eq!(of_now(&view, &["7"]), ["Roadmap", "Now · 7"]);
    assert_eq!(
        of_now(&view, &["people", "agents"]),
        ["Now", "people/agents"]
    );
}
