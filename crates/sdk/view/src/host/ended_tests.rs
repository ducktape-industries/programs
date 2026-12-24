//! How a sent op ended, told once: as the host answered it, and one in doubt as the block that
//! carried it says, or that none can carry it any more.
use serde::{Deserialize, Serialize};

use super::{Ended, Error};
use crate::methods::{
    Capability, ChainHeads, ChainTx, Head, Located, NamedChanges, Outcome, Receipt, Submitted, Tx,
    refusal,
};
use crate::testing::TestAppContext;
use crate::{Context, Entity, IntoElement, Render, View, Window};

const FRAME: [u8; 32] = [3; 32];
const UNTIL: u64 = 9;

#[derive(Default, Serialize, Deserialize)]
struct Sender {
    #[serde(skip)]
    ended: Option<Ended>,
}

impl View for Sender {
    const NAME: &'static str = "Sender";
    const CAPABILITIES: &'static [Capability] = &[Capability::Chain, Capability::Program];
}

impl Render for Sender {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div()
    }
}

fn told(
    cx: &mut TestAppContext,
    sender: &Entity<Sender>,
    answer: Result<Submitted, Error>,
) -> Option<Ended> {
    cx.update(sender, |_, _, cx| {
        let host = cx.host();
        cx.spawn(async move |sender, cx| {
            let ended = host.ended("shop", answer).await;
            let _ = sender.update(cx, |sender, cx| {
                sender.ended = Some(ended);
                cx.notify();
            });
        })
        .detach();
    });
    cx.run_until_parked();
    sender.read(|sender| sender.ended.clone())
}

fn opened() -> (TestAppContext, Entity<Sender>) {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stream::<ChainHeads>();
    let _ = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    let sender = cx.open::<Sender>();
    (cx, sender)
}

fn carried(outcome: Outcome) -> Located {
    Located {
        tx: Tx {
            hash: FRAME,
            receipt: Some(Receipt {
                program: "shop".into(),
                outcome,
                events: Vec::new(),
                nested: Vec::new(),
            }),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn past_its_last_height(cx: &mut TestAppContext) {
    cx.host().stream::<ChainHeads>().send(Head {
        height: UNTIL + 1,
        ..Head::default()
    });
    cx.run_until_parked();
}

#[test]
fn an_answer_that_says_how_it_ended_is_told_at_once_and_nothing_is_asked() {
    let closed = Error::new("wrong_state", "The shop is closed.");
    let (frame, until, output) = (FRAME, UNTIL, vec![7]);
    let sold_out = || Error::new(refusal::CONSENT_REFUSED, "You cancelled it.");
    let answers = [
        (
            Ok(Submitted::Applied {
                frame,
                until,
                output: output.clone(),
            }),
            Ended::Applied(output),
        ),
        (
            Ok(Submitted::Refused {
                frame,
                until,
                refusal: closed.clone(),
            }),
            Ended::Refused(closed),
        ),
        (Err(sold_out()), Ended::Unsent(sold_out())),
        (
            Err(Error::new(refusal::REQUEST_CLOSED, "the host went away")),
            Ended::Unknown,
        ),
        (Ok(Submitted::InDoubt { frame, until: 0 }), Ended::Unknown),
    ];
    for (answer, ended) in answers {
        let (mut cx, sender) = opened();
        assert_eq!(told(&mut cx, &sender, answer), Some(ended));
        assert!(cx.host().requests::<ChainTx>().is_empty());
    }
}

#[test]
fn one_in_doubt_ends_as_its_receipt_says_or_is_lost_once_no_block_can_carry_it() {
    let refused = Error::new("wrong_state", "The shop is closed.");
    let ends = [
        (
            Some(carried(Outcome::Applied { output: vec![7] })),
            Ended::Applied(vec![7]),
        ),
        (
            Some(carried(Outcome::Rejected(refused.clone()))),
            Ended::Refused(refused),
        ),
        (None, Ended::Lost),
    ];
    for (found, ended) in ends {
        let (mut cx, sender) = opened();
        let in_doubt = Ok(Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        });
        assert_eq!(
            told(&mut cx, &sender, in_doubt),
            None,
            "a block may yet carry it"
        );
        cx.host().handle::<ChainTx>(move |_| Ok(found.clone()));
        past_its_last_height(&mut cx);
        assert_eq!(sender.read(|sender| sender.ended.clone()), Some(ended));
    }
}
