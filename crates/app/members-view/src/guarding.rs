//! Approving only once the reader was checked: how this device checks them, which keys of their account sign
//! only then (`Guards`), turning that on beside a way back, and a device that asks to be one of them.
use approvals_trait::{Target, ToSign, act::AskToSign};
use identity_contract::Op;
use identity_role::{AccountNumber, Key, PageRequest, ask, is_a_passkey};
use program::abi::open::Open;
use view::host::Ended;
use view::prelude::*;

use crate::approvals::Press;
use crate::{Members, Page, words};

const RECOVERY_WORDS: &str = "recovery-words";

#[derive(Default)]
pub(crate) struct Guarding {
    pub(crate) here: GuardHere,
    /// Every key of the reader's account.
    keys: Reread<Vec<Key>>,
    guards: Reread<Vec<Key>>,
    /// The keys of the account that words on paper hold, as each said itself (`RecoveryKeys`).
    words: Reread<Vec<Vec<u8>>>,
    /// Whether a computer of the reader's approves changes to the network for them by its own key, which it
    /// no longer may from the first guard on.
    a_computer_approves: Reread<bool>,
    is_asked: bool,
}

/// How approving stands for the reader, on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// No key of theirs asks for them first. This device would, and `has_a_way_back` says whether another
    /// key besides it does, so that losing this device isn't the end of their approving.
    Off {
        check: PersonCheck,
        has_a_way_back: bool,
    },
    On(PersonCheck),
    /// Others of their keys do. This device can and isn't one of them.
    Beside(PersonCheck),
    /// Others do, and nothing here can.
    Elsewhere,
}

impl Guarding {
    /// This device's, with nobody read on it yet.
    pub(crate) fn kept(&mut self) -> Self {
        Self {
            here: std::mem::take(&mut self.here),
            ..Self::default()
        }
    }

    pub(crate) fn guards(&self) -> &[Key] {
        self.guards.ready().map(Vec::as_slice).unwrap_or_default()
    }

    /// Whether this device asked to be one of the keys, and one of those has yet to approve it.
    pub(crate) fn is_asked(&self) -> bool {
        self.is_asked
    }

    pub(crate) fn is_here(&self, guard: &Key) -> bool {
        let is_a_passkey = is_a_passkey(guard.scheme, guard.label.as_deref());
        self.here.signs_with(&guard.key, is_a_passkey)
    }

    /// Whether words on paper hold `key`.
    pub(crate) fn is_words(&self, key: &Key) -> bool {
        let words = self.words.ready();
        words.is_some_and(|words| words.contains(&key.key))
    }

    pub(crate) fn a_computer_approves(&self) -> bool {
        self.a_computer_approves.ready() == Some(&true)
    }

    /// `None` where the network's identity has no guards, and where nothing asks for the reader and nothing
    /// here could.
    pub(crate) fn stage(&self) -> Option<Stage> {
        let guards = self.guards.ready()?;
        let check = self.here.check;
        if guards.is_empty() {
            return self.off(check?);
        }
        let is_one = guards.iter().any(|guard| self.is_here(guard));
        Some(match check {
            Some(check) if is_one => Stage::On(check),
            None | Some(PersonCheck::Passkey) => Stage::Elsewhere,
            Some(check) => Stage::Beside(check),
        })
    }

    /// A browser checks its person by a passkey of the account alone, which is then no way back from itself.
    fn off(&self, check: PersonCheck) -> Option<Stage> {
        let ways = self.ways_back()?.len();
        let signs_itself = match check {
            PersonCheck::Passkey => {
                let mut keys = self.keys.ready()?.iter();
                keys.find(|key| is_a_passkey(key.scheme, key.label.as_deref()))?;
                1
            }
            PersonCheck::Face | PersonCheck::Finger => 0,
        };
        let has_a_way_back = ways > signs_itself;
        Some(Stage::Off {
            check,
            has_a_way_back,
        })
    }

    /// The keys of the account that ask for the reader without this device: their recovery words and
    /// passkeys. `None` until it is known which keys words hold.
    fn ways_back(&self) -> Option<Vec<Vec<u8>>> {
        let words = self.words.ready()?;
        let is_a_way_back = |key: &&Key| {
            let is_a_passkey = is_a_passkey(key.scheme, key.label.as_deref());
            is_a_passkey | words.contains(&key.key)
        };
        let ways = self.keys.ready()?.iter().filter(is_a_way_back);
        Some(ways.map(|key| key.key.clone()).collect())
    }

