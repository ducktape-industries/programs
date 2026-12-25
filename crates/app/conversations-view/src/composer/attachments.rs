//! A draft's files: each picked, pasted, dropped or attached again from a message, named in its own
//! message's folder (a room's `/chat/<channel>/<message>/<name>`, another place's
//! `/chat/at/<its address>/<message>/<name>`) and committed to files with where it came from.
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use conversations_contract::message::Attachment;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use view::Image;
use view::design::{Moves, Sent};
use view::methods::{BlobBody, NewBlob, Picked};

use super::{Draft, Send, Target};
use crate::voice::Voice;

// what a name files takes no segment from becomes
const FALLBACK: &str = "file";

const ON_ITS_WAY: &str = "on-its-way/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upload {
    // the host puts its chunks: the bytes it has sent so far
    Putting { sent: u64 },
    // its chunks are held; the commit waits for the draft's message id
    Held(Vec<[u8; 32]>),
    Committing,
    Landed(Attachment),
    // why it is not up, in every view's words
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub send: Send,
    pub target: Target,
    pub message_id: Option<String>,
    pub files: Vec<Attaching>,
    pub row: String,
    #[serde(default)]
    pub stage: crate::delivery::Stage,
    #[serde(default)]
    pub owner: view::methods::Session,
    #[serde(default)]
    pub call: Option<view::methods::Call>,
    #[serde(default)]
    pub number: u64,
    #[serde(skip)]
    pub here: bool,
    #[serde(skip)]
    pub checking: bool,
    #[serde(skip)]
    pub is_taken_up: bool,
    #[serde(skip)]
    pub is_failure_told: bool,
    #[serde(skip)]
    pub naming: bool,
    #[serde(skip)]
    pub network_holds_it: bool,
}

/// A file a message has, to be attached again: the chunks its bytes are in, and its voice.
#[derive(Clone, Debug)]
pub(crate) struct Kept {
    pub(crate) file: Attachment,
    pub(crate) chunks: Vec<[u8; 32]>,
    pub(crate) voice: Option<Voice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attaching {
    pub id: u64,
    // its name in the message's folder
    pub name: String,
    // its name as the device gave it
    pub original: String,
    pub size: u64,
    pub content_type: String,
    pub upload: Upload,
    // the host's handle while it holds the file
    #[serde(skip)]
    pub file: Option<u64>,
    // carried by a send still in flight
    #[serde(skip)]
    pub sent: bool,
    // how far the upload was when it failed
    #[serde(skip)]
    pub stopped: Option<(u64, u64)>,
    #[serde(skip)]
    pub photo: Option<Arc<Image>>,
    #[serde(default)]
    pub voice: Option<Voice>,
    // a message's file it is attached again from: read in its place till it lands
    #[serde(skip)]
    pub again: Option<Attachment>,
}

/// How much of each picture was up when it was last drawn.
#[derive(Clone, Default)]
pub struct Went(Rc<Moves<u64, Sent>>);

impl std::fmt::Debug for Went {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Went")
    }
}

impl Went {
    pub fn before(&self, file: &Attaching, cx: &view::App) -> Option<Sent> {
        Some(self.0.row(file.id, file.went(), cx)?.from)
    }
}

impl Attaching {
    pub fn is_unfinished(&self) -> bool {
        matches!(self.upload, Upload::Putting { .. } | Upload::Held(_))
    }

    pub fn is_picture(&self, shows: view::file_preview::Shows) -> bool {
        let preview = view::file_preview::of_type(&self.content_type, &self.name, shows);
        preview == view::file_preview::Preview::Picture
    }

    pub fn landed(&self) -> Option<&Attachment> {
        match &self.upload {
            Upload::Landed(file) => Some(file),
            _ => None,
        }
    }

    // where its bytes are read, once a file in files has them
    pub fn read_as(&self) -> Option<&Attachment> {
        self.landed().or(self.again.as_ref())
    }

    pub fn failed(&self) -> Option<&str> {
        match &self.upload {
            Upload::Failed(why) => Some(why),
            _ => None,
        }
    }

    // the bytes the host has sent of all it sends for the file
    pub fn progress(&self) -> Option<(u64, u64)> {
        match self.upload {
            Upload::Putting { sent } => Some((sent, framed(self.size))),
            Upload::Failed(_) => self.stopped,
            _ => None,
        }
    }

