//! Approving only once the reader was checked: how this device checks them, which keys of their account sign
//! only then (identity's `Guards`), turning that on beside a way back, and a device that asks to be one of them.
use approvals_trait::{ToSign, act::AskToSign};
use identity_contract::view::Removal;
use identity_contract::{Key, Op, PageRequest, ask, is_a_passkey};
use view::host::Ended;
use view::prelude::*;

use crate::Settings;
use crate::queries::{self, Seat};
use crate::words;

const RECOVERY_WORDS: &str = "recovery-words";
const RIDES: &str = "programs";
const APPROVALS: &str = "approvals";

#[derive(Default)]
pub(crate) struct Guarding {
    pub(crate) here: GuardHere,
    guards: Reread<Vec<Key>>,
    /// The keys of the account that words on paper hold, as each said itself (identity's `RecoveryKeys`).
    words: Reread<Vec<Vec<u8>>>,
    out: Option<Task<()>>,
    refused: Option<String>,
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
    pub(crate) fn kept(&mut self) -> Self {
        Self {
            here: std::mem::take(&mut self.here),
            ..Self::default()
        }
    }

    pub(crate) fn guards(&self) -> &[Key] {
        self.guards.ready().map(Vec::as_slice).unwrap_or_default()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some()
    }

    pub(crate) fn problem(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// Whether this device asked to be one of the keys, and one of those has yet to approve it.
    pub(crate) fn is_asked(&self) -> bool {
        self.is_asked
    }

    pub(crate) fn is_here(&self, guard: &Key) -> bool {
        let is_a_passkey = is_a_passkey(guard.scheme, guard.label.as_deref());
        self.here.signs_with(&guard.key, is_a_passkey)
    }
}

impl Settings {
    pub(crate) fn read_guards(&mut self, cx: &mut Context<Self>) {
        self.guarding = self.guarding.kept();
        let Some(account) = self.session.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.guarding.guards,
            ask::Guards {
                account,
                page: PageRequest::default(),
            },
            |guards| guards.items,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.guarding.words,
            ask::RecoveryKeys {
                account,
                page: PageRequest::default(),
            },
            |words| words.items.into_iter().map(|words| words.key).collect(),
            |_, _| {},
        );
    }

    /// What Remove does to a key of the reader's. While some of their keys ask for them first, one of
    /// those signs it: this device's, or else the one the app sends them to.
    pub(crate) fn removal_of(&self, removed: &queries::Key) -> Removal {
        let Some(Some(Seat::Account(account))) = self.account.ready() else {
            return Removal::Kept;
        };
        let guards = self.guarding.guards();
        let mine = guards.iter().find(|guard| self.guarding.is_here(guard));
        match (guards, mine) {
            ([], _) => {
                let signer = design::unhex(&self.session.signer).unwrap_or_default();
                account.removal(guards, &signer, removed)
            }
            (_, Some(mine)) => account.removal(guards, &mine.key, removed),
            (_, None) => Removal::Now,
        }
    }

    /// `None` where it isn't the reader's to say, where the network's identity has no guards, and where
    /// nothing asks for them and nothing here could.
    pub(crate) fn guarding_stage(&self) -> Option<Stage> {
        self.person()?;
        let guards = self.guarding.guards.ready()?;
        let check = self.guarding.here.check;
        if guards.is_empty() {
            let check = check?;
            let ways = self.ways_back()?.len();
            return match check {
                PersonCheck::Passkey => self.has_a_passkey().then_some(Stage::Off {
                    check,
                    has_a_way_back: ways > 1,
                }),
                PersonCheck::Face | PersonCheck::Finger => Some(Stage::Off {
                    check,
                    has_a_way_back: ways > 0,
                }),
            };
        }
        let is_one = guards.iter().any(|guard| self.guarding.is_here(guard));
        Some(match check {
            Some(check) if is_one => Stage::On(check),
            None | Some(PersonCheck::Passkey) => Stage::Elsewhere,
            Some(check) => Stage::Beside(check),
        })
    }

    /// The keys of the account that ask for the reader without this device: their recovery words and
    /// passkeys. `None` until it is known which keys words hold.
    fn ways_back(&self) -> Option<Vec<Vec<u8>>> {
        let words = self.guarding.words.ready()?;
        let is_a_way_back = |key: &&queries::Key| key.is_a_passkey() || words.contains(&key.key);
        let ways = self.person()?.keys.iter().filter(is_a_way_back);
        Some(ways.map(|key| key.key.clone()).collect())
    }

