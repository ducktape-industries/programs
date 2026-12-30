//! What a device and its network's sender seal to each other: the enrollment that says how to wake
//! the device or to move a card it shows, the letter each wake carries it, and the envelope a
//! provider hands that letter over in. A phone installed today reads and writes these for as long as it
//! is installed, so each is sealed as an `Open`: what one end adds, the other passes over.
use abi::open::{Later, Open};
use abi::{AccountNumber, BlobId, ProgramId};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as URL};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use notifications_role::{Notice, Said, Told as Answered, Words};
use sha2::{Digest as _, Sha256};
use store::progress::{Progress, cut};

use crate::{Key, Token};

/// The bytes every letter takes before it is sealed, and the most a card's words take whatever room its
/// device has, so that the push that carries them stays within the 4 KB a phone maker takes of one.
pub const ROOM: usize = 2600;

/// The field of a provider's payload that carries a letter to the device.
pub const CARRIED: &str = "wake";

/// The least a letter cuts a longer text to, in bytes: the four lines a locked phone shows of a message,
/// some hundred letters of Korean. A notice with room for less is left to the device's network.
pub const LEAST: usize = 300;

/// Bytes sealed to a key, and in the interface what they hold once opened.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed<T> {
    pub bytes: Vec<u8>,
    holds: [T; 0],
}

impl<T> Sealed<T> {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, holds: [] }
    }
}

/// The key of a device, and in the interface what is sealed to it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reads<T> {
    pub key: Key,
    reads: [T; 0],
}

impl<T> Reads<T> {
    pub fn new(key: Key) -> Self {
        Self { key, reads: [] }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Enrollment {
    Device(Enrolled),
    Card(EnrolledCard),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Enrolled {
    pub holder: Holder,
    pub sender: Key,
    pub letters: Reads<Open<Letter>>,
    pub token: Sealed<Open<Token>>,
    /// Whether a letter may name its holder's key by the key's digest. A device from before that reads one
    /// that names it whole and no other, and a key may be as long as most of a push.
    pub by_digest: Later<bool>,
}

/// One card a device shows outside its app: the thing whose progress it shows, the key its words are
/// sealed to, made for this card and kept in it alone, the token that moves it and nothing else, and how many
/// bytes of words its device has room for before they are sealed. A device from before it `draws` what the
/// thing's program drew takes the words alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EnrolledCard {
    pub holder: Holder,
    pub address: String,
    pub sender: Key,
    pub words: Reads<Open<Progress>>,
    pub token: Sealed<Open<Token>>,
    pub room: u32,
    pub draws: Later<bool>,
}

/// The device an enrollment or a letter is of: on which network, for which account, under which of
/// its keys and at which generation of that key's membership.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Holder {
    pub network: Vec<u8>,
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub generation: u64,
}

impl Holder {
    fn by_digest(&self) -> Self {
        Self {
            key: Sha256::digest(&self.key).to_vec(),
            ..self.clone()
        }
    }
}

impl Enrolled {
    /// What the device is told of `change`, its holder named as it reads one.
    pub fn told(&self, change: u64, what: What) -> Told {
        let holder = match self.by_digest.0 {
            true => self.holder.by_digest(),
            false => self.holder.clone(),
        };
        Told::new(holder, change, what)
    }
}

impl Enrollment {
    pub fn seal(
        &self,
        program: &str,
        random: &delivery::Seeds,
    ) -> Result<Sealed<Open<Enrollment>>, delivery::Refused> {
        let sender = match self {
            Enrollment::Device(device) => &device.sender,
            Enrollment::Card(card) => &card.sender,
        };
        to_sender(abi::encode(&Open::of(self)), program, sender, random).map(Sealed::new)
    }

    /// The device this opened enrollment is of, unless it was sealed as another's or to another sender.
    pub fn of(opened: &[u8], holder: &Holder, sender: &Key) -> Option<Enrolled> {
        let Enrollment::Device(device) = read(opened)? else {
            return None;
        };
        let its_own = device.holder == *holder && device.sender == *sender;
        its_own.then_some(device)
    }

