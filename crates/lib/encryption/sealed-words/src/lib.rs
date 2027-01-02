//! Parts of a text kept encrypted where they stand, each a token
//! `[[sealed:<item>:<check>:<sealed>]]`, and what opens the files a message attaches in one of its own,
//! `[[sealed-files:…]]`. `item` is the part's name in the thing whose key it is under, `check` a salted
//! hash of its text, so whoever is given that text without the key can tell that it is this one, and
//! `sealed` what the salt and the text were encrypted to. A part that a notice may repeat carries the
//! notice's words after it, encrypted by themselves.
pub mod feed;
pub mod landing;
mod noticed;

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use borsh::{BorshDeserialize, BorshSerialize};
use encryption_role::Sealed;
pub use noticed::notice;
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

const OPENS: &str = "[[sealed:";
const FILES: &str = "[[sealed-files:";
const ENDS: &str = "]]";
const SALT: usize = 32;

pub type Check = [u8; 32];

/// The texts a reader has, by their checks.
pub type Held = BTreeMap<Check, Vec<u8>>;

/// What a device encrypts, and gets back as it decrypts: `bytes` by the name `item`. Of a part they are
/// its salt and then its text, of a notice what a notice of that name holds.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Text {
    pub item: String,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Text({}, {} bytes)", self.item, self.bytes.len())
    }
}

impl Text {
    pub fn new(item: &str, salt: [u8; SALT], text: &[u8]) -> Text {
        Text {
            item: item.to_owned(),
            bytes: [&salt, text].concat(),
        }
    }

    /// The check that stands beside a part of this text. None where there is no salt.
    pub fn check(&self) -> Option<Check> {
        Some(self.checked()?.0)
    }

    /// The check of a part's text, beside that text. None where there is no salt.
    fn checked(&self) -> Option<(Check, &[u8])> {
        let (salt, text) = self.bytes.split_first_chunk::<SALT>()?;
        let length = u32::try_from(self.item.len()).ok()?.to_le_bytes();
        let hashed = [salt.as_slice(), &length, self.item.as_bytes(), text];
        let check = hashed.iter().fold(Sha256::new(), Sha256::chain_update);
        Some((check.finalize().into(), text))
    }
}

pub fn held<'a>(texts: impl IntoIterator<Item = &'a Text>) -> Held {
    let checked = texts.into_iter().filter_map(Text::checked);
    checked
        .map(|(check, text)| (check, text.to_vec()))
        .collect()
}

/// A file a message attaches: what it is, and what opens it. Its bytes stand in `chunks`, each a segment
/// (`seal::segments`) under `key`.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct File {
    pub name: String,
    pub media: String,
    pub size: u64,
    pub key: [u8; 32],
    pub chunks: Vec<[u8; 32]>,
    /// What is told of it beside its name and type, such as how long a voice message is.
    pub meta: BTreeMap<String, String>,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "File({}, {} bytes)", self.name, self.size)
    }
}

pub fn files_text(item: &str, salt: [u8; SALT], files: &[File]) -> Text {
    let plain = borsh::to_vec(files).expect("what a message attaches writes to memory");
    Text::new(item, salt, &plain)
}

/// A stretch of a text cut where it attaches files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Text(String),
    Files(Vec<File>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Words,
    Files,
}

impl Holds {
    fn opens(self) -> &'static str {
        match self {
            Holds::Words => OPENS,
            Holds::Files => FILES,
        }
    }
}

/// One part as it stands in a text. `sealed` is empty in a text whose parts are still to be encrypted
/// ([`filled`]), and so is `notice` there, where a notice may repeat the part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub holds: Holds,
    pub item: String,
    pub check: Check,
    pub sealed: Option<Sealed>,
    pub notice: Option<Option<Sealed>>,
}

fn written(sealed: Option<&Sealed>) -> String {
    let bytes = sealed.map(|sealed| borsh::to_vec(sealed).expect("bytes write to memory"));
    bytes.map_or_else(String::new, |bytes| URL_SAFE_NO_PAD.encode(bytes))
}

fn read(sealed: &str) -> Option<Option<Sealed>> {
    if sealed.is_empty() {
        return Some(None);
    }
    let bytes = URL_SAFE_NO_PAD.decode(sealed).ok()?;
    borsh::from_slice(&bytes).ok().map(Some)
}

/// Whether a name in an item may have the letter.
pub fn is_plain(letter: char) -> bool {
    letter.is_ascii_alphanumeric() | matches!(letter, '-' | '_')
}

/// Whether a part can go by `item`: names of letters, digits, `-` and `_`, with a slash between two.
pub fn is_item(item: &str) -> bool {
    let is_name = |name: &str| !name.is_empty() & name.chars().all(is_plain);
    item.split('/').all(is_name)
}

