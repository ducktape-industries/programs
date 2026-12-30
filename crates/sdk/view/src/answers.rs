//! The part of a program's view module that answers the code of other programs on this device
//! (`device.ask`): `Answers`, and `export_answers!` beside `export_view!`. The README's "Answering
//! another program" says how one is written.
use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;

use borsh::BorshDeserialize;

use crate::host::Error;
use crate::methods::{
    AnswerDevice, Capability, ConfirmDevice, DeviceAnswer, DeviceAsked, DeviceConfirm,
    WatchDeviceAsks, refusal,
};
use crate::{Context, Host, Notifier, Task};

/// What answers other programs on this device, one per program and network.
pub trait Answers: 'static + Sized {
    const NAME: &'static str;
    const CAPABILITIES: &'static [Capability] = &[Capability::Device];
    const PACK: Option<&'static crate::sentence::Pack> = None;

    fn new(host: Host) -> Self;

    fn answer(
        self: Rc<Self>,
        asked: Asked,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + 'static;
}

/// One ask of another program's code, `from` as the app knows it.
pub struct Asked {
    pub from: String,
    pub body: Vec<u8>,
    ask: u64,
    host: Host,
}

impl Asked {
    pub fn read<T: BorshDeserialize>(&self) -> Result<T, Error> {
        borsh::from_slice(&self.body).map_err(|unread| {
            Error::new(
                refusal::MALFORMED_REQUEST,
                format!("the ask does not read: {unread}"),
            )
        })
    }

    pub async fn confirm(&self, what: impl Into<String>) -> Result<bool, Error> {
        let confirm = DeviceConfirm {
            ask: self.ask,
            what: what.into(),
        };
        self.host.ask::<ConfirmDevice>(confirm).await
    }
}

/// An [`Answers`] as the host runs it: a notifier that hears `device.asks`.
#[doc(hidden)]
pub struct Answering<A: Answers> {
    answers: Rc<A>,
    open: BTreeMap<u64, Task<()>>,
}

impl<A: Answers> Notifier for Answering<A> {
    const NAME: &'static str = A::NAME;
    const CAPABILITIES: &'static [Capability] = A::CAPABILITIES;
    const PACK: Option<&'static crate::sentence::Pack> = A::PACK;

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<WatchDeviceAsks>((), |answering, asked, cx| match asked {
            Ok(DeviceAsked::Open { ask, from, body }) => {
                let host = cx.host();
                let asked = Asked {
                    from,
                    body,
                    ask,
                    host,
                };
                answering.opens(ask, asked, cx);
            }
            Ok(DeviceAsked::Closed { ask }) => {
                answering.open.remove(&ask);
            }
            Err(_) => answering.open.clear(),
        })
        .detach();
        Self {
            answers: Rc::new(A::new(cx.host())),
            open: BTreeMap::new(),
        }
    }
}

impl<A: Answers> Answering<A> {
    fn opens(&mut self, ask: u64, asked: Asked, cx: &mut Context<Self>) {
        let host = cx.host();
        let answer = self.answers.clone().answer(asked);
        let answered = cx.spawn(async move |answering, cx| {
            let answer = answer.await;
            host.notify::<AnswerDevice>(DeviceAnswer { ask, answer });
            _ = answering.update(cx, |answering, _| answering.open.remove(&ask));
        });
        self.open.insert(ask, answered);
    }
}