    /// The card of `address` this opened enrollment is of, as `of` answers a device.
    pub fn card(
        opened: &[u8],
        holder: &Holder,
        address: &str,
        sender: &Key,
    ) -> Option<EnrolledCard> {
        let Enrollment::Card(card) = read(opened)? else {
            return None;
        };
        let its_own = card.holder == *holder && card.sender == *sender;
        (its_own && card.address == address).then_some(card)
    }
}

pub(crate) fn to_sender(
    opened: Vec<u8>,
    program: &str,
    sender: &Key,
    random: &delivery::Seeds,
) -> Result<Vec<u8>, delivery::Refused> {
    let recipient = delivery::node_recipient(sender)?;
    let letter = abi::encode(&(program.to_owned(), opened));
    delivery::seal(recipient, random, &letter)
}

fn read(opened: &[u8]) -> Option<Enrollment> {
    abi::decode::<Open<Enrollment>>(opened).ok()?.read()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Letter {
    Told(Told),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub holder: Holder,
    /// The number of the notice's change in the record of the notifications role.
    pub change: u64,
    pub what: What,
    /// What a notice says, none where the device is to read that from its network.
    pub says: Later<Option<Open<Says>>>,
    /// Zeros, as many as bring every letter to `ROOM` bytes.
    pad: Later<Vec<u8>>,
    /// Where what was said sealed is too large for `says`: the notice without it, in the words that stand for
    /// it, for a device that cannot read the whole from its network in time.
    pub in_short: Later<Option<Open<Says>>>,
}

/// What a notice says as its network had it when the letter was written: the answer the notifications
/// role's program gives of it, and whom that names as having said it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Says {
    pub notice: Open<Notice>,
    pub words: Open<Words>,
    pub said: Option<(ProgramId, Open<Said>)>,
    pub by: Option<SaidBy>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SaidBy {
    pub name: String,
    pub face: Option<BlobId>,
    pub agent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    /// A notice to show.
    Notice,
    /// A ring, and who rings where an account does: a phone names its caller before it can ask.
    Ring { by: Option<String> },
    /// The notice, or the ring, that change `added` told is over, or was seen on another device.
    Over { added: u64 },
}

/// A letter as the device that holds the key it was sealed to reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Told {
        change: u64,
        what: What,
        says: Option<Open<Says>>,
        in_short: Option<Open<Says>>,
    },
    /// Sealed to this device, and in a shape it does not know or for what it held before.
    Unread,
}

/// `text` in `room` bytes; none where that leaves less of it than `least`.
fn cut_to(mut text: String, room: usize, least: usize) -> Option<String> {
    let excess = text.len().saturating_sub(room);
    cut(&mut text, excess);
    (excess == 0 || text.len() >= least).then_some(text)
}

impl Says {
    /// None where the notice stands no more, or its program has nothing left to say of it.
    pub fn of(told: Answered) -> Option<Self> {
        let words = told.words.filter(|_| told.stands)?;
        Some(Self {
            notice: told.notice,
            words,
            said: told.said.0,
            by: None,
        })
    }

    fn size(&self) -> usize {
        abi::encode(&Open::of(self)).len()
    }