    pub fn went(&self) -> Sent {
        let up = |(sent, all): (u64, u64)| Sent::Share(sent as f32 / all.max(1) as f32);
        match &self.upload {
            Upload::Landed(_) => Sent::Whole,
            Upload::Held(_) | Upload::Committing => Sent::Share(1.),
            Upload::Putting { .. } | Upload::Failed(_) => {
                self.progress().map_or(Sent::Share(0.), up)
            }
        }
    }

    pub fn fail(&mut self, why: String) {
        self.stopped = self.progress();
        self.upload = Upload::Failed(why);
    }

    pub(crate) fn given_back(&mut self) -> Option<u64> {
        match self.voice {
            Some(_) => None,
            None => self.file.take(),
        }
    }

    pub(crate) fn can_go_again(&self) -> bool {
        self.failed().is_some() && self.voice.is_some() && self.file.is_some()
    }
}

impl Draft {
    // `picked` among the draft's files, named apart from the others and
    // from every name its message's folder took; its id, the host's handle
    // and its size, to put it by
    pub fn attach(&mut self, picked: Picked, voice: Option<Voice>) -> (u64, u64, u64) {
        let name = self.name_for(&picked.name);
        self.attached += 1;
        self.attachments.push(Attaching {
            id: self.attached,
            content_type: view::file_preview::content_type(&name).to_owned(),
            name,
            original: picked.name,
            size: picked.size,
            upload: Upload::Putting { sent: 0 },
            file: Some(picked.file),
            sent: false,
            stopped: None,
            voice,
            photo: None,
            again: None,
        });
        (self.attached, picked.file, picked.size)
    }

    // a file a message has, among the draft's as one of its own: its chunks are up already, so
    // only its commit is left
    pub(crate) fn attach_again(&mut self, kept: Kept) {
        let Kept {
            file,
            chunks,
            voice,
        } = kept;
        let name = self.name_for(&file.name);
        self.attached += 1;
        self.attachments.push(Attaching {
            id: self.attached,
            content_type: file.content_type.clone(),
            name,
            original: file.name.clone(),
            size: file.size,
            upload: Upload::Held(chunks),
            file: None,
            sent: false,
            stopped: None,
            voice,
            photo: None,
            again: Some(file),
        });
    }

    fn name_for(&self, original: &str) -> String {
        let folder = (self.message_id.iter()).flat_map(|_| &self.filed);
        let taken: Vec<&str> = self
            .attachments
            .iter()
            .map(|file| file.name.as_str())
            .chain(folder.map(String::as_str))
            .collect();
        named(original, &taken)
    }

    pub fn file_mut(&mut self, id: u64) -> Option<&mut Attaching> {
        let waiting = self
            .waiting
            .iter_mut()
            .flat_map(|waiting| waiting.files.iter_mut());
        self.attachments
            .iter_mut()
            .chain(waiting)
            .find(|file| file.id == id)
    }

    // the files a send carries, each spoken for until the send lands, and
    // the message id their folder is named by; an edit keeps its own
    pub fn take_files(&mut self, target: &Target) -> (Vec<Attachment>, Option<String>) {
        if let Target::Edit { .. } = target {
            return (self.kept.clone(), None);
        }
        let files: Vec<Attachment> = self
            .attachments
            .iter_mut()
            .filter(|file| !file.sent)
            .filter_map(|file| {
                let landed = file.landed()?.clone();
                file.sent = true;
                Some(landed)
            })
            .collect();
        let message = match files.is_empty() {
            true => None,
            false => self.message_id.take(),
        };
        (files, message)
    }

    // a send of `files` landed: they leave the draft
    pub fn sent_files(&mut self, files: &[Attachment]) {
        self.attachments.retain(|file| {
            !(file.sent && file.landed().is_some_and(|landed| files.contains(landed)))
        });
    }

    // a send of `files` did not land: they are the draft's to send again,
    // under the message id they were filed by, back in the strip if a held
    // send had taken them out of it
    pub fn unsent_files(&mut self, files: &[Attachment], message: Option<String>) {
        for landed in files {
            let kept = self
                .attachments
                .iter_mut()
                .find(|file| file.landed() == Some(landed));
            match kept {
                Some(file) => file.sent = false,
                None => {
                    self.attached += 1;
                    self.attachments.push(Attaching {
                        id: self.attached,
                        name: landed.name.clone(),
                        original: landed.name.clone(),
                        size: landed.size,
                        content_type: landed.content_type.clone(),
                        upload: Upload::Landed(landed.clone()),
                        file: None,
                        sent: false,
                        stopped: None,
                        voice: None,
                        photo: None,
                        again: None,
                    });
                }
            }
        }
        if self.message_id.is_none() {
            self.message_id = message;
        }
    }
}

