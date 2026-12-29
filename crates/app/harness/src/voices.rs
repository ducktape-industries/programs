//! What an agent is told of a voice: the words the program seated at transcripts has of it, read
//! from there as a request shows them. A request waits for one still being written down until
//! something newer asks; a conversation asked over a voice is told its words once they are there.
use std::collections::BTreeSet;

use ::program::within::{Sealed, filled_by};
use ::program::{BlobId, Ctx, Error, ExecCtx, ProgramId, QueryCtx, Range, all};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_trait::Snapshot;
use messaging_trait::Block;
use messaging_trait::message::{Attachment, every_block, in_words};
use transcripts_trait::{SOUND_MS, Said};

use crate::heard_text::heard_text;
use crate::pictures::{Picture, PictureSource};
use crate::state::{HEARING, PICTURES, RUNNING, THREADS};
use crate::{Asking, Body, HarnessNotice, ThreadRow};

// one message's voices being written down: since when this conversation waits for them, and the
// newest input it had then, past which its requests no longer wait
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hearing {
    pub since: u64,
    pub newest: u64,
}

pub(crate) struct Unwritten {
    pub seq: u64,
    sounds: Vec<(ProgramId, Vec<BlobId>)>,
}

/// A voice a message attaches, and the blobs its bytes are in, as transcripts names a sound.
pub(crate) struct Voice {
    pub file: Attachment,
    pub sound: Vec<BlobId>,
}

pub(crate) fn of(ctx: &QueryCtx, blocks: &[Block]) -> Vec<Voice> {
    let files = every_block(blocks).filter_map(|block| match block {
        Block::Attachment(file) => Some(file),
        _ => None,
    });
    files.filter_map(|file| voice(ctx, file)).collect()
}

fn voice(ctx: &QueryCtx, file: &Attachment) -> Option<Voice> {
    let at = Snapshot::named(BlobId::Sha256(file.snapshot));
    // a file its path no longer holds is read as any attachment is, by its name
    let found = files_trait::file_at(ctx, &file.path, Some(at)).ok()??;
    let held = files_trait::held(ctx, found.file).ok()??;
    held.meta.contains_key(SOUND_MS).then(|| Voice {
        file: file.clone(),
        sound: held.blobs(),
    })
}

pub(crate) fn text(ctx: &QueryCtx, blocks: &[Block]) -> String {
    let voices = of(ctx, blocks);
    let words = |file: &Attachment| {
        let voice = voices.iter().find(|voice| voice.file == *file)?;
        Some(format!("[{}]", told(&file.name, said(ctx, &voice.sound))))
    };
    heard_text(&in_words(blocks, &words))
}

pub(crate) fn told(name: &str, said: Option<Said>) -> String {
    match said {
        Some(Said::Words(words)) => format!(
            "{name}: a voice message, written down by a machine that may have misheard a word: \"{words}\""
        ),
        Some(Said::Nothing) => format!("{name}: a voice message in which nobody speaks"),
        Some(Said::Writing) => format!("{name}: a voice message, still being written down"),
        Some(Said::Unwritten(why)) => {
            let why = why.lines().next().unwrap_or_default();
            format!("{name}: a voice message that could not be written down ({why})")
        }
        Some(Said::Off) => format!(
            "{name}: a voice message you cannot hear, since no computer of this network writes voices down. If it is yours to answer, say that you cannot hear it and ask for it in writing"
        ),
        None => format!("{name}: a voice message nobody has written down"),
    }
}

fn asked(ctx: &QueryCtx, sound: &[BlobId]) -> Result<Option<Said>, Error> {
    let said = transcripts_trait::said(ctx, vec![sound.to_vec()])?;
    Ok(said.into_iter().flatten().find_map(|said| said.read()))
}

pub(crate) fn said(ctx: &QueryCtx, sound: &[BlobId]) -> Option<Said> {
    asked(ctx, sound).ok().flatten()
}

fn writer(ctx: &QueryCtx, sound: &[BlobId]) -> Option<ProgramId> {
    match asked(ctx, sound).ok()? {
        None | Some(Said::Writing) => filled_by::<transcripts_trait::Op>(ctx),
        Some(Said::Words(_) | Said::Nothing | Said::Unwritten(_) | Said::Off) => None,
    }
}

