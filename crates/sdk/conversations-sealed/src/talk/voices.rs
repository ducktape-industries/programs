//! Search the words already kept for a voice in a public message. Only the blocks as they stood
//! on the network reach this read, never a file opened on this device.
use std::collections::{BTreeMap, BTreeSet};

use error::Error;
use files_trait::BlobId;
use futures::future::try_join_all;
use messaging_trait::{Attachment, Block, Message, every_block, message::in_words};
use transcripts_trait::{Query, Reply, SOUND_MS, Said};
use view::Host;

struct Recordings(Vec<Vec<BlobId>>);

impl From<Recordings> for Query {
    fn from(recordings: Recordings) -> Self {
        Query::Said {
            sounds: recordings.0,
        }
    }
}

impl program::Ask for Recordings {
    type Program = program::within::ByTrait<transcripts_trait::Op>;
    type Reply = Reply;
    const ROUTE: &'static str = "Said Said";

    fn answer(reply: Reply) -> Option<Reply> {
        Some(reply)
    }

    fn says_the_same(before: &Reply, now: &Reply) -> bool {
        before == now
    }
}

type File = (String, [u8; 32]);

fn named(file: &Attachment) -> File {
    (file.path.clone(), file.snapshot)
}

async fn voice(host: &Host, name: File) -> Result<Option<(File, Vec<BlobId>)>, Error> {
    let (path, snapshot) = name.clone();
    let attached = messaging_trait::ask::Attached { path, snapshot };
    let Some(file) = host.query_where_known(attached).await?.flatten() else {
        return Ok(None);
    };
    let held = host
        .query_where_known(files_trait::ask::Held { file })
        .await?
        .flatten();
    let voice = held.filter(|file| !file.sealed && file.meta.contains_key(SOUND_MS));
    Ok(voice.map(|file| (name, file.blobs())))
}

pub(super) async fn worded<'a>(
    host: &Host,
    public: impl Iterator<Item = &'a mut Message>,
) -> Result<(), Error> {
    let mut files = BTreeSet::new();
    let mut said = Vec::new();
    for row in public {
        let mut attached = false;
        for block in every_block(&row.blocks) {
            if let Block::Attachment(file) = block {
                files.insert(named(file));
                attached = true;
            }
        }
        if attached {
            said.push(row);
        }
    }
    let voices = try_join_all(files.into_iter().map(|file| voice(host, file))).await?;
    let (names, sounds): (Vec<_>, Vec<_>) = voices.into_iter().flatten().unzip();
    if sounds.is_empty() {
        return Ok(());
    }
    let Some(Reply::Said(lines)) = host.query_where_known(Recordings(sounds)).await? else {
        return Ok(());
    };
    let written = names
        .into_iter()
        .zip(lines)
        .filter_map(|(name, line)| {
            let Said::Words(text) = line?.read()? else {
                return None;
            };
            Some((name, text))
        })
        .collect::<BTreeMap<_, _>>();
    if !written.is_empty() {
        for row in said {
            row.blocks = in_words(&row.blocks, &|file| written.get(&named(file)).cloned());
        }
    }
    Ok(())
}