impl Part {
    /// `text` as it stands before it is encrypted. None where `text` has no salt.
    pub fn blank(holds: Holds, text: &Text, is_noticed: bool) -> Option<Part> {
        Some(Part {
            holds,
            item: text.item.clone(),
            check: text.check()?,
            sealed: None,
            notice: is_noticed.then_some(None),
        })
    }

    pub fn token(&self) -> String {
        let Part {
            holds,
            item,
            check,
            sealed,
            notice,
        } = self;
        let check = URL_SAFE_NO_PAD.encode(check);
        let sealed = written(sealed.as_ref());
        let notice = notice.as_ref().map(|notice| written(notice.as_ref()));
        let notice = notice.map_or_else(String::new, |notice| format!(":{notice}"));
        format!("{}{item}:{check}:{sealed}{notice}{ENDS}", holds.opens())
    }

    fn read(holds: Holds, inside: &str) -> Option<Part> {
        let mut fields = inside.split(':');
        let (item, check, sealed) = (fields.next()?, fields.next()?, fields.next()?);
        let (notice, more) = (fields.next(), fields.next());
        let check = URL_SAFE_NO_PAD.decode(check).ok()?;
        let part = Part {
            holds,
            item: item.to_owned(),
            check: check.try_into().ok()?,
            sealed: read(sealed)?,
            notice: match notice {
                Some(notice) => Some(read(notice)?),
                None => None,
            },
        };
        (is_item(item) & more.is_none()).then_some(part)
    }

    /// What of it stands encrypted, itself and its notice. None while any of that is still blank.
    pub fn encrypted(&self) -> Option<Vec<&Sealed>> {
        let own = self.sealed.as_ref()?;
        match &self.notice {
            Some(notice) => Some(vec![own, notice.as_ref()?]),
            None => Some(vec![own]),
        }
    }

    fn opened<'a>(&self, held: &'a Held) -> Option<&'a [u8]> {
        held.get(&self.check).map(Vec::as_slice)
    }

    fn words<'a>(&self, held: &'a Held) -> Option<&'a str> {
        let opened = self.opened(held).filter(|_| self.holds == Holds::Words)?;
        std::str::from_utf8(opened).ok()
    }

    fn files(&self, held: &Held) -> Option<Vec<File>> {
        let opened = self.opened(held).filter(|_| self.holds == Holds::Files)?;
        borsh::from_slice(opened).ok()
    }
}