    /// The op that makes this device's key and those `beside` it guards. The device makes its key where it
    /// has none on the account yet; a browser has none of its own and signs with a passkey.
    fn this_guard(
        &self,
        beside: Vec<Vec<u8>>,
        host: Host,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + 'static + use<> {
        let mine = self.here.key.clone();
        let keys = self.keys.ready().map(Vec::as_slice).unwrap_or_default();
        let held = mine.filter(|mine| keys.iter().any(|key| key.key == *mine));
        let has_none = self.here.check == Some(PersonCheck::Passkey);
        async move {
            match held {
                None if !has_none => host.ask::<NewGuard>(beside).await,
                held => Ok(guards(held.into_iter().chain(beside), true)),
            }
        }
    }
}

impl Members {
    /// Reads what the guards of `account` stand on, and rests it for none.
    pub(crate) fn read_guards(&mut self, account: Option<AccountNumber>, cx: &mut Context<Self>) {
        let guarding = &mut self.guarding;
        guarding.keys = Reread::default();
        guarding.guards = Reread::default();
        guarding.words = Reread::default();
        guarding.a_computer_approves = Reread::default();
        let Some(account) = account else {
            return;
        };
        let page = PageRequest::default();
        cx.stand(
            self,
            |view| &mut view.guarding.keys,
            ask::Get { number: account },
            |account| {
                account
                    .map(|account| account.keys().to_vec())
                    .unwrap_or_default()
            },
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.guarding.guards,
            ask::Guards {
                account,
                page: page.clone(),
            },
            |guards| guards.items,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.guarding.words,
            ask::RecoveryKeys { account, page },
            |words| words.items.into_iter().map(|words| words.key).collect(),
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.guarding.a_computer_approves,
            validators_role::ask::Voters,
            move |voters| {
                let mut voters = voters.iter().filter_map(Open::read);
                voters.any(|voter| voter.votes == Some(account))
            },
            |_, _| {},
        );
    }

    /// One op, since from the first guard on the key that signs this can name no other.
    pub(crate) fn turn_guards_on(&mut self, cx: &mut Context<Self>) {
        let Some(Stage::Off {
            has_a_way_back: true,
            ..
        }) = self.guarding.stage()
        else {
            return;
        };
        let host = cx.host();
        let beside = self.guarding.ways_back().unwrap_or_default();
        let all = self.guarding.this_guard(beside, host.clone());
        let turned = async move {
            match all.await {
                Ok(op) => sent(host, op).await,
                Err(refusal) => Ended::Unsent(refusal),
            }
        };
        self.send_acting(Press::Guards, turned, |_| {}, cx);
    }

    pub(crate) fn turn_guards_off(&mut self, cx: &mut Context<Self>) {
        let all = self.guarding.guards().iter().map(|guard| guard.key.clone());
        let turned = sent(cx.host(), guards(all, false));
        self.send_acting(Press::Guards, turned, |_| {}, cx);
    }

    /// Asks the reader, where they can approve, to let this device do so too.
    pub(crate) fn ask_to_guard_here(&mut self, cx: &mut Context<Self>) {
        let Some((me, from)) = self.me.zip(self.link_to(Page::Approvals)) else {
            return;
        };
        let host = cx.host();
        let mine = self.guarding.this_guard(Vec::new(), host.clone());
        let asked = async move {
            let op = match mine.await {
                Ok(op) => op,
                Err(refusal) => return Ended::Unsent(refusal),
            };
            let why = words::let_this_device_approve(&op);
            let program = identity_contract::PROGRAM.into();
            let to_sign = ToSign {
                target: Target::Op { program, op },
                why,
                signers: vec![me],
                from,
            };
            host.act(AskToSign(to_sign)).await
        };
        let landed = |view: &mut Self| view.guarding.is_asked = true;
        self.send_acting(Press::Guards, asked, landed, cx);
    }

    pub(crate) fn make_recovery_words(&mut self, cx: &mut Context<Self>) {
        let page = Place::Page(RECOVERY_WORDS.to_owned());
        cx.host().notify::<HostShow>(page);
    }

    /// Whether words on paper are one of the keys that ask for the reader, so that they can let a device in.
    pub(crate) fn words_approve(&self) -> bool {
        let guards = self.guarding.guards();
        guards.iter().any(|guard| self.guarding.is_words(guard))
    }

    /// Opens the app's own page for the words, which no view may see.
    pub(crate) fn approve_here_by_words(&mut self, cx: &mut Context<Self>) {
        let page = Place::Page(Place::APPROVE_HERE.to_owned());
        cx.host().notify::<HostShow>(page);
    }
}

fn guards(keys: impl IntoIterator<Item = Vec<u8>>, guards: bool) -> Vec<u8> {
    let keys = keys.into_iter().collect();
    program::abi::encode(&Op::SetGuards { keys, guards })
}

async fn sent(host: Host, body: Vec<u8>) -> Ended {
    let target = identity_contract::PROGRAM;
    let op = Call {
        target: target.to_owned(),
        body,
    };
    let answer = host.ask::<NamedSubmit>(op).await;
    host.ended(target, answer).await
}