// The device's name as files spells a path's segment (NFC), or the
// fallback where it makes none; a name `taken` already gets a number.
pub fn named(original: &str, taken: &[&str]) -> String {
    let name: String = original.nfc().collect();
    let one_segment = !name.is_empty() && !name.contains('/');
    let name = match one_segment && files_contract::paths::change_path(&format!("/{name}")).is_ok()
    {
        true => name,
        false => FALLBACK.to_owned(),
    };
    if !taken.contains(&name.as_str()) {
        return name;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, Some(extension)),
        _ => (name.as_str(), None),
    };
    (2..)
        .map(|number| match extension {
            Some(extension) => format!("{stem} ({number}).{extension}"),
            None => format!("{stem} ({number})"),
        })
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .unwrap_or(name)
}

pub fn folder(channel: &str) -> String {
    let at = crate::place::address(channel);
    if let Some(room) = chat_contract::room_of(&at.root_key()) {
        return room;
    }
    let mut path = chat_contract::conversation_path(&at, 0);
    path.pop();
    path.join("/")
}

pub fn path(channel: &str, message: &str, name: &str) -> String {
    format!(
        "/{}/{}/{message}/{name}",
        chat_contract::FILES_ROOT,
        folder(channel)
    )
}

// What the file's put says of where it came from.
pub fn meta(
    channel: &str,
    message: &str,
    uploader: Option<u64>,
    file: &Attaching,
) -> BTreeMap<String, String> {
    let mut meta = BTreeMap::from([
        (
            "source.program".to_owned(),
            chat_contract::PROGRAM.to_owned(),
        ),
        ("source.channel".to_owned(), folder(channel)),
        (
            conversations_contract::PUT_FOR.to_owned(),
            message.to_owned(),
        ),
        ("name".to_owned(), file.original.clone()),
        ("content-type".to_owned(), file.content_type.clone()),
    ]);
    meta.extend(uploader.map(|number| ("uploader".to_owned(), number.to_string())));
    meta.extend(file.voice.iter().flat_map(Voice::meta));
    meta
}

pub(crate) fn on_its_way(key: &str, file: &Attaching) -> Attachment {
    Attachment {
        path: format!("{ON_ITS_WAY}{key}/{}", file.id),
        snapshot: [0; 32],
        name: file.name.clone(),
        size: file.size,
        content_type: file.content_type.clone(),
    }
}

pub(crate) fn is_on_its_way(file: &Attachment) -> bool {
    file.path.starts_with(ON_ITS_WAY)
}

// A chunk blob per `files_contract::CHUNK_SIZE` of the held file, in order, each
// read by the host from the file, never through the view.
pub fn blobs(file: u64, size: u64) -> Vec<NewBlob> {
    (0..size.div_ceil(files_contract::CHUNK_SIZE))
        .map(|index| {
            let offset = index * files_contract::CHUNK_SIZE;
            NewBlob {
                kind: files_contract::CHUNK.into(),
                body: BlobBody::Picked {
                    file,
                    offset,
                    len: files_contract::CHUNK_SIZE.min(size - offset),
                },
            }
        })
        .collect()
}

