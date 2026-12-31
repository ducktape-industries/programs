//! What the voices of the rows held say, as conversations answers it while they are held, drawn
//! under each, and the press that has one written down.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use conversations_contract::message::Attachment;
use conversations_contract::{Block, MsgRow, Said, Voice, every_block, in_words};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::attach::{FileKey, key_of};
use crate::find::Found;
use crate::message::ChatMessage;
use crate::pressed_on::Holder;
use crate::{Conversation, Pane, words};

type Key = (u64, FileKey);

/// What became of each voice, none where nobody asked for its words yet, and the messages a press
/// here asks it for.
#[derive(Default)]
pub(crate) struct Spoken {
    says: BTreeMap<Key, Option<Said>>,
    asking: BTreeSet<u64>,
    moves: design::Moves<(Pane, Key), Option<Said>>,
}

/// What stands under one voice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stands {
    said: Option<Said>,
    arrives: bool,
    asking: bool,
}

fn may_carry_a_voice(row: &MsgRow) -> bool {
    let is_a_sound = |block: &Block| match block {
        Block::Attachment(file) => file.content_type.starts_with("audio/"),
        _ => false,
    };
    let posted = row.seq > 0 && !row.deleted;
    posted && every_block(&row.blocks).any(is_a_sound)
}

fn says(voices: &[Open<Voice>]) -> BTreeMap<Key, Option<Said>> {
    let told = |voice: Voice| {
        let said = match voice.said {
            Some(said) => Some(said.read()?),
            None => None,
        };
        Some(((voice.seq, key_of(&voice.file)), said))
    };
    let voices = voices.iter().filter_map(Open::read);
    voices.filter_map(told).collect()
}

impl Conversation {
    pub(crate) fn follow_voices(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let seqs = room.seqs_where(may_carry_a_voice);
        if seqs.is_empty() {
            room.voices_followed = None;
            room.spoken = Spoken::default();
            return;
        }
        let id = room.id.clone();
        let asked = || conversations_contract::ask::Voices {
            resource: crate::place::resource(&id),
            seqs: seqs.clone(),
        };
        let stands = (room.voices_followed.as_ref()).is_some_and(|held| held.asks(asked()));
        if stands {
            return;
        }
        let watched = id.clone();
        let standing = cx.watch(asked(), move |chat, voices, cx| {
            let says = match voices {
                Ok(voices) => says(&voices),
                Err(refusal) => return cx.log_refused("what the voices say", &refusal),
            };
            let Some(room) = chat.room.as_mut().filter(|room| room.id == watched) else {
                return;
            };
            if room.spoken.says != says {
                room.spoken.says = says;
                cx.notify();
            }
        });
        room.voices_followed = Some(standing);
    }

    pub(crate) fn spoken(
        &self,
        file: &Attachment,
        (pane, seq): Holder,
        cx: &App,
    ) -> Option<Stands> {
        let spoken = &self.room.as_ref()?.spoken;
        let key = (seq, key_of(file));
        let said = spoken.says.get(&key)?.clone();
        let moved = spoken.moves.row((pane, key), said.clone(), cx);
        Some(Stands {
            said,
            arrives: moved.is_some(),
            asking: spoken.asking.contains(&seq),
        })
    }

    fn written(
        &self,
        message: &ChatMessage,
        reads: fn(&Attachment, &str) -> String,
    ) -> Option<Vec<Block>> {
        let says = &self.room.as_ref()?.spoken.says;
        let words = |file: &Attachment| match says.get(&(message.seq, key_of(file)))? {
            Some(Said::Words(words)) => Some(reads(file, words)),
            _ => None,
        };
        let speaks = |block: &Block| match block {
            Block::Attachment(file) => words(file).is_some(),
            _ => false,
        };
        let is_written = every_block(&message.blocks).any(speaks);
        is_written.then(|| in_words(&message.blocks, &words))
    }

    pub(crate) fn text_of(&self, message: &ChatMessage) -> String {
        match self.written(message, |_, words| words.to_owned()) {
            Some(blocks) => crate::message::message_body(&blocks, self.names()),
            None => message.body.clone(),
        }
    }

    pub(crate) fn has_words(&self, message: &ChatMessage) -> bool {
        let written = self.written(message, |_, words| words.to_owned());
        let blocks = written.as_deref().unwrap_or(&message.blocks);
        let says = |block: &Block| !matches!(block, Block::Attachment(_) | Block::Divider);
        every_block(blocks).any(says) && !self.text_of(message).trim().is_empty()
    }

    pub(crate) fn heard_of(&self, message: &ChatMessage) -> String {
        let voice = |file: &Attachment, words: &str| {
            let file = crate::words::file_heard(file);
            format!("{file}: {words}")
        };
        match self.written(message, voice) {
            Some(blocks) => {
                let written = ChatMessage {
                    blocks,
                    ..message.clone()
                };
                crate::message::heard(&written, self.names())
            }
            None => crate::message::heard(message, self.names()),
        }
    }

    pub(crate) fn write_down(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        if !room.spoken.asking.insert(seq) {
            return;
        }
        let ask = conversations_contract::Op::WriteDown {
            resource: crate::place::resource(&room.id),
            seq,
        };
        let over = move |chat: &mut Self, _: &mut Context<Self>| {
            if let Some(room) = &mut chat.room {
                room.spoken.asking.remove(&seq);
            }
        };
        self.submit_then(ask, over, over, cx);
        cx.notify();
    }
}

fn press(
    chat: &Conversation,
    id: &str,
    label: Words,
    (seq, asking): (u64, bool),
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Option<AnyElement> {
    chat.my_account()?;
    let write = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.write_down(seq, cx));
    let id = ElementId::Name(format!("{id}/write-down").into());
    let button = design::button(id, label, ladder, theme, write);
    Some(button.small().busy(asking).into_any_element())
}

pub(crate) fn under(
    chat: &Conversation,
    id: &str,
    file: &Attachment,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let holder = holder?;
    let (_, seq) = holder;
    let Stands {
        said,
        arrives,
        asking,
    } = chat.spoken(file, holder, cx)?;
    let line = |part: &str| {
        div()
            .id(ElementId::Name(format!("{id}/{part}").into()))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
    };
    let mut press = |label| press(chat, id, label, (seq, asking), cx, (theme, ladder));
    let stands = match said {
        Some(Said::Words(words)) => {
            let marks = Found::at(chat, seq, theme).marks(&words, Vec::new());
            let text = StyledText::new(words).with_highlights(marks);
            line("words")
                .w_full()
                .cursor_text()
                .child(InteractiveText::new("said", text).w_full())
        }
        Some(Said::Writing) => {
            design::spinner_after(line("writing").child(words::WRITING_DOWN), theme)
        }
        Some(Said::Nothing) => line("nothing").child(words::NO_WORDS),
        Some(Said::Unwritten(_)) => line("unwritten")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .child(words::NOT_WRITTEN_DOWN)
            .children(press(design::TRY_AGAIN)),
        None => line("unasked").flex().child(press(words::WRITE_DOWN)?),
        Some(Said::Off) => return None,
    };
    Some(stands.when(arrives, |stands| stands.motion(design::arrives())))
}
