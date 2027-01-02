//! A conversation's frame: options from its embedder, notices and asks in borsh.
//! Fields are only appended. A close-only listener takes no asks.
use crate::{KeptFile, SealedFile};
use abi::open::Later;
use borsh::io::{Read, Result, Write};
use borsh::{BorshDeserialize, BorshSerialize};
use messaging_trait::{Address, Block};

pub fn decode<T: BorshDeserialize>(body: &[u8]) -> Option<T> {
    T::deserialize(&mut &body[..]).ok()
}

pub fn encode<T: BorshSerialize>(body: &T) -> Vec<u8> {
    borsh::to_vec(body).expect("a frame body writes to memory")
}

fn each<T: BorshSerialize>(items: &[T]) -> Vec<Vec<u8>> {
    items.iter().map(encode).collect()
}

fn known<T: BorshDeserialize>(each: Vec<Vec<u8>>) -> Vec<T> {
    each.iter().map(Vec::as_slice).filter_map(decode).collect()
}

pub const CLOSE: &str = "conversations.close";

pub const THREAD_OPEN: &str = "conversations.thread.open";

pub const SHOWN: &str = "conversations.shown";

pub const THREAD_FOLLOWED: &str = "conversations.thread.followed";

pub const MORE_SESSIONS: &str = "conversations.more_sessions";

pub const ROWS: &str = "conversations.rows";

pub const SEALED_OPEN: &str = "conversations.sealed.open";

pub const POST: &str = "conversations.post";

pub const ROOMS: &str = "conversations.rooms";

pub const ROOMS_OFFERED: &str = "conversations.rooms.offered";

pub const LANDED: &str = "conversations.landed";

pub const ACCESSORIES: &str = "conversations.accessories";

pub const ACCESSORY_ACT: &str = "conversations.accessory.act";

/// How far over the foot of a phone's screen a conversation's field reaches with what is pressed in it,
/// a thread's with a voice being recorded too, in design pixels. Where the screen is `a_few_words_wide`
/// (`Ladder::narrow`), the field has its buttons in more rows. What stands over every screen rests over
/// that.
pub const fn pressed_up_to(a_few_words_wide: bool) -> f32 {
    match a_few_words_wide {
        true => 160.,
        false => 110.,
    }
}

#[derive(BorshSerialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub entry: Option<u64>,
    pub rows: Option<u64>,
    pub fold: bool,
    pub tag: Option<String>,
    // the place of a revision older frames asked an embedder's lines by, kept for the fields after it
    pub notes: u64,
    pub inline: bool,
    pub intro: Option<String>,
    pub posts: bool,
    pub whole: bool,
    pub rooms: u64,
    pub seal: u64,
    pub close_only: bool,
    pub accessories: u64,
    pub compose: bool,
    pub latest: bool,
    pub hidden: bool,
    pub full_width: bool,
    pub story: bool,
    pub visit: u64,
    pub said_alone: bool,
    pub write: Option<ToWrite>,
    pub root_row: Vec<u8>,
    pub in_a_card: bool,
    pub followed_beside: Option<u64>,
    pub topics: Option<Topics>,
    /// Whom the words written here go to, where that is not what the conversation is called: its field
    /// asks for a message to them. Empty while their name is being read.
    pub writes_to: Option<String>,
    pub files: FilesHere,
    // what an earlier embedder said it draws beside words that each brought a ground: no view reads it
    // now, and it is kept for the fields after it
    pub floats: Option<RoomLeft>,
    /// It floats over a screen that is not its own, on a ground its embedder draws: the messages, what
    /// is under way and the field stand on that one and draw none behind or around them. Its embedder
    /// gives it a frame as tall as its words, which stands at least as tall as the field once its first
    /// messages are read, and until then holds nothing but what the app draws of a view that loads.
    pub floats_on: Option<Ground>,
    /// Which start of the embedder's view hands this, counted from 1, and 0 from one that does not say. An
    /// ask an earlier start left unanswered ended with it: a post is handed on again to the next.
    pub start: u64,
    /// Work belonging to this conversation even where it happens elsewhere. The frame asks the agents
    /// what they do, and tells the steps that led to each answer, even under `said_alone`.
    pub at_the_end: Option<AtTheEnd>,
    /// Every row behind `rows` stands before the first message and none between two: words wait for them
    /// only where the first message is in sight.
    pub rows_come_first: bool,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct AtTheEnd {
    pub conversations: Vec<u64>,
    /// Not all sessions are known. A press for the next page tells the embedder `MORE_SESSIONS`.
    pub more: bool,
    pub first: Option<First>,
    pub finished: bool,
    pub helped: Vec<Helped>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct First {
    pub agent: u64,
    /// What it rests on while none of its sessions runs, none where it has no line then. Where nothing is
    /// `said`, that isn't known yet: its line is laid empty, and what comes to stand there pushes no words.
    pub rests: Option<Rests>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Rests {
    pub said: String,
    pub since: Option<u64>,
    pub opens: Option<String>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Helped {
    pub agent: u64,
    pub said: String,
    pub opens: String,
}

/// What an earlier embedder drew beside and over the field of a conversation that floats.
#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomLeft {
    pub left: u16,
    pub right: u16,
    pub over: u16,
}

/// Where the field of a conversation stands on the ground its embedder draws, in pixels, and what it
/// leaves clear there for what else its embedder draws.
#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    // an earlier embedder had the field at the top by it: the field stands under the words wherever it
    // floats now, no view reads this, and it is kept for the fields after it
    pub is_field_first: bool,
    /// How tall it stands with one line in it, the line that parts it from the words among that.
    pub field: u16,
    pub left: u16,
    pub right: u16,
    // what the same embedder drew between a field at the top and the words, as little read
    pub between: u16,
}

/// Whether the embedder sends the files a post in a sealed place attaches (`PostAsk::files`): `Untold`
/// by one that seals words alone, and `Refused` with why none go from this place, in its words.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub enum FilesHere {
    #[default]
    Untold,
    Sent,
    Refused(String),
}

