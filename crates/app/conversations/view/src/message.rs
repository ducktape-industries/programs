//! One message as the frame draws it: a row the program served, folded
//! with the name directory into author lines, bodies and styled runs, and
//! grouped into runs the way Slack groups them.
use std::collections::HashMap;

use conversations_contract::{
    AccountNumber, Address, Block, Category, Kind, Mark, MsgRow, Notice, Principal, Reaction, Span,
    namespace as ids,
};
use rooms_trait::lines;
use view::HighlightStyle;
use view::motion::{Motion, Timing};
use view::prelude::*;

use crate::Conversation;
use crate::pressed_on::{Holder, heard_on_its_links};
use crate::ui::pill::{Posted, Tag};
use crate::words;
use view::accounts::Names;

/// One message as the frame draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: String,
    /// 0 for a pending row
    pub seq: u64,
    /// who wrote it; a run of messages is one principal's
    pub from: Principal,
    /// news of a program this room asked to hear, which chat tells it in that program's name
    pub is_heard: bool,
    pub author: String,
    pub spoken: String,
    /// the message as one run of plain text: the copy range's line
    pub body: String,
    /// the editable markdown of the same body, mentions as stable tokens
    pub edit_body: String,
    /// the message as chat keeps it; the frame styles it as it draws
    pub blocks: Vec<Block>,
    pub pending: bool,
    pub edited: bool,
    pub deleted: bool,
    pub reply_count: u64,
    pub thread: Option<u64>,
    /// Opens a run: the first message, one whose author differs from the
    /// one above, the first unread, or one after a long quiet (see
    /// [`mark_message_groups`]).
    pub show_author: bool,
    pub newest_face: bool,
    /// The first served row of its day, so its separator is drawn above it
    /// ([`mark_message_groups`], [`new_day`]).
    pub opens_day: bool,
    /// What began with it, which is said above it ([`mark_message_groups`]).
    pub begins: Option<Begins>,
    /// What stands over it at the whole width ([`mark_message_groups`]).
    pub parting: Parting,
    /// The pane was opened on it, so it says who wrote it: the row that said so for its run may
    /// stand above the pane's top ([`crate::Drawn::opened_on`]).
    pub opened_on: bool,
    pub took: Took,
    /// the author is an agent
    pub agent: bool,
    /// what the author is beside a person, by its name: "Agent · managed
    /// by Dev", "Program · forge" ([`Names::badge`])
    pub badge: Option<String>,
    pub network: Option<String>,
    pub logo: Option<String>,
    pub time: Option<u64>,
    pub edited_at: Option<u64>,
    pub reactions: Vec<Reaction>,
    // a program's own post ([`conversations_contract::program_post`]): shown as that program's event, not as a
    // code block
    pub system: Option<SystemLine>,
    pub origin: Option<Origin>,
    pub(crate) post: Option<std::rc::Rc<crate::origins::Post>>,
    pub joined: bool,
    pub failed: bool,
    /// It goes out once its network is back, and says so under its words.
    pub waits: bool,
    pub is_sent: bool,
    /// The chain's time as it was sent from here, till its block gives it its own.
    pub sent_at: Option<u64>,
    pub unlisted: Option<Unlisted>,
    /// The network holds it sealed, or it is on its way there sealed.
    pub sealed: bool,
    /// It was written in the clear in a conversation sealed by then, as an agent does that posts there
    /// from another of its conversations.
    pub in_the_open: bool,
    /// The reader's own newest sealed message, with nothing after it.
    pub just_sealed: bool,
    pub(crate) led: Option<std::rc::Rc<crate::story::Led>>,
}

/// An answer's message its room does not list yet: still written, with what its last line said before
/// the newest piece of it came and whether its agent may yet say others in its place, or posted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlisted {
    Written {
        stood: Vec<Span>,
        may_give_way: bool,
    },
    Posted,
}

/// The newest piece of a line that is still written: what the line said before it, and whether the line may
/// give way.
#[derive(Clone, Copy)]
pub(crate) struct Newest<'a> {
    stood: &'a [Span],
    may_give_way: bool,
}

impl Newest<'_> {
    fn ink(&self, theme: &Theme) -> Hsla {
        match self.may_give_way {
            true => theme.muted,
            false => theme.foreground,
        }
    }

    /// The end of what `text` said before. A word the piece only ends goes with it, since letters on
    /// two sides of a change of colour are shaped apart and would come together as it goes.
    fn begins(&self, text: &str, names: &Names) -> usize {
        let stood: String = (said_spans(self.stood, names).into_iter())
            .map(|span| span.text)
            .collect();
        let Some(more) = text.strip_prefix(&stood) else {
            return text.len();
        };
        let ends_a_word = stood.is_empty() || stood.ends_with(char::is_whitespace);
        let goes_with_it = (more.split_inclusive(char::is_whitespace))
            .next()
            .filter(|_| !ends_a_word);
        stood.len() + goes_with_it.map_or(0, str::len)
    }
}

/// The conversation an agent's post came from: a few words after its author's name, none until its
/// room's name is read; the link that opens its place where another one shows, and that place's title
/// where the words say it by a number; and what a pointer over them reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub conversation: u64,
    pub label: Option<String>,
    pub title: Option<String>,
    pub opens: Option<String>,
    pub about: Vec<String>,
}

// A program's own post as the frame draws it: the program, what the line says, and the
// program's room it is about (`forge:web:3`), which its link opens where the program shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemLine {
    pub program: String,
    pub namespace: String,
    pub said: String,
    pub room: String,
}

// A program's post in a room of its own says its code, about that room. Posted in another room
// (forge's lines in a job's room), a code ending `<name> <n>` is about the program's room
// `<program>:<name>:<n>` and reads `<name> #<n> <event>`: `opened programs 213` is
// `programs #213 opened`, about `forge:programs:213`.
pub fn system_line(program: &str, namespace: &str, code: &str, channel: &str) -> SystemLine {
    let own = ids::is_of(channel, namespace);
    let about = || {
        let (rest, n) = code.rsplit_once(' ')?;
        let n: u64 = n.parse().ok()?;
        let (event, name) = rest.rsplit_once(' ')?;
        Some((event, name, n))
    };
    match about().filter(|_| !own) {
        Some((event, name, n)) => SystemLine {
            program: program.into(),
            namespace: namespace.into(),
            said: format!("{name} #{n} {event}"),
            room: ids::id(namespace, &format!("{name}:{n}")),
        },
        None => SystemLine {
            program: program.into(),
            namespace: namespace.into(),
            said: code.into(),
            room: channel.into(),
        },
    }
}

impl ChatMessage {
    /// Whether its words are grey, being no message yet: a post of the reader's own that the network
    /// does not hold, or what an agent writes that may give way.
    pub(crate) fn unconfirmed(&self) -> bool {
        match self.unlisted {
            Some(_) => self.may_give_way(),
            None => self.pending && !self.is_sent,
        }
    }

    pub(crate) fn may_give_way(&self) -> bool {
        matches!(
            self.unlisted,
            Some(Unlisted::Written {
                may_give_way: true,
                ..
            })
        )
    }

    pub(crate) fn is_told_as_written(&self) -> bool {
        self.led.is_some() && self.is_written()
    }

    /// Whether its agent writes it still.
    pub(crate) fn is_written(&self) -> bool {
        self.newest().is_some()
    }

