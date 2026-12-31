//! This device's MLS member of chat's sealed rooms, as conversations-sealed's `Holder`: the app
//! host keeps it, and the view signs, sends and sees its ops land.
use conversations_sealed::{Holder, Op, Sent, Unlanded, Words};
use mls_view::mls_keys;
use view::prelude::*;

use crate::words;

/// The app host holds this device's member and sends its ops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InApp;

pub(crate) type Rooms = chat_sealed::Rooms<InApp>;
pub(crate) type Slot = chat_sealed::Slot<InApp>;

impl Holder for InApp {
    type Host = Host;
    type Kept = mls_keys::Hosted;
    type Keys<'a> = mls_keys::Asked<mls_keys::Hosted>;

    fn words() -> Words {
        Words {
            unopened: words::SEALED_UNOPENED.said(),
            waits: words::SEAL_WAITS.said(),
            not_live: words::DEVICE_NOT_LIVE.said(),
            not_landed: words::SEAL_NOT_LANDED.said(),
        }
    }

    async fn open(host: &Host, _chain: Vec<u8>, _account: u64) -> Result<mls_keys::Hosted, Error> {
        mls_keys::Hosted::open(host, chat_contract::PROGRAM).await
    }

    fn keys<'a>(_host: &'a Host, kept: &'a mls_keys::Hosted) -> mls_keys::Asked<mls_keys::Hosted> {
        mls_keys::Asked(kept.clone())
    }

    async fn submit(host: &Host, op: Op) -> Sent {
        let no_answer = say!(no_answer_came_back);
        conversations_sealed::submit(host, op, &words::NO_BLOCK, no_answer).await
    }

    async fn landed<T>(
        host: &Host,
        ops: Vec<Op>,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Unlanded> {
        conversations_sealed::landed(host, ops, say!(no_answer_came_back), shown).await
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use conversations_sealed::Client;
    use serde::{Deserialize, Serialize};
    use view::testing::TestAppContext;

    use super::*;

    #[derive(Default, Serialize, Deserialize)]
    struct Sender {}

    impl View for Sender {
        const NAME: &'static str = "Sender";
        const CAPABILITIES: &'static [Capability] =
            &[Capability::Chain, Capability::Program, Capability::Op];
    }

    impl Render for Sender {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn carried(outcome: Outcome) -> Located {
        Located {
            tx: Tx {
                receipt: Some(Receipt {
                    program: ::conversations::PROGRAM.into(),
                    outcome,
                    events: Vec::new(),
                    nested: Vec::new(),
                }),
                ..Tx::default()
            },
            ..Located::default()
        }
    }

    fn sent_in_doubt(found: Option<Located>) -> String {
        let mut cx = TestAppContext::new();
        let _ = cx.host().stream::<ChainHeads>();
        let _ = cx.host().stream::<NamedChanges>();
        cx.host().handle::<ChainTx>(|_| Ok(None));
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(|_| {
                Ok(Submitted::InDoubt {
                    frame: [3; 32],
                    until: 9,
                })
            });
        let sender = cx.open::<Sender>();
        let told = Rc::new(RefCell::new(None));
        let heard = told.clone();
        cx.update(&sender, |_, _, cx| {
            let host = cx.host();
            cx.spawn(async move |_, _| {
                let sent = match Rooms::submit(&host, an_op()).await {
                    Sent::Taken => "taken".to_owned(),
                    Sent::Refused(refusal) => format!("refused: {}", refusal.message),
                    Sent::Unknown(error) => format!("unknown: {}", error.message),
                };
                heard.replace(Some(sent));
            })
            .detach();
        });
        cx.run_until_parked();
        assert_eq!(*told.borrow(), None, "a block may yet carry it");
        cx.host().handle::<ChainTx>(move |_| Ok(found.clone()));
        let head = Head {
            height: 10,
            ..Head::default()
        };
        cx.host().stream::<ChainHeads>().send(head);
        cx.run_until_parked();
        told.take().expect("how it ended is told")
    }

    fn an_op() -> Op {
        Op::PublishKeyPackages {
            program: chat_contract::PROGRAM.into(),
            key_packages: Vec::new(),
            last_resort: None,
        }
    }

    /// How ops end that the app answers so, with a block past the last that may carry them where that is
    /// waited for, and where what they do shows or does not.
    fn landed_as(answer: Result<Submitted, Error>, shows: bool) -> Result<Option<()>, Unlanded> {
        let mut cx = TestAppContext::new();
        let _ = cx.host().stream::<ChainHeads>();
        let _ = cx.host().stream::<NamedChanges>();
        cx.host().handle::<ChainTx>(|_| Ok(None));
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(move |_| answer.clone());
        let sender = cx.open::<Sender>();
        let told = Rc::new(RefCell::new(None));
        let heard = told.clone();
        cx.update(&sender, |_, _, cx| {
            let host = cx.host();
            cx.spawn(async move |_, _| {
                let shown = async || Ok(shows.then_some(()));
                heard.replace(Some(Rooms::landed(&host, vec![an_op()], shown).await));
            })
            .detach();
        });
        cx.run_until_parked();
        if told.borrow().is_none() {
            let head = Head {
                height: 10,
                ..Head::default()
            };
            cx.host().stream::<ChainHeads>().send(head);
            cx.run_until_parked();
        }
        told.take().expect("how it ended is told")
    }

    #[test]
    fn a_groups_op_counts_as_refused_only_where_no_block_can_carry_it_any_more() {
        let (frame, until) = ([3; 32], 9);
        let output = Vec::new();
        let applied = Submitted::Applied {
            frame,
            until,
            output,
        };
        assert_eq!(landed_as(Ok(applied), true), Ok(Some(())));
        let refusal = Error::new("wrong_state", "the room is archived");
        let refused = Submitted::Refused {
            frame,
            until,
            refusal: refusal.clone(),
        };
        let was_refused = Err(Unlanded::Refused(refusal));
        assert_eq!(landed_as(Ok(refused), false), was_refused);
        let in_doubt = Submitted::InDoubt { frame, until };
        assert_eq!(landed_as(Ok(in_doubt), false), Ok(None));
        let cut_off = || {
            Err(Error::new(
                view::methods::refusal::NODE_FAILED,
                "the line went down",
            ))
        };
        assert_eq!(landed_as(cut_off(), true), Ok(Some(())));
        let ended = landed_as(cut_off(), false);
        assert!(matches!(ended, Err(Unlanded::Unanswered(_))), "{ended:?}");
    }

    #[test]
    fn a_message_of_another_network_goes_there_by_the_id_chat_copied_it_from() {
        for chat in ["chat", chat_contract::PROGRAM] {
            for there in ["m1", "answer-7", "chat:joined:7"] {
                let copy = chat_contract::copy_id(chat, 5, there);
                assert_eq!(Rooms::id_there(&copy), Some(there), "{copy}");
            }
        }
        for written_here in ["m1", "chat:joined-7", "chat:05:m1"] {
            assert_eq!(Rooms::id_there(written_here), None, "{written_here}");
        }
    }

    #[test]
    fn a_sealed_op_in_doubt_ends_as_the_block_that_carried_it_says() {
        let applied = Outcome::Applied { output: Vec::new() };
        let refusal = Error::new("wrong_state", "the room is archived");
        assert_eq!(sent_in_doubt(Some(carried(applied))), "taken");
        assert_eq!(
            sent_in_doubt(Some(carried(Outcome::Rejected(refusal)))),
            "refused: the room is archived"
        );
        assert_eq!(
            sent_in_doubt(None),
            format!("unknown: {}", words::NO_BLOCK.said())
        );
    }
}
