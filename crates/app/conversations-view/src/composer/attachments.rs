//! A draft's files: each picked, pasted, dropped or attached again from a message, named in its own
//! message's folder (a room's `/chat/<channel>/<message>/<name>`, another place's
//! `/chat/at/<its address>/<message>/<name>`) and committed to files with where it came from. In a
//! sealed place it goes up sealed under a key of its own, and conversations keeps its chunks for the
//! account (`Op::KeepFile`) under a name the file carries from there on. Its message alone says what it
//! is called, its type and its key.
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use conversations_contract::message::Attachment;
use conversations_contract::{KeptFile, SealedFile};
use file_reads::picked::{framed, named};
use seal::segments;
use serde::{Deserialize, Serialize};
use view::Image;
use view::design::{Moves, Sent};
use view::methods::Picked;

use super::{Draft, Send, Target};
use crate::attach::{FileKey, key_of};
use crate::voice::Voice;

const ON_ITS_WAY: &str = "on-its-way/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upload {
    // the host puts its chunks: the bytes it has sent so far
    Putting { sent: u64 },
    // its chunks are held; its commit, or its keeping, waits for the draft's message id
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
    pub stage: crate::delivery::Stage,
    #[serde(default)]
    pub owner: view::methods::Session,
    #[serde(default)]
    pub call: Option<view::methods::Call>,
    #[serde(default)]
    pub number: u64,
    // the chain's time as it was sent
    #[serde(default)]
    pub sent_at: Option<u64>,
    #[serde(skip)]
    pub here: bool,
    #[serde(skip)]
    pub checking: bool,
    #[serde(skip)]
    pub is_taken_up: bool,
    #[serde(skip)]
    pub lost_its_embedder: bool,
    #[serde(skip)]
    pub is_failure_told: bool,
    #[serde(skip)]
    pub naming: bool,
    #[serde(skip)]
    pub network_holds_it: bool,
}

/// A file a message has, to be attached again: the chunks its bytes are in, its voice, and what opens
/// it where the message is sealed.
#[derive(Clone, Debug)]
pub(crate) struct Kept {
    pub(crate) file: Attachment,
    pub(crate) chunks: Vec<[u8; 32]>,
    pub(crate) voice: Option<Voice>,
    pub(crate) sealed: Option<SealedFile>,
}

/// Whether a file goes up sealed, as the messages of its place do, and what opens it once it is up.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sealing {
    #[default]
    No,
    UnderWay,
    Done(KeptFile),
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
    #[serde(default)]
    pub sealing: Sealing,
}

/// How much of each picture was up when it was last drawn.
#[derive(Clone, Default)]
pub struct Went(Rc<Moves<u64, Sent>>);

impl std::fmt::Debug for Went {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Went").finish()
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

    pub(crate) fn goes_sealed(&self) -> bool {
        self.sealing != Sealing::No
    }

    pub(crate) fn kept(&self) -> Option<&KeptFile> {
        match &self.sealing {
            Sealing::Done(kept) => Some(kept),
            Sealing::No | Sealing::UnderWay => None,
        }
    }

    pub(crate) fn sealed(&self) -> Option<&SealedFile> {
        Some(&self.kept()?.file)
    }

    pub(crate) fn landed_photo(&self) -> Option<(FileKey, Arc<Image>)> {
        Some((key_of(self.landed()?), self.photo.clone()?))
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
        let goes_up = match self.goes_sealed() {
            true => segments::sealed_size(self.size),
            false => self.size,
        };
        match self.upload {
            Upload::Putting { sent } => Some((sent, framed(goes_up))),
            Upload::Failed(_) => self.stopped,
            _ => None,
        }
    }

    pub fn went(&self) -> Sent {
        let up = |(sent, all): (u64, u64)| Sent::Share(sent as f32 / all.max(1) as f32);
        match &self.upload {
            Upload::Landed(_) => Sent::Whole,
            Upload::Held(_) | Upload::Committing => Sent::Gone,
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
            sealing: Sealing::No,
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
            sealed,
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
            sealing: sealed.map_or(Sealing::No, |file| Sealing::Done(file.into())),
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
        (files_contract::PUT_FOR.to_owned(), message.to_owned()),
        (
            files_contract::TAKEN_OUT_BY.to_owned(),
            conversations_contract::PROGRAM.to_owned(),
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

/// What a draft or a post on its way shows `file` as: the file its bytes are read in, else one on
/// its way there.
pub(crate) fn stands_as(key: &str, file: &Attaching) -> Attachment {
    (file.read_as().cloned()).unwrap_or_else(|| on_its_way(key, file))
}

pub(crate) fn is_on_its_way(file: &Attachment) -> bool {
    file.path.starts_with(ON_ITS_WAY)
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
    fn a_put_names_its_message_and_the_program_that_takes_it_out_with_it() {
        let mut draft = Draft::default();
        draft.attach(picked("plan.txt", 1), None);
        let said = meta("general", "message-1", Some(7), &draft.attachments[0]);
        let of = |key: &str| said.get(key).map(String::as_str);
        assert_eq!(of(files_contract::PUT_FOR), Some("message-1"));
        assert_eq!(
            of(files_contract::TAKEN_OUT_BY),
            Some(conversations::PROGRAM)
        );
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
    fn cells_pasted_stand_as_a_table_on_lines_of_their_own_and_in_code_as_they_are() {
        const CELLS: &str = "Item\tPrice\r\nTape\t3\r\n";
        const TABLE: &str = "| Item | Price |\n| --- | --- |\n| Tape | 3 |\n";
        let pastes = |body: &str, at: usize| {
            let draft = Draft::from_body(body, &[]);
            host::selects(&draft.field, at..at);
            match draft.paste("c/editor", CELLS) {
                Some(wire::WidgetCommand::Replace { text, cursor, .. }) => {
                    (text, cursor.start as usize)
                }
                other => panic!("one edit: {other:?}"),
            }
        };
        assert_eq!(pastes("", 0), (TABLE.to_owned(), TABLE.len()));
        assert_eq!(pastes("so:\n", 4), (TABLE.to_owned(), 4 + TABLE.len()));
        let beside = format!("\n{TABLE}");
        assert_eq!(pastes("so: this", 4), (beside, 5 + TABLE.len()));
        let (in_code, _) = pastes("```\n\n```", 4);
        assert_eq!(in_code, "Item\tPrice\nTape\t3\n");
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
                over: None,
            })
        );
        draft.attachments[0].upload = Upload::Failed("refused".into());
        assert!(!draft.can_send());
    }
}
