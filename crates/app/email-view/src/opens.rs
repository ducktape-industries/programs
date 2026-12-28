//! Mail opened on this device with a mailbox's secrets: an envelope for a list, a body for its
//! thread, and why a letter was refused.
use std::collections::BTreeMap;
use std::sync::Arc;

use email_contract::{Envelope, Letter, Mail, PROGRAM, Sealed, Way, What};
use futures::future::try_join_all;
use mail::reading::{HTTPS, Read, addresses, drawn_as_read, quoted_after};
use mail::sealing::{KEY, Kept};
use markdown::{Block, Marks, Text};
use view::picture::{picture_format, picture_size};
use view::pictures::read_blob;
use view::prelude::*;

use crate::keys::Secrets;

#[derive(Clone, PartialEq)]
pub(crate) struct Opens {
    pub(crate) network: Vec<u8>,
    pub(crate) address: String,
    pub(crate) secrets: Secrets,
}

/// A mail's body as its page draws it, its attached pictures ready by the number of their file.
pub(crate) struct Opened {
    pub(crate) read: Read,
    /// What the mail says itself, and what it quotes at its end; none where it says or quotes nothing.
    pub(crate) own: Option<Block>,
    pub(crate) quoted: Option<Block>,
    pub(crate) pictures: BTreeMap<usize, Picture>,
}

pub(crate) struct Picture {
    pub(crate) image: Arc<Image>,
    pub(crate) size: (u32, u32),
}

fn unopened() -> Error {
    Error::new("unauthorized", say!(this_device_cant_open_this_mail))
}

/// A mail's words as they are written, each address in them a link to itself, its scheme in the small
/// letters an app opens.
fn words_of(text: &str) -> Option<Block> {
    let mut said = Text::default();
    let mut after = 0;
    for place in addresses(text) {
        let link = Some(format!(
            "{HTTPS}{}",
            &text[place.start + HTTPS.len()..place.end]
        ));
        said.push(&text[after..place.start], Marks::default());
        after = place.end;
        let marks = Marks {
            link,
            ..Marks::default()
        };
        said.push(&text[place], marks);
    }
    said.push(&text[after..], Marks::default());
    (!text.is_empty()).then_some(Block::Paragraph(said))
}

fn letter(letter: Letter) -> Read {
    Read {
        from: letter.from,
        to: letter.to,
        cc: letter.cc,
        subject: letter.subject,
        refers: letter.refers,
        text: drawn_as_read(letter.text),
        files: letter.files,
        ..Read::default()
    }
}

impl Opened {
    fn of(read: Read) -> Opened {
        let picture = |bytes: &Vec<u8>| {
            let format = picture_format(bytes)?;
            let size = picture_size(bytes)?;
            let image = Arc::new(Image::from_bytes(format, bytes.clone()));
            Some(Picture { image, size })
        };
        let files = read.files.iter().enumerate();
        let pictures = files.filter_map(|(at, file)| Some((at, picture(&file.bytes)?)));
        let (own, quoted) = quoted_after(&read.text);
        Opened {
            own: words_of(own),
            quoted: words_of(quoted).map(|words| Block::Quote(vec![words])),
            pictures: pictures.collect(),
            read,
        }
    }
}

impl Opens {
    fn kept(&self, sealed: &Sealed) -> Kept<'_> {
        Kept {
            network: &self.network,
            program: PROGRAM,
            address: &self.address,
            mail: sealed.id,
        }
    }

    pub(crate) fn content(&self, sealed: &Sealed) -> Option<[u8; KEY]> {
        let kept = self.kept(sealed);
        let mut of_its_key = self.secrets.iter().filter(|(n, _)| *n == sealed.key);
        of_its_key.find_map(|(_, secret)| kept.content(*secret, sealed).ok())
    }

    pub(crate) fn envelope(&self, sealed: &Sealed) -> Option<Envelope> {
        let content = self.content(sealed)?;
        self.kept(sealed).envelope(&content, sealed).ok()
    }

    pub(crate) fn why(&self, sealed: &Sealed, attempt: u32, why: &[u8]) -> Option<String> {
        let content = self.content(sealed)?;
        let what = What::Why { attempt };
        let plain = self.kept(sealed).open(&content, what, why).ok()?;
        String::from_utf8(plain).ok()
    }

    pub(crate) async fn body(self, host: Host, mail: Mail) -> Result<Opened, Error> {
        let sealed = &mail.sealed;
        let content = self.content(sealed).ok_or_else(unopened)?;
        let parts = sealed.body.iter().map(|part| read_blob(&host, part));
        let parts = try_join_all(parts).await?;
        let body = self.kept(sealed).body(&content, &parts);
        let body = body.map_err(|_| unopened())?;
        let read = match mail.way {
            Way::In => mail::reading::read(&body),
            Way::Out { .. } => abi::decode::<Letter>(&body).ok().map(letter),
        };
        let read =
            read.ok_or_else(|| Error::new("invalid_input", say!(what_came_is_not_written)))?;
        Ok(Opened::of(read))
    }
}
