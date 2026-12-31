//! A direct room of one person and one agent, encrypted: how the agent stands there, what was said there
//! opened, and a post to it. The room's key is one that the person's devices make and that they alone
//! have (`encryption`), so the agent holds none and no computer does: an app of the person's tells the
//! computer that answers what is said, which has it until the agent is done there (`model`). Whatever brings an ask to
//! the keys is the client's own.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::message::Attachment;
use conversations_contract::{
    Address, Block, EncryptedWords, Kept, Op, PostedFile, Resource, SealedFile, Unsealed,
    every_block, parse_message, typed_text,
};
use conversations_sealed::{Post, Sent as Outcome};
use encryption_role::device::{Asks, Error as Closed, Keys};
use encryption_role::{KEY_BEHIND, NO_KEY, in_thing};
use error::{Error, code};
use futures::future::{try_join, try_join_all};
use mls_keys::Store;
use mls_view::Device;
use sealed_talk_trait::{NotAnswered, SealedTalk};
use sealed_words::feed::{Begun, Key};
use sealed_words::{Check, File, Held, Holds, Part, Said, Text};

use crate::{Awaits, Holder, Sent, Shown, Unsent};

const PAGE: u64 = 100;

/// How an agent stands in its direct room, as the person of it reads it on this device.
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
    /// The versions of the room's key that the notes or what failed are under and that are not on this
    /// device yet: read again once each came (`Keys::wait_to_open`), it has them.
    pub missing: BTreeSet<u32>,
    /// The newest message from before the room was encrypted; None until something was said in it that is.
    pub since: Option<u64>,
}

fn room(channel: &str) -> Resource {
    chat_contract::address_of_place(channel).resource
}

fn other_than(me: u64, channel: &str) -> Option<u64> {
    let (one, other) = chat_contract::dm_peers(channel)?;
    match (one == me, other == me) {
        (true, _) => Some(other),
        (_, true) => Some(one),
        (false, false) => None,
    }
}

/// Whether a question was put to nobody who could answer it here: none runs, or it is from before it
/// knew the question.
fn is_unknown_here(refused: &Error) -> bool {
    let nobody_answers = [
        code::UNSUPPORTED,
        code::INVALID_INPUT,
        code::UNKNOWN_PROGRAM,
    ];
    nobody_answers.contains(&refused.code.as_str())
}

/// How the agent stands, as whatever runs it says. None where nothing here does, or it is from before
/// it could answer what is encrypted. What does not read is refused, or the next message would go out
/// for everybody to read.
async fn stands<H: Device>(
    host: &H,
    channel: &str,
    agent: u64,
) -> Result<Option<SealedTalk>, Error> {
    let asked = sealed_talk_trait::ask::SealedTalk {
        agent,
        resource: Some(room(channel)),
    };
    let talk = match host.query(asked).await {
        Err(refused) if is_unknown_here(&refused) => None,
        answered => answered?,
    };
    let unread = || {
        let why = format!("how account {agent} stands in {channel} does not read here");
        Error::new(code::UNEXPECTED_REPLY, why)
    };
    talk.map(|talk| talk.read().ok_or_else(unread)).transpose()
}

async fn said_after<H: Device>(
    host: &H,
    channel: &str,
    after: u64,
    limit: u64,
) -> Result<Option<EncryptedWords>, Error> {
    let asked = conversations_contract::ask::EncryptedWords {
        resource: room(channel),
        after,
        limit: limit.min(PAGE) as u32,
    };
    match host.query(asked).await {
        Err(refused) if is_unknown_here(&refused) => Ok(None),
        answered => Ok(answered?.and_then(|words| words.read())),
    }
}

/// Whether `channel` is a room of `me` and an agent that answers there what is encrypted, so that a post
/// to it goes out encrypted.
pub async fn answers<H: Device>(host: &H, channel: &str, me: u64) -> Result<bool, Error> {
    match other_than(me, channel) {
        Some(agent) => Ok(stands(host, channel, agent).await?.is_some()),
        None => Ok(false),
    }
}

/// Whether something was said encrypted with an agent in `channel`, of whatever kind it is.
pub async fn is_encrypted<H: Device>(host: &H, channel: &str) -> Result<bool, Error> {
    match chat_contract::dm_peers(channel) {
        Some(_) => Ok(said_after(host, channel, u64::MAX, 1).await?.is_some()),
        None => Ok(false),
    }
}

#[derive(Default)]
struct Opened {
    held: Held,
    /// The versions of the room's key that are not on this device yet.
    missing: BTreeSet<u32>,
}