fn sounds(ctx: &QueryCtx, pictures: &[Picture]) -> Vec<(ProgramId, Vec<BlobId>)> {
    let unwritten = |picture: &Picture| match &picture.source {
        PictureSource::Voice { sound, .. } => Some((writer(ctx, sound)?, sound.clone())),
        PictureSource::File { .. }
        | PictureSource::PlainJpeg { .. }
        | PictureSource::Blob { .. }
        | PictureSource::Sealed { .. } => None,
    };
    pictures.iter().filter_map(unwritten).collect()
}

// the messages a request reads afresh whose voices nobody waits for yet, but those this drive
// waited for already
pub(crate) fn unwritten(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    tried: &BTreeSet<u64>,
) -> Result<Vec<Unwritten>, Error> {
    let whole = PICTURES.prefix_of(&thread.id);
    let range = Range::new(PICTURES.key(&(thread.id, thread.tail_from)), whole.end);
    let mut unwritten = Vec::new();
    for ((id, seq), pictures) in PICTURES.scan(ctx, range)? {
        let key = (id, seq);
        let left_out = crate::turns::is_left_out(ctx, id, seq);
        let passed = tried.contains(&seq) || HEARING.has(ctx, &key) || left_out;
        let sounds = match passed {
            true => Vec::new(),
            false => sounds(ctx, &pictures),
        };
        if !sounds.is_empty() {
            unwritten.push(Unwritten { seq, sounds });
        }
    }
    Ok(unwritten)
}

// the waits a harness update cut off, each to be taken up again
pub(crate) fn cut_off(ctx: &QueryCtx, thread: u64) -> Result<Vec<Unwritten>, Error> {
    let running = RUNNING.get(ctx)?.map_or(0, |(_, since)| since);
    let mut cut = Vec::new();
    for ((id, seq), hearing) in HEARING.scan(ctx, HEARING.prefix_of(&thread))? {
        if hearing.since < running {
            let pictures = PICTURES.get(ctx, &(id, seq))?.unwrap_or_default();
            let sounds = sounds(ctx, &pictures);
            cut.push(Unwritten { seq, sounds });
        }
    }
    Ok(cut)
}

// whether the next request waits for a voice: one is being written down, and nothing asked since
pub(crate) fn holds(ctx: &QueryCtx, thread: &ThreadRow) -> Result<bool, Error> {
    let hearing = HEARING.scan(ctx, HEARING.prefix_of(&thread.id))?;
    Ok(hearing
        .iter()
        .any(|(_, hearing)| hearing.newest == thread.last_input))
}

// waits until transcripts is done with each, which keeps the words itself; a conversation asked
// over one meanwhile is told what it says
pub(crate) async fn hear(ctx: &Ctx, id: u64, unwritten: Vec<Unwritten>) -> Result<(), Error> {
    let newest = crate::agents::thread(ctx, id)?.last_input;
    let since = ctx.env().height;
    let mut calls = Vec::new();
    for message in &unwritten {
        let key = (id, message.seq);
        let newest = HEARING
            .get(ctx, &key)?
            .map_or(newest, |before| before.newest);
        HEARING.put(ctx, &key, &Hearing { since, newest });
        for (program, sound) in &message.sounds {
            let write = Sealed::of::<transcripts_trait::Op>(&transcripts_trait::Op::Write {
                sound: sound.clone(),
                tell: None,
            });
            calls.push(ctx.call_raw(program.clone(), abi::encode(&write)));
        }
    }
    all(calls).await;
    let mut row = crate::agents::thread(ctx, id)?;
    for message in unwritten {
        HEARING.remove(ctx, &(id, message.seq));
        let asked_over = message.seq <= asked_upto(&row);
        if asked_over && !row.closed {
            written_down(ctx, &mut row, message.seq)?;
        }
    }
    THREADS.put(ctx, &id, &row);
    Ok(())
}

fn asked_upto(thread: &ThreadRow) -> u64 {
    match thread.asking {
        Asking::Asked { upto } => upto.max(thread.seen),
        Asking::Idle | Asking::Learning | Asking::Compacting { .. } | Asking::Running => {
            thread.seen
        }
    }
}

fn written_down(ctx: &ExecCtx, thread: &mut ThreadRow, seq: u64) -> Result<(), Error> {
    let pictures = PICTURES.get(ctx, &(thread.id, seq))?.unwrap_or_default();
    let mut voices = Vec::new();
    for picture in &pictures {
        if let PictureSource::Voice { sound, .. } = &picture.source {
            voices.push(told(&picture.label(), said(ctx, sound)));
        }
    }
    let notice = HarnessNotice::WrittenDown { voices };
    crate::turns::say(ctx, thread, Body::Harness { notice })
}