/// What an earlier embedder laid a room out as the list of its topics by. No view reads it now, and it is
/// always handed as none: what follows it in `Given` is read past it.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
)]
pub struct Topics {
    pub open: Option<u64>,
}

impl Given {
    /// What the one message a link's card shows is framed with: read whole at its Show more, and cut off
    /// at the card's edge.
    pub fn a_cards_message() -> Self {
        Given {
            inline: true,
            in_a_card: true,
            fold: true,
            ..Given::default()
        }
    }
}

impl BorshDeserialize for Given {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let entry = Option::<u64>::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let mut rest = rest.as_slice();
        let rows = Option::<u64>::deserialize(&mut rest).ok().flatten();
        let fold = bool::deserialize(&mut rest).unwrap_or_default();
        let tag = Option::<String>::deserialize(&mut rest).ok().flatten();
        let notes = u64::deserialize(&mut rest).unwrap_or_default();
        let inline = bool::deserialize(&mut rest).unwrap_or_default();
        let intro = Option::<String>::deserialize(&mut rest).unwrap_or_default();
        let posts = bool::deserialize(&mut rest).unwrap_or_default();
        let whole = bool::deserialize(&mut rest).unwrap_or_default();
        let rooms = u64::deserialize(&mut rest).unwrap_or_default();
        let seal = u64::deserialize(&mut rest).unwrap_or_default();
        let close_only = bool::deserialize(&mut rest).unwrap_or_default();
        let accessories = u64::deserialize(&mut rest).unwrap_or_default();
        let compose = bool::deserialize(&mut rest).unwrap_or_default();
        let latest = bool::deserialize(&mut rest).unwrap_or_default();
        let hidden = bool::deserialize(&mut rest).unwrap_or_default();
        let full_width = bool::deserialize(&mut rest).unwrap_or_default();
        let story = bool::deserialize(&mut rest).unwrap_or_default();
        let visit = u64::deserialize(&mut rest).unwrap_or_default();
        let said_alone = bool::deserialize(&mut rest).unwrap_or_default();
        let write = Option::<ToWrite>::deserialize(&mut rest).ok().flatten();
        let root_row = Vec::<u8>::deserialize(&mut rest).unwrap_or_default();
        let in_a_card = bool::deserialize(&mut rest).unwrap_or_default();
        let followed_beside = Option::<u64>::deserialize(&mut rest).ok().flatten();
        let topics = Option::<Topics>::deserialize(&mut rest).ok().flatten();
        let writes_to = Option::<String>::deserialize(&mut rest).unwrap_or_default();
        let files = FilesHere::deserialize(&mut rest).unwrap_or_default();
        let floats = Option::<RoomLeft>::deserialize(&mut rest).unwrap_or_default();
        let floats_on = Option::<Ground>::deserialize(&mut rest).unwrap_or_default();
        let start = u64::deserialize(&mut rest).unwrap_or_default();
        let at_the_end = Option::<AtTheEnd>::deserialize(&mut rest).unwrap_or_default();
        let rows_come_first = bool::deserialize(&mut rest).unwrap_or_default();
        Ok(Given {
            entry,
            rows,
            fold,
            tag,
            notes,
            inline,
            intro,
            posts,
            whole,
            rooms,
            seal,
            close_only,
            accessories,
            compose,
            latest,
            hidden,
            full_width,
            story,
            visit,
            said_alone,
            write,
            root_row,
            in_a_card,
            followed_beside,
            topics,
            writes_to,
            files,
            floats,
            floats_on,
            start,
            at_the_end,
            rows_come_first,
        })
    }
}

