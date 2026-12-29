//! What an agent is told of each file a message attaches: that it is a file, of what type and size, and
//! where files holds it as a tool names one, or that files does not. What it hears shows a picture and
//! tells a voice's words beside that (`shown_beside`); what it reads has the words in the text itself.
use ::program::{BlobId, QueryCtx};
use files_trait::Snapshot;
use messaging_trait::Block;
use messaging_trait::message::{Attachment, every_block, in_words};
use transcripts_trait::SOUND_MS;

use crate::heard_text::heard_text;
use crate::pictures::{Picture, PictureSource, amount, named_with_what_opens_it};
use crate::voices;

pub(crate) struct Attached {
    file: Attachment,
    shown: Shown,
}

/// What files shows where the message names the file.
enum Shown {
    Nothing,
    Voice { sound: Vec<BlobId> },
    File,
}

pub(crate) fn of(ctx: &QueryCtx, blocks: &[Block]) -> Vec<Attached> {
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
    fn at(&self) -> BlobId {
        BlobId::Sha256(self.file.snapshot)
    }

    fn picture(&self) -> Option<Picture> {
        let path = self.file.path.clone();
        let snapshot = self.at();
        let is_image = self.file.content_type.starts_with("image/");
        let source = match &self.shown {
            Shown::Voice { sound } => PictureSource::Voice {
                path,
                snapshot,
                sound: sound.clone(),
            },
            Shown::File | Shown::Nothing if is_image => PictureSource::File { path, snapshot },
            Shown::File | Shown::Nothing => return None,
        };
        let name = self.file.name.clone();
        Some(Picture { name, source })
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
        let words = voices::told(&named, voices::said(ctx, sound));
        Some(format!("[{words}]"))
    }
}

pub(crate) fn shown_beside(attached: &[Attached]) -> Vec<Picture> {
    attached.iter().filter_map(Attached::picture).collect()
}

pub(crate) fn text_heard(blocks: &[Block], attached: &[Attached]) -> String {
    worded(blocks, attached, Attached::told)
}

pub(crate) fn text_read_alone(ctx: &QueryCtx, blocks: &[Block]) -> String {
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
