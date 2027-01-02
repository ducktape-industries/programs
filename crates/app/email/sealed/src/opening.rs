//! Mail opened on this device with what it has of a mailbox: an envelope for a list, a body for its
//! thread, and why a letter was refused.
use email_contract::{Envelope, File, Goes, Letter, Mail, PROGRAM, Sealed, Way, What};
use error::Error;
use futures::future::try_join_all;
use mail::page;
use mail::reading::{Picture, Read, drawn_as_read, is_a_picture};
use mail::sealing::{KEY, Kept};

use crate::{Contents, Mailer, Secrets, Unopened};

/// What this device opens an address's mail with.
#[derive(Clone, PartialEq)]
pub struct Opens {
    pub network: Vec<u8>,
    pub address: String,
    pub secrets: Secrets,
    pub contents: Contents,
}

/// Why a mail's body is not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Nothing this device holds opens it.
    Shut,
    /// It opened, and what came is not written as a mail.
    NoMail,
    Failed(Error),
}

pub(crate) fn written_here(letter: Letter) -> Read {
    let page = letter.page().and_then(|html| page::read([html]));
    let (mut pictures, mut files) = (Vec::new(), Vec::new());
    for file in letter.files {
        let content_type = file.kind().to_owned();
        let id = match file.goes() {
            Goes::Page => continue,
            Goes::Picture(id) => is_a_picture(&content_type).then(|| id.to_owned()),
            Goes::Attached => None,
        };
        let file = File {
            content_type,
            ..file
        };
        match id {
            Some(id) => pictures.push(Picture { id, file }),
            None => files.push(file),
        }
    }
    let read = Read {
        from: letter.from,
        to: letter.to,
        cc: letter.cc,
        subject: letter.subject,
        refers: letter.refers,
        text: drawn_as_read(letter.text),
        pictures,
        files,
        ..Read::default()
    };
    read.laid_out(page)
}

impl Opens {
    pub fn of(chain: &str, address: &str, secrets: Secrets) -> Opens {
        Opens {
            network: mls_view::network(chain).into_bytes(),
            address: address.to_owned(),
            secrets,
            contents: Contents::new(),
        }
    }

    pub fn with(self, contents: Contents) -> Opens {
        Opens { contents, ..self }
    }

    /// What opens the mail of an address that shares this one's key.
    pub fn at(&self, address: &str) -> Opens {
        Opens {
            address: address.to_owned(),
            ..self.clone()
        }
    }

    pub(crate) fn kept(&self, mail: [u8; email_contract::ID]) -> Kept<'_> {
        Kept {
            network: &self.network,
            program: PROGRAM,
            address: &self.address,
            mail,
        }
    }

    pub(crate) fn content(&self, sealed: &Sealed) -> Option<[u8; KEY]> {
        if !sealed.is_earlier() {
            return self.contents.get(&sealed.id)?.as_ref().ok().copied();
        }
        let kept = self.kept(sealed.id);
        let mut of_its_key = self.secrets.iter().filter(|(n, _)| *n == sealed.key);
        of_its_key.find_map(|(_, secret)| kept.content(*secret, sealed).ok())
    }

    pub fn shut(&self, sealed: &Sealed) -> Option<&Unopened> {
        self.contents.get(&sealed.id)?.as_ref().err()
    }

    pub fn envelope(&self, sealed: &Sealed) -> Option<Envelope> {
        let content = self.content(sealed)?;
        self.kept(sealed.id).envelope(&content, sealed).ok()
    }

    pub fn why(&self, sealed: &Sealed, attempt: u32, why: &[u8]) -> Option<String> {
        let content = self.content(sealed)?;
        let what = What::Why { attempt };
        let plain = self.kept(sealed.id).open(&content, what, why).ok()?;
        String::from_utf8(plain).ok()
    }

    pub async fn body<S: Mailer>(&self, host: &S::Host, mail: &Mail) -> Result<Read, Unread> {
        let sealed = &mail.sealed;
        let content = self.content(sealed).ok_or(Unread::Shut)?;
        let parts = sealed.body.iter().map(|part| S::part(host, part));
        let parts = try_join_all(parts).await.map_err(Unread::Failed)?;
        let body = self.kept(sealed.id).body(&content, &parts);
        let body = body.map_err(|_| Unread::Shut)?;
        let read = match mail.way {
            Way::In => mail::reading::read(&body),
            Way::Out { .. } => abi::decode::<Letter>(&body).ok().map(written_here),
        };
        read.ok_or(Unread::NoMail)
    }
}
