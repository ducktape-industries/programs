//! Many readers of one program's interface on an empty store, as op cards settling together are:
//! one read of its schema section serves them all, and a refused read is asked again by the next
//! reader. And a program asked by its interface alone, once and as its answers move.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ::store::glance::{self, Glance, GlanceMark, Glances};
use ::store::labels::{self, Labels};
use ::store::standings::{self, Stage, Standing, Standings};
use abi::open::Open;
use borsh::schema::BorshSchemaContainer;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use serde::{Deserialize, Serialize};

use serde_json::{Value, json};

use super::{
    KEPT_PART, KEPT_SCHEMA, Unanswered, ask, ask_listing, only, part_in, read, read_at, read_for,
};
use crate::labels::tests::{Answered, Asked, Op, Plain, Titled, schema_of};
use crate::methods::{
    BlobSection, Capability, ChainHeads, Head, NamedQuery, Query as Ask, Sectioned, refusal,
};
use crate::testing::TestAppContext;
use crate::{Context, Entity, IntoElement, Render, Reread, Task, View, Window};

const READERS: usize = 13;

#[derive(Default, Serialize, Deserialize)]
struct Cards {
    #[serde(skip)]
    read: Vec<bool>,
}

impl Cards {
    fn read_every_card(&mut self, cx: &mut Context<Self>) {
        for _ in 0..READERS {
            let host = cx.host();
            let reading = async move { Ok(read(&host, "plain").await.is_ok()) };
            cx.land(reading, |cards: &mut Cards, read, _| {
                cards.read.push(read.unwrap_or(false));
            })
            .detach();
        }
    }
}

impl View for Cards {
    const NAME: &'static str = "Cards";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Store, Capability::Blob];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read_every_card(cx);
    }
}

impl Render for Cards {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

pub(crate) fn host_with_plain(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Ask<programs_contract::Contract>>(|query| {
            let programs_contract::Query::Program(name) = query else {
                panic!("a program lookup")
            };
            Ok(programs_contract::Reply::Program {
                height: 1,
                entry: Some(programs_contract::Entry {
                    code: abi::BlobId::Sha256([2; 32]),
                    program: name,
                    params: vec![],
                }),
            })
        });
}

pub(crate) fn plain_section() -> Option<Sectioned> {
    Some(Sectioned {
        section: Some(schema_of::<Plain>()),
    })
}

#[test]
fn readers_settling_together_on_an_empty_store_read_the_section_once() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host().never::<BlobSection>();
    let view = cx.open::<Cards>();
    cx.run_until_parked();
    let asked = cx.host().requests::<BlobSection>();
    assert_eq!(
        asked.len(),
        1,
        "every reader waits on the one read in flight"
    );
    assert_eq!(asked[0].name, ::program::schema::SECTION);
    cx.host().handle::<BlobSection>(|_| Ok(plain_section()));
    cx.host().answer_held::<BlobSection>();
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read, vec![true; READERS]));
    assert_eq!(cx.host().requests::<BlobSection>().len(), 1);
}

#[test]
fn code_with_no_schema_section_reads_as_no_schema() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: None })));
    let view = cx.open::<Cards>();
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read, vec![false; READERS]));
    assert_eq!(
        cx.host().requests::<BlobSection>().len(),
        1,
        "a code with no schema is kept as read"
    );
}

#[test]
fn a_refused_fetch_fails_its_readers_and_the_next_reader_asks_again() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    let refusing = Rc::new(Cell::new(true));
    let refused = refusing.clone();
    cx.host()
        .handle::<BlobSection>(move |_| match refused.get() {
            true => Err(crate::host::Error {
                code: ::error::code::UNSUPPORTED.into(),
                message: "the node is away".into(),
            }),
            false => Ok(plain_section()),
        });
    let view = cx.open::<Cards>();
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read, vec![false; READERS]));
    assert_eq!(cx.host().requests::<BlobSection>().len(), 1);
    refusing.set(false);
    cx.update(&view, |cards, _, cx| cards.read_every_card(cx));
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read[READERS..], [true; READERS]));
    assert_eq!(cx.host().requests::<BlobSection>().len(), 2);
}

#[derive(Default, Serialize, Deserialize)]
struct Asking {
    #[serde(skip)]
    said: Vec<String>,
}

impl View for Asking {
    const NAME: &'static str = "Asking";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Store, Capability::Blob];
}

