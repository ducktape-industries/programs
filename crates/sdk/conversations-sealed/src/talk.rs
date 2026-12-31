//! A conversation of one person and one agent, encrypted: how the agent stands there, what was said there
//! opened, and a message to it. The conversation's key is one that the person's devices make and that they
//! alone have (`encryption`), so the agent holds none and no computer does: an app of the person's tells the
//! computer that answers what is said, which has it until the agent is done there (`model`). Which program
//! keeps the conversation is told by its resource alone, and what a client reads, opens and sends by is its
//! own ([`Device`], [`Keys`]).
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{KeptFile, PostedFile, SealedFile, Unsealed};
use encryption_role::device::{Asks, Error as Closed, Keys};
use encryption_role::{KEY_BEHIND, NO_KEY, in_thing};
use error::{Error, code};
use futures::future::{try_join, try_join_all};
use messaging_trait::{Attachment, Block, Resource, every_block, parse_message, typed_text};
use sealed_talk_trait::{NotAnswered, SealedTalk};
use sealed_words::feed::{Begun, Key};
use sealed_words::{Check, File, Held, Holds, Part, Said, Text};

#[cfg(feature = "view")]
mod in_view;
#[cfg(feature = "view")]
pub mod keys;
#[cfg(feature = "view")]
mod missing;
#[cfg(feature = "view")]
mod voices;
#[cfg(feature = "view")]
pub use missing::Waits;
#[cfg(feature = "view")]
pub mod on_device;
#[cfg(feature = "view")]
pub use in_view::{became, post, send_when_it_can};
#[cfg(all(feature = "testing", not(target_arch = "wasm32")))]
pub mod testing;

pub use crate::Sent as Outcome;
use mls_view::Device;
use sealed_answers_trait::{AgentWords, Kept};

const PAGE: u64 = 100;

/// The conversation, as its program names it, and the agent in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct With {
    pub at: Resource,
    pub agent: u64,
}

/// How an agent stands in the conversation, as the person of it reads it on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    pub agent: u64,
    /// What people call the provider whose model answers.
    pub provider: String,
    /// The computers that may answer, by their keys.
    pub computers: Vec<Vec<u8>>,
    /// What the agent keeps of what was said; None too where this device does not open it.
    pub notes: Option<String>,
    /// Why the newest message has no answer. What failed is empty where this device does not open it.
    pub stopped: Option<NotAnswered>,
    /// The versions of the conversation's key that the notes or what failed are under and that are not on this
    /// device yet: read again once each came (`Keys::wait_to_open`), it has them.
    pub missing: BTreeSet<u32>,
    /// The newest message from before it was encrypted; None until something was said in it that is.
    pub since: Option<u64>,
}

/// A message as its writer has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub sender: u64,
    pub message_id: String,
    pub blocks: Vec<Block>,
    pub files: Vec<KeptFile>,
}

/// A message as it goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encrypted {
    pub at: Resource,
    pub message_id: String,
    pub words: String,
    pub files: Vec<PostedFile>,
}

/// The key a message waits for: the conversation's first one, or the one that follows `after`. `is_made`
/// where its program had one made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextKey {
    pub after: Option<u32>,
    pub is_made: bool,
}

pub enum Sent {
    Landed,
    /// It may stand in the conversation.
    Unknown(Error),
    Held(NextKey),
    Refused(Error),
    /// The agent answers nothing encrypted there, so nothing was sent: the message comes back.
    InTheClear(Message),
}

/// Whether a question was put to nobody who could answer it here: none runs, or it is from before it
/// knew the question.
pub fn is_unknown_here(refused: &Error) -> bool {
    let nobody_answers = [
        code::UNSUPPORTED,
        code::INVALID_INPUT,
        code::UNKNOWN_PROGRAM,
    ];
    nobody_answers.contains(&refused.code.as_str())
}

/// Whether an agent answers what is encrypted, before there is a conversation with it.
pub async fn answers_encrypted<H: Device>(host: &H, agent: u64) -> Result<bool, Error> {
    Ok(stands(host, agent, None).await?.is_some())
}

/// How the agent stands, as whatever runs it says. None where nothing here does, or it is from before
/// it could answer what is encrypted. What does not read is refused, or the next message would go out
/// for everybody to read.
async fn stands<H: Device>(
    host: &H,
    agent: u64,
    resource: Option<Resource>,
) -> Result<Option<SealedTalk>, Error> {
    let asked = sealed_talk_trait::ask::SealedTalk { agent, resource };
    let talk = match host.query(asked).await {
        Err(refused) if is_unknown_here(&refused) => None,
        answered => answered?,
    };
    let unread = || {
        let why = format!("how account {agent} stands does not read here");
        Error::new(code::UNEXPECTED_REPLY, why)
    };
    talk.map(|talk| talk.read().ok_or_else(unread)).transpose()
}