    /// None where it takes more than `room` with its text cut to `least`, or holds what is sealed, which is
    /// not cut.
    fn within(self, room: usize, least: usize) -> Option<Self> {
        if self.size() <= room {
            return Some(self);
        }
        let mut words = self.words.read()?;
        let mut said = match &self.said {
            Some((program, said)) => Some((program.clone(), said.read()?)),
            None => None,
        };
        let is_sealed = (said.as_ref()).is_some_and(|(_, said)| said.sealed.0.is_some());
        if is_sealed {
            return None;
        }
        let body = std::mem::take(&mut words.body);
        let text = match &mut said {
            Some((_, said)) => std::mem::take(&mut said.text),
            None => String::new(),
        };
        let holding = |words: &Words, said: &Option<(ProgramId, Said)>| Self {
            words: Open::of(words),
            said: (said.as_ref()).map(|(program, said)| (program.clone(), Open::of(said))),
            ..self.clone()
        };
        let left = room.checked_sub(holding(&words, &said).size())?;
        let body = cut_to(body, left / 2, least)?;
        let text = cut_to(text, left - body.len(), least)?;
        words.body = body;
        if let Some((_, said)) = &mut said {
            said.text = text;
        }
        Some(holding(&words, &said))
    }

    /// Without what was said sealed; none where nothing was.
    fn in_short(self) -> Option<Self> {
        let (program, said) = self.said.as_ref()?;
        let mut said = said.read()?;
        said.sealed.0.take()?;
        let said = Some((program.clone(), Open::of(&said)));
        Some(Self { said, ..self })
    }
}

impl Told {
    /// One that leaves what its notice says to the device's network.
    pub fn new(holder: Holder, change: u64, what: What) -> Self {
        Self {
            holder,
            change,
            what,
            says: Later(None),
            pad: Later(Vec::new()),
            in_short: Later(None),
        }
    }

    fn bare(&self) -> Self {
        Self {
            pad: Later(Vec::new()),
            ..self.clone()
        }
    }

    fn room_left(&self) -> usize {
        let bare = Open::of(&Letter::Told(self.bare()));
        ROOM.saturating_sub(abi::encode(&bare).len())
    }

    /// With what its notice says, a long text cut to what one push holds, and without it where that
    /// is not enough: in short then, where only what was said sealed is too large. A device shows a ring's
    /// title alone, so that one is said however little of its text is left.
    pub fn saying(self, says: Says) -> Self {
        let room = self.room_left();
        let least = match self.what {
            What::Ring { .. } => 0,
            What::Notice | What::Over { .. } => LEAST,
        };
        let whole = says.clone().within(room, least);
        let in_short = match whole {
            Some(_) => None,
            None => says.in_short().and_then(|says| says.within(room, least)),
        };
        Self {
            says: Later(whole.map(Open::from)),
            in_short: Later(in_short.map(Open::from)),
            ..self
        }
    }
}

impl Letter {
    /// What is sealed to the device: as long as any other letter, so that whoever carries it learns
    /// nothing of what it says from its size.
    pub fn written(&self) -> Vec<u8> {
        let Letter::Told(told) = self;
        let filled = Told {
            pad: Later(vec![0; told.room_left()]),
            ..told.bare()
        };
        abi::encode(&Open::of(&Letter::Told(filled)))
    }

    /// None where the letter is sealed to another key.
    pub fn open(pending: delivery::Pending, sealed: &[u8], holder: &Holder) -> Option<Opened> {
        let bytes = pending.accept(sealed).ok()?;
        let letter = abi::decode::<Open<Letter>>(&bytes);
        let is_its_own = |named: &Holder| *named == *holder || *named == holder.by_digest();
        Some(match letter.ok().and_then(|letter| letter.read()) {
            Some(Letter::Told(told)) if is_its_own(&told.holder) => Opened::Told {
                change: told.change,
                what: told.what,
                says: told.says.0,
                in_short: told.in_short.0,
            },
            _ => Opened::Unread,
        })
    }
}

/// What a card's sealed words are, read with the seed it keeps: none where they are another card's.
pub fn words(seed: [u8; 32], sealed: &[u8]) -> Option<Progress> {
    let bytes = delivery::Pending::from_seed(seed).accept(sealed).ok()?;
    abi::decode::<Open<Progress>>(&bytes).ok()?.read()
}

pub fn carried(letter: &[u8]) -> String {
    URL.encode(letter)
}

pub fn uncarried(text: &str) -> Option<Vec<u8>> {
    URL.decode(text).ok()
}
