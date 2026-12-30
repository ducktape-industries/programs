//! What a message says as the words an agent reads: its text with each link in it, and of each file
//! it attaches that it is a file, of what type and size, and where files holds it as a tool names
//! one, or that files does not. A voice is its words where it is read alone.
mod links;
#[cfg(test)]
mod tests;

use ::program::{BlobId, Error, QueryCtx};
use files_trait::Snapshot;
use messaging_trait::Block;
use messaging_trait::message::{Attachment, every_block, in_words};
use transcripts_trait::{SOUND_MS, Said};

pub use links::heard_text;

pub struct Attached {
    pub file: Attachment,
    pub shown: Shown,
}

/// What files shows where the message names the file.
pub enum Shown {
    Nothing,
    Voice { sound: Vec<BlobId> },
    File,
}

pub fn of(ctx: &QueryCtx, blocks: &[Block]) -> Vec<Attached> {
    let files = every_block(blocks).filter_map(|block| match block {
        Block::Attachment(file) => Some(file.clone()),
        _ => None,
    });
    files
        .map(|file| Attached {
            shown: shown(ctx, &file),
            file,
        })
        .collect()
}

fn shown(ctx: &QueryCtx, file: &Attachment) -> Shown {
    let at = Snapshot::named(BlobId::Sha256(file.snapshot));
    let Ok(Some(found)) = files_trait::file_at(ctx, &file.path, Some(at)) else {
        return Shown::Nothing;
    };
    let held = files_trait::held(ctx, found.file).ok().flatten();
    match held.filter(|held| held.meta.contains_key(SOUND_MS)) {
        Some(voice) => Shown::Voice {
            sound: voice.blobs(),
        },
        None => Shown::File,
    }
}

impl Attached {
    pub fn at(&self) -> BlobId {
        BlobId::Sha256(self.file.snapshot)
    }

    fn told(&self) -> String {
        let Attachment { name, path, .. } = &self.file;
        let kind = format!("{}, {}", self.file.content_type, amount(self.file.size));
        match &self.shown {
            Shown::Voice { .. } | Shown::File => {
                let named = named_with_what_opens_it(name, path, &self.at());
                format!("[attached file {named}: {kind}]")
            }
            Shown::Nothing => format!(
                "[attached file {name}: {kind}, not in files at {path} as it was sent; ask for it again if you need it]"
            ),
        }
    }

    fn in_its_words(&self, ctx: &QueryCtx) -> Option<String> {
        let Shown::Voice { sound } = &self.shown else {
            return None;
        };
        let Attachment { name, path, .. } = &self.file;
        let named = named_with_what_opens_it(name, path, &self.at());
        let words = voice_told(&named, said_in(ctx, sound).ok().flatten());
        Some(format!("[{words}]"))
    }
}

/// The text as it is heard beside its files: each named, what it holds left to whoever shows them.
pub fn text_heard(blocks: &[Block], attached: &[Attached]) -> String {
    worded(blocks, attached, Attached::told)
}

/// The text as it is read by itself, a voice as its words.
pub fn text_read_alone(ctx: &QueryCtx, blocks: &[Block]) -> String {
    worded(blocks, &of(ctx, blocks), |file| {
        file.in_its_words(ctx).unwrap_or_else(|| file.told())
    })
}

fn worded(blocks: &[Block], attached: &[Attached], told: impl Fn(&Attached) -> String) -> String {
    let words = |file: &Attachment| {
        let attached = attached.iter().find(|attached| attached.file == *file);
        attached.map(&told)
    };
    heard_text(&in_words(blocks, &words))
}

pub fn named_with_what_opens_it(name: &str, path: &str, snapshot: &BlobId) -> String {
    let at = abi::hex(snapshot.digest());
    format!("{name} (files {path} at snapshot {at})")
}

pub fn amount(bytes: u64) -> String {
    let kilo = 1024;
    if bytes < kilo {
        return format!("{bytes} bytes");
    }
    if bytes < kilo * kilo {
        return format!("{} KB", bytes.div_ceil(kilo));
    }
    let tenths = (bytes * 10).div_ceil(kilo * kilo);
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// What the program seated at transcripts has of a voice's words.
pub fn said_in(ctx: &QueryCtx, sound: &[BlobId]) -> Result<Option<Said>, Error> {
    let said = transcripts_trait::said(ctx, vec![sound.to_vec()])?;
    Ok(said.into_iter().flatten().find_map(|said| said.read()))
}

pub fn voice_told(name: &str, said: Option<Said>) -> String {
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
