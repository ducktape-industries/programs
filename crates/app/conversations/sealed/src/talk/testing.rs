//! For the tests of a view that shows or sends what is encrypted with an agent: the keys as one device has
//! them, and what stands on the network under them. A text under one says its name and its words, so a test
//! reads both.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use encryption_role::device::Call;
use encryption_role::{Ask, Named, Public, ROLE, Sealed, TRAIT, Until};
use view::methods::{AskDevice, DeviceAsk, Query as Asked, WaitDevice, decode, encode};
use view::testing::FakeHost;

use super::*;

/// The keys of every conversation, on one device.
pub struct Device {
    /// The version they are at; none while no device of the person's made one.
    pub key: Cell<Option<u32>>,
    /// Whether the network waits for a device to make the first.
    pub is_to_be_made: Cell<bool>,
    /// The versions that did not come to this device yet.
    pub lacks: RefCell<BTreeSet<u32>>,
}

impl Default for Device {
    fn default() -> Self {
        Device {
            key: Cell::new(Some(1)),
            is_to_be_made: Cell::new(false),
            lacks: RefCell::default(),
        }
    }
}

impl Device {
    /// `host` is this device: the code of the program that keeps a conversation has its keys there, whoever
    /// asks it, and the network says how they stand.
    pub fn keeps_keys(self: &Rc<Self>, host: &FakeHost) {
        let device = self.clone();
        host.handle::<AskDevice>(move |asked| {
            let answer = device.answers(ask_in(asked));
            answer.expect("what is asked so is answered at once")
        });
        let device = self.clone();
        host.handle_or_hold::<WaitDevice>(move |asked| {
            let ask = ask_in(asked);
            if let Ask::Decrypt { sealed, .. } = &ask
                && device.lacks.borrow().contains(&sealed.version)
            {
                return None;
            }
            device.answers(ask)
        });
        let device = self.clone();
        host.handle::<Asked<encryption_role::Contract>>(move |query| match query {
            encryption_role::Query::Key { .. } => Ok(encryption_role::Reply::Key(device.stands())),
            query => panic!("only how a key stands is asked here: {query:?}"),
        });
    }

    fn stands(&self) -> Option<encryption_role::Key> {
        let key = |version, public| encryption_role::Key {
            version,
            is_current: true,
            bound_to: ROLE.to_owned(),
            public,
        };
        let public = Public {
            scheme: "a test's".to_owned(),
            key: vec![9; 32],
        };
        let made = self.key.get().map(|version| key(version, Some(public)));
        made.or_else(|| self.is_to_be_made.get().then(|| key(0, None)))
    }

    /// None while what is waited for did not come.
    fn answers(&self, ask: Ask) -> Option<Result<Vec<u8>, Error>> {
        let is_here = |version: &u32| !self.lacks.borrow().contains(version);
        let no_key = || Err(Closed::NoKey.into());
        Some(match ask {
            Ask::Encrypt { item, plain, .. } => match self.key.get().filter(is_here) {
                Some(version) => Ok(encode(&Sealed {
                    version,
                    bytes: encode(&(item, plain)),
                })),
                None => no_key(),
            },
            Ask::Decrypt { sealed, .. } if !is_here(&sealed.version) => no_key(),
            Ask::Decrypt { item, sealed, .. } => {
                let (named, plain): (String, Vec<u8>) = decode(&sealed.bytes).unwrap();
                assert_eq!(named, item);
                Ok(plain)
            }
            Ask::Wait { until, .. } => {
                let came = match until {
                    Until::Next { after } => self.key.get().filter(|now| Some(*now) > after),
                    Until::Opens { version } => Some(version).filter(is_here),
                };
                return came.map(|version| Ok(encode(&version)));
            }
            Ask::Bring { .. } | Ask::Brought { .. } => panic!("a conversation brings no key"),
        })
    }
}

/// What the program of a conversation is asked, as its code then asks the keys' own.
fn ask_in(DeviceAsk { to, body }: DeviceAsk) -> Ask {
    if to == ROLE {
        return decode(&body).expect("the keys are asked by their trait");
    }
    let (by, call): (String, Call) = decode(&body).expect("a program is asked by the trait");
    assert_eq!(by, TRAIT);
    match call {
        Call::Encrypt { thing, plain } => {
            let Named { thing, item } = Named::of(&thing);
            Ask::Encrypt {
                kind: thing.kind,
                id: thing.id,
                item,
                plain,
            }
        }
        Call::Decrypt { thing, sealed } => {
            let Named { thing, item } = Named::of(&thing);
            Ask::Decrypt {
                kind: thing.kind,
                id: thing.id,
                item,
                sealed,
            }
        }
    }
}

pub fn text(item: &str, said: &str) -> Text {
    Text::new(item, [3; 32], said.as_bytes())
}

/// What the key's version `version` makes of a text.
pub fn sealed(text: &Text, version: u32) -> Sealed {
    Sealed {
        version,
        bytes: encode(&(text.item.clone(), text.bytes.clone())),
    }
}

/// A text as it stands on the network.
pub fn token(text: &Text, version: u32) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let part = Part {
        sealed: Some(sealed(text, version)),
        ..blank
    };
    part.token()
}

/// The names that what is encrypted in `words` goes by.
pub fn items(words: &str) -> Vec<String> {
    let parts = sealed_words::parts(words).into_iter();
    parts.map(|part| part.item).collect()
}

/// What `words` says to whoever has every key.
pub fn opened_whole(words: &str) -> String {
    let texts = sealed_words::parts(words).into_iter().filter_map(|part| {
        let (item, bytes) = decode(&part.sealed?.bytes).expect("a test's key made it");
        Some(Text { item, bytes })
    });
    let texts: Vec<Text> = texts.collect();
    sealed_words::open(words, &sealed_words::held(texts.iter()))
}

/// How an agent stands that answers what is encrypted, on no computer yet.
pub fn answers_what_is_encrypted(agent: u64) -> SealedTalk {
    SealedTalk {
        agent,
        provider: "Anthropic".to_owned(),
        computers: Vec::new(),
        notes: None,
        stopped: None,
        feed: None,
    }
}
