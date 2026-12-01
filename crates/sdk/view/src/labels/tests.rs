//! Labels against a fake host whose programs answer by their own schemas: a program's own labels,
//! a program with no link_previews read as its program and path, and a read that fails.
use std::cell::Cell;
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use super::Labels;
use crate::methods::{BlobGet, Call, Capability, NamedQuery, Query as Ask};
use crate::testing::TestAppContext;
use crate::{Context, IntoElement, Render, View, Window};

const CHAIN: &str = "testnet#0a1b2c3d";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Op {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    Other(u8),
    LinkPreviews(::store::labels::LinkPreviews),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answered {
    Other(u8),
    LinkPreviews(::store::labels::Labels),
}

struct Titled;

impl ::program::Program for Titled {
    const NAME: &'static str = "titled";
    type Op = Op;
    type Query = Asked;
    type Reply = Answered;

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

    fn query(_: &::program::QueryCtx, asked: u8) -> Result<u8, ::program::Error> {
        Ok(asked)
    }
}

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

pub(crate) fn module_of<P: ::program::Program>() -> Vec<u8>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let schema = borsh::to_vec(&::program::schema::interface::<P>()).unwrap();
    let name = ::program::schema::SECTION.as_bytes();
    let mut payload = leb(name.len());
    payload.extend(name);
    payload.extend(schema);
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    module.push(0);
    module.extend(leb(payload.len()));
    module.extend(payload);
    module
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
            .show(CHAIN, shown(), 1, cx, |view: &mut Linked| &mut view.labels);
    }
}

impl Render for Linked {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn host_with_programs(cx: &mut TestAppContext, titled_answers: Rc<Cell<bool>>) {
    cx.host()
        .handle::<Ask<programs_contract::Contract>>(|query| {
            let programs_contract::Query::Program(name) = query else {
                panic!("a program lookup")
            };
            let code = match name.as_str() {
                "titled" => Some(1),
                "plain" => Some(2),
                _ => None,
            };
            Ok(programs_contract::Reply::Program {
                height: 1,
                entry: code.map(|code| programs_contract::Entry {
                    code: abi::BlobId::Sha256([code; 32]),
                    program: name,
                    params: vec![],
                }),
            })
        });
    cx.host().handle::<BlobGet>(|id| {
        let titled = id.contains(&abi::hex(&[1u8; 32]));
        Ok(Some(match titled {
            true => module_of::<Titled>(),
            false => module_of::<Plain>(),
        }))
    });
    cx.host().handle::<NamedQuery>(move |call: Call| {
        assert_eq!(call.target, "titled", "only titled answers link_previews");
        if !titled_answers.get() {
            return Err(crate::host::Error {
                code: ::error::code::UNSUPPORTED.into(),
                message: "the node is away".into(),
            });
        }
        let Asked::LinkPreviews(ask) = abi::decode(&call.body).unwrap() else {
            panic!("link_previews")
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
        assert_eq!(
            labels.label(&link("plain", &["a", "b"])),
            Some("plain · a/b")
        );
        assert_eq!(labels.label(&link("gone", &["1"])), None);
        let elsewhere = ducklink::mint("elsewhere#0a1b2c3e", "titled", &["7"]).unwrap();
        assert_eq!(labels.label(&elsewhere), None);
        assert_eq!(labels.by_link().len(), 2);
    });

    let mut cx = TestAppContext::new();
    let titled_answers = Rc::new(Cell::new(false));
    host_with_programs(&mut cx, titled_answers);
    let view = cx.open::<Linked>();
    cx.run_until_parked();
    view.read(|linked| {
        assert_eq!(linked.labels.label(&link("titled", &["7"])), None);
        assert_eq!(
            linked.labels.label(&link("plain", &["a", "b"])),
            Some("plain · a/b")
        );
    });
}