/// `sealed-answers` is addressed to the program that keeps the conversation, in the messaging role.
struct AnswersOf;

impl program::Interface for AnswersOf {
    const NAME: &'static str = sealed_answers_trait::NAME;
    const ROLE: Option<&'static str> = Some(messaging_trait::NAME);
    const TRAIT: Option<&'static str> = Some(sealed_answers_trait::NAME);
    type Op = sealed_answers_trait::Op;
    type Query = sealed_answers_trait::Query;
    type Reply = sealed_answers_trait::Reply;
}

struct WordsOf(sealed_answers_trait::Query);

impl From<WordsOf> for sealed_answers_trait::Query {
    fn from(asked: WordsOf) -> Self {
        asked.0
    }
}

impl program::Ask for WordsOf {
    type Program = AnswersOf;
    type Reply = Option<AgentWords>;
    const ROUTE: &'static str = "AgentWords AgentWords";

    fn answer(reply: sealed_answers_trait::Reply) -> Option<Self::Reply> {
        let sealed_answers_trait::Reply::AgentWords(words) = reply;
        Some(words)
    }

    fn says_the_same(before: &Self::Reply, now: &Self::Reply) -> bool {
        before == now
    }
}

async fn said_after<H: Device>(
    host: &H,
    at: &Resource,
    after: u64,
    limit: u64,
) -> Result<Option<AgentWords>, Error> {
    let asked = sealed_answers_trait::Query::AgentWords {
        resource: at.clone(),
        after,
        limit: limit.min(PAGE) as u32,
        reader: None,
    };
    match host.query(WordsOf(asked)).await {
        Err(refused) if is_unknown_here(&refused) => Ok(None),
        answered => answered,
    }
}

/// Whether the agent answers there what is encrypted, so that a message to it goes out encrypted.
pub async fn answers<H: Device>(host: &H, with: &With) -> Result<bool, Error> {
    Ok(stands(host, with.agent, Some(with.at.clone()))
        .await?
        .is_some())
}

/// Whether something was said encrypted with an agent in a conversation, of whatever kind it is.
pub async fn is_encrypted<H: Device>(host: &H, at: &Resource) -> Result<bool, Error> {
    Ok(said_after(host, at, u64::MAX, 1).await?.is_some())
}

#[derive(Default)]
struct Opened {
    held: Held,
    /// The versions of the conversation's key that are not on this device yet.
    missing: BTreeSet<u32>,
}

/// What this device opens of `text`s' parts. One that is not under the name it goes by stays shut.
async fn opened<'a, A: Asks>(
    keys: &Keys<A>,
    at: &Resource,
    texts: impl Iterator<Item = &'a str>,
) -> Result<Opened, Error> {
    let parts = texts.flat_map(sealed_words::parts);
    let parts: BTreeMap<Check, Part> = parts.map(|part| (part.check, part)).collect();
    let open = |Part { item, sealed, .. }: Part| async move {
        let Some(sealed) = sealed else {
            return Ok((None, None));
        };
        let version = sealed.version;
        match keys.decrypt(&in_thing(at, &item), sealed).await {
            Ok(bytes) => Ok((Some(Text { item, bytes }), None)),
            Err(Closed::NoKey | Closed::KeyBehind) => Ok((None, Some(version))),
            Err(Closed::Damaged | Closed::NotAllowed) => Ok((None, None)),
            Err(failed @ (Closed::AppTooOld | Closed::Failed(_))) => Err(Error::from(failed)),
        }
    };
    let read = try_join_all(parts.into_values().map(open)).await?;
    let (texts, missing): (Vec<Option<Text>>, Vec<Option<u32>>) = read.into_iter().unzip();
    Ok(Opened {
        held: sealed_words::held(texts.iter().flatten()),
        missing: missing.into_iter().flatten().collect(),
    })
}

/// What an agent's call kept, which stands as the call wrote it: `{"<field>": …}`. What a person wrote
/// stands as it is.
fn kept_as(field: &str, call: String) -> String {
    let read = serde_json::from_str::<serde_json::Value>(&call).ok();
    let text = read.and_then(|call| Some(call.get(field)?.as_str()?.to_owned()));
    text.unwrap_or(call)
}