    /// Whether the account holds a passkey, which is all that a browser checks its person by.
    fn has_a_passkey(&self) -> bool {
        let keys = self.person().map(|person| person.keys.as_slice());
        keys.unwrap_or_default()
            .iter()
            .any(queries::Key::is_a_passkey)
    }

    /// The op that makes this device's key and those `beside` it guards. The device makes its key where it
    /// has none on the account yet; a browser has none of its own and signs with a passkey.
    fn this_guard(
        &self,
        beside: Vec<Vec<u8>>,
        host: Host,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + 'static + use<> {
        let mine = self.guarding.here.key.clone();
        let held = mine.filter(|mine| {
            let keys = self.person().map(|person| person.keys.as_slice());
            keys.unwrap_or_default().iter().any(|key| key.key == *mine)
        });
        let has_none = self.guarding.here.check == Some(PersonCheck::Passkey);
        async move {
            match held {
                None if !has_none => host.ask::<NewGuard>(beside).await,
                held => Ok(guards(held.into_iter().chain(beside), true)),
            }
        }
    }

    /// One op, since from the first guard on the key that signs this can name no other.
    pub(crate) fn turn_guarding_on(&mut self, cx: &mut Context<Self>) {
        let Some(Stage::Off {
            has_a_way_back: true,
            ..
        }) = self.guarding_stage()
        else {
            return;
        };
        let host = cx.host();
        let all = self.this_guard(self.ways_back().unwrap_or_default(), host.clone());
        let turned = async move {
            match all.await {
                Ok(op) => sent(host, op).await,
                Err(refusal) => Ended::Unsent(refusal),
            }
        };
        self.send_guarding(turned, |_| {}, cx);
    }

    pub(crate) fn turn_guarding_off(&mut self, cx: &mut Context<Self>) {
        let all = self.guarding.guards().iter().map(|guard| guard.key.clone());
        let turned = sent(cx.host(), guards(all, false));
        self.send_guarding(turned, |_| {}, cx);
    }

    /// Asks the reader, where they can approve, to let this device do so too.
    pub(crate) fn ask_to_guard_here(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let chain = &self.session.chain_id;
        let Some(from) = ducklink::mint(chain, RIDES, &[APPROVALS]) else {
            return;
        };
        let host = cx.host();
        let mine = self.this_guard(Vec::new(), host.clone());
        let asked = async move {
            let op = match mine.await {
                Ok(op) => op,
                Err(refusal) => return Ended::Unsent(refusal),
            };
            let to_sign = ToSign {
                program: identity_contract::PROGRAM.into(),
                why: words::let_this_device_approve(&op),
                op,
                signers: vec![me],
                from,
            };
            host.act(AskToSign(to_sign)).await
        };
        self.send_guarding(asked, |view| view.guarding.is_asked = true, cx);
    }

    pub(crate) fn make_recovery_words(&mut self, cx: &mut Context<Self>) {
        let page = Place::Page(RECOVERY_WORDS.to_owned());
        cx.host().notify::<HostShow>(page);
    }

    /// Whether words on paper are one of the keys that ask for the reader, so that they can let a device in.
    pub(crate) fn words_approve(&self) -> bool {
        let words = self.guarding.words.ready();
        let guards = self.guarding.guards();
        words.is_some_and(|words| guards.iter().any(|guard| words.contains(&guard.key)))
    }

    /// Opens the app's own page for the words, which no view may see.
    pub(crate) fn approve_here_by_words(&mut self, cx: &mut Context<Self>) {
        let page = Place::Page(Place::APPROVE_HERE.to_owned());
        cx.host().notify::<HostShow>(page);
    }

    fn send_guarding(
        &mut self,
        sent: impl Future<Output = Ended> + 'static,
        then: fn(&mut Self),
        cx: &mut Context<Self>,
    ) {
        if self.guarding.is_busy() {
            return;
        }
        let hears = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.guarding.out = None;
            match design::ended(&ended) {
                None => {
                    let shown = cx.once_read_anew(move |view: &mut Self, cx| {
                        view.guarding.out = None;
                        then(view);
                        cx.notify();
                    });
                    view.guarding.out = Some(shown);
                }
                Some(_) if ended.is_declined() => {}
                Some(problem) => view.guarding.refused = Some(problem),
            }
            cx.notify();
        });
        self.guarding.refused = None;
        self.guarding.out = Some(hears);
        cx.notify();
    }
}

fn guards(keys: impl IntoIterator<Item = Vec<u8>>, guards: bool) -> Vec<u8> {
    let keys = keys.into_iter().collect();
    abi::encode(&Op::SetGuards { keys, guards })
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
