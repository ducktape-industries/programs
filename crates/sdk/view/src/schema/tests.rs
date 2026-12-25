//! Many readers of one program's interface on an empty store, as op cards settling together are:
//! one read of its schema section serves them all, and a refused read is asked again by the next
//! reader. And a program asked by its interface alone.
use std::cell::Cell;
use std::rc::Rc;

use ::store::glance::{self, Glance, GlanceMark, Glances};
use ::store::labels::{self, Labels};
use abi::open::Open;
use borsh_json::Interface;
use serde::{Deserialize, Serialize};

use serde_json::{Value, json};

use super::{Unanswered, ask, only, read};
use crate::labels::tests::{Answered, Plain, Titled, schema_of};
use crate::methods::{BlobSection, Capability, NamedQuery, Query as Ask, Sectioned};
use crate::testing::TestAppContext;
use crate::{Context, Entity, IntoElement, Render, View, Window};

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
