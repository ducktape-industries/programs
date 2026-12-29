//! What a message's voices say. The program seated at transcripts writes each one down once its
//! message is posted and tells conversations when it is over; from then on the voice reads as its
//! words wherever the message is read as text, and search finds the message by them.
use std::borrow::Cow;

use ::program::within::{filled_by, wanted_of};
use ::program::{
    BlobId, Error, ExecCtx, ProgramId, QueryCtx, not_found, unauthorized, wrong_state,
};
use abi::open::Open;
use files_trait::Held;
use store::Map;
use transcripts_trait::Said;

use crate::message::Attachment;
use crate::reader::Reader;
use crate::state::{MESSAGE_IDS, RootKey, message, stored};
use crate::{Block, MsgRow, Op, SOUND_MS, Voice};

type At = (String, [u8; 32], RootKey, u64);

pub(crate) const VOICES: Map<At, Vec<BlobId>> = Map::new("voices/");

fn is_voice(held: &Held) -> bool {
    held.meta.contains_key(SOUND_MS)
}

pub(crate) fn keep(ctx: &ExecCtx, at: &At, held: &Held) {
    if is_voice(held) {
        VOICES.put(ctx, at, &held.blobs());
    }
}

pub(crate) fn ask(ctx: &ExecCtx, row: &MsgRow, before: &[Block]) -> Result<(), Error> {
    let Some(program) = filled_by::<transcripts_trait::Op>(ctx) else {
        return Ok(());
    };
    let was: Vec<&Attachment> = crate::attached::files(before).collect();
    for file in crate::attached::files(&row.blocks) {
        if was.contains(&file) {
            continue;
        }
        if let Some(sound) = VOICES.get(ctx, &crate::attached::at(row, file))? {
            write(ctx, &program, row, file, sound)?;
        }
    }
    Ok(())
}

pub(crate) fn write_down(ctx: &ExecCtx, root_key: &str, seq: u64) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let access = crate::opened::access(ctx, root_key)?;
    if access.is_some_and(|access| !access.readers.admit(by)) {
        return Err(unauthorized(format!(
            "{root_key} is kept to its readers: one of them asks for the words of a voice there"
        )));
    }
    let off = || {
        wrong_state(
            "no computer of this network writes voices down: the program in the transcripts role says how one comes to",
        )
    };
    let program = filled_by::<transcripts_trait::Op>(ctx).ok_or_else(off)?;
    let row = message(ctx, root_key, seq)?;
    let voices = carried(ctx, &row)?;
    if voices.is_empty() {
        return Err(not_found(format!(
            "message {seq} in {root_key} carries no voice"
        )));
    }
    let sounds = voices.iter().map(|(_, sound)| sound.clone()).collect();
    let said = transcripts_trait::said(ctx, sounds)?;
    if (said.iter().flatten()).any(|said| said.read() == Some(Said::Off)) {
        return Err(off());
    }
    for (file, sound) in voices {
        VOICES.put(ctx, &crate::attached::at(&row, &file), &sound);
        write(ctx, &program, &row, &file, sound)?;
    }
    Ok(())
}

fn write(
    ctx: &ExecCtx,
    program: &ProgramId,
    row: &MsgRow,
    file: &Attachment,
    sound: Vec<BlobId>,
) -> Result<(), Error> {
    let asked = transcripts_trait::Op::Write {
        sound,
        tell: Some(tell(&row.message_id)),
    };
    let sent = wanted_of(ctx, program.clone(), &asked);
    let files = vec![file.path.clone()];
    crate::refused::sent_of(ctx, &row.message_id, (program, files), &sent)
}

fn tell(message_id: &str) -> Vec<u8> {
    let said = Open::of(&Said::Writing);
    let appended = abi::encode(&said).len();
    let mut op = abi::encode(&Op::Transcribed {
        message_id: message_id.to_owned(),
        said,
    });
    op.truncate(op.len() - appended);
    op
}