/// How the agent stands in the conversation; None with one that answers nothing encrypted, where a
/// message goes as it always did.
pub async fn read<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    with: &With,
) -> Result<Option<Talk>, Error> {
    let Some(talk) = stands(host, with.agent, Some(with.at.clone())).await? else {
        return Ok(None);
    };
    let failed = match &talk.stopped {
        Some(NotAnswered::Failed(why)) => Some(why),
        _ => None,
    };
    let texts = talk.notes.iter().chain(failed).map(String::as_str);
    let newest = said_after(host, &with.at, u64::MAX, 1);
    let (newest, Opened { held, missing }) =
        try_join(newest, opened(keys, &with.at, texts)).await?;
    let read = |text: &str| sealed_words::whole(text, &held);
    let stopped = talk.stopped.map(|stopped| match stopped {
        NotAnswered::Failed(why) => NotAnswered::Failed(read(&why).unwrap_or_default()),
        stopped => stopped,
    });
    Ok(Some(Talk {
        agent: with.agent,
        provider: talk.provider,
        computers: talk.computers,
        notes: talk
            .notes
            .and_then(|notes| read(&notes))
            .map(|notes| kept_as("text", notes)),
        stopped,
        missing,
        since: newest.map(|words| words.since),
    }))
}

/// The encrypted words at `wanted`, read a page at a time from each that is still to come. Keep
/// deletions too: a deletion since reading a page leaves neither its old words nor a placeholder to
/// search. None where nothing is encrypted with an agent.
async fn sealed_at<H: Device>(
    host: &H,
    at: &Resource,
    wanted: &BTreeSet<u64>,
) -> Result<Option<BTreeMap<u64, Option<String>>>, Error> {
    let mut sealed = BTreeMap::new();
    let mut left = wanted.clone();
    while let (Some(&next), Some(&last)) = (left.first(), left.last()) {
        let words = said_after(host, at, next.saturating_sub(1), last - next + 1).await?;
        let Some(AgentWords { said, .. }) = words else {
            return Ok(None);
        };
        let Some(newest) = said.last().map(|word| word.seq) else {
            break;
        };
        let asked = said.into_iter().filter(|word| left.contains(&word.seq));
        sealed.extend(asked.filter_map(|word| match word.words {
            Kept::Sealed(words) => Some((word.seq, Some(words))),
            Kept::Deleted => Some((word.seq, None)),
            Kept::Clear(_) => None,
        }));
        if newest >= last {
            break;
        }
        left = left.split_off(&(newest.max(next) + 1));
    }
    Ok(Some(sealed))
}

/// A message by its number, None for one this device does not open.
pub type Shown = (u64, Option<Unsealed>);

/// What was said, and the versions of the conversation's key that are not on this device yet: what is
/// under one opens once it came (`Keys::wait_to_open`).
pub type AllShown = (Vec<Shown>, BTreeSet<u32>);

/// An entry even for an encrypted message the device could not open: what stands there for
/// everybody to read is no part of what was said.
#[derive(Default)]
pub struct OpenedAt {
    messages: BTreeMap<u64, Option<Unsealed>>,
    pub missing: BTreeSet<u32>,
}

#[cfg(feature = "view")]
impl OpenedAt {
    pub fn is_public(&self, seq: u64) -> bool {
        !self.messages.contains_key(&seq)
    }

    pub fn take_blocks(&mut self, row: messaging_trait::Message) -> Option<Vec<Block>> {
        match self.messages.get_mut(&row.seq) {
            Some(message) => message.take().map(|message| message.blocks),
            None => Some(row.blocks),
        }
    }
}

async fn opened_at<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    at: &Resource,
    wanted: &BTreeSet<u64>,
) -> Result<Option<OpenedAt>, Error> {
    let Some(sealed) = sealed_at(host, at, wanted).await? else {
        return Ok(None);
    };
    let texts = sealed.values().filter_map(Option::as_deref);
    let Opened { held, missing } = opened(keys, at, texts).await?;
    let messages = sealed
        .into_iter()
        .map(|(seq, words)| (seq, words.and_then(|text| posted(&text, &held))));
    Ok(Some(OpenedAt {
        messages: messages.collect(),
        missing,
    }))
}

