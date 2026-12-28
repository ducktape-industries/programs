//! This device's MLS member of chat's sealed rooms, as chat-sealed's `Holder`: the app host keeps it,
//! and the view signs, sends and sees its ops land.
use chat_sealed::Holder;
use conversations_contract::Op;
use conversations_sealed::{Sent, Words};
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
        let no_answer = says!("no answer came back", "응답이 없습니다");
        conversations_sealed::submit(host, op, &words::NO_BLOCK, no_answer).await
    }

    async fn landed<T>(
        host: &Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        conversations_sealed::landed(host, op, shown).await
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
                    program: ::conversations_contract::PROGRAM.into(),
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
            .handle::<Submit<::conversations_contract::Contract>>(|_| {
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
                let op = Op::PublishKeyPackages {
                    program: chat_contract::PROGRAM.into(),
                    key_packages: Vec::new(),
                    last_resort: None,
                };
                let sent = match Rooms::submit(&host, op).await {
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