    pub(crate) fn newest(&self) -> Option<Newest<'_>> {
        match self.unlisted.as_ref()? {
            Unlisted::Written {
                stood,
                may_give_way,
            } => Some(Newest {
                stood,
                may_give_way: *may_give_way,
            }),
            Unlisted::Posted => None,
        }
    }

    fn conversation(&self) -> Option<u64> {
        self.origin.as_ref().map(|origin| origin.conversation)
    }

    pub(crate) fn home(&self) -> Option<design::Network<'_>> {
        let logo = self.logo.as_deref();
        (self.network.as_deref()).map(|name| design::Network { name, logo })
    }

    pub(crate) fn in_thread(&self) -> crate::InThread {
        crate::InThread::of(self.seq, self.thread)
    }

    pub(crate) fn reacted(&self, emoji: &str) -> bool {
        self.reactions
            .iter()
            .any(|reaction| reaction.emoji == emoji && reaction.reacted_by_me)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatSpan {
    pub text: String,
    pub style: SpanStyle,
}

/// The one style arm a run renders through: a link outranks every other
/// mark, a mention outranks code, code outranks emphasis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpanStyle {
    Plain,
    Bold,
    Italic,
    BoldItalic,
    Link(String),
    /// the account the mention names, in decimal ("" for a program)
    Mention(String),
    Code,
}

pub fn chat_message(
    row: MsgRow,
    names: &Names,
    rooms: &crate::links::Rooms,
    stored: &crate::programs::Programs,
) -> ChatMessage {
    let room = crate::message::room_id(&row);
    let system = conversations_contract::program_post(&row, names.program(&row.author))
        .map(|(program, code)| system_line(program, stored.program(program), code, &room));
    let joined = (stored.chat_kept())
        .and_then(|chat| lines::joined_by(chat, &row.message_id, &row.blocks))
        .filter(|_| !row.deleted)
        .map(|by| words::joined(by.map(|by| names.author(by)).as_deref()));
    let is_joined = joined.is_some();
    let from = told_by(&row, names, stored);
    let time = (row.seq != 0).then_some(row.time);
    let edited = row.rev > 0 && !row.deleted;
    let (body, edit_body, blocks) = if row.deleted {
        (
            words::MESSAGE_DELETED.to_string(),
            String::new(),
            vec![Block::paragraph(words::MESSAGE_DELETED)],
        )
    } else {
        let blocks = conversations_contract::citations::normalize(&row.blocks, &[]);
        (
            message_body(&blocks, names),
            conversations_contract::typed_text(&blocks),
            rooms.blocks(blocks),
        )
    };
    let home = names.network(&from);
    ChatMessage {
        is_heard: from != row.author,
        id: row.message_id,
        seq: row.seq,
        author: names.author(&from),
        spoken: names.spoken(&from),
        body: joined.unwrap_or(body),
        edit_body,
        blocks,
        pending: time.is_none(),
        edited,
        deleted: row.deleted,
        reply_count: row.reply_count,
        thread: row.thread,
        show_author: true,
        newest_face: false,
        opens_day: time.is_some(),
        begins: None,
        parting: Parting::default(),
        opened_on: false,
        took: Took::default(),
        agent: agent(names, &from),
        badge: names.badge(&from),
        network: home.map(|home| home.name.to_owned()),
        logo: home.and_then(|home| home.logo).map(str::to_owned),
        from,
        time,
        edited_at: row.edited_at,
        reactions: row.reactions,
        system,
        origin: None,
        post: None,
        joined: is_joined,
        failed: false,
        waits: false,
        is_sent: false,
        sent_at: None,
        unlisted: None,
        sealed: false,
        in_the_open: false,
        just_sealed: false,
        led: None,
    }
}

/// Whom a message is shown as from: its author, or the program whose news a room's line tells.
fn told_by(row: &MsgRow, names: &Names, stored: &crate::programs::Programs) -> Principal {
    let chat = stored.chat_kept();
    names
        .program(&row.author)
        .filter(|author| Some(stored.program(author)) == chat)
        .and_then(|author| lines::heard_from(stored.program(author), &row.message_id))
        .map_or_else(|| row.author.clone(), Principal::Account)
}

/// Whether the roster says `principal` is an agent.
pub fn agent(names: &Names, principal: &Principal) -> bool {
    matches!(
        names.kind(principal),
        Some(Kind::Program {
            category: Category::Agent,
            ..
        })
    )
}

pub(crate) fn notice_spans(notice: &Notice, chain: &str) -> Vec<Span> {
    let link = (notice.link.as_deref()).and_then(|link| crate::links::notice_link(chain, link));
    let text = match notice.subject.is_empty() {
        true => link.clone().unwrap_or_default(),
        false => notice.subject.clone(),
    };
    let subject = Span {
        text,
        marks: link.into_iter().map(Mark::Link).collect(),
    };
    std::iter::once(subject)
        .chain(after_the_subject(notice))
        .collect()
}

/// A notice's words as they are drawn: its link stands under its subject, and is written out only
/// where it is all the notice has.
fn notice_said(notice: &Notice, names: &Names) -> String {
    let said = notice.subject.clone() + &span_text(&after_the_subject(notice), names);
    match said.trim() {
        "" => notice.link.clone().unwrap_or_default(),
        said => said.to_owned(),
    }
}

/// What a notice says under `title`, which may be its subject already.
pub(crate) fn notice_under(title: Option<&str>, notice: &Notice, names: &Names) -> Option<String> {
    let after = span_text(&after_the_subject(notice), names);
    conversations_contract::notice_beside(title, notice, &after)
}

fn after_the_subject(notice: &Notice) -> Vec<Span> {
    let mut spans = Vec::new();
    if let Some(status) = words::notice_status(notice.status) {
        spans.push(Span::plain(" "));
        spans.push(Span {
            text: status.to_owned(),
            marks: vec![Mark::Bold],
        });
    }
    if !notice.detail.is_empty() {
        spans.push(Span::plain(format!(" — {}", notice.detail)));
    }
    for (at, account) in notice.concerns.iter().enumerate() {
        spans.push(Span::plain(match at {
            0 => format!(" · {} ", words::NOTICE_FOR),
            _ => ", ".to_owned(),
        }));
        spans.push(Span {
            text: format!("<@{account}>"),
            marks: vec![Mark::Mention(Principal::Account(*account))],
        });
    }
    spans
}

pub(crate) fn accounts_tagged(blocks: &[Block]) -> impl Iterator<Item = AccountNumber> + '_ {
    let told_of = conversations_contract::every_block(blocks)
        .filter_map(|block| match block {
            Block::Notice(notice) => Some(&notice.concerns),
            _ => None,
        })
        .flatten()
        .copied();
    conversations_contract::attributed::mentioned(blocks).chain(told_of)
}

pub(crate) fn notice_tone(
    status: conversations_contract::message::Status,
    theme: &view::Theme,
) -> view::Hsla {
    use conversations_contract::message::Status;
    match status {
        Status::Note => theme.muted,
        Status::Running => theme.accent,
        Status::Passed => theme.success,
        Status::Failed => theme.danger,
    }
}

/// A quiet longer than this opens a new run, as Slack's does.
pub const GROUP_GAP_MS: u64 = 5 * 60 * 1000;