impl Render for Asking {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn said_to(cx: &mut TestAppContext, view: &Entity<Asking>, query: Value) -> String {
    cx.update(view, |_, _, cx| {
        let host = cx.host();
        let asked = async move {
            let interface = read(&host, "plain").await.expect("plain's interface");
            Ok(match ask(&host, "plain", &interface, &query).await {
                Ok(answer) => format!("answered {answer}"),
                Err(Unanswered::Unfit(_)) => "unfit".to_owned(),
                Err(Unanswered::Refused(refusal)) => format!("refused: {}", refusal.message),
                Err(Unanswered::Illegible(_)) => "illegible".to_owned(),
            })
        };
        cx.land(asked, |asking: &mut Asking, said, _| {
            asking.said.extend(said)
        })
        .detach();
    });
    cx.run_until_parked();
    let said = view.read(|asking| asking.said.last().cloned());
    said.expect("an answer")
}

#[test]
fn a_program_asked_by_its_interface_answers_or_says_why_not() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host().handle::<BlobSection>(|_| Ok(plain_section()));
    cx.host().handle::<NamedQuery>(|call| Ok(call.body));
    let view = cx.open::<Asking>();
    assert_eq!(said_to(&mut cx, &view, json!(7)), "answered 7");
    assert_eq!(said_to(&mut cx, &view, json!("seven")), "unfit");
    let mut asked = cx.host().requests::<NamedQuery>();
    asked.retain(|call| call.target == "plain");
    assert_eq!(asked.len(), 1, "an unfit query is not asked");
    cx.host().handle::<NamedQuery>(|_| Ok(Vec::new()));
    assert_eq!(said_to(&mut cx, &view, json!(7)), "illegible");
    cx.host().refuse::<NamedQuery>("unauthorized", "not yours");
    assert_eq!(said_to(&mut cx, &view, json!(7)), "refused: not yours");
}

fn labels_part(cx: &mut TestAppContext, view: &Entity<Asking>, code: u8) -> String {
    cx.update(view, |_, _, cx| {
        let host = cx.host();
        let asked = async move {
            let code = abi::BlobId::Sha256([code; 32]);
            let part = part_in(&host, "titled", code, labels::QUERY).await;
            let asks = labels::query(labels::QUERY, &[vec!["7".to_owned()]], &Value::Null, 1);
            Ok(match part {
                Ok(Some(part)) => format!("asks it: {}", part.encode_query(&asks).is_ok()),
                Ok(None) => "has no such query".to_owned(),
                Err(_) => "unread".to_owned(),
            })
        };
        cx.land(asked, |asking: &mut Asking, said, _| {
            asking.said.extend(said)
        })
        .detach();
    });
    cx.run_until_parked();
    let said = view.read(|asking| asking.said.last().cloned());
    said.expect("an answer")
}

#[test]
fn a_query_every_program_is_asked_is_read_once_of_each_code_and_kept_without_the_rest() {
    let mut cx = TestAppContext::new();
    let titled = || Sectioned {
        section: Some(schema_of::<Titled>()),
    };
    cx.host().handle::<BlobSection>(move |_| Ok(Some(titled())));
    let view = cx.open::<Asking>();
    let read = |cx: &TestAppContext| cx.host().requests::<BlobSection>().len();
    for _ in 0..2 {
        assert_eq!(labels_part(&mut cx, &view, 1), "asks it: true");
        assert_eq!(read(&cx), 1);
    }
    assert_eq!(cx.host().keys_kept(KEPT_PART).len(), 1);
    assert_eq!(cx.host().keys_kept(KEPT_SCHEMA), Vec::<String>::new());

    cx.host()
        .refuse::<BlobSection>("unsupported", "the node is away");
    assert_eq!(labels_part(&mut cx, &view, 2), "unread");
    cx.host().handle::<BlobSection>(|_| Ok(plain_section()));
    assert_eq!(labels_part(&mut cx, &view, 2), "has no such query");
    assert_eq!(labels_part(&mut cx, &view, 2), "has no such query");
    assert_eq!(
        read(&cx),
        3,
        "a refused read is made again, one answered is kept"
    );
}

#[derive(Default, Serialize, Deserialize)]
struct Met {
    #[serde(skip)]
    ways: [Reread<bool>; 3],
}

impl Met {
    fn read_by(&mut self, way: usize, cx: &mut Context<Self>) {
        cx.reread(
            self,
            move |view| &mut view.ways[way],
            move |_, reading| {
                let host = reading.host();
                async move {
                    let code = abi::BlobId::Sha256([2; 32]);
                    let query = labels::QUERY;
                    Ok(match way {
                        0 => read(&host, "plain").await.is_ok(),
                        1 => read_for(&host, "plain", query).await.is_ok(),
                        _ => part_in(&host, "plain", code, query).await.is_ok(),
                    })
                }
            },
            move |view, cx| view.read_by(way, cx),
        );
    }
}