/// What was said in the conversation at `seqs`; None where nothing in it is encrypted with an agent.
pub async fn shown<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    at: &Resource,
    seqs: &[u64],
) -> Result<Option<AllShown>, Error> {
    let wanted: BTreeSet<u64> = seqs.iter().copied().collect();
    let Some(mut read) = opened_at(host, keys, at, &wanted).await? else {
        return Ok(None);
    };
    let shown = |seq| (seq, read.messages.remove(&seq).flatten());
    Ok(Some((
        wanted.into_iter().map(shown).collect(),
        read.missing,
    )))
}

/// What opens on a page of messages. On a page known to be sealed, no answer from the
/// program that opens it means no page, not a page of public messages.
#[cfg(feature = "view")]
pub async fn open_page<A: Asks>(
    host: &view::Host,
    keys: &Keys<A>,
    at: &Resource,
    rows: &[messaging_trait::Message],
) -> Result<Option<OpenedAt>, Error> {
    let sealed = rows
        .first()
        .and_then(|row| row.place.as_ref())
        .map(|place| place.sealed);
    if sealed == Some(false) {
        return Ok(Some(OpenedAt::default()));
    }
    let wanted = rows.iter().map(|row| row.seq).collect();
    match opened_at(host, keys, at, &wanted).await? {
        None if sealed.is_none() => Ok(Some(OpenedAt::default())),
        opened => Ok(opened),
    }
}

/// The newest matching message this device can read, and the keys missing on the pages read.
#[cfg(feature = "view")]
#[derive(Default)]
pub struct Found {
    pub newest: Option<Vec<Block>>,
    pub missing: BTreeSet<u32>,
}

/// Only the device knows what is sought, even where some or all of the conversation is in the clear.
#[cfg(feature = "view")]
pub async fn newest_matching<A: Asks>(
    host: &view::Host,
    keys: &Keys<A>,
    at: &Resource,
    holds: impl Fn(&[Block]) -> bool,
) -> Result<Found, Error> {
    use messaging_trait::{Address, PageRequest, ask::Messages};
    let mut found = Found::default();
    let mut after = None;
    loop {
        let page = host
            .query(Messages {
                at: Address::of(at.clone()),
                around: None,
                reader: None,
                page: PageRequest { after, limit: None },
            })
            .await?;
        let mut said: Vec<_> = page.items.into_iter().filter(|row| !row.deleted).collect();
        let Some(mut read) = open_page(host, keys, at, &said).await? else {
            return Ok(found);
        };
        found.missing.append(&mut read.missing);
        let clear = said.iter_mut().filter(|row| read.is_public(row.seq));
        voices::worded(host, clear).await?;
        found.newest = said
            .into_iter()
            .filter_map(|row| read.take_blocks(row))
            .find(|blocks| holds(blocks));
        if found.newest.is_some() || page.next.is_none() {
            return Ok(found);
        }
        after = page.next;
    }
}

/// What a conversation goes by on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Called {
    By(String),
    /// No name or encrypted question was found.
    Nothing,
    /// It could not be opened. These versions of its key, if any, have yet to arrive.
    Shut(BTreeSet<u32>),
}

impl Called {
    fn once(missing: BTreeSet<u32>, name: Option<String>) -> Self {
        match name {
            Some(name) => Called::By(name),
            None => Called::Shut(missing),
        }
    }

    pub fn name(self) -> Option<String> {
        match self {
            Called::By(name) => Some(name),
            Called::Nothing | Called::Shut(_) => None,
        }
    }
}

/// Only an agent's tool input wraps the name in JSON. A person can give that very JSON as the name.
fn title_in(encrypted: &str, said: String) -> String {
    let parts = sealed_words::parts(encrypted);
    match parts.first().and_then(|part| part.item.split('/').nth(1)) {
        Some("name") => said,
        _ => kept_as("name", said),
    }
}

/// What a name kept encrypted says.
pub async fn name_in<A: Asks>(keys: &Keys<A>, at: &Resource, name: &str) -> Result<Called, Error> {
    let Opened { held, missing } = opened(keys, at, std::iter::once(name)).await?;
    let title = sealed_words::whole(name, &held).map(|said| title_in(name, said));
    Ok(Called::once(missing, title))
}

/// The name it was given, or what its program calls it by the first message sent encrypted.
pub async fn called<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    at: &Resource,
    name: Option<&str>,
    name_from: fn(&[Block]) -> Option<String>,
) -> Result<Called, Error> {
    if let Some(name) = name {
        return name_in(keys, at, name).await;
    }
    let mut begun = said_after(host, at, 0, 1).await?;
    let since = begun.as_ref().map_or(0, |begun| begun.since);
    if since > 0 {
        begun = said_after(host, at, since, 1).await?;
    }
    let first = begun.and_then(|begun| begun.said.into_iter().next());
    let Some(Kept::Sealed(first)) = first.map(|word| word.words) else {
        return Ok(Called::Nothing);
    };
    let Opened { held, missing } = opened(keys, at, std::iter::once(&*first)).await?;
    let line = posted(&first, &held).and_then(|said| name_from(&said.blocks));
    Ok(Called::once(missing, line))
}