/// How far the reader had read as they came, and who they are: what they write themself is never new.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadTo {
    pub(crate) seq: u64,
    pub(crate) reader: Option<Principal>,
}

pub fn unread_seq(messages: &[ChatMessage], read: Option<&ReadTo>) -> Option<u64> {
    let read = read?;
    let is_new = |message: &&ChatMessage| {
        let is_the_readers = read.reader.as_ref() == Some(&message.from);
        !message.pending && !is_the_readers && message.seq > read.seq
    };
    messages.iter().find(is_new).map(|message| message.seq)
}

const DAY_MS: u64 = 86_400_000;

pub fn zone() -> u64 {
    design::local(DAY_MS)
}

/// The reader's day a time in milliseconds falls on, as a number two
/// times compare by.
pub fn day_of(millis: u64) -> u64 {
    design::local(millis) / DAY_MS
}

// The day message `index` opens, as its separator says it ([`day_label`]), when it is the first
// of its day as `mark_message_groups` found it.
pub fn new_day(messages: &[ChatMessage], index: usize, today: Option<u64>) -> Option<String> {
    let message = messages.get(index).filter(|message| message.opens_day)?;
    let label = |time| day_label(time, today);
    Some(message.time.map_or_else(|| words::TODAY.into(), label))
}

// A day as both designs' separators say it: Today and Yesterday by `today`, the chain's day in
// the reader's zone ([`day_of`]), and any other day by its date.
pub fn day_label(time: u64, today: Option<u64>) -> String {
    let day = day_of(time);
    match today {
        Some(today) if today == day => words::TODAY.into(),
        Some(today) if today == day + 1 => words::YESTERDAY.into(),
        _ => design::day(time),
    }
}

/// What stands around a pane's messages and is none of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// The time of what the first stands under, where that is drawn outside the pane, as a thread's
    /// root is.
    pub under: Option<u64>,
    pub starts: Starts,
    /// The messages whose thread is open below them: what others say stands between each and the
    /// next, which so says whose it is even where it goes on from there.
    pub unfolded: Vec<u64>,
}

/// Where a sealed conversation begins, each time by the newest message from before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Starts {
    /// Its first encrypted words, where it stood open until then: 0 where nothing was said before.
    pub sealed: Option<u64>,
    /// Each time it was started anew.
    pub again: Vec<u64>,
}

impl Starts {
    fn between(&self, above: &ChatMessage, this: &ChatMessage) -> Option<Begins> {
        let between = above.seq.max(1)..this.seq;
        let is_here = |newest: &u64| between.contains(newest);
        let again = self.again.iter().any(is_here).then_some(Begins::Again);
        again.or(self.sealed.filter(is_here).map(|_| Begins::Sealed))
    }
}

/// Slack-style grouping: a message shows its author header only when it
/// opens a run. Deleted messages, a post its delivery failed, the unread divider, the message the
/// pane was opened on, another of an agent's conversations, and a quiet longer than [`GROUP_GAP_MS`]
/// always break a run, as do a thread open below the message above and each start of a sealed
/// conversation ([`Around`]).
/// Laid at the whole width, one that stands bare opens a run too, unless it goes on from a bare one
/// above ([`ChatMessage::goes_on`]), since a box of the reader's own words says no name; and `lay` says
/// what parts the two.
/// A row whose day differs from the row above it (or that has none above) opens its day. A pending
/// row carries no time and is of `today`, as it is once served, so its day stands from the moment it
/// is sent; one whose delivery failed is of no day. Its quiet is counted from when it was sent, so
/// that its author's name stands over it from then on too. The first of those that wait for their network
/// opens a group, since what it waits for is said beside that name.
pub fn mark_message_groups(
    messages: &mut [ChatMessage],
    read: Option<&ReadTo>,
    around: &Around,
    today: Option<u64>,
    lay: &Lay,
) {
    let unread = unread_seq(messages, read);
    let mut last_day = around.under.map(day_of);
    let mut newest_faces: HashMap<AccountNumber, usize> = HashMap::new();
    for index in 0..messages.len() {
        let this = &messages[index];
        let day = this.time.map(day_of).or(today.filter(|_| !this.failed));
        let opens_day = day.is_some_and(|day| last_day.replace(day) != Some(day));
        let above = index.checked_sub(1).map(|i| &messages[i]);
        let begins = above.and_then(|above| around.starts.between(above, this));
        let in_the_open = (around.starts.sealed)
            .is_some_and(|newest| !this.sealed & !this.deleted & (this.seq > newest));
        let opens = above.is_none_or(|above| {
            this.deleted
                || above.deleted
                || this.failed
                || above.failed
                || (this.waits && !above.waits)
                || above.from != this.from
                || above.conversation() != this.conversation()
                || unread == Some(this.seq)
                || opens_day
                || begins.is_some()
                || around.unfolded.contains(&above.seq)
                || this.opened_on
                || this.led.is_some()
                || (lay.leaves_bare(this) && !(lay.leaves_bare(above) && this.goes_on(above)))
                || (this.time.or(this.sent_at))
                    .zip(above.time.or(above.sent_at))
                    .is_some_and(|(now, then)| now.saturating_sub(then) > GROUP_GAP_MS)
        });
        let parting = opens.then(|| lay.parts(above, this));
        let agent = this.from.account().filter(|_| this.agent && opens);
        let older = agent.and_then(|agent| newest_faces.insert(agent, index));
        messages[index].show_author = opens;
        messages[index].opens_day = opens_day;
        messages[index].parting = parting.unwrap_or_default();
        messages[index].newest_face = agent.is_some();
        if let Some(older) = older {
            messages[older].newest_face = false;
        }
        messages[index].begins = begins;
        messages[index].in_the_open = in_the_open;
    }
}

/// What of a sealed conversation begins with a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begins {
    /// Its seal: what stands above was written in the open.
    Sealed,
    /// The sealed conversation anew.
    Again,
}

impl Begins {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Begins::Sealed => "sealed-from",
            Begins::Again => "again",
        }
    }

    pub(crate) fn title(self) -> Words {
        match self {
            Begins::Sealed => words::SEALED_FROM_HERE,
            Begins::Again => words::STARTED_AGAIN,
        }
    }

    pub(crate) fn caption(self) -> Words {
        match self {
            Begins::Sealed => words::SEALED_FROM_HERE_CAPTION,
            Begins::Again => words::STARTED_AGAIN_CAPTION,
        }
    }
}

/// How a pane lays its messages out: each beside its face, or at its whole width, the reader's own
/// in a box and anyone else's bare. `root` is the thread's, where the pane is one, and `has_older`
/// says that messages over the ones it holds are not read yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lay {
    BesideFaces,
    WholeWidth {
        reader: Option<Principal>,
        root: Option<u64>,
        has_older: bool,
    },
}

/// What stands over a message laid at the whole width, to part it from the one above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parting {
    #[default]
    Nothing,
    Space,
    Line,
}

impl Lay {
    fn leaves_bare(&self, message: &ChatMessage) -> bool {
        match self {
            Lay::BesideFaces => false,
            Lay::WholeWidth { reader, .. } => !message.is_said_by(reader.as_ref()),
        }
    }