impl View for Met {
    const NAME: &'static str = "Met";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Store,
        Capability::Blob,
        Capability::Chain,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        for way in 0..self.ways.len() {
            self.read_by(way, cx);
        }
    }
}

impl Render for Met {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn an_interface_no_node_was_reached_for_is_read_by_itself_once_one_may_answer() {
    let head = |height| Head {
        height,
        ..Head::default()
    };
    let ways =
        |view: &Entity<Met>| view.read(|met| [0, 1, 2].map(|way| met.ways[way].ready().copied()));
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host().refuse::<BlobSection>(refusal::RPC_CLIENT, "away");
    let heads = cx.host().stream::<ChainHeads>();
    heads.hold(head(7));
    let view = cx.open::<Met>();
    cx.run_until_parked();
    assert_eq!(ways(&view), [Some(false); 3]);
    cx.host().handle::<BlobSection>(|_| Ok(plain_section()));
    heads.send(head(8));
    cx.run_until_parked();
    assert_eq!(ways(&view), [Some(true); 3]);
    assert!(!heads.subscribed(), "nothing is waited for any more");
}

#[test]
fn what_one_query_needs_of_an_interface_reads_as_the_whole_does_and_knows_no_other() {
    let whole = Interface::read(&schema_of::<Titled>()).unwrap();
    let path = vec!["7".to_owned()];
    let labels = Labels {
        height: 1,
        items: vec![(path.clone(), Some("Roadmap".to_owned()))],
        next: None,
    };
    let glance = Glance {
        words: "2 wait on you".into(),
        mark: GlanceMark::Due,
        who: vec![7],
    };
    let glances = Glances {
        height: 1,
        items: vec![(path.clone(), Some(Open::of(&glance)))],
        next: None,
    };
    let replies = [
        (labels::QUERY, Answered::LinkPreviews(labels)),
        (glance::QUERY, Answered::LinkGlances(glances)),
    ];
    for (query, reply) in replies {
        let part = Interface::read(&abi::encode(&only(&whole, query))).unwrap();
        let asked = labels::query(query, std::slice::from_ref(&path), &Value::Null, 2);
        let written = part.encode_query(&asked).unwrap();
        assert_eq!(written, whole.encode_query(&asked).unwrap());
        let said = abi::encode(&reply);
        let read = part.decode_reply(&said).unwrap();
        assert_eq!(read, whole.decode_reply(&said).unwrap());
        let another = json!({"other": 1});
        assert!(whole.encode_query(&another).is_ok() & part.encode_query(&another).is_err());
    }
}

/// Reads one page as it stands, passing over its height and to the byte, and counts each run.
#[derive(Default, Serialize, Deserialize)]
struct Following {
    #[serde(skip)]
    listing: usize,
    #[serde(skip)]
    whole: usize,
    #[serde(skip)]
    kept: Vec<Task<()>>,
}

fn standings_query() -> Value {
    let path = vec!["7".to_owned()];
    labels::query(standings::QUERY, &[path], &Value::Null, 1)
}

impl View for Following {
    const NAME: &'static str = "Following";
    const CAPABILITIES: &'static [Capability] = Asking::CAPABILITIES;
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let listing = cx.keep(
            |_: &mut Following, reading| {
                let host = reading.host();
                async move {
                    let interface = read(&host, "titled").await.expect("titled's interface");
                    let read = ask_listing(&host, "titled", &interface, &standings_query()).await;
                    Ok(read.expect("a page"))
                }
            },
            |view, _, _| view.listing += 1,
        );
        let whole = cx.keep(
            |_: &mut Following, reading| {
                let host = reading.host();
                async move {
                    let interface = read(&host, "titled").await.expect("titled's interface");
                    let read = ask(&host, "titled", &interface, &standings_query()).await;
                    Ok(read.expect("a page"))
                }
            },
            |view, _, _| view.whole += 1,
        );
        self.kept = vec![listing, whole];
    }
}

impl Render for Following {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn a_page_that_differs_by_its_height_alone_runs_again_only_who_shows_the_height() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host().handle::<BlobSection>(|_| {
        Ok(Some(Sectioned {
            section: Some(schema_of::<Titled>()),
        }))
    });
    let (height, since) = (Rc::new(Cell::new(1)), Rc::new(Cell::new(1)));
    let says = (height.clone(), since.clone());
    cx.host().handle::<NamedQuery>(move |_| {
        let (height, since) = (says.0.get(), says.1.get());
        let standing = Standing {
            stage: Stage::UnderWay,
            since,
        };
        let items = vec![(vec!["7".to_owned()], Some(standing))];
        let page = Standings {
            height,
            items,
            next: None,
        };
        Ok(abi::encode(&Answered::LinkStandings(page)))
    });
    let titled = cx.host().stand::<Titled>();
    let view = cx.open::<Following>();
    cx.run_until_parked();
    let ran = || view.read(|view| (view.listing, view.whole));
    assert_eq!(ran(), (1, 1));
    height.set(2);
    titled.moved();
    cx.run_until_parked();
    assert_eq!(ran(), (1, 2), "the page lists what it did");
    since.set(2);
    titled.moved();
    cx.run_until_parked();
    assert_eq!(ran(), (2, 3), "it lists otherwise");
}