/// A name for the conversation, encrypted: `item` is one that none was kept by before.
pub async fn named<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    (at, sender): (&Resource, u64),
    (item, name): (&str, &str),
) -> Result<String, Closed> {
    let item = format!("{sender}/name/{item}");
    let text = Text::new(&item, host.random32().await?, name.as_bytes());
    Ok(part(keys, at, Holds::Words, text).await?.0)
}

/// The key that an answer being written there is heard by, opened out of how its telling begins.
pub async fn heard_by<A: Asks>(keys: Keys<A>, heard: crate::frame::HeardKey) -> Result<Key, Error> {
    let Begun { item, key, .. } = conversations_contract::frame::decode(&heard.begun)
        .ok_or_else(|| Error::new(code::INVALID_INPUT, "no answer begins so"))?;
    let opened = keys
        .decrypt(&in_thing(&heard.at.resource, &item), key)
        .await?;
    let other = |_| Error::new(code::INVALID_INPUT, format!("{item} is no key"));
    opened.try_into().map_err(other)
}

/// The files a message attaches, each as its block names it and with what opens it. One in the open is
/// refused: the words that name it would be encrypted and the file read by all.
fn attached(message: &Message) -> Result<Vec<File>, Error> {
    let attachments = every_block(&message.blocks).filter_map(|block| match block {
        Block::Attachment(attachment) => Some(attachment),
        _ => None,
    });
    let file = |attachment: &Attachment| {
        let named = SealedFile::named_by(attachment);
        let sealed =
            (message.files.iter().map(|kept| &kept.file)).find(|file| named == Some(file.id()));
        let sealed = sealed.ok_or_else(|| {
            let name = &attachment.name;
            let why =
                format!("{name} is not sealed, and a sealed post attaches no file in the open");
            Error::new(code::INVALID_INPUT, why)
        })?;
        Ok(File {
            name: attachment.name.clone(),
            media: attachment.content_type.clone(),
            size: attachment.size,
            key: sealed.key,
            chunks: sealed.chunks.clone(),
            meta: sealed.meta.clone(),
        })
    };
    attachments.map(file).collect()
}

/// A message as it was posted, out of its parts; None until the words and all its files open.
fn posted(sealed: &str, held: &Held) -> Option<Unsealed> {
    let mut unsealed = Unsealed::default();
    let mut text = String::new();
    let mut attachments = Vec::new();
    for said in sealed_words::parted(sealed, held) {
        let files = match said {
            Said::Text(said) => {
                text.push_str(&said);
                continue;
            }
            Said::Files(files) => files,
        };
        for file in files {
            let sealed = SealedFile {
                key: file.key,
                chunks: file.chunks,
                meta: file.meta,
            };
            let attachment = sealed.attached(file.name, file.size, file.media);
            attachments.push(Block::Attachment(attachment));
            unsealed.files.push(sealed);
        }
    }
    let words = sealed_words::whole(&text, held)?;
    let is_files_alone = words.trim().is_empty() & !attachments.is_empty();
    if !is_files_alone {
        unsealed.blocks = parse_message(&words);
    }
    unsealed.blocks.extend(attachments);
    Some(unsealed)
}

/// A text as it stands on the network, and the version of the key it is under.
async fn part<A: Asks>(
    keys: &Keys<A>,
    at: &Resource,
    holds: Holds,
    text: Text,
) -> Result<(String, u32), Closed> {
    let mut part = Part::blank(holds, &text, false).ok_or(Closed::Damaged)?;
    let sealed = keys.encrypt(&in_thing(at, &text.item), text.bytes).await?;
    let version = sealed.version;
    part.sealed = Some(sealed);
    Ok((part.token(), version))
}

