//! A draft's files: each picked, pasted, dropped or attached again from a message. Until its message is
//! sent a file is its writer's alone: a copy of it goes up locked under a key of its own, which
//! conversations keeps for the account (`Op::KeepFile`) under a name the file carries from there on,
//! and only the draft has the key. A message of a sealed place goes with that copy, and alone says
//! what the file is called, its type and its key. As a message leaves for an open place its files go
//! up as they are ([`Attaching::open`]), each named in its message's folder (a room's
//! `/chat/<channel>/<message>/<name>`, another place's `/chat/at/<its address>/<message>/<name>`) and
//! committed to files with where it came from.
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use conversations_contract::message::Attachment;
use conversations_contract::{KeptFile, SealedFile, link};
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

/// The two ways up a file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Way {
    /// locked, for its writer and for whom a sealed message tells its key
    Locked,
    /// as it is, for everybody who reads the open place its message is in
    Open,
}

/// What a file is put from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Device(u64),
    /// its locked copy, read back
    Copy(SealedFile),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upload {
    // on this device alone, till its message leaves
    Here,
    // the host puts its chunks: the bytes it has sent so far
    Putting { sent: u64 },
    // its chunks are held; its commit, or its keeping, waits for the message's id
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
    /// It was sent as one that goes sealed, so it goes sealed or not at all.
    #[serde(default)]
    pub only_sealed: bool,
    /// Its writer read that it can't go sealed any more: sent again, it goes as one written open.
    #[serde(default)]
    pub may_go_open: bool,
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

/// Whether what [`Attaching::upload`] tells of is a file's locked copy, and what opens it once it is up.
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
    // how its locked copy stands, or the chunks of a file an open message has
    pub upload: Upload,
    /// Its way into an open place, begun as its message leaves and never before.
    #[serde(default)]
    pub open: Option<Upload>,
    // the host's handle while it holds the file: till the file lies where its message names it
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
    #[serde(default)]
    pub again: Option<Attachment>,
    #[serde(default)]
    pub sealing: Sealing,
    /// The link of what it is a text of, where whoever embeds this view handed it in: that is told to those
    /// its message is sealed for, or to nobody.
    #[serde(default)]
    pub handed: Option<String>,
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
    /// The way it is on: into its open place once it set out for it.
    fn trip(&self) -> &Upload {
        self.open.as_ref().unwrap_or(&self.upload)
    }

    pub(crate) fn trip_on(&mut self, way: Way) -> Option<&mut Upload> {
        match way {
            Way::Locked => Some(&mut self.upload),
            Way::Open => self.open.as_mut(),
        }
    }

    pub(crate) fn is_committing(&self, way: Way) -> bool {
        let trip = match way {
            Way::Locked => Some(&self.upload),
            Way::Open => self.open.as_ref(),
        };
        trip == Some(&Upload::Committing)
    }

    pub fn is_unfinished(&self) -> bool {
        matches!(self.trip(), Upload::Putting { .. }) || (self.is_held() && !self.rests())
    }

    /// Its bytes are up, and it waits to be put where the message will name it.
    pub fn is_held(&self) -> bool {
        matches!(self.trip(), Upload::Held(_))
    }

    /// Nothing more goes on for it until its message leaves.
    pub(crate) fn rests(&self) -> bool {
        (self.upload == Upload::Here && self.open.is_none()) || self.outlasts_its_view()
    }

    /// It rests, and another device goes on with it, or this one started anew: its locked copy is kept,
    /// or its chunks are those of a file an open message has.
    pub(crate) fn outlasts_its_view(&self) -> bool {
        let is_on_the_network = match self.upload {
            Upload::Landed(_) => true,
            Upload::Held(_) => self.sealing == Sealing::No,
            _ => false,
        };
        self.open.is_none() && is_on_the_network
    }

    /// The view that held it is gone, and with it what went on for it there.
    pub(crate) fn is_left(&mut self, why: &str) {
        if self.landed().is_some() || self.failed().is_some() {
            return;
        }
        self.open = None;
        if !self.outlasts_its_view() {
            let why = match self.voice {
                Some(_) => crate::words::VOICE_LOST.said(),
                None => why,
            };
            self.fail(why.to_owned());
        }
    }

    pub fn is_picture(&self, shows: view::file_preview::Shows) -> bool {
        let preview = view::file_preview::of_type(&self.content_type, &self.name, shows);
        preview == view::file_preview::Preview::Picture
    }

    pub fn landed(&self) -> Option<&Attachment> {
        landed_at(self.trip())
    }

    pub(crate) fn goes_sealed(&self) -> bool {
        self.open.is_none() && self.sealing != Sealing::No
    }

    /// Its bytes went up where everybody reads them, or are on their way there.
    pub(crate) fn is_out(&self) -> bool {
        let never_left = matches!(self.upload, Upload::Here | Upload::Failed(_));
        self.open.is_some() || (self.sealing == Sealing::No && !never_left)
    }

    /// The path and snapshot it has in files, for everybody to read.
    pub(crate) fn filed(&self) -> Option<(String, [u8; 32])> {
        let file = self.landed().filter(|_| !self.goes_sealed())?;
        Some((file.path.clone(), file.snapshot))
    }

    /// Whether it is where its message names it, a sealed one or one of an open place. What is out
    /// already never is where a sealed one would, and its post is told so (`post_minted`).
    pub(crate) fn is_there(&self, is_sealed: bool) -> bool {
        self.landed().is_some() && (is_sealed || !self.goes_sealed())
    }

    /// A text handed in goes sealed or not at all: where it would go open it fails, and says why.
    pub(crate) fn refuses_to_go_open(&mut self) -> bool {
        let is_handed_in = self.handed.is_some();
        if is_handed_in {
            let why = crate::words::NOT_SEALED_NOT_ATTACHED.to_owned();
            self.open = Some(Upload::Failed(why));
        }
        is_handed_in
    }

    /// Its message leaves: what is to be put for it, and which way. `None` where nothing is: it is
    /// there or on its way there, its chunks are on the network as they are, or it is lost.
    pub(crate) fn sets_out(&mut self, is_sealed: bool) -> Option<(Way, Source)> {
        let has_set_out = self.open.is_some() || self.failed().is_some();
        if has_set_out {
            return None;
        }
        if !is_sealed && self.refuses_to_go_open() {
            return None;
        }
        let device = self.file.map(Source::Device);
        if is_sealed {
            if self.upload != Upload::Here {
                return None;
            }
            let Some(device) = device else {
                self.is_left(&crate::words::PICK_AGAIN);
                return None;
            };
            self.locks();
            return Some((Way::Locked, device));
        }
        match &self.upload {
            Upload::Landed(_) if !self.goes_sealed() => return None,
            Upload::Held(chunks) if !self.goes_sealed() => {
                self.open = Some(Upload::Held(chunks.clone()));
                return None;
            }
            _ => {}
        }
        let copy = landed_at(&self.upload).and(self.sealed()).cloned();
        let Some(source) = device.or(copy.map(Source::Copy)) else {
            self.is_left(&crate::words::PICK_AGAIN);
            return None;
        };
        self.open = Some(match self.size {
            0 => Upload::Held(Vec::new()),
            _ => Upload::Putting { sent: 0 },
        });
        (self.size > 0).then_some((Way::Open, source))
    }

    /// Its locked copy goes up from here on.
    pub(crate) fn locks(&mut self) {
        self.upload = Upload::Putting { sent: 0 };
        self.sealing = Sealing::UnderWay;
    }

    pub(crate) fn has_no_copy(&mut self) {
        self.upload = Upload::Here;
        self.sealing = Sealing::No;
    }

    /// Whether its locked copy is still being sent, which an open message has no use for. One whose
    /// bytes are all up is kept and let go of, since nothing else takes them off the network.
    pub(crate) fn copy_can_stop(&self) -> bool {
        let is_going = matches!(self.upload, Upload::Putting { .. }) && self.goes_sealed();
        is_going && self.handed.is_none() && self.progress().is_some_and(|(sent, all)| sent < all)
    }

    /// The locked copy nobody needs once the file lies open where its message names it.
    pub(crate) fn leaves_its_copy(&mut self) -> Option<KeptFile> {
        let is_open = self.open.as_ref().and_then(landed_at).is_some();
        let copy = landed_at(&self.upload).and(self.kept()).cloned();
        let copy = copy.filter(|_| is_open)?;
        self.has_no_copy();
        Some(copy)
    }

    /// Goes on from what is still here of it, or up.
    pub(crate) fn starts_over(&mut self) {
        self.open = None;
        self.stopped = None;
        if self.failed().is_some() {
            self.has_no_copy();
        }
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

    // where its bytes are read, once the network has them
    pub fn read_as(&self) -> Option<&Attachment> {
        let copy = || landed_at(&self.upload);
        self.landed().or_else(copy).or(self.again.as_ref())
    }

    pub fn failed(&self) -> Option<&str> {
        match self.trip() {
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
        match self.trip() {
            Upload::Putting { sent } => Some((*sent, framed(goes_up))),
            Upload::Failed(_) => self.stopped,
            _ => None,
        }
    }

    pub fn went(&self) -> Sent {
        let up = |(sent, all): (u64, u64)| Sent::Share(sent as f32 / all.max(1) as f32);
        match self.trip() {
            _ if self.rests() => Sent::Whole,
            Upload::Here | Upload::Landed(_) => Sent::Whole,
            Upload::Held(_) | Upload::Committing => Sent::Gone,
            Upload::Putting { .. } | Upload::Failed(_) => {
                self.progress().map_or(Sent::Share(0.), up)
            }
        }
    }

    pub fn fail(&mut self, why: String) {
        self.stopped = self.progress();
        *self.open.as_mut().unwrap_or(&mut self.upload) = Upload::Failed(why);
    }

    /// It failed, and this pane alone holds what it can go again from.
    pub(crate) fn is_held_here(&self) -> bool {
        self.failed().is_some() && self.file.is_some()
    }

    /// It failed, and its bytes are at hand: this device holds the file, or its locked copy is kept.
    /// The chunks of another message's file go with that message, so files may not have them any more.
    pub(crate) fn can_go_again(&self) -> bool {
        let has_its_bytes = self.file.is_some() || landed_at(&self.upload).is_some();
        self.failed().is_some() && has_its_bytes
    }

    /// The person picked another file in its place.
    pub(crate) fn is_replaced(&mut self, id: u64, picked: &Picked) {
        self.id = id;
        self.size = picked.size;
        self.file = Some(picked.file);
        self.again = None;
        self.open = None;
        self.stopped = None;
        self.has_no_copy();
    }
}

fn landed_at(trip: &Upload) -> Option<&Attachment> {
    match trip {
        Upload::Landed(file) => Some(file),
        _ => None,
    }
}

/// Names each of a message's files apart from the others, as they go into one folder: a draft joined
/// from two devices' may have two of one name.
pub(crate) fn name_apart(files: &mut [Attaching]) {
    let mut taken: Vec<String> = Vec::with_capacity(files.len());
    for file in files {
        let is_filed = file.filed().is_some();
        if !is_filed && taken.contains(&file.name) {
            let names: Vec<&str> = taken.iter().map(String::as_str).collect();
            file.name = named(&file.original, &names);
        }
        taken.push(file.name.clone());
    }
}

impl Draft {
    // `picked` among the draft's files, named apart from the others; its id, the host's handle and
    // its size
    pub fn attach(&mut self, picked: Picked, voice: Option<Voice>) -> (u64, u64, u64) {
        let attached = self.attach_unheld(picked.name, picked.size);
        attached.file = Some(picked.file);
        attached.voice = voice;
        (attached.id, picked.file, picked.size)
    }

    // the same of a file the host holds none of the bytes of
    pub(crate) fn attach_unheld(&mut self, original: String, size: u64) -> &mut Attaching {
        let name = self.name_for(&original);
        self.attached += 1;
        self.attachments.push_mut(Attaching {
            id: self.attached,
            content_type: view::file_preview::content_type(&name).to_owned(),
            name,
            original,
            size,
            upload: Upload::Here,
            open: None,
            file: None,
            sent: false,
            stopped: None,
            voice: None,
            photo: None,
            again: None,
            sealing: Sealing::No,
            handed: None,
        })
    }

    // a file a message has, among the draft's as one of its own: its chunks are up already, so
    // only its commit is left, or its keeping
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
            open: None,
            file: None,
            sent: false,
            stopped: None,
            voice,
            photo: None,
            again: Some(file),
            sealing: sealed.map_or(Sealing::No, |file| Sealing::Done(file.into())),
            handed: None,
        });
    }

    fn name_for(&self, original: &str) -> String {
        let files = self.attachments.iter();
        let taken: Vec<&str> = files.map(|file| file.name.as_str()).collect();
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
    if let Some(room) = crate::place::room(at.clone()) {
        return room;
    }
    let mut path = link::chat_path(link::CHAT_AT, &at, 0);
    path.pop();
    path.join("/")
}

pub fn path(channel: &str, message: &str, name: &str) -> String {
    format!(
        "/{}/{}/{message}/{name}",
        conversations_contract::FILES_ROOT,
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
            crate::place::resource(channel).program,
        ),
        ("source.channel".to_owned(), folder(channel)),
        (files_trait::PUT_FOR.to_owned(), message.to_owned()),
        (
            files_trait::TAKEN_OUT_BY.to_owned(),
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
        assert_eq!(of(files_trait::PUT_FOR), Some("message-1"));
        assert_eq!(of(files_trait::TAKEN_OUT_BY), Some(conversations::PROGRAM));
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
        }) = draft.field.paste("c/editor", "there\r\n")
        else {
            panic!("one edit")
        };
        let replaced = (range.range(), text.as_str(), cursor.start as usize);
        assert_eq!(replaced, (3..6, "there\n", 9));
        assert!(draft.field.paste("c/editor", "").is_none());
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