#[test]
fn where_an_answer_names_its_block_is_read_off_the_programs_own_interface() {
    /// Its page says how many there are before its height, and its glance says its words.
    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    enum Counted {
        Other(u8),
        LinkStandings {
            of: u32,
            height: u64,
            next: Option<u8>,
        },
        LinkGlances {
            said: String,
            height: u64,
        },
        LinkProgress(u64),
    }
    let mut interface = Interface::read(&schema_of::<Titled>()).unwrap();
    let place = |interface: &Interface, query| {
        let at = read_at(interface, query)?;
        Some((at.variant, at.block))
    };
    let here = place(&interface, "link_standings");
    assert_eq!(here, Some((vec![2], 1..9)));
    assert_eq!(place(&interface, "link_progress"), None);
    let counted = abi::encode(&BorshSchemaContainer::for_type::<Counted>());
    interface.schema = borsh_json::Schema::read(&counted).unwrap();
    interface.reply = Counted::declaration();
    assert_eq!(place(&interface, "link_standings"), Some((vec![1], 5..13)));
    assert_eq!(place(&interface, "link_glances"), None);
    assert_eq!(place(&interface, "link_progress"), None);
}

/// Titled as new code answers it: something stands where its page named its block.
struct Relaid;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Laid {
    Other(u8),
    LinkPreviews(u8),
    LinkStandings { since: u64, height: u64 },
}

impl ::program::Program for Relaid {
    const NAME: &'static str = "titled";
    type Op = Op;
    type Query = Asked;
    type Reply = Laid;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &::program::QueryCtx, _: Asked) -> Result<Laid, ::program::Error> {
        Ok(Laid::Other(0))
    }
}

/// Reads one page by the interface the program has as it reads, and counts each run.
#[derive(Default, Serialize, Deserialize)]
struct Outlasting {
    #[serde(skip)]
    interface: Option<Rc<Interface>>,
    #[serde(skip)]
    ran: usize,
    #[serde(skip)]
    kept: Option<Task<()>>,
}

impl Outlasting {
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.kept = Some(cx.keep(
            |view: &mut Outlasting, reading| {
                let (host, interface) = (reading.host(), view.interface.clone());
                async move {
                    let interface = interface.expect("the program's interface");
                    let read = ask_listing(&host, "titled", &interface, &standings_query()).await;
                    Ok(read.expect("a page"))
                }
            },
            |view, _, _| view.ran += 1,
        ));
    }
}

impl View for Outlasting {
    const NAME: &'static str = "Outlasting";
    const CAPABILITIES: &'static [Capability] = Asking::CAPABILITIES;
}

impl Render for Outlasting {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

#[test]
fn a_page_new_code_lays_out_otherwise_is_compared_by_where_that_code_names_its_block() {
    let mut cx = TestAppContext::new();
    let page = Standings {
        height: 1,
        items: Vec::new(),
        next: None,
    };
    let says = Rc::new(RefCell::new(abi::encode(&Answered::LinkStandings(page))));
    let said = says.clone();
    cx.host()
        .handle::<NamedQuery>(move |_| Ok(said.borrow().clone()));
    let titled = cx.host().stand::<Titled>();
    let view = cx.open::<Outlasting>();
    cx.update(&view, |view, _, cx| {
        let interface = Interface::read(&schema_of::<Titled>()).unwrap();
        view.interface = Some(Rc::new(interface));
        view.follow(cx);
    });
    cx.run_until_parked();
    let relaid = Interface::read(&schema_of::<Relaid>()).unwrap();
    cx.update(&view, |view, _, _| view.interface = Some(Rc::new(relaid)));
    let mut runs_as_it_says = |since, height| {
        *says.borrow_mut() = abi::encode(&Laid::LinkStandings { since, height });
        titled.moved();
        cx.run_until_parked();
        view.read(|view| view.ran)
    };
    assert_eq!(runs_as_it_says(1, 1), 2, "the new code's page");
    assert_eq!(runs_as_it_says(2, 1), 3, "what stands where the height did");
    assert_eq!(runs_as_it_says(2, 2), 3, "its height alone");
}