/// Why a message is not encrypted now, or how its parts stand and the version of the key they are under.
async fn encrypted<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    With { at, .. }: &With,
    message: &Message,
) -> Result<(String, u32), Closed> {
    let item = format!("{}/{}", message.sender, message.message_id);
    let files = attached(message)?;
    let said = Text::new(
        &item,
        host.random32().await?,
        typed_text(&message.blocks).as_bytes(),
    );
    let (mut words, mut under) = part(keys, at, Holds::Words, said).await?;
    if !files.is_empty() {
        let item = format!("{item}/files");
        let files = sealed_words::files_text(&item, host.random32().await?, &files);
        let (files, version) = part(keys, at, Holds::Files, files).await?;
        words.push_str(&files);
        under = under.min(version);
    }
    Ok((words, under))
}

/// Whether a key exists or a device has been asked to make it. An op that asked for one can
/// succeed without doing either, for example where no program makes keys any more.
pub async fn key_requested<H: Device>(host: &H, at: &Resource) -> Result<bool, Error> {
    let thing = at.clone();
    Ok(host
        .query(encryption_role::ask::Key { thing })
        .await?
        .is_some())
}

async fn held<H: Device>(host: &H, at: &Resource, after: Option<u32>) -> Sent {
    match key_requested(host, at).await {
        Ok(is_made) => Sent::Held(NextKey { after, is_made }),
        Err(refused) => Sent::Refused(refused),
    }
}

/// Sends a message encrypted where the agent answers there what is, as `lands` puts it on the network.
/// Held where the key to write under is not on this device yet. How the agent stands is asked as the
/// message goes, so none leaves in the clear by what was read before.
pub async fn send<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    with: &With,
    message: Message,
    lands: impl AsyncFnOnce(Encrypted) -> Outcome,
) -> Sent {
    match stands(host, with.agent, Some(with.at.clone())).await {
        Ok(Some(_)) => {}
        Ok(None) => return Sent::InTheClear(message),
        Err(refused) => return Sent::Refused(refused),
    }
    let (words, version) = match encrypted(host, keys, with, &message).await {
        Ok(encrypted) => encrypted,
        Err(Closed::NoKey | Closed::KeyBehind) => return held(host, &with.at, None).await,
        Err(why) => return Sent::Refused(why.into()),
    };
    let encrypted = Encrypted {
        at: with.at.clone(),
        message_id: message.message_id,
        words,
        files: message.files.iter().map(PostedFile::from).collect(),
    };
    match lands(encrypted).await {
        Outcome::Taken => Sent::Landed,
        Outcome::Unknown(why) => Sent::Unknown(why),
        Outcome::Refused(why) if [KEY_BEHIND, NO_KEY].contains(&why.code.as_str()) => {
            held(host, &with.at, Some(version)).await
        }
        Outcome::Refused(why) => Sent::Refused(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> SealedFile {
        SealedFile {
            key: [5; 32],
            chunks: vec![[11; 32]],
            meta: BTreeMap::from([("ms".to_owned(), "1200".to_owned())]),
        }
    }

    fn block() -> Block {
        Block::Attachment(file().attached("plan.md".into(), 3, "text/markdown".into()))
    }

    fn message(files: Vec<KeptFile>) -> Message {
        Message {
            sender: 10,
            message_id: "m-1".into(),
            blocks: vec![block()],
            files,
        }
    }

    #[test]
    fn a_file_in_the_open_is_attached_to_no_encrypted_words() {
        let refused = attached(&message(Vec::new())).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }

    #[test]
    fn a_file_alone_is_read_as_it_was_posted() {
        let files = attached(&message(vec![file().into()])).unwrap();
        let said = Text::new("10/m-1", [9; 32], b"");
        let files = sealed_words::files_text("10/m-1/files", [8; 32], &files);
        let words = Part::blank(Holds::Words, &said, false).unwrap().token();
        let sealed = words + &Part::blank(Holds::Files, &files, false).unwrap().token();
        let read = posted(&sealed, &sealed_words::held([&said, &files])).unwrap();
        assert_eq!(read.blocks, [block()]);
        assert_eq!(read.files, [file()]);
        assert_eq!(posted(&sealed, &Held::new()), None);
        assert_eq!(posted(&sealed, &sealed_words::held([&said])), None);
        assert_eq!(posted(&sealed, &sealed_words::held([&files])), None);
    }

    #[test]
    fn only_a_name_from_a_tool_is_unwrapped() {
        let name = r#"{"name":"VRAM"}"#;
        let read = |item| {
            let text = Text::new(item, [9; 32], name.as_bytes());
            let token = Part::blank(Holds::Words, &text, false).unwrap().token();
            title_in(&token, name.into())
        };
        assert_eq!(read("10/42/1/n"), "VRAM");
        assert_eq!(read("9/name/1"), name);
    }
}