pub(crate) fn transcribed(ctx: &ExecCtx, message_id: &String) -> Result<(), Error> {
    let told_by_it = match filled_by::<transcripts_trait::Op>(ctx) {
        Some(program) => ctx.sent_by_program(&program)?,
        None => false,
    };
    if !told_by_it {
        return Err(unauthorized(
            "what became of a voice is told by the program seated at transcripts alone",
        ));
    }
    let Some((root_key, seq)) = MESSAGE_IDS.get(ctx, message_id)? else {
        return Ok(());
    };
    match stored(ctx, &(root_key, seq))? {
        Some(kept) => crate::index::reworded(ctx, &kept.row()),
        None => Ok(()),
    }
}

fn carried(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<(Attachment, Vec<BlobId>)>, Error> {
    let mut voices = Vec::new();
    for file in crate::attached::files(&row.blocks) {
        let sound = match VOICES.get(ctx, &crate::attached::at(row, file))? {
            Some(kept) => Some(kept),
            None => crate::attached::held_file(ctx, row, file)?
                .filter(is_voice)
                .map(|file| file.blobs()),
        };
        voices.extend(sound.map(|sound| (file.clone(), sound)));
    }
    Ok(voices)
}

pub(crate) fn of(
    ctx: &QueryCtx,
    reader: &Reader,
    resource_key: &str,
    seqs: &[u64],
) -> Result<Vec<Open<Voice>>, Error> {
    let mut voices = Vec::new();
    for &seq in seqs {
        let root_key = crate::state::place_of(ctx, resource_key, seq)?;
        let row = stored(ctx, &(root_key, seq))?.map(|kept| kept.row());
        let Some(row) = crate::blocked::shown_row(ctx, reader, row)? else {
            continue;
        };
        let (files, sounds): (Vec<_>, Vec<_>) = carried(ctx, &row)?.into_iter().unzip();
        if files.is_empty() {
            continue;
        }
        let said = transcripts_trait::said(ctx, sounds.clone())?;
        for ((file, sound), said) in files.into_iter().zip(sounds).zip(said) {
            voices.push(Open::from(Voice {
                seq,
                file,
                sound,
                said,
            }));
        }
    }
    Ok(voices)
}

pub(crate) fn worded<'a>(
    ctx: &QueryCtx,
    root_key: &str,
    seq: u64,
    blocks: &'a [Block],
) -> Result<Cow<'a, [Block]>, Error> {
    let mut files = Vec::new();
    let mut sounds = Vec::new();
    for file in crate::attached::files(blocks) {
        let at = (file.path.clone(), file.snapshot, root_key.to_owned(), seq);
        if let Some(sound) = VOICES.get(ctx, &at)? {
            files.push(file);
            sounds.push(sound);
        }
    }
    if files.is_empty() {
        return Ok(Cow::Borrowed(blocks));
    }
    let said = transcripts_trait::said(ctx, sounds).unwrap_or_default();
    let said: Vec<_> = files.into_iter().zip(said).collect();
    let words = |file: &Attachment| {
        let (_, said) = said.iter().find(|(voice, _)| *voice == file)?;
        match said.as_ref()?.read()? {
            Said::Words(words) => Some(words),
            Said::Writing | Said::Nothing | Said::Unwritten(_) | Said::Off => None,
        }
    };
    Ok(Cow::Owned(crate::in_words(blocks, &words)))
}

pub(crate) fn in_its_words(ctx: &QueryCtx, row: MsgRow) -> Result<MsgRow, Error> {
    let blocks = worded(ctx, &row.root_key, row.seq, &row.blocks)?.into_owned();
    Ok(MsgRow { blocks, ..row })
}

pub(crate) fn text(ctx: &QueryCtx, row: &MsgRow) -> Result<String, Error> {
    let blocks = worded(ctx, &row.root_key, row.seq, &row.blocks)?;
    Ok(crate::plain_text(&blocks))
}