/// Where the person last pressed to write, and the number of that press: a new one hands that place's
/// composer the keyboard once.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct ToWrite {
    pub press: u64,
    pub at: Address,
}

/// The message a route landed the view on, told once the view shows it or could not read it.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub at: Address,
    pub seq: u64,
}

/// Where a message's row places what its embedder draws for it.
#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    /// beside the time, on a row that shows its author
    Byline,
    /// beside the words, on a row that shows no author
    Gutter,
    /// under the message's body
    Under,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessoriesAsk {
    pub at: Address,
    pub batch: u64,
    pub slots: Vec<Slot>,
    pub messages: Vec<String>,
}

impl BorshSerialize for AccessoriesAsk {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.at.serialize(writer)?;
        self.batch.serialize(writer)?;
        each(&self.slots).serialize(writer)?;
        self.messages.serialize(writer)
    }
}

impl BorshDeserialize for AccessoriesAsk {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let at = Address::deserialize_reader(reader)?;
        let batch = u64::deserialize_reader(reader)?;
        let slots = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let messages = Vec::<String>::deserialize_reader(reader)?;
        Ok(AccessoriesAsk {
            at,
            batch,
            slots,
            messages,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accessories {
    pub items: Vec<Accessory>,
}

impl BorshSerialize for Accessories {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        each(&self.items).serialize(writer)
    }
}

impl BorshDeserialize for Accessories {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let items = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        Ok(Accessories { items })
    }
}

/// What the embedder draws in one slot of one message: one target, with its hint and its action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accessory {
    pub message: String,
    pub slot: Slot,
    pub pieces: Vec<Piece>,
    pub hint: String,
    pub action: Option<String>,
}

impl BorshSerialize for Accessory {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.message.serialize(writer)?;
        self.slot.serialize(writer)?;
        each(&self.pieces).serialize(writer)?;
        self.hint.serialize(writer)?;
        self.action.serialize(writer)
    }
}

impl BorshDeserialize for Accessory {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let message = String::deserialize_reader(reader)?;
        let slot = Slot::deserialize_reader(reader)?;
        let pieces = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let hint = String::deserialize_reader(reader)?;
        let action = Option::<String>::deserialize_reader(reader)?;
        Ok(Accessory {
            message,
            slot,
            pieces,
            hint,
            action,
        })
    }
}

