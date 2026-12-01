//! Many readers of one program's interface on an empty store, as op cards settling together are:
//! one fetch of its code serves them all, and a refused fetch is asked again by the next reader.
use std::cell::Cell;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::read;
use crate::labels::tests::{Plain, module_of};
use crate::methods::{BlobGet, Capability, Query as Ask};
use crate::testing::TestAppContext;
use crate::{Context, IntoElement, Render, View, Window};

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

fn host_with_plain(cx: &mut TestAppContext) {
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

#[test]
fn readers_settling_together_on_an_empty_store_fetch_the_code_once() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    cx.host().never::<BlobGet>();
    let view = cx.open::<Cards>();
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<BlobGet>().len(),
        1,
        "every reader waits on the one fetch in flight"
    );
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(module_of::<Plain>())));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read, vec![true; READERS]));
    assert_eq!(cx.host().requests::<BlobGet>().len(), 1);
}

#[test]
fn a_refused_fetch_fails_its_readers_and_the_next_reader_asks_again() {
    let mut cx = TestAppContext::new();
    host_with_plain(&mut cx);
    let refusing = Rc::new(Cell::new(true));
    let refused = refusing.clone();
    cx.host().handle::<BlobGet>(move |_| match refused.get() {
        true => Err(crate::host::Error {
            code: ::error::code::UNSUPPORTED.into(),
            message: "the node is away".into(),
        }),
        false => Ok(Some(module_of::<Plain>())),
    });
    let view = cx.open::<Cards>();
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read, vec![false; READERS]));
    assert_eq!(cx.host().requests::<BlobGet>().len(), 1);
    refusing.set(false);
    cx.update(&view, |cards, _, cx| cards.read_every_card(cx));
    cx.run_until_parked();
    view.read(|cards| assert_eq!(cards.read[READERS..], [true; READERS]));
    assert_eq!(cx.host().requests::<BlobGet>().len(), 2);
}