    /// A thread's root ends in its count of replies, so nothing parts the first from it. Where older
    /// ones are not read yet, the one over the first is taken for a bare one, as most are, so that it
    /// stays where it is as they land.
    fn parts(&self, above: Option<&ChatMessage>, message: &ChatMessage) -> Parting {
        let Lay::WholeWidth {
            root, has_older, ..
        } = self
        else {
            return Parting::Nothing;
        };
        let above = above.filter(|above| *root != Some(above.seq));
        let is_the_root = *root == Some(message.seq);
        let is_the_first = above.is_none() && !has_older;
        if is_the_root || is_the_first {
            return Parting::Nothing;
        }
        let both_bare =
            self.leaves_bare(message) && above.is_none_or(|above| self.leaves_bare(above));
        match both_bare {
            true => Parting::Line,
            false => Parting::Space,
        }
    }
}

/// What a message took over from a deleted one above it, which opens as that one's place closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Took {
    pub head: bool,
    pub day: bool,
    pub begins: bool,
    pub unread: bool,
}

impl ChatMessage {
    pub(crate) fn takes_over(&mut self, was: &ChatMessage, line: (Option<u64>, Option<u64>)) {
        let (unread_was, unread) = line;
        let line_moved_here = unread == Some(self.seq) && unread_was != unread;
        self.took = Took {
            head: was.took.head || (self.show_author && !was.show_author),
            day: was.took.day || (self.opens_day && !was.opens_day),
            begins: was.took.begins || (self.begins.is_some() && was.begins.is_none()),
            unread: was.took.unread || line_moved_here,
        };
        if !self.show_author {
            self.parting = was.parting;
        }
        self.show_author |= was.show_author;
    }

    /// Words of the reader's own, which stand in a box at the whole width.
    pub(crate) fn is_said_by(&self, reader: Option<&Principal>) -> bool {
        let is_mine = reader == Some(&self.from);
        let is_said = self.system.is_none() && !self.joined;
        is_mine && is_said
    }

    /// A person types in bursts and a program tells events, so one of a single piece goes on under
    /// the name above it; an agent's post is an answer of its own.
    fn goes_on(&self, above: &ChatMessage) -> bool {
        let is_one_piece = |message: &ChatMessage| {
            let blocks = message.blocks.as_slice();
            matches!(blocks, [Block::Paragraph(_) | Block::Notice(_)]) || message.system.is_some()
        };
        !self.agent && is_one_piece(above) && is_one_piece(self)
    }

    pub(crate) fn stands_headed(&self) -> bool {
        self.show_author && !self.took.head
    }
}

pub(crate) fn place_key(id: &str) -> String {
    format!("chat-message-{id}-place")
}

/// The message as one run of plain text — the copy range's lines and the
/// search hit's preview. A mention reads as the NAME it addresses.
pub fn message_body(blocks: &[Block], names: &Names) -> String {
    body_text(
        &conversations_contract::citations::normalize(blocks, &[]),
        names,
        For::Copying,
    )
}

pub(crate) fn heard(message: &ChatMessage, names: &Names) -> String {
    words_of(message, names, For::Hearing)
}

pub(crate) fn blocks_heard(blocks: &[Block], names: &Names) -> String {
    body_text(blocks, names, For::Hearing)
}

pub(crate) fn quoted(message: &ChatMessage, names: &Names) -> String {
    words_of(message, names, For::Quoting)
}

fn words_of(message: &ChatMessage, names: &Names, to: For) -> String {
    if let Some(post) = &message.system {
        return post.said.clone();
    }
    match message.joined || message.blocks.is_empty() {
        true => message.body.clone(),
        false => body_text(&message.blocks, names, to),
    }
}

/// What a message's words are written out for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum For {
    Copying,
    Hearing,
    Quoting,
}