#[macro_export]
macro_rules! export_answers {
    ($answers:ty) => {
        const ANSWERS_MANIFEST_LEN: usize =
            $crate::Manifested::of_notifier::<$crate::Answering<$answers>>().encoded_len();

        #[cfg_attr(
            target_arch = "wasm32",
            unsafe(link_section = "ducktape.answers.manifest")
        )]
        #[used]
        static ANSWERS_MANIFEST: [u8; ANSWERS_MANIFEST_LEN] =
            $crate::Manifested::of_notifier::<$crate::Answering<$answers>>().bytes();

        #[cfg(target_arch = "wasm32")]
        mod answers_exports {
            use super::*;

            #[unsafe(export_name = "answers_init")]
            extern "C" fn answers_init() {
                $crate::exports::notifier_init::<$crate::Answering<$answers>>()
            }

            #[unsafe(export_name = "answers_tick")]
            extern "C" fn answers_tick(ptr: u32, len: u32) -> u64 {
                $crate::exports::notifier_tick::<$crate::Answering<$answers>>(ptr, len)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{Answering, Answers, Asked};
    use crate::prelude::*;
    use crate::testing::TestAnswers;
    use crate::{Host, Manifested};

    /// Gives a letter to the program it came from, and to another once the person said yes.
    struct Letters;
    impl Answers for Letters {
        const NAME: &'static str = "Letters";
        fn new(_: Host) -> Self {
            Letters
        }
        async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, Error> {
            let letter: u32 = asked.read()?;
            let may_have = match asked.from == "acme/letters" {
                true => true,
                false => asked.confirm(format!("letter {letter}")).await?,
            };
            if !may_have {
                return Err(Error::new("not_allowed", "the person said no"));
            }
            Ok(vec![letter as u8])
        }
    }

    #[test]
    fn an_ask_gets_what_the_program_gives_the_one_that_asks() {
        let mut letters = TestAnswers::<Letters>::new();
        letters.start();
        let ours = letters.ask("acme/letters", &7u32);
        assert_eq!(letters.answer(ours), Some(Ok(vec![7])));
        assert!(letters.host().requests::<ConfirmDevice>().is_empty());

        let unread = letters.ask("acme/letters", &7u8);
        let refused = letters.answer(unread).unwrap().unwrap_err();
        assert_eq!(refused.code, refusal::MALFORMED_REQUEST);
    }

    #[test]
    fn another_program_gets_it_once_the_person_said_yes_on_a_card_that_names_it() {
        for yes in [true, false] {
            let mut letters = TestAnswers::<Letters>::new();
            letters.host().handle::<ConfirmDevice>(move |_| Ok(yes));
            letters.start();
            let ask = letters.ask("acme/clock", &7u32);
            let cards = letters.host().requests::<ConfirmDevice>();
            assert_eq!(cards.len(), 1);
            assert_eq!((cards[0].ask, &*cards[0].what), (ask, "letter 7"));
            let said_no = Error::new("not_allowed", "the person said no");
            let expected = yes.then(|| vec![7]).ok_or(said_no);
            assert_eq!(letters.answer(ask), Some(expected));
        }
    }

    #[test]
    fn an_ask_its_asker_let_go_of_is_dropped_where_it_waits_and_others_go_on() {
        let mut letters = TestAnswers::<Letters>::new();
        letters.host().handle_or_hold::<ConfirmDevice>(|_| None);
        letters.start();
        let left = letters.ask("acme/clock", &7u32);
        let kept = letters.ask("acme/clock", &8u32);
        letters.let_go(left);
        letters.host().handle::<ConfirmDevice>(|_| Ok(true));
        letters.host().answer_held::<ConfirmDevice>();
        letters.run_until_parked();
        assert_eq!(letters.answer(left), None);
        assert_eq!(letters.answer(kept), Some(Ok(vec![8])));
    }

    #[test]
    fn its_manifest_reads_as_a_notifiers() {
        const LEN: usize = Manifested::of_notifier::<Answering<Letters>>().encoded_len();
        let bytes: [u8; LEN] = Manifested::of_notifier::<Answering<Letters>>().bytes();
        let text = std::str::from_utf8(&bytes).unwrap();
        let manifest = crate::wire::manifest::Manifest::parse(text).unwrap();
        assert_eq!(manifest.name, "Letters");
        assert_eq!(manifest.capabilities, [Capability::Device]);
    }
}
