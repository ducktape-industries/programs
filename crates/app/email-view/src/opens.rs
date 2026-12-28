//! A mail's body as a page draws it, once this device opened it: its words with their addresses as
//! links, what it quotes apart, and its attached pictures.
use std::collections::BTreeMap;
use std::sync::Arc;

use email_contract::Mail;
use email_sealed::{Opens, Unread};
use mail::reading::{HTTPS, Read, addresses, quoted_after};
use markdown::{Block, Marks, Text};
use view::picture::{picture_format, picture_size};
use view::prelude::*;

use crate::member::InApp;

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

pub(crate) async fn body(host: Host, opens: Opens, mail: Mail) -> Result<Opened, Error> {
    let read = opens.body::<InApp>(&host, &mail).await;
    read.map(Opened::of).map_err(|unread| match unread {
        Unread::Shut => Error::new("unauthorized", say!(this_device_cant_open_this_mail)),
        Unread::NoMail => Error::new("invalid_input", say!(what_came_is_not_written)),
        Unread::Failed(refusal) => refusal,
    })
}