fn body_text(blocks: &[Block], names: &Names, to: For) -> String {
    let is_heard = to == For::Hearing;
    let is_copied = to == For::Copying;
    blocks
        .iter()
        .filter(|block| is_copied || !matches!(block, Block::Divider))
        .map(|block| match block {
            Block::Details { summary, blocks } => {
                let pieces = [span_text(summary, names), body_text(blocks, names, to)];
                let said: Vec<String> = (pieces.into_iter())
                    .filter(|piece| !piece.is_empty())
                    .collect();
                said.join("\n")
            }
            Block::Paragraph(spans) => span_text(spans, names),
            Block::Quote(spans) => format!("“{}”", span_text(spans, names)),
            Block::Code { lang, text } => match lang {
                Some(lang) => format!("{lang}\n{text}"),
                None => text.clone(),
            },
            Block::Divider => "────────".to_owned(),
            Block::Attachment(file) if is_heard => words::file_heard(file),
            Block::Attachment(file) => file.name.clone(),
            Block::Notice(notice) if is_copied => conversations_contract::notice_text(notice),
            Block::Notice(notice) => notice_said(notice, names),
            Block::Citations(citations) => conversations_contract::citations::text(citations),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn said_spans(spans: &[Span], names: &Names) -> Vec<ChatSpan> {
    let has_no_mark = spans.iter().all(|span| span.marks.is_empty());
    if has_no_mark {
        return vec![ChatSpan {
            text: span_text(spans, names),
            style: SpanStyle::Plain,
        }];
    }
    let mut styled: Vec<ChatSpan> = Vec::new();
    for span in spans {
        let mut text = span_display(span, names);
        if text.is_empty() {
            continue;
        }
        let is_reference = span
            .marks
            .iter()
            .any(|mark| matches!(mark, Mark::Citation(_)));
        let raised = is_reference.then(|| raised_figures(&text)).flatten();
        if let Some(figures) = raised {
            hug_preceding_text(&mut styled);
            let follows_raised_figures = styled
                .last()
                .is_some_and(|preceding| preceding.text.ends_with(SUPERSCRIPT_FIGURES));
            text = if follows_raised_figures {
                format!("\u{2009}{figures}")
            } else {
                figures
            };
        }
        let link = span.marks.iter().find_map(|mark| match mark {
            Mark::Link(url) => Some(url.clone()),
            _ => None,
        });
        let mention = span.marks.iter().find_map(|mark| match mark {
            Mark::Mention(Principal::Account(account)) => Some(account.to_string()),
            Mark::Mention(_) => Some(String::new()),
            Mark::RoomMention(_) => Some(String::new()),
            _ => None,
        });
        let bold = span.marks.contains(&Mark::Bold);
        let italic = span.marks.contains(&Mark::Italic);
        let code = span.marks.contains(&Mark::Code);
        let style = match (link, mention, bold, italic) {
            (Some(url), _, _, _) => SpanStyle::Link(url),
            (None, Some(account), _, _) => SpanStyle::Mention(account),
            (None, None, _, _) if code => SpanStyle::Code,
            (None, None, true, true) => SpanStyle::BoldItalic,
            (None, None, true, false) => SpanStyle::Bold,
            (None, None, false, true) => SpanStyle::Italic,
            (None, None, false, false) => SpanStyle::Plain,
        };
        styled.push(ChatSpan { text, style });
    }
    styled
}

const SUPERSCRIPT_FIGURES: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

fn raised_figures(reference: &str) -> Option<String> {
    let number = reference.strip_prefix('[')?.strip_suffix(']')?;
    if number.is_empty() {
        return None;
    }
    number
        .chars()
        .map(|figure| {
            figure
                .to_digit(10)
                .map(|digit| SUPERSCRIPT_FIGURES[digit as usize])
        })
        .collect()
}

fn hug_preceding_text(styled: &mut Vec<ChatSpan>) {
    let Some(preceding) = styled.last_mut() else {
        return;
    };
    if preceding.style == SpanStyle::Code {
        return;
    }
    preceding.text.truncate(preceding.text.trim_end().len());
    if preceding.text.is_empty() {
        styled.pop();
    }
}

/// Spans to text; a mention plate shows the account's current name.
pub fn span_text(spans: &[Span], names: &Names) -> String {
    spans.iter().map(|span| span_display(span, names)).collect()
}

fn span_display(span: &Span, names: &Names) -> String {
    span.marks
        .iter()
        .find_map(|mark| match mark {
            Mark::Mention(principal) => Some(names.mention(principal)),
            _ => None,
        })
        .unwrap_or_else(|| span.text.clone())
}

pub(crate) struct Run {
    pub text: String,
    pub style: HighlightStyle,
    pub target: Option<String>,
    pub code: bool,
    pub tag: Option<Tag>,
}

impl Run {
    fn marks(&self, range: &std::ops::Range<usize>) -> impl Iterator<Item = view::wire::TextMark> {
        use view::wire::Mark;
        let code = self.code.then_some(Mark::Code);
        let link = self.target.clone().map(Mark::Link);
        let range = range.clone();
        (code.into_iter().chain(link)).map(move |mark| view::wire::TextMark {
            range: range.clone().into(),
            mark,
        })
    }

    fn word(&self, word: &str) -> view::Div {
        let range = 0..word.len();
        let is_plain = self.style == HighlightStyle::default();
        let looks = (!is_plain).then(|| (range.clone(), self.style));
        let code = self.code.then(|| view::wire::TextMark {
            range: range.into(),
            mark: view::wire::Mark::Code,
        });
        let word = StyledText::new(word.to_owned())
            .with_highlights(looks)
            .with_marks(code);
        div().child(word)
    }

    pub(crate) fn of(span: &ChatSpan, style: HighlightStyle, target: Option<&String>) -> Run {
        Run {
            text: span.text.clone(),
            style,
            target: target.filter(|target| !target.is_empty()).cloned(),
            code: false,
            tag: None,
        }
    }

    pub(crate) fn mention(
        span: &ChatSpan,
        account: &String,
        posted: Option<&Posted>,
        style: HighlightStyle,
    ) -> Run {
        let tag = posted.and_then(|posted| posted.tag(account, &span.text));
        let style = match tag {
            Some(_) => HighlightStyle::default(),
            None => style,
        };
        Run {
            tag,
            ..Run::of(span, style, Some(account))
        }
    }
}

/// A line of a message's text as a frame draws it: its runs in one text, with its pills and pictures
/// over the words they stand for, or, in an app that draws none over a text, the words and pictures of
/// a line that names a custom emoji flowing in a wrapping row. A line that is still written stands in a
/// box whose colour its newest words take.
pub(crate) enum Line {
    Text(InteractiveText),
    Flow(view::Stateful<view::Div>),
    Written(view::Stateful<view::Div>),
}

impl Styled for Line {
    fn style(&mut self) -> &mut view::StyleRefinement {
        match self {
            Line::Text(text) => text.style(),
            Line::Flow(line) | Line::Written(line) => line.style(),
        }
    }
}

impl IntoElement for Line {
    type Element = AnyElement;

    fn into_element(self) -> AnyElement {
        match self {
            Line::Text(text) => text.into_any_element(),
            Line::Flow(line) | Line::Written(line) => line.into_any_element(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drawn_line(
    id: ElementId,
    spans: &[Span],
    chat: &Conversation,
    heard: (&crate::find::Found, Option<Holder>),
    height: view::Rems,
    (newest, turn): (Option<(Newest<'_>, &Theme)>, Option<usize>),
    cx: &mut Context<Conversation>,
    run: impl Fn(&ChatSpan) -> Run,
) -> Line {
    let custom = &chat.custom;
    let styled = said_spans(spans, chat.names());
    let shows = styled
        .iter()
        .any(|span| span.style != SpanStyle::Code && custom.shows(&span.text));
    let one_text_holds_it = !shows || chat.host_draws_ranges;
    if one_text_holds_it {
        let pictures = (shows || turn.is_some()).then_some((custom, height));
        let Some((newest, theme)) = newest else {
            let line = one_text(id, &styled, pictures, heard, (None, turn), cx, run);
            return Line::Text(line);
        };
        let text: String = styled.iter().map(|span| span.text.as_str()).collect();
        let ink = newest.ink(theme);
        let stands = Some((newest.begins(&text, chat.names()), ink));
        let piece = format!("{id}-written-{}", text.len());
        let line = one_text(id, &styled, pictures, heard, (stands, None), cx, run);
        return Line::Written(comes_clear(piece, ink).child(line));
    }
    let flow = flow(id, &styled, custom, heard.0, height, cx, run);
    Line::Flow(flow.w_full())
}

/// The box of a line that is still written, one for each piece of it, whose colour comes from faint to
/// clear once.
fn comes_clear(piece: String, ink: Hsla) -> view::Stateful<view::Div> {
    let faint = view::StyleRefinement::default().text_color(ink.opacity(0.));
    (div().id(piece).w_full())
        .text_color(ink)
        .motion(design::clears_from(faint, design::ARRIVE))
}

fn flow(
    id: ElementId,
    styled: &[ChatSpan],
    custom: &crate::custom::Custom,
    found: &crate::find::Found,
    height: view::Rems,
    cx: &mut Context<Conversation>,
    run: impl Fn(&ChatSpan) -> Run,
) -> view::Stateful<view::Div> {
    let mut flow = div().id(id.clone()).flex().flex_wrap().items_center();
    let mut at = 0;
    for span in styled {
        let mut drawn = run(span);
        let stays_whole = span.style == SpanStyle::Code || drawn.tag.is_some();
        let pieces = match stays_whole {
            true => vec![crate::custom::Piece::Text(drawn.text.clone())],
            false => custom.pieces(&drawn.text),
        };
        for piece in pieces {
            at += 1;
            flow = match piece {
                crate::custom::Piece::Break => flow.child(div().w_full()),
                crate::custom::Piece::Emoji { shown, picture } => {
                    flow.child(crate::custom::picture(&shown, &picture, height))
                }
                crate::custom::Piece::Text(text) => {
                    let piece = ElementId::Name(format!("{id}-{at}").into());
                    flow.child(word(piece, text, &mut drawn, found, cx))
                }
            };
        }
    }
    flow
}

fn word(
    id: ElementId,
    text: String,
    drawn: &mut Run,
    found: &crate::find::Found,
    cx: &mut Context<Conversation>,
) -> InteractiveText {
    let range = 0..text.len();
    let pill = (drawn.tag.take()).map(|tag| tag.pill(found.mark_over(&text, &range)));
    let highlights = match pill {
        Some(_) => Vec::new(),
        None => found.marks(&text, vec![(range.clone(), drawn.style)]),
    };
    let styled = StyledText::new(text)
        .with_highlights(highlights)
        .with_marks(drawn.marks(&range));
    let word = InteractiveText::new(id, styled);
    let word = match pill {
        Some(pill) => word.draw_over(range.clone(), pill),
        None => word,
    };
    let Some(target) = drawn.target.clone() else {
        return word;
    };
    let open = cx.processor(move |chat, _: usize, _window, cx| {
        chat.open_link(target.clone(), cx);
    });
    word.on_click(vec![range], open)
}

const WORD_AFTER_WORD_MS: u32 = 45;
const LAST_WORDS_AFTER_MS: u32 = 6_000;

/// How far a message is that comes word by word: hidden until it begins, then with the turn of the
/// first word of what is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comes {
    Hidden,
    Turn(usize),
}

impl Comes {
    pub(crate) fn past(self, words: usize) -> Self {
        match self {
            Self::Hidden => self,
            Self::Turn(turn) => Self::Turn(turn + words),
        }
    }

    pub(crate) fn turn(self) -> Option<usize> {
        match self {
            Self::Hidden => None,
            Self::Turn(turn) => Some(turn),
        }
    }
}

pub(crate) fn comes_at(turn: usize) -> Motion {
    let after = u32::try_from(turn).unwrap_or(u32::MAX);
    let delay_ms = (after.saturating_mul(WORD_AFTER_WORD_MS)).min(LAST_WORDS_AFTER_MS);
    let faint = view::StyleRefinement::default().opacity(0.);
    let timing = Timing {
        delay_ms,
        ..design::ARRIVE
    };
    design::clears_from(faint, timing)
}

pub(crate) fn words_in(blocks: &[Block]) -> usize {
    let words = |span: &Span| span.text.split_whitespace().count();
    let turns = |block: &Block| match block {
        Block::Paragraph(spans) | Block::Quote(spans) => spans.iter().map(words).sum(),
        _ => 1,
    };
    blocks.iter().map(turns).sum()
}

/// The words of `run`, each over its own place. Where a line runs under or through them, a word holds the
/// space after it, or the line would stop there.
fn word_by_word(
    run: &Run,
    (custom, height): (&crate::custom::Custom, view::Rems),
) -> Vec<(std::ops::Range<usize>, view::Div)> {
    use crate::custom::Piece;
    let pieces = match run.code {
        true => vec![Piece::Text(run.text.clone())],
        false => custom.pieces(&run.text),
    };
    let mut at = 0;
    let mut over = Vec::new();
    for piece in pieces {
        let from = at;
        match piece {
            Piece::Break => at += '\n'.len_utf8(),
            Piece::Emoji { shown, picture } => {
                at += shown.len();
                let picture = crate::custom::picture(&shown, &picture, height);
                over.push((from..at, div().child(picture)));
            }
            Piece::Text(text) => {
                at += text.len();
                let is_ruled = run.style.underline.is_some() || run.style.strikethrough.is_some();
                let word = match is_ruled && at < run.text.len() {
                    true => text.as_str(),
                    false => text.trim_end(),
                };
                if !text.trim_end().is_empty() {
                    over.push((from..from + word.len(), run.word(word)));
                }
            }
        }
    }
    over
}

/// `stands` is where the newest words of a line that is still written begin, and the ink of those before
/// them, which without it would take the colour the newest come clear in. `turn` is that of its first
/// word, in a message that comes word by word.
fn one_text(
    id: ElementId,
    styled: &[ChatSpan],
    pictures: Option<(&crate::custom::Custom, view::Rems)>,
    (found, menu_of): (&crate::find::Found, Option<Holder>),
    (stands, turn): (Option<(usize, Hsla)>, Option<usize>),
    cx: &mut Context<Conversation>,
    run: impl Fn(&ChatSpan) -> Run,
) -> InteractiveText {
    let runs: Vec<Run> = styled.iter().map(run).collect();
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let mut start = 0;
    let mut highlights = Vec::new();
    let mut clickable = Vec::new();
    let mut targets = Vec::new();
    let mut marks = Vec::new();
    let mut over = Vec::new();
    let mut pills = Vec::new();
    for (span, drawn) in styled.iter().zip(runs) {
        let range = start..start + drawn.text.len();
        marks.extend(drawn.marks(&range));
        let holds_pictures = span.style != SpanStyle::Code && drawn.tag.is_none();
        let each_by_itself = match (turn, &drawn.tag, pictures) {
            (Some(_), None, Some(drawn_by)) => word_by_word(&drawn, drawn_by),
            _ => Vec::new(),
        };
        for (at, word) in each_by_itself {
            let at = start + at.start..start + at.end;
            pills.push(at.clone());
            over.push((at, word));
        }
        let pictures = pictures.filter(|_| holds_pictures && turn.is_none());
        over.extend(pictures.into_iter().flat_map(|(custom, height)| {
            (custom.drawn_in(&drawn.text, height).into_iter())
                .map(move |(at, picture)| (start + at.start..start + at.end, picture))
        }));
        if let Some(tag) = drawn.tag {
            over.push((range.clone(), tag.pill(found.mark_over(&text, &range))));
            pills.push(range.clone());
        }
        if let Some(target) = drawn.target {
            clickable.push(range.clone());
            targets.push(target);
        }
        start = range.end;
        let (stood, ink) = stands.unzip();
        let newest = stood.unwrap_or(range.start).clamp(range.start, range.end);
        let in_ink = HighlightStyle {
            color: drawn.style.color.or(ink),
            ..drawn.style
        };
        highlights.push((range.start..newest, in_ink));
        highlights.push((newest..range.end, drawn.style));
    }
    let mut highlights = found.marks(&text, highlights);
    highlights.retain(|(range, style)| {
        let is_under_a_pill = pills.iter().any(|pill| pill.contains(&range.start));
        !range.is_empty() && *style != HighlightStyle::default() && !is_under_a_pill
    });
    let styled = StyledText::new(text)
        .with_highlights(highlights)
        .with_marks(marks);
    let line = InteractiveText::new(id, styled).w_full();
    let line = match targets.is_empty() {
        true => line,
        false => {
            let leads = targets.clone();
            let open = cx.processor(move |chat, index: usize, _window, cx| {
                if let Some(target) = targets.get(index) {
                    chat.open_link(target.clone(), cx);
                }
            });
            heard_on_its_links(line, clickable.clone(), leads, menu_of, cx)
                .on_click(clickable, open)
        }
    };
    (over.into_iter().enumerate()).fold(line, |line, (at, (range, over))| {
        let over = match turn {
            Some(turn) => div().child(over.id("comes").motion(comes_at(turn + at))),
            None => over,
        };
        line.draw_over(range, over)
    })
}

pub(crate) fn citation_spans(
    citation: &conversations_contract::Citation,
    index: usize,
) -> Vec<Span> {
    let mut spans = vec![Span::plain(format!("[{}] ", index + 1))];
    spans.push(match &citation.source {
        Some(source) => Span {
            text: if source.title.is_empty() {
                source.url.clone()
            } else {
                source.title.clone()
            },
            marks: vec![Mark::Link(source.url.clone())],
        },
        None => Span::plain(say!(source_unavailable)),
    });
    spans
}

pub(crate) fn room_id(row: &MsgRow) -> String {
    let at = Address::of_root_key(&row.root_key);
    at.and_then(crate::place::room).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seq: u64, time: u64) -> ChatMessage {
        let row = MsgRow {
            seq,
            time,
            blocks: vec![Block::paragraph("hi")],
            ..MsgRow::by(Principal::Account(7))
        };
        let stored = crate::programs::Programs::testing();
        chat_message(
            row,
            &Names::empty(),
            &crate::links::Rooms::default(),
            &stored,
        )
    }

    #[test]
    fn a_note_draws_no_status_word_and_a_run_draws_its_own_in_bold() {
        use conversations::message::Status;
        let notice = |status| Notice {
            kind: "page".into(),
            group: "pages".into(),
            subject: "Edited".into(),
            link: None,
            status,
            detail: String::new(),
            concerns: vec![],
        };
        let words = |status| {
            notice_spans(&notice(status), "testnet#0a1b2c3d")
                .into_iter()
                .map(|span| (span.text, span.marks))
                .collect::<Vec<_>>()
        };
        assert_eq!(words(Status::Note), vec![("Edited".to_owned(), vec![])]);
        assert_eq!(
            words(Status::Passed),
            vec![
                ("Edited".to_owned(), vec![]),
                (" ".to_owned(), vec![]),
                ("passed".to_owned(), vec![Mark::Bold]),
            ]
        );
    }

    #[test]
    fn chats_joined_line_reads_as_joining_and_who_added_them_and_no_one_elses_does() {
        let joined = |message_id: &str, added: Option<u64>| {
            let notice = Notice {
                kind: chat::JOINED.into(),
                group: "general".into(),
                subject: chat::JOINED.into(),
                link: None,
                status: conversations::message::Status::Note,
                detail: String::new(),
                concerns: Vec::new(),
            };
            let added = added.map(|account| {
                Block::Paragraph(vec![
                    Span::plain("added by "),
                    Span {
                        text: format!("<@{account}>"),
                        marks: vec![Mark::Mention(Principal::Account(account))],
                    },
                ])
            });
            let row = MsgRow {
                seq: 2,
                message_id: message_id.into(),
                blocks: std::iter::once(Block::Notice(notice))
                    .chain(added)
                    .collect(),
                ..MsgRow::by(Principal::Account(7))
            };
            let stored = crate::programs::Programs::testing();
            chat_message(
                row,
                &Names::of([]),
                &crate::links::Rooms::default(),
                &stored,
            )
            .body
        };
        let chats = chat::namespace::id(chat::PROGRAM, "joined:general:2");
        let by = Names::of([]).author(&Principal::Account(9));
        assert_eq!(joined(&chats, None), "joined the channel");
        assert_eq!(
            joined(&chats, Some(9)),
            format!("joined the channel, added by {by}")
        );
        assert_ne!(
            joined("mine", None),
            "joined the channel",
            "only chat writes the line"
        );
    }

    #[test]
    fn a_line_chat_heard_is_shown_as_from_the_program_whose_news_it_tells() {
        let system = |number, name: &str, program: &str| {
            identity_role::Known::from(identity_role::Profile {
                number,
                name: name.into(),
                kind: identity_role::Kind::System(program.into()),
            })
        };
        let names = Names::of([
            system(4, "chat", chat::PROGRAM),
            system(41, "Feeds", "feeds"),
        ]);
        let from = |author, message_id: String| {
            let row = MsgRow {
                seq: 2,
                message_id,
                blocks: vec![Block::paragraph("New: Open Day")],
                ..MsgRow::by(Principal::Account(author))
            };
            let stored = crate::programs::Programs::testing();
            let shown = chat_message(row, &names, &crate::links::Rooms::default(), &stored);
            (shown.author, shown.from)
        };
        let heard = chat::heard_id(chat::PROGRAM, 41, 7, "open-days");
        let feeds = ("Feeds".to_owned(), Principal::Account(41));
        assert_eq!(from(4, heard.clone()), feeds);
        let joined = chat::namespace::id(chat::PROGRAM, "joined:open-days:2");
        assert_eq!(from(4, joined).1, Principal::Account(4));
        assert_eq!(
            from(9, heard).1,
            Principal::Account(9),
            "only chat says whose news a line is"
        );
    }

    #[test]
    fn a_programs_line_in_another_room_names_the_room_it_is_about() {
        let line = system_line("forge", "forge", "review 2 programs 213", "j-101");
        assert_eq!(line.said, "programs #213 review 2");
        assert_eq!(line.room, "forge:programs:213");
        for (code, channel) in [
            ("opened", "forge:programs:213"),
            ("opened programs 213", "forge:programs:213"),
            ("opened", "j-101"),
            ("opened programs x", "j-101"),
        ] {
            let line = system_line("forge", "forge", code, channel);
            assert_eq!((line.said.as_str(), line.room.as_str()), (code, channel));
        }
    }

    #[test]
    fn a_renamed_programs_rooms_are_the_ones_it_opened_under_the_name_it_is_kept_under() {
        const NOW: &str = "ducktape-industries/forge";
        let line = system_line(NOW, "forge", "review 2 programs 213", "j-101");
        assert_eq!(line.room, "forge:programs:213");
        let own = system_line(NOW, "forge", "opened", "forge:programs:213");
        assert_eq!(
            (own.said.as_str(), own.room.as_str()),
            ("opened", "forge:programs:213")
        );
    }

    #[test]
    fn a_run_breaks_at_the_unread_divider_and_after_a_long_quiet() {
        let minute = 60 * 1000;
        let mut messages = vec![
            at(1, 0),
            at(2, minute),
            at(3, 2 * minute),
            at(4, 3 * minute + GROUP_GAP_MS),
        ];
        let read = |reader| ReadTo { seq: 2, reader };
        mark_message_groups(
            &mut messages,
            Some(&read(None)),
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        let heads: Vec<bool> = messages.iter().map(|m| m.show_author).collect();
        assert_eq!(heads, [true, false, true, true]);

        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        let heads: Vec<bool> = messages.iter().map(|m| m.show_author).collect();
        assert_eq!(heads, [true, false, false, true]);
    }

    #[test]
    fn a_line_told_of_the_reader_under_their_own_words_says_who_it_is_of() {
        let told = |seq, joined| ChatMessage {
            joined,
            ..at(seq, seq * 1000)
        };
        let mut messages = vec![told(1, false), told(2, true), told(3, true), told(4, false)];
        let mut heads = |lay: &Lay| -> Vec<bool> {
            mark_message_groups(&mut messages, None, &Around::default(), None, lay);
            messages.iter().map(|m| m.show_author).collect()
        };
        let lay = Lay::WholeWidth {
            reader: Some(Principal::Account(7)),
            root: None,
            has_older: false,
        };
        assert_eq!(heads(&lay), [true, true, false, false]);
        assert_eq!(heads(&Lay::BesideFaces), [true, false, false, false]);
    }

    #[test]
    fn only_the_newest_face_of_an_agent_speaks_for_it() {
        let said = |seq, agent| ChatMessage {
            agent,
            from: Principal::Account(if agent { 8 } else { 7 }),
            ..at(seq, seq * 1000)
        };
        let mut messages = vec![said(1, true), said(2, false), said(3, true), said(4, true)];
        let newest = |messages: &[ChatMessage]| -> Vec<bool> {
            messages.iter().map(|m| m.newest_face).collect()
        };
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        assert_eq!(newest(&messages), [false, false, true, false]);
        messages.extend([said(5, false), said(6, true)]);
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        assert_eq!(newest(&messages), [false, false, false, false, false, true]);
    }

    #[test]
    fn a_run_breaks_where_a_sealed_conversation_started_again() {
        let mut messages = vec![at(4, 0), at(7, 1), at(9, 2), at(0, 0)];
        let marked = |messages: &[ChatMessage]| -> Vec<(bool, bool)> {
            let marks = messages.iter();
            let marks = marks.map(|m| (m.begins == Some(Begins::Again), m.show_author));
            marks.collect()
        };
        let around = |again: &[u64]| {
            let (sealed, again) = (None, again.to_vec());
            Around {
                starts: Starts { sealed, again },
                ..Around::default()
            }
        };
        let lay = Lay::BesideFaces;
        mark_message_groups(&mut messages, None, &around(&[3, 7, 9]), None, &lay);
        let marks = marked(&messages);
        assert_eq!(
            marks,
            [(false, true), (false, false), (true, true), (false, false)]
        );
        mark_message_groups(&mut messages, None, &around(&[8]), None, &lay);
        assert_eq!(marked(&messages), marks);
    }

    #[test]
    fn a_conversation_says_where_its_seal_begins_and_only_there() {
        let sealed = |seq| ChatMessage {
            sealed: true,
            ..at(seq, seq)
        };
        let marked = |messages: &mut Vec<ChatMessage>, sealed: Option<u64>| {
            let again = Vec::new();
            let around = Around {
                starts: Starts { sealed, again },
                ..Around::default()
            };
            mark_message_groups(messages, None, &around, None, &Lay::BesideFaces);
            let marks = messages.iter();
            let marks = marks.map(|message| (message.begins.is_some(), message.in_the_open));
            marks.collect::<Vec<_>>()
        };
        let (from_here, open, neither) = ((true, false), (false, true), (false, false));
        let mut talk = vec![
            at(1, 1),
            at(2, 2),
            sealed(3),
            sealed(4),
            at(5, 5),
            sealed(6),
        ];
        assert_eq!(
            marked(&mut talk, Some(2)),
            [neither, neither, from_here, neither, open, neither]
        );
        let mut later = vec![sealed(4), at(5, 5)];
        assert_eq!(marked(&mut later, Some(2)), [neither, open]);
        assert_eq!(marked(&mut talk, None), [neither; 6]);
        let mut from_the_start = vec![sealed(1), sealed(2)];
        assert_eq!(marked(&mut from_the_start, Some(0)), [neither; 2]);
    }

    #[test]
    fn only_acceptance_gives_a_message_its_time() {
        let mut messages = [at(1, 0), at(0, DAY_MS)];
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        assert_eq!(messages[0].time, Some(0));
        assert_eq!(messages[1].time, None);
        assert!(messages[0].opens_day);
        assert!(!messages[1].opens_day);
        assert!(!messages[1].show_author);
    }

    #[test]
    fn a_message_on_its_way_stands_under_the_day_it_will_land_on() {
        let today = Some(1);
        let days = |rows: &[ChatMessage]| -> Vec<Option<String>> {
            let mut rows = rows.to_vec();
            mark_message_groups(
                &mut rows,
                None,
                &Around::default(),
                today,
                &Lay::BesideFaces,
            );
            (0..rows.len())
                .map(|at| new_day(&rows, at, today))
                .collect()
        };
        let (sent, landed) = (at(0, 0), at(2, DAY_MS + 5));
        let said = Some(words::TODAY.to_owned());
        for row in [&sent, &landed] {
            assert_eq!(days(std::slice::from_ref(row))[0], said);
            assert_eq!(days(&[at(1, 0), row.clone()])[1], said);
            assert_eq!(days(&[at(1, DAY_MS), row.clone()])[1], None);
        }
        let failed = ChatMessage {
            failed: true,
            ..sent
        };
        assert_eq!(days(&[failed]), [None], "one that never left is of no day");
    }

    #[test]
    fn a_pending_row_runs_on_under_its_authors_served_row() {
        let mut messages = vec![at(1, 1_790_264_527_000), at(0, 0)];
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        let heads: Vec<bool> = messages.iter().map(|m| m.show_author).collect();
        assert_eq!(heads, [true, false]);
    }

    #[test]
    fn at_the_whole_width_an_agents_posts_open_each_with_a_line_and_a_persons_short_ones_go_on() {
        let said = |seq, from, pieces| ChatMessage {
            from: Principal::Account(from),
            agent: from == 8,
            blocks: vec![Block::paragraph("hi"); pieces],
            ..at(seq, DAY_MS)
        };
        let mut messages = [
            said(1, 8, 1),
            said(2, 8, 1),
            said(3, 9, 1),
            said(4, 9, 1),
            said(5, 9, 2),
            said(6, 9, 1),
            said(7, 7, 1),
            said(8, 7, 2),
            said(9, 8, 1),
        ];
        let mut marked = |lay: &Lay| {
            mark_message_groups(&mut messages, None, &Around::default(), None, lay);
            let marks = messages.iter().map(|m| (m.show_author, m.parting));
            marks.collect::<Vec<_>>()
        };
        let reader = Some(Principal::Account(7));
        assert_eq!(
            marked(&Lay::WholeWidth {
                reader,
                root: None,
                has_older: false
            }),
            [
                (true, Parting::Nothing),
                (true, Parting::Line),
                (true, Parting::Line),
                (false, Parting::Nothing),
                (true, Parting::Line),
                (true, Parting::Line),
                (true, Parting::Space),
                (false, Parting::Nothing),
                (true, Parting::Space),
            ]
        );
        let opens = [true, false, true, false, false, false, true, false, true];
        assert_eq!(
            marked(&Lay::BesideFaces),
            opens.map(|opens| (opens, Parting::Nothing))
        );
    }

    #[test]
    fn the_first_is_parted_from_older_ones_not_read_yet_and_from_a_threads_root_by_its_count() {
        let parted = |root, has_older| {
            let answer = |seq| ChatMessage {
                agent: true,
                ..at(seq, DAY_MS)
            };
            let mut messages = [answer(1), answer(2)];
            let lay = Lay::WholeWidth {
                reader: None,
                root,
                has_older,
            };
            mark_message_groups(&mut messages, None, &Around::default(), None, &lay);
            messages.map(|message| message.parting)
        };
        assert_eq!(parted(None, false), [Parting::Nothing, Parting::Line]);
        assert_eq!(parted(None, true), [Parting::Line, Parting::Line]);
        assert_eq!(parted(Some(1), false), [Parting::Nothing; 2]);
        assert_eq!(parted(Some(1), true), [Parting::Nothing, Parting::Line]);
    }

    #[test]
    fn a_failed_post_opens_a_run_and_the_post_after_it_opens_another() {
        let mut messages = vec![at(1, 1_790_264_527_000), at(0, 0), at(0, 0)];
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        let heads: Vec<bool> = messages.iter().map(|m| m.show_author).collect();
        assert_eq!(heads, [true, false, false]);
        messages[1].failed = true;
        mark_message_groups(
            &mut messages,
            None,
            &Around::default(),
            None,
            &Lay::BesideFaces,
        );
        let heads: Vec<bool> = messages.iter().map(|m| m.show_author).collect();
        assert_eq!(heads, [true, true, true]);
    }
}