// What the host sends for a file of `size` bytes: each chunk framed with
// its kind (`<kind> <len>\0<body>`), as its progress counts them.
pub fn framed(size: u64) -> u64 {
    (0..size.div_ceil(files_contract::CHUNK_SIZE))
        .map(|index| {
            let len = files_contract::CHUNK_SIZE.min(size - index * files_contract::CHUNK_SIZE);
            format!("{} {len}\0", files_contract::CHUNK).len() as u64 + len
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::super::draft::host;
    use super::super::{Outcome, Send};
    use super::*;
    use view::wire;

    fn picked(name: &str, file: u64) -> Picked {
        Picked {
            name: name.into(),
            size: 3,
            file,
        }
    }

    #[test]
    fn a_places_files_go_under_its_address_and_a_rooms_under_its_channel() {
        let mut at = conversations::Address::of(conversations::Resource::new(
            "ducktape-industries/pages",
            "page",
            "1",
        ));
        at.anchor.push(conversations::Part::new("block", "5"));
        let place = at.place_key();
        let filed = path(&place, "message-1", "image.png");
        assert_eq!(
            filed,
            "/chat/at/@ducktape-industries/pages/page/1/block:5/message-1/image.png"
        );
        assert!(!filed.contains('\0'));
        let room = conversations::Address::of(chat::room("general")).place_key();
        assert_eq!(
            path(&room, "message-1", "image.png"),
            "/chat/general/message-1/image.png"
        );
    }

    #[test]
    fn a_name_is_its_nfc_and_a_second_of_one_name_is_numbered() {
        assert_eq!(named("e\u{301}te\u{301}.png", &[]), "\u{e9}t\u{e9}.png");
        assert_eq!(named("image.png", &["image.png"]), "image (2).png");
        let taken = ["image.png", "image (2).png"];
        assert_eq!(named("image.png", &taken), "image (3).png");
        assert_eq!(named("README", &["README"]), "README (2)");
        assert_eq!(named(".profile", &[".profile"]), ".profile (2)");
        for unnamed in ["", "a/b", ".", ".."] {
            assert_eq!(named(unnamed, &[]), "file", "{unnamed:?}");
        }
    }

    #[test]
    fn a_refused_send_puts_back_the_files_a_held_send_took_out_of_the_strip() {
        let landed = Attachment {
            path: "/m1/a.png".into(),
            snapshot: [0; 32],
            name: "a.png".into(),
            size: 3,
            content_type: "image/png".into(),
        };
        let mut draft = Draft::default();
        draft.unsent_files(std::slice::from_ref(&landed), Some("m1".into()));
        assert_eq!(draft.attachments.len(), 1);
        assert_eq!(draft.attachments[0].landed(), Some(&landed));
        assert!(!draft.attachments[0].sent);
        assert_eq!(draft.message_id.as_deref(), Some("m1"));
        draft.unsent_files(std::slice::from_ref(&landed), None);
        assert_eq!(draft.attachments.len(), 1);
    }

    #[test]
    fn progress_is_of_the_framed_bytes_the_host_counts() {
        assert_eq!(framed(0), 0);
        assert_eq!(framed(3), "chunk 3\0".len() as u64 + 3);
        let whole = files::CHUNK_SIZE;
        let first = format!("chunk {whole}\0").len() as u64 + whole;
        assert_eq!(framed(whole + 1), first + "chunk 1\0".len() as u64 + 1);
        let blobs = blobs(4, whole + 1);
        let lens: Vec<u64> = blobs
            .iter()
            .map(|blob| match blob.body {
                BlobBody::Picked { file: 4, len, .. } => len,
                ref other => panic!("a slice of the held file: {other:?}"),
            })
            .collect();
        assert_eq!(lens, [whole, 1]);
    }

    #[test]
    fn the_paste_key_is_claimed_and_its_text_replaces_the_selection_as_one_edit() {
        let mut draft = Draft::from_body("hi you", &[]);
        let keystroke = view::Keystroke::parse("cmd-v").unwrap();
        let paste = wire::keyboard::KeyState::from(&keystroke);
        assert_eq!(
            draft.key_tag(&paste, false, &[], false).as_deref(),
            Some("paste")
        );
        assert!(draft.claims(&[], false).iter().any(|claim| {
            claim.command && claim.key == wire::keyboard::Key::Character("v".into())
        }));
        let (asks, outcome) = draft.act("paste", "c/editor", &[]);
        assert!(asks.is_empty());
        assert_eq!(outcome, Outcome::Action("paste".into()));
        host::selects(&draft.field, 3..6);
        let Some(wire::WidgetCommand::Replace {
            range,
            text,
            cursor,
            ..
        }) = draft.paste("c/editor", "there\r\n")
        else {
            panic!("one edit")
        };
        let replaced = (range.range(), text.as_str(), cursor.start as usize);
        assert_eq!(replaced, (3..6, "there\n", 9));
        assert!(draft.paste("c/editor", "").is_none());
    }

    #[test]
    fn files_alone_send_and_a_file_that_failed_holds_the_send_back() {
        let mut draft = Draft::default();
        assert!(!draft.can_send());
        draft.attach(picked("a.txt", 1), None);
        assert_eq!(draft.attach(picked("a.txt", 2), None), (2, 2, 3));
        assert_eq!(draft.attachments[1].name, "a (2).txt");
        assert!(draft.can_send());
        let (asks, outcome) = draft.act("send", "c/editor", &[]);
        assert!(asks.is_empty(), "no text to clear");
        assert_eq!(outcome, Outcome::Action("send".into()));
        assert_eq!(
            draft.submitted,
            Some(Send {
                body: String::new(),
                quote: None,
                to_channel: false,
            })
        );
        draft.attachments[0].upload = Upload::Failed("refused".into());
        assert!(!draft.can_send());
    }
}