/// What this device opens of `text`s' parts. One that is not under the name it goes by stays shut.
async fn opened<'a, A: Asks>(
    keys: &Keys<A>,
    room: &Resource,
    texts: impl Iterator<Item = &'a str>,
) -> Result<Opened, Error> {
    let parts = texts.flat_map(sealed_words::parts);
    let parts: BTreeMap<Check, Part> = parts.map(|part| (part.check, part)).collect();
    let open = |Part { item, sealed, .. }: Part| async move {
        let Some(sealed) = sealed else {
            return Ok((None, None));
        };
        let version = sealed.version;
        match keys.decrypt(&in_thing(room, &item), sealed).await {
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

/// The text of notes, which stand as the call that kept them wrote them: `{"text": …}`.
fn noted(call: String) -> String {
    let read = serde_json::from_str::<serde_json::Value>(&call).ok();
    let text = read.and_then(|call| Some(call.get("text")?.as_str()?.to_owned()));
    text.unwrap_or(call)
}

/// How `me` and an agent stand in their direct room; None for any other room, and with an agent that
/// answers nothing encrypted, where a post goes as it always did.
pub async fn read<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    channel: &str,
    me: u64,
) -> Result<Option<Talk>, Error> {
    let Some(agent) = other_than(me, channel) else {
        return Ok(None);
    };
    let Some(talk) = stands(host, channel, agent).await? else {
        return Ok(None);
    };
    let failed = match &talk.stopped {
        Some(NotAnswered::Failed(why)) => Some(why),
        _ => None,
    };
    let texts = talk.notes.iter().chain(failed).map(String::as_str);
    let room = room(channel);
    let newest = said_after(host, channel, u64::MAX, 1);
    let (newest, Opened { held, missing }) = try_join(newest, opened(keys, &room, texts)).await?;
    let read = |text: &str| sealed_words::whole(text, &held);
    let stopped = talk.stopped.map(|stopped| match stopped {
        NotAnswered::Failed(why) => NotAnswered::Failed(read(&why).unwrap_or_default()),
        stopped => stopped,
    });
    Ok(Some(Talk {
        agent,
        provider: talk.provider,
        computers: talk.computers,
        notes: talk.notes.and_then(|notes| read(&notes)).map(noted),
        stopped,
        missing,
        since: newest.map(|words| words.since),
    }))
}

/// The encrypted words at `wanted`, read a page at a time from each that is still to come. None where
/// nothing is encrypted with an agent.
async fn sealed_at<H: Device>(
    host: &H,
    channel: &str,
    wanted: &BTreeSet<u64>,
) -> Result<Option<BTreeMap<u64, String>>, Error> {
    let mut sealed = BTreeMap::new();
    let mut left = wanted.clone();
    while let (Some(&next), Some(&last)) = (left.first(), left.last()) {
        let words = said_after(host, channel, next.saturating_sub(1), last - next + 1).await?;
        let Some(EncryptedWords { said, .. }) = words else {
            return Ok(None);
        };
        let Some(newest) = said.last().map(|word| word.seq) else {
            break;
        };
        let asked = said.into_iter().filter(|word| left.contains(&word.seq));
        sealed.extend(asked.filter_map(|word| match word.words {
            Kept::Sealed(words) => Some((word.seq, words)),
            Kept::Clear(_) | Kept::Deleted => None,
        }));
        left = left.split_off(&(newest.max(next) + 1));
    }
    Ok(Some(sealed))
}

/// What was said, None for what this device does not open, and the versions of the room's key that are
/// not on it yet: what is under one opens once it came (`Keys::wait_to_open`).
pub type AllShown = (Vec<Shown>, BTreeSet<u32>);

/// What was said in the room at `seqs`; None where nothing in it is encrypted with an agent.
pub async fn shown<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    channel: &str,
    seqs: &[u64],
) -> Result<Option<AllShown>, Error> {
    let wanted: BTreeSet<u64> = seqs.iter().copied().collect();
    let Some(sealed) = sealed_at(host, channel, &wanted).await? else {
        return Ok(None);
    };
    let texts = sealed.values().map(String::as_str);
    let Opened { held, missing } = opened(keys, &room(channel), texts).await?;
    let shown = |seq| (seq, sealed.get(&seq).and_then(|words| posted(words, &held)));
    Ok(Some((wanted.into_iter().map(shown).collect(), missing)))
}

/// The key that an answer being written in the room is heard by, opened out of how its telling begins.
pub async fn heard_by<A: Asks>(
    keys: &Keys<A>,
    channel: &str,
    Begun { item, key, .. }: Begun,
) -> Result<Key, Error> {
    let opened = keys.decrypt(&in_thing(&room(channel), &item), key).await?;
    let other = |_| Error::new(code::INVALID_INPUT, format!("{item} is no key"));
    opened.try_into().map_err(other)
}

/// The files a post attaches, each as its block names it and with what opens it. One in the open is
/// refused: the words that name it would be encrypted and the file read by all.
fn attached(post: &Post) -> Result<Vec<File>, Error> {
    let attachments = every_block(&post.blocks).filter_map(|block| match block {
        Block::Attachment(attachment) => Some(attachment),
        _ => None,
    });
    let file = |attachment: &Attachment| {
        let named = SealedFile::named_by(attachment);
        let sealed =
            (post.files.iter().map(|kept| &kept.file)).find(|file| named == Some(file.id()));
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

/// A message as it was posted, out of its parts; None where `held` opens none of it.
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
    let words = sealed_words::open(&text, held);
    if words == sealed {
        return None;
    }
    let is_files_alone = words.trim().is_empty() & !attachments.is_empty();
    if !is_files_alone {
        unsealed.blocks = parse_message(&words);
    }
    unsealed.blocks.extend(attachments);
    Some(unsealed)
}

/// Why a post is not encrypted now, or how its parts stand and the version of the key they are under.
async fn encrypted<H: Store, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    (channel, me): (&str, u64),
    post: &Post,
) -> Result<(String, u32), Closed> {
    let item = format!("{me}/{}", post.message_id);
    let files = attached(post)?;
    let said = Text::new(
        &item,
        host.random32().await?,
        typed_text(&post.blocks).as_bytes(),
    );
    let mut texts = vec![(Holds::Words, said)];
    if !files.is_empty() {
        let item = format!("{item}/files");
        let files = sealed_words::files_text(&item, host.random32().await?, &files);
        texts.push((Holds::Files, files));
    }
    let room = room(channel);
    let mut words = String::new();
    let mut under = u32::MAX;
    for (holds, text) in texts {
        let mut part = Part::blank(holds, &text, false).ok_or(Closed::Damaged)?;
        let sealed = keys
            .encrypt(&in_thing(&room, &text.item), text.bytes)
            .await?;
        under = under.min(sealed.version);
        part.sealed = Some(sealed);
        words.push_str(&part.token());
    }
    Ok((words, under))
}

async fn held<H: Device>(host: &H, channel: &str, after: Option<u32>) -> Sent {
    let thing = room(channel);
    match host.query(encryption_role::ask::Key { thing }).await {
        Ok(key) => Sent::Held(Awaits::Key {
            after,
            is_made: key.is_some(),
        }),
        Err(refused) => Sent::Unsent(Unsent::Refused(refused)),
    }
}

/// Sends a post encrypted where `channel` is a room of `me` and an agent that answers there what is.
/// Held where the key to write under is not on this device yet. A post to any other room comes back
/// (`Sent::Unsealed`), which is asked as it goes, so none leaves in the clear by what was read before.
pub async fn send<S: Holder, A: Asks>(
    host: &S::Host,
    keys: &Keys<A>,
    (channel, me): (&str, u64),
    post: Post,
) -> Sent {
    let Some(agent) = other_than(me, channel) else {
        return Sent::Unsealed(post);
    };
    match stands(host, channel, agent).await {
        Ok(Some(_)) => to_the_agent::<S, A>(host, keys, (channel, me), post).await,
        Ok(None) => Sent::Unsealed(post),
        Err(refused) => Sent::Unsent(Unsent::Refused(refused)),
    }
}

async fn to_the_agent<S: Holder, A: Asks>(
    host: &S::Host,
    keys: &Keys<A>,
    (channel, me): (&str, u64),
    post: Post,
) -> Sent {
    if !post.at.anchor.is_empty() {
        return Sent::Unsent(Unsent::TakesNoThreads);
    }
    let (words, version) = match encrypted(host, keys, (channel, me), &post).await {
        Ok(encrypted) => encrypted,
        Err(Closed::NoKey | Closed::KeyBehind) => return held(host, channel, None).await,
        Err(why) => return Sent::Unsent(Unsent::Refused(why.into())),
    };
    let op = Op::PostSealed {
        at: Address::of(room(channel)),
        message_id: post.message_id,
        words,
        files: post.files.iter().map(PostedFile::from).collect(),
        in_timeline: false,
    };
    match S::submit(host, op).await {
        Outcome::Taken => Sent::Landed,
        Outcome::Unknown(why) => Sent::Unknown(why),
        Outcome::Refused(why) if [KEY_BEHIND, NO_KEY].contains(&why.code.as_str()) => {
            held(host, channel, Some(version)).await
        }
        Outcome::Refused(why) => Sent::Unsent(Unsent::Refused(why)),
    }
}

#[cfg(test)]
mod tests {
    use conversations_contract::KeptFile;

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

    fn post(files: Vec<KeptFile>) -> Post {
        Post {
            at: Address::of(room("dm-1-10")),
            message_id: "m-1".into(),
            blocks: vec![block()],
            in_timeline: false,
            files,
        }
    }

    #[test]
    fn a_file_in_the_open_is_attached_to_no_encrypted_words() {
        let refused = attached(&post(Vec::new())).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }

    #[test]
    fn a_file_alone_is_read_as_it_was_posted() {
        let files = attached(&post(vec![file().into()])).unwrap();
        let said = Text::new("1/m-1", [9; 32], b"");
        let files = sealed_words::files_text("1/m-1/files", [8; 32], &files);
        let words = Part::blank(Holds::Words, &said, false).unwrap().token();
        let sealed = words + &Part::blank(Holds::Files, &files, false).unwrap().token();
        let read = posted(&sealed, &sealed_words::held([&said, &files])).unwrap();
        assert_eq!(read.blocks, [block()]);
        assert_eq!(read.files, [file()]);
        assert_eq!(posted(&sealed, &Held::new()), None);
    }
}