/// A press on an accessory, told with the batch that answered it.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct AccessoryAct {
    pub at: Address,
    pub batch: u64,
    pub message: String,
    pub action: String,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct SealedOpen {
    pub at: Address,
    pub seqs: Vec<u64>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct SealedOpened {
    pub rows: Vec<(u64, Option<Vec<Block>>)>,
    /// What opens the files the rows attach, each found by its [`SealedFile::id`].
    pub files: Later<Vec<SealedFile>>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct PostAsk {
    pub at: Address,
    pub message_id: String,
    pub blocks: Vec<Block>,
    pub in_timeline: bool,
    /// The files `blocks` attach. What opens each goes with the words and nowhere else.
    pub files: Later<Vec<KeptFile>>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct RoomsAsk {
    pub at: Address,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedRooms {
    pub rooms: Vec<NamedRoom>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct NamedRoom {
    pub name: String,
    pub link: String,
    pub group: Option<String>,
    pub offered: bool,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub enum Posted {
    Taken,
    Refused(String),
    /// There is nothing to seal: the frame posts it itself, as it does where nobody embeds it.
    Yours,
}

/// The thread a press opens, or a route's message stands in (`landing`), the reply it lands on,
/// whether the press asked to write one (`reply`), and the message the thread stands under as the
/// asker shows it (`root_row`): bytes of conversations' own, which the embedder reads nothing of and
/// hands to that thread's frame as they are (`Given::root_row`), empty where the asker shows none.
/// `unasked` was said of a topic an earlier view opened by itself (`Topics`), and is never so now.
#[derive(BorshSerialize, Clone, Debug, PartialEq, Eq)]
pub struct ThreadOpen {
    pub at: Address,
    pub root: u64,
    pub seq: Option<u64>,
    pub landing: bool,
    pub reply: bool,
    pub root_row: Vec<u8>,
    pub unasked: bool,
}

impl BorshDeserialize for ThreadOpen {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let at = Address::deserialize_reader(reader)?;
        let root = u64::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let mut rest = rest.as_slice();
        let seq = Option::<u64>::deserialize(&mut rest).ok().flatten();
        let landing = bool::deserialize(&mut rest).unwrap_or_default();
        let reply = bool::deserialize(&mut rest).unwrap_or_default();
        let root_row = Vec::<u8>::deserialize(&mut rest).unwrap_or_default();
        let unasked = bool::deserialize(&mut rest).unwrap_or_default();
        Ok(ThreadOpen {
            at,
            root,
            seq,
            landing,
            reply,
            root_row,
            unasked,
        })
    }
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadOpened {
    Opened,
    Below,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub at: Address,
    pub read_to: Option<u64>,
    pub threads: Vec<(u64, u64)>,
}

/// Whether the reader of a frame of one thread reads each reply as it comes: its newest stands on a
/// screen they look at. The embedder tells the room beside it (`Given::followed_beside`).
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct ThreadFollowed {
    pub at: Address,
    pub root: u64,
    pub followed: bool,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct RowsAsk {
    pub since: Option<u64>,
    pub after: Option<Vec<u8>>,
    pub limit: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub items: Vec<Row>,
    pub next: Option<Vec<u8>>,
    pub reached: Option<u64>,
    pub time: Option<u64>,
    pub said_to: Vec<(u64, u64)>,
    /// Whose work the conversation is about: what that account says there is for whoever follows it.
    pub told_by: Option<u64>,
}

impl BorshSerialize for Rows {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        each(&self.items).serialize(writer)?;
        self.next.serialize(writer)?;
        self.reached.serialize(writer)?;
        self.time.serialize(writer)?;
        self.said_to.serialize(writer)?;
        self.told_by.serialize(writer)
    }
}

impl BorshDeserialize for Rows {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let items = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let next = Option::<Vec<u8>>::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let mut rest = rest.as_slice();
        let reached = Option::<u64>::deserialize(&mut rest).ok().flatten();
        let time = Option::<u64>::deserialize(&mut rest).ok().flatten();
        let said_to = Vec::<(u64, u64)>::deserialize(&mut rest).unwrap_or_default();
        let told_by = Option::<u64>::deserialize(&mut rest).ok().flatten();
        Ok(Rows {
            items,
            next,
            reached,
            time,
            said_to,
            told_by,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub time: u64,
    pub actors: Vec<u64>,
    pub pieces: Vec<Piece>,
    pub link: Option<String>,
    pub details: Vec<Vec<Piece>>,
    /// The message its [`Piece::Said`] words are, whose links, mentions and marks a reader draws and presses as a
    /// message's; empty where they are words alone.
    pub blocks: Vec<Block>,
}

impl BorshSerialize for Row {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.key.serialize(writer)?;
        self.time.serialize(writer)?;
        self.actors.serialize(writer)?;
        each(&self.pieces).serialize(writer)?;
        self.link.serialize(writer)?;
        let details: Vec<Vec<Vec<u8>>> = self.details.iter().map(Vec::as_slice).map(each).collect();
        details.serialize(writer)?;
        self.blocks.serialize(writer)
    }
}

impl BorshDeserialize for Row {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let key = String::deserialize_reader(reader)?;
        let time = u64::deserialize_reader(reader)?;
        let actors = Vec::<u64>::deserialize_reader(reader)?;
        let pieces = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let link = Option::<String>::deserialize_reader(reader)?;
        let details = Vec::<Vec<Vec<u8>>>::deserialize_reader(reader)?;
        let details = details.into_iter().map(known).collect();
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let blocks = Vec::<Block>::deserialize(&mut rest.as_slice()).unwrap_or_default();
        Ok(Row {
            key,
            time,
            actors,
            pieces,
            link,
            details,
            blocks,
        })
    }
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Strong(String),
    State {
        text: String,
        tone: Tone,
    },
    Count {
        n: u64,
        label: String,
        tone: Tone,
    },
    Grid(Vec<(String, Tone)>),
    Link {
        text: String,
        href: String,
    },
    Account(u64),
    /// The row says these words as its first actor's own, drawn as a message is; the newest such row stands out. They
    /// are the words a reader sees, as plain text; what they link and mention is the row's `blocks`.
    Said(String),
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Warning,
    Danger,
    Quiet,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_given_from_before_a_field_reads_it_at_its_default_and_one_with_all_reads_whole() {
        let before = borsh::to_vec(&Some(7u64)).unwrap();
        let read = decode::<Given>(&before).unwrap();
        let entry_only = Given {
            entry: Some(7),
            ..Given::default()
        };
        assert_eq!(read, entry_only);
        let with_rows = borsh::to_vec(&(None::<u64>, Some(3u64))).unwrap();
        let rows_only = Given {
            rows: Some(3),
            ..Given::default()
        };
        assert_eq!(decode::<Given>(&with_rows), Some(rows_only));
        let now = Given {
            entry: None,
            rows: None,
            fold: true,
            tag: Some("bug".into()),
            notes: 4,
            inline: true,
            intro: Some("This is the start of #general.".into()),
            posts: true,
            whole: true,
            rooms: 2,
            seal: 3,
            close_only: true,
            accessories: 5,
            compose: true,
            latest: true,
            hidden: true,
            full_width: true,
            story: true,
            visit: 6,
            said_alone: true,
            write: None,
            root_row: Vec::new(),
            in_a_card: false,
            followed_beside: None,
            topics: None,
            writes_to: None,
            files: FilesHere::Untold,
            floats: None,
            floats_on: None,
            start: 0,
            at_the_end: None,
            rows_come_first: false,
        };
        let handed = Given {
            root_row: vec![1, 2, 3],
            in_a_card: true,
            followed_beside: Some(2),
            topics: Some(Topics { open: Some(9) }),
            writes_to: Some("ada".into()),
            files: FilesHere::Refused("not there yet".into()),
            floats: Some(RoomLeft {
                left: 0,
                right: 62,
                over: 54,
            }),
            floats_on: Some(Ground {
                is_field_first: true,
                field: 55,
                left: 60,
                right: 0,
                between: 36,
            }),
            start: 7,
            at_the_end: Some(AtTheEnd {
                first: Some(First {
                    agent: 9,
                    rests: Some(Rests {
                        said: "Waiting".into(),
                        since: Some(88),
                        opens: None,
                    }),
                }),
                conversations: vec![41, 42],
                ..AtTheEnd::default()
            }),
            rows_come_first: true,
            ..now.clone()
        };
        assert_eq!(decode::<Given>(&encode(&handed)), Some(handed));
        let mut previous = encode(&now);
        for _rows_come_first_then_at_the_end in 0..2 {
            previous.pop();
            assert_eq!(decode::<Given>(&previous), Some(now.clone()));
        }
        previous.truncate(previous.len() - 8);
        assert_eq!(decode::<Given>(&previous), Some(now.clone()));
        for _floats_on_then_floats_then_files_then_writes_to_then_topics_then_followed_beside_then_in_a_card in
            0..7
        {
            previous.pop();
            assert_eq!(decode::<Given>(&previous), Some(now.clone()));
        }
        previous.truncate(previous.len() - 4);
        assert_eq!(decode::<Given>(&previous), Some(now.clone()));
        previous.pop();
        let asked = Given {
            write: Some(ToWrite {
                press: 8,
                at: Address::of(messaging_trait::Resource::new("chat", "room", "general")),
            }),
            ..now.clone()
        };
        assert_eq!(decode::<Given>(&encode(&asked)), Some(asked));
        let before_write = now.clone();
        assert_eq!(decode::<Given>(&previous), Some(before_write.clone()));
        previous.pop();
        let before_said_alone = Given {
            said_alone: false,
            ..before_write
        };
        assert_eq!(decode::<Given>(&previous), Some(before_said_alone.clone()));
        previous.truncate(previous.len() - 8);
        let before_visit = Given {
            visit: 0,
            ..before_said_alone
        };
        assert_eq!(decode::<Given>(&previous), Some(before_visit.clone()));
        previous.pop();
        let before_story = Given {
            story: false,
            ..before_visit
        };
        assert_eq!(decode::<Given>(&previous), Some(before_story.clone()));
        previous.pop();
        let before_full_width = Given {
            full_width: false,
            ..before_story
        };
        assert_eq!(decode::<Given>(&previous), Some(before_full_width.clone()));
        previous.pop();
        let before_hidden = Given {
            hidden: false,
            ..before_full_width
        };
        assert_eq!(decode::<Given>(&previous), Some(before_hidden.clone()));
        previous.pop();
        let before_latest = Given {
            latest: false,
            ..before_hidden
        };
        assert_eq!(decode::<Given>(&previous), Some(before_latest.clone()));
        previous.pop();
        let before_compose = Given {
            compose: false,
            ..before_latest
        };
        assert_eq!(decode::<Given>(&previous), Some(before_compose.clone()));
        previous.truncate(previous.len() - 8);
        assert_eq!(
            decode::<Given>(&previous),
            Some(Given {
                accessories: 0,
                ..before_compose
            })
        );
        assert_eq!(decode::<Given>(&encode(&now)), Some(now));
    }

    #[test]
    fn a_reader_of_entry_alone_reads_a_given_with_every_field() {
        let now = encode(&Given {
            entry: Some(2),
            rows: Some(9),
            fold: true,
            tag: None,
            notes: 0,
            inline: false,
            intro: None,
            posts: false,
            whole: false,
            rooms: 0,
            seal: 0,
            close_only: true,
            accessories: 4,
            compose: true,
            latest: true,
            hidden: true,
            full_width: true,
            story: true,
            visit: 6,
            said_alone: true,
            write: None,
            root_row: vec![1, 2, 3],
            in_a_card: true,
            followed_beside: Some(2),
            topics: Some(Topics { open: None }),
            writes_to: Some("ada".into()),
            files: FilesHere::Sent,
            floats: Some(RoomLeft::default()),
            floats_on: Some(Ground::default()),
            start: 7,
            at_the_end: Some(AtTheEnd::default()),
            rows_come_first: true,
        });
        assert_eq!(decode::<Option<u64>>(&now), Some(Some(2)));
    }

    #[test]
    fn the_embedders_asks_and_answers_go_and_come_back_whole() {
        let at = Address::of(messaging_trait::Resource::new("chat", "room", "general"));
        let open = SealedOpen {
            at: at.clone(),
            seqs: vec![3, 4],
        };
        assert_eq!(decode::<SealedOpen>(&encode(&open)), Some(open));
        let rooms = RoomsAsk { at: at.clone() };
        assert_eq!(decode::<RoomsAsk>(&encode(&rooms)), Some(rooms));
        let named = NamedRooms {
            rooms: vec![NamedRoom {
                name: "general".into(),
                link: "duck://testnet-0a1b2c3d/chat/general".into(),
                group: Some("jobs".into()),
                offered: true,
            }],
        };
        assert_eq!(decode::<NamedRooms>(&encode(&named)), Some(named));
        let file = SealedFile {
            key: [7; 32],
            chunks: vec![[1; 32], [2; 32]],
            meta: Default::default(),
        };
        let rows = vec![(3, Some(vec![Block::paragraph("hi")])), (4, None)];
        let opened = SealedOpened {
            rows: rows.clone(),
            files: Later(vec![file.clone()]),
        };
        assert_eq!(decode::<SealedOpened>(&encode(&opened)), Some(opened));
        let from_before_files = SealedOpened {
            rows: rows.clone(),
            files: Later::default(),
        };
        assert_eq!(decode(&encode(&rows)), Some(from_before_files));
        let post = PostAsk {
            at: at.clone(),
            message_id: "m1".into(),
            blocks: vec![Block::paragraph("hi")],
            in_timeline: true,
            files: Later(vec![KeptFile {
                file,
                kept_as: Some("m1".into()),
            }]),
        };
        assert_eq!(decode::<PostAsk>(&encode(&post)), Some(post.clone()));
        let words_alone = PostAsk {
            files: Later::default(),
            ..post
        };
        let kept_before_files = (at, "m1", words_alone.blocks.clone(), true);
        assert_eq!(decode(&encode(&kept_before_files)), Some(words_alone));
        let refused = Posted::Refused("no".into());
        assert_eq!(decode::<Posted>(&encode(&refused)), Some(refused));
        assert_eq!(decode(&encode(&Posted::Yours)), Some(Posted::Yours));
        let followed = ThreadFollowed {
            at: Address::of(messaging_trait::Resource::new("chat", "room", "general")),
            root: 2,
            followed: true,
        };
        assert_eq!(decode::<ThreadFollowed>(&encode(&followed)), Some(followed));
    }

    #[test]
    fn a_row_or_piece_its_reader_cannot_read_is_skipped_and_an_appended_field_left_unread() {
        let later_piece = vec![200, 1, 2, 3];
        let text = encode(&Piece::Text("known".into()));
        let details: Vec<Vec<Vec<u8>>> = Vec::new();
        let fields = (
            "a".to_string(),
            5u64,
            Vec::<u64>::new(),
            vec![later_piece, text],
            None::<String>,
            details,
        );
        let mut row = encode(&fields);
        row.extend_from_slice(&[9, 9]);
        let later_row = vec![1, 2, 3];
        let rows = encode(&(vec![row, later_row], None::<Vec<u8>>));
        let read = decode::<Rows>(&rows).expect("the rows read");
        let known = Row {
            key: "a".into(),
            time: 5,
            pieces: vec![Piece::Text("known".into())],
            ..Row::default()
        };
        assert_eq!(read.items, [known]);
    }

    #[test]
    fn rows_go_and_come_back_whole() {
        let rows = Rows {
            items: vec![Row {
                key: "checks@dd75c25".into(),
                time: 9,
                actors: vec![37],
                pieces: vec![
                    Piece::Strong("programs #1606".into()),
                    Piece::Count {
                        n: 3,
                        label: "passed".into(),
                        tone: Tone::Good,
                    },
                    Piece::Grid(vec![("crates".into(), Tone::Danger)]),
                ],
                link: Some("duck://duckpond-725bcad1/forge/programs/change/1606".into()),
                details: vec![vec![Piece::Text("crates: failed".into())]],
                blocks: messaging_trait::parse_message(
                    "**Read** [this](duck://example-0a1b2c3d/forge) <@18>",
                ),
            }],
            next: Some(vec![1]),
            reached: Some(4),
            time: Some(9),
            said_to: vec![(41, 18)],
            told_by: Some(21),
        };
        assert_eq!(decode::<Rows>(&encode(&rows)), Some(rows));
    }

    #[test]
    fn a_row_from_before_its_blocks_or_with_later_ones_still_says_its_words() {
        let said = vec![encode(&Piece::Said("Read this".into()))];
        let details: Vec<Vec<Vec<u8>>> = Vec::new();
        let before = encode(&("now-4", 5u64, vec![21u64], said, None::<String>, details));
        let row = Row {
            key: "now-4".into(),
            time: 5,
            actors: vec![21],
            pieces: vec![Piece::Said("Read this".into())],
            ..Row::default()
        };
        assert_eq!(decode::<Row>(&before), Some(row.clone()));
        let of_a_later_kind = [before.as_slice(), &[1, 0, 0, 0, 200]].concat();
        assert_eq!(decode::<Row>(&of_a_later_kind), Some(row.clone()));
        let with_blocks = encode(&Row {
            blocks: vec![Block::paragraph("Read this")],
            ..row
        });
        assert!(with_blocks.starts_with(&before), "an older reader reads it");
    }

    #[test]
    fn rows_from_before_a_field_read_with_none_and_a_reader_before_it_reads_them_whole() {
        let rows = Rows {
            items: Vec::new(),
            next: Some(vec![2]),
            reached: Some(5),
            time: Some(70),
            said_to: vec![(41, 18)],
            told_by: Some(21),
        };
        let before_reached = encode(&(Vec::<Vec<u8>>::new(), Some(vec![2u8])));
        assert_eq!(
            decode::<Rows>(&before_reached),
            Some(Rows {
                reached: None,
                time: None,
                said_to: Vec::new(),
                told_by: None,
                ..rows.clone()
            })
        );
        let before_time = encode(&(Vec::<Vec<u8>>::new(), Some(vec![2u8]), Some(5u64)));
        assert_eq!(
            decode::<Rows>(&before_time),
            Some(Rows {
                time: None,
                said_to: Vec::new(),
                told_by: None,
                ..rows.clone()
            })
        );
        let before_said_to = encode(&(
            Vec::<Vec<u8>>::new(),
            Some(vec![2u8]),
            Some(5u64),
            Some(70u64),
        ));
        assert_eq!(
            decode::<Rows>(&before_said_to),
            Some(Rows {
                said_to: Vec::new(),
                told_by: None,
                ..rows.clone()
            })
        );
        let before_told_by = encode(&(
            Vec::<Vec<u8>>::new(),
            Some(vec![2u8]),
            Some(5u64),
            Some(70u64),
            vec![(41u64, 18u64)],
        ));
        assert_eq!(
            decode::<Rows>(&before_told_by),
            Some(Rows {
                told_by: None,
                ..rows.clone()
            })
        );
        type BeforeReached = (Vec<Vec<u8>>, Option<Vec<u8>>);
        let old = decode::<BeforeReached>(&encode(&rows));
        assert_eq!(old, Some((Vec::new(), Some(vec![2]))));
        type BeforeTime = (Vec<Vec<u8>>, Option<Vec<u8>>, Option<u64>);
        let old = decode::<BeforeTime>(&encode(&rows));
        assert_eq!(old, Some((Vec::new(), Some(vec![2]), Some(5))));
        type BeforeSaidTo = (Vec<Vec<u8>>, Option<Vec<u8>>, Option<u64>, Option<u64>);
        let old = decode::<BeforeSaidTo>(&encode(&rows));
        assert_eq!(old, Some((Vec::new(), Some(vec![2]), Some(5), Some(70))));
    }

    #[test]
    fn a_thread_open_from_before_a_field_reads_it_at_its_default_and_a_reader_before_it_the_rest() {
        let at = Address::of(messaging_trait::Resource::new("chat", "room", "general"));
        let on_a_reply = ThreadOpen {
            at: at.clone(),
            root: 2,
            seq: Some(6),
            landing: true,
            reply: true,
            root_row: vec![1, 2, 3],
            unasked: true,
        };
        let whole = encode(&on_a_reply);
        let read_before = decode::<(Address, u64, Option<u64>)>(&whole);
        assert_eq!(read_before, Some((at.clone(), 2, Some(6))));
        assert_eq!(decode::<ThreadOpen>(&whole), Some(on_a_reply.clone()));
        let with_its_row = encode(&(at.clone(), 2u64, Some(6u64), true, true, vec![1u8, 2, 3]));
        let by_a_press_alone = ThreadOpen {
            unasked: false,
            ..on_a_reply
        };
        let read = decode::<ThreadOpen>(&with_its_row);
        assert_eq!(read, Some(by_a_press_alone.clone()));
        let written_before = encode(&(at.clone(), 2u64, Some(6u64), true, true));
        let without_its_row = ThreadOpen {
            root_row: Vec::new(),
            ..by_a_press_alone
        };
        let read = decode::<ThreadOpen>(&written_before);
        assert_eq!(read, Some(without_its_row.clone()));
        let landing_before = encode(&(at.clone(), 2u64, Some(6u64), true));
        let to_be_read = ThreadOpen {
            reply: false,
            ..without_its_row
        };
        let read = decode::<ThreadOpen>(&landing_before);
        assert_eq!(read, Some(to_be_read.clone()));
        let pressed_before = encode(&(at.clone(), 2u64, Some(6u64)));
        let by_a_press = ThreadOpen {
            landing: false,
            ..to_be_read
        };
        let read = decode::<ThreadOpen>(&pressed_before);
        assert_eq!(read, Some(by_a_press.clone()));
        let asked_before = encode(&(at, 2u64));
        let on_no_reply = ThreadOpen {
            seq: None,
            ..by_a_press
        };
        assert_eq!(decode::<ThreadOpen>(&asked_before), Some(on_no_reply));
    }

    #[test]
    fn accessories_their_ask_and_a_press_go_and_come_back_whole() {
        let at = Address::of(messaging_trait::Resource::new("chat", "room", "general"));
        let ask = AccessoriesAsk {
            at: at.clone(),
            batch: 3,
            slots: vec![Slot::Byline, Slot::Gutter, Slot::Under],
            messages: vec!["m1".into()],
        };
        assert_eq!(decode::<AccessoriesAsk>(&encode(&ask)), Some(ask));
        let given = Accessories {
            items: vec![Accessory {
                message: "m1".into(),
                slot: Slot::Under,
                pieces: vec![Piece::State {
                    text: "Not delivered".into(),
                    tone: Tone::Warning,
                }],
                hint: "The other workspace did not take it".into(),
                action: Some("reason".into()),
            }],
        };
        assert_eq!(decode::<Accessories>(&encode(&given)), Some(given));
        let act = AccessoryAct {
            at,
            batch: 3,
            message: "m1".into(),
            action: "reason".into(),
        };
        assert_eq!(decode::<AccessoryAct>(&encode(&act)), Some(act));
    }

    #[test]
    fn a_slot_an_accessory_or_a_piece_its_reader_cannot_read_is_skipped_alone() {
        let at = Address::of(messaging_trait::Resource::new("chat", "room", "general"));
        let later_slot = vec![200u8];
        let slots = vec![later_slot, encode(&Slot::Under)];
        let ask = encode(&(at, 1u64, slots, vec!["m1".to_string()]));
        let read = decode::<AccessoriesAsk>(&ask).expect("the ask reads");
        assert_eq!(read.slots, [Slot::Under]);
        let later_piece = vec![200u8, 1, 2];
        let pieces = vec![later_piece, encode(&Piece::Text("sent".into()))];
        let fields = (
            "m1".to_string(),
            Slot::Byline,
            pieces,
            "Delivered".to_string(),
            None::<String>,
        );
        let mut known_item = encode(&fields);
        known_item.extend_from_slice(&[9, 9]);
        let in_a_later_slot = encode(&(
            "m2".to_string(),
            200u8,
            Vec::<Vec<u8>>::new(),
            String::new(),
            None::<String>,
        ));
        let answered = encode(&vec![in_a_later_slot, known_item]);
        let read = decode::<Accessories>(&answered).expect("the answer reads");
        let known = Accessory {
            message: "m1".into(),
            slot: Slot::Byline,
            pieces: vec![Piece::Text("sent".into())],
            hint: "Delivered".into(),
            action: None,
        };
        assert_eq!(read.items, [known]);
    }
}