enum Piece<'a> {
    Plain(&'a str),
    Part(&'a str, Part),
}

/// Where the first part of `text` may start, where what it holds does, and which that is.
fn first(text: &str) -> Option<(usize, usize, Holds)> {
    let kinds = [Holds::Words, Holds::Files];
    let found = kinds.into_iter().filter_map(|holds| {
        let start = text.find(holds.opens())?;
        Some((start, start + holds.opens().len(), holds))
    });
    found.min_by_key(|(start, ..)| *start)
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut rest = text;
    let mut from = 0;
    while let Some((start, inside, holds)) = first(&rest[from..]) {
        let (start, inside) = (from + start, from + inside);
        let Some(length) = rest[inside..].find(ENDS) else {
            break;
        };
        let end = inside + length + ENDS.len();
        let Some(part) = Part::read(holds, &rest[inside..inside + length]) else {
            from = inside;
            continue;
        };
        if start > 0 {
            pieces.push(Piece::Plain(&rest[..start]));
        }
        pieces.push(Piece::Part(&rest[start..end], part));
        rest = &rest[end..];
        from = 0;
    }
    if !rest.is_empty() {
        pieces.push(Piece::Plain(rest));
    }
    pieces
}

/// The parts of `text`, in their order.
pub fn parts(text: &str) -> Vec<Part> {
    let part = |piece| match piece {
        Piece::Plain(_) => None,
        Piece::Part(_, part) => Some(part),
    };
    pieces(text).into_iter().filter_map(part).collect()
}

/// `text` with each blank part as `next` answers it, a part's own and then its notice's. None where it
/// answers none for one.
pub fn filled(text: &str, next: &mut impl FnMut() -> Option<Sealed>) -> Option<String> {
    let mut whole = String::new();
    for piece in pieces(text) {
        match piece {
            Piece::Plain(plain) => whole.push_str(plain),
            Piece::Part(_, part) if part.sealed.is_none() => {
                let sealed = Some(next()?);
                let notice = match part.notice {
                    Some(_) => Some(Some(next()?)),
                    None => None,
                };
                let part = Part {
                    sealed,
                    notice,
                    ..part
                };
                whole.push_str(&part.token());
            }
            Piece::Part(token, _) => whole.push_str(token),
        }
    }
    Some(whole)
}

/// `text` cut where it attaches files that `held` has. Its words stay as they stand, for [`open`].
pub fn parted(text: &str, held: &Held) -> Vec<Said> {
    let mut said: Vec<Said> = Vec::new();
    for piece in pieces(text) {
        let whole = match piece {
            Piece::Plain(plain) => plain,
            Piece::Part(token, part) => {
                if let Some(files) = part.files(held) {
                    said.push(Said::Files(files));
                    continue;
                }
                token
            }
        };
        match said.last_mut() {
            Some(Said::Text(before)) => before.push_str(whole),
            _ => said.push(Said::Text(whole.to_owned())),
        }
    }
    said
}

/// `text` with the words of each part that `held` has. What stood encrypted is never read for parts, and
/// one that `held` lacks, or that holds files, stays as it stands.
pub fn open(text: &str, held: &Held) -> String {
    let said = |piece: &Piece| match piece {
        Piece::Plain(plain) => (*plain).to_owned(),
        Piece::Part(token, part) => part.words(held).unwrap_or(token).to_owned(),
    };
    pieces(text).iter().map(said).collect()
}

/// `text` as `open` has it; None where `held` lacks the words of any part.
pub fn whole(text: &str, held: &Held) -> Option<String> {
    let is_here = parts(text).iter().all(|part| part.words(held).is_some());
    is_here.then(|| open(text, held))
}

/// `text` with `instead` where files were attached, for whoever leaves them out.
pub fn without_files(text: &str, instead: &str) -> String {
    let kept = |piece: &Piece| match piece {
        Piece::Plain(plain) => (*plain).to_owned(),
        Piece::Part(token, part) => match part.holds {
            Holds::Words => (*token).to_owned(),
            Holds::Files => instead.to_owned(),
        },
    };
    pieces(text).iter().map(kept).collect()
}

/// Whether `text` attaches files, as whoever holds no key can tell.
pub fn has_files(text: &str) -> bool {
    parts(text).iter().any(|part| part.holds == Holds::Files)
}

/// `text` with `said` in each part's place, for whoever holds no key.
pub fn hidden(text: &str, said: &str) -> String {
    let mut shown = String::new();
    let mut after_a_part = false;
    for piece in pieces(text) {
        match piece {
            Piece::Plain(plain) => shown.push_str(plain),
            Piece::Part(..) if after_a_part => {}
            Piece::Part(..) => shown.push_str(said),
        }
        after_a_part = matches!(piece, Piece::Part(..));
    }
    shown
}

/// `text` with nothing in it that a key opens. What stands encrypted on the network anyone may copy, so a
/// part in what somebody else wrote is a copy, which opened would read as their own words.
pub fn shut(text: &str) -> String {
    [OPENS, FILES].iter().fold(text.to_owned(), |text, opens| {
        let apart = opens.replacen("[[", "[[ ", 1);
        text.replace(opens, &apart)
    })
}

/// Whether `text` is parts with only space between them, each of them encrypted, as whoever holds no key
/// can tell.
pub fn is_sealed(text: &str) -> bool {
    let is_shut = |piece: &Piece| match piece {
        Piece::Plain(plain) => plain.trim().is_empty(),
        Piece::Part(_, part) => part.encrypted().is_some(),
    };
    let pieces = pieces(text);
    let has_parts = pieces.iter().any(|piece| matches!(piece, Piece::Part(..)));
    has_parts & pieces.iter().all(is_shut)
}

/// The name a network's keys are bound to: its label, which a chain id keeps across its foundings, as
/// `mls-keys` has it for the devices.
pub fn network(chain_id: &str) -> String {
    let id = chain_id.parse::<ducklink::ChainId>();
    id.map_or_else(|_| chain_id.to_owned(), |chain| chain.label)
}

/// How many bytes of an encrypted text are none of its own. The first says how it was encrypted: under the
/// thing's key itself, or, by whoever has no more than the public half, under a key of its own.
fn beside_the_text(encrypted: &[u8]) -> usize {
    const TAG: usize = 16;
    let is_by_the_public_half = encrypted.first() == Some(&1);
    1 + match is_by_the_public_half {
        true => seal::hybrid::ADDED,
        false => seal::NONCE + TAG,
    }
}

/// How many bytes `text` is once each part of it is open.
pub fn length(text: &str) -> usize {
    let length = |piece: &Piece| match piece {
        Piece::Plain(plain) => plain.len(),
        Piece::Part(token, part) => match &part.sealed {
            Some(Sealed { bytes, .. }) => {
                let beside = beside_the_text(bytes) + SALT;
                bytes.len().saturating_sub(beside)
            }
            None => token.len(),
        },
    };
    pieces(text).iter().map(length).sum()
}
