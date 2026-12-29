//! Voices a message carries: each is asked to be written down once, as its message is posted, and
//! from the moment the program seated at transcripts has its words it reads and is found by them.
use ::program::BlobId;
use ::program::implements::Called;
use abi::open::Open;
use transcripts_trait::Said;

use super::attachments::{SNAPSHOT, filed, recorded, sealed, with_files};
use super::*;
use crate::message::Attachment;
use crate::voices::VOICES;
use crate::{Block, Voice};

const HEARD: &str = "Shall we meet at three?";

/// Another program than this network ships, which is all a voice needs: it fills the role.
pub(super) const SCRIBE: &str = "someone/scribe";

struct Scribe;

impl Program for Scribe {
    const NAME: &'static str = SCRIBE;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Scribe: transcripts_trait));

    fn query(_: &QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

impl transcripts_trait::Transcripts for Scribe {
    fn write(_: &ExecCtx, _: Vec<BlobId>, _: Option<Vec<u8>>) -> Result<(), ::program::Error> {
        Err(::program::invalid("the scribe takes no op here"))
    }

    fn said(
        ctx: &QueryCtx,
        sounds: Vec<Vec<BlobId>>,
    ) -> Result<Vec<Option<Open<Said>>>, ::program::Error> {
        let said = |sound: Vec<BlobId>| ctx.get(abi::encode(&sound)).map(Open::carried);
        Ok(sounds.into_iter().map(said).collect())
    }
}

struct Room {
    chat: Talk,
    files: MockHost,
    written: MockHost,
}

impl Room {
    fn new() -> Room {
        let (mut chat, files) = with_files();
        chat.transcribing = true;
        let written = MockHost::default();
        chat.store.sibling::<Scribe>(SCRIBE, &written);
        Room {
            chat,
            files,
            written,
        }
    }

    fn put(&self, id: &str, bytes: &[u8]) -> (Attachment, BlobId, BlobId) {
        let file = Attachment {
            path: format!("/chat/general/{id}/Voice message.ogg"),
            snapshot: SNAPSHOT,
            name: "Voice message.ogg".into(),
            size: 2,
            content_type: "audio/ogg".into(),
        };
        let (object, chunk) = filed(&self.chat, &self.files, &file.path, bytes);
        (file, object, chunk)
    }

    fn voice(&self, id: &str, bytes: &[u8]) -> (Attachment, BlobId) {
        let (file, object, chunk) = self.put(id, bytes);
        recorded(&self.files, &object);
        (file, chunk)
    }

    fn send(&mut self, id: &str, blocks: Vec<Block>) {
        let post = Op::Post {
            at: at(GENERAL, None),
            message_id: id.into(),
            blocks,
            in_timeline: false,
        };
        self.chat.ok(&ADA, post);
    }

    fn asked(&self) -> Vec<(Vec<BlobId>, Vec<u8>)> {
        (self.chat.store.take_emissions().into_iter())
            .filter(|sent| sent.target == SCRIBE)
            .map(|sent| {
                let asked =
                    Called::opened::<transcripts_trait::Op, transcripts_trait::Op>(&sent.payload);
                let transcripts_trait::Op::Write { sound, tell } = asked.unwrap();
                (sound, tell.expect("a voice is asked for with whom to tell"))
            })
            .collect()
    }

    fn becomes(&mut self, sound: BlobId, said: Said, tell: &[u8]) {
        let kept = abi::encode(&vec![sound]);
        let mut op = tell.to_vec();
        op.extend(abi::encode(&Open::of(&said)));
        self.written
            .borrow_mut()
            .state
            .insert(kept, abi::encode(&said));
        self.chat.ok(&TRANSCRIPTS, abi::decode(&op).unwrap());
    }

    fn text(&self, seq: u64) -> String {
        let Reply::Messages(rows) = self.chat.ask(Query::MessagesAround {
            resource: room(GENERAL),
            seq,
            viewer: Vec::new(),
            page: PageRequest::every(),
        }) else {
            panic!("MessagesAround answers Messages");
        };
        rows.into_iter().find(|row| row.seq == seq).unwrap().text
    }

    fn voices(&self, seqs: &[u64]) -> Vec<Voice> {
        let Reply::Voices(voices) = self.chat.ask(Query::Voices {
            resource: room(GENERAL),
            seqs: seqs.to_vec(),
        }) else {
            panic!("Voices answers Voices");
        };
        voices.iter().map(|voice| voice.read().unwrap()).collect()
    }
}

fn words(said: &str) -> Said {
    Said::Words(said.into())
}

fn write_down(seq: u64) -> Op {
    Op::WriteDown {
        resource: room(GENERAL),
        seq,
    }
}

#[test]
fn a_posted_voice_is_asked_for_once_and_then_reads_and_is_found_as_its_words() {
    let mut room = Room::new();
    let (file, sound) = room.voice("m1", b"hi");
    room.send("m1", vec![Block::Attachment(file.clone())]);
    let asked = room.asked();
    let [(named, tell)] = asked.as_slice() else {
        panic!("one voice is asked for once: {asked:?}");
    };
    assert_eq!(*named, [sound]);
    assert_eq!(room.text(1), "Voice message.ogg");
    assert_eq!(room.chat.search("voice"), [1]);
    room.becomes(sound, words(HEARD), tell);
    assert_eq!(room.text(1), HEARD);
    assert_eq!(room.chat.search("meet"), [1]);
    assert!(room.chat.search("voice").is_empty());
    let voice = Voice {
        seq: 1,
        file,
        sound: vec![sound],
        said: Some(words(HEARD).into()),
    };
    assert_eq!(room.voices(&[1]), [voice]);
    room.chat.post(&BO, "m2", "at four", Some(1));
    room.chat.ok(&BO, react(1, "👍", true));
    assert!(room.asked().is_empty());
    assert_eq!(room.chat.search("meet"), [1]);
    room.chat.ok(&ADA, delete(1));
    assert!(room.chat.search("meet").is_empty());
    let left = super::search::everywhere(&room.chat.reads());
    let of_the_reply = left
        .iter()
        .all(|(word, ..)| ["at", "four"].contains(&word.as_str()));
    assert!(of_the_reply, "a deleted voice leaves no word: {left:?}");
}

#[test]
fn a_voice_written_down_before_is_found_by_its_words_in_the_message_it_is_sent_in_again() {
    let mut room = Room::new();
    let (first, sound) = room.voice("m1", b"hi");
    room.send("m1", vec![Block::Attachment(first)]);
    let tell = room.asked().remove(0).1;
    room.becomes(sound, words(HEARD), &tell);
    let (again, same) = room.voice("m2", b"hi");
    assert_eq!(same, sound);
    room.send("m2", vec![Block::Attachment(again)]);
    let tell = room.asked().remove(0).1;
    room.becomes(sound, words(HEARD), &tell);
    assert_eq!(room.chat.search("meet"), [2, 1]);
}

#[test]
fn an_edit_that_keeps_a_voice_asks_nothing_and_one_that_drops_it_drops_its_words() {
    let mut room = Room::new();
    let (file, sound) = room.voice("m1", b"hi");
    let voice = Block::Attachment(file);
    room.send("m1", vec![voice.clone()]);
    let tell = room.asked().remove(0).1;
    room.becomes(sound, words(HEARD), &tell);
    let edited = |blocks: Vec<Block>| Op::Edit {
        resource: super::room(GENERAL),
        seq: 1,
        blocks,
        base_rev: None,
    };
    let kept = vec![Block::paragraph("About lunch"), voice];
    room.chat.ok(&ADA, edited(kept));
    assert!(room.asked().is_empty());
    assert_eq!(room.text(1), format!("About lunch {HEARD}"));
    assert_eq!(room.chat.search("meet lunch"), [1]);
    room.chat
        .ok(&ADA, edited(vec![Block::paragraph("About lunch")]));
    assert!(room.chat.search("meet").is_empty());
    assert!(room.voices(&[1]).is_empty());
}

#[test]
fn a_sound_nobody_recorded_as_a_voice_and_a_sealed_one_are_not_asked_for() {
    let mut room = Room::new();
    let (song, _, _) = room.put("m1", b"la");
    let (secret, object, _) = room.put("m2", b"sh");
    recorded(&room.files, &object);
    sealed(&room.files, &object);
    room.send("m1", vec![Block::Attachment(song)]);
    room.send("m2", vec![Block::Attachment(secret)]);
    assert!(room.asked().is_empty());
    assert!(room.voices(&[1, 2]).is_empty());
    assert_eq!(room.chat.refused(&ADA, write_down(1)), "not_found");
}

#[test]
fn a_reader_has_an_older_voice_or_an_unwritten_one_written_down() {
    let mut room = Room::new();
    room.chat.transcribing = false;
    let (file, sound) = room.voice("m1", b"hi");
    room.send("m1", vec![Block::Attachment(file)]);
    assert!(room.asked().is_empty());
    let said = |room: &Room| room.voices(&[1]).remove(0).said;
    assert_eq!(said(&room), Some(Said::Off.into()));
    assert_eq!(room.chat.refused(&BO, write_down(1)), "wrong_state");
    let lines = VOICES.all(&room.chat.reads()).unwrap();
    for (line, _) in lines {
        VOICES.remove(&room.chat.next(&ADA), &line);
    }
    room.chat.transcribing = true;
    assert_eq!(said(&room), None);
    room.chat.ok(&BO, write_down(1));
    let tell = room.asked().remove(0).1;
    let unwritten = Said::Unwritten("the computer went away".into());
    room.becomes(sound, unwritten.clone(), &tell);
    assert_eq!(said(&room), Some(unwritten.into()));
    assert_eq!(room.text(1), "Voice message.ogg");
    room.chat.ok(&BO, write_down(1));
    let tell = room.asked().remove(0).1;
    room.becomes(sound, words(HEARD), &tell);
    assert_eq!(room.text(1), HEARD);
}

#[test]
fn a_voice_no_computer_writes_down_says_so_and_writing_it_down_is_refused() {
    let mut room = Room::new();
    let (file, sound) = room.voice("m1", b"hi");
    room.send("m1", vec![Block::Attachment(file)]);
    let tell = room.asked().remove(0).1;
    room.becomes(sound, Said::Off, &tell);
    assert_eq!(room.voices(&[1]).remove(0).said, Some(Said::Off.into()));
    assert_eq!(room.text(1), "Voice message.ogg");
    assert_eq!(room.chat.refused(&BO, write_down(1)), "wrong_state");
    assert!(room.asked().is_empty());
}

#[test]
fn only_the_program_seated_at_transcripts_says_a_voice_is_written() {
    let mut room = Room::new();
    let told = || Op::Transcribed {
        message_id: "m1".into(),
        said: words(HEARD).into(),
    };
    assert_eq!(room.chat.refused(&ADA, told()), "unauthorized");
    assert_eq!(room.chat.refused(&FORGE, told()), "unauthorized");
    room.chat.ok(&TRANSCRIPTS, told());
    room.chat.transcribing = false;
    assert_eq!(room.chat.refused(&TRANSCRIPTS, told()), "unauthorized");
}

#[test]
fn a_room_reads_while_transcripts_does_not_answer() {
    let (mut chat, files) = with_files();
    chat.transcribing = true;
    let mut room = Room {
        chat,
        files,
        written: MockHost::default(),
    };
    let (file, _) = room.voice("m1", b"hi");
    room.send("m1", vec![Block::Attachment(file)]);
    assert_eq!(room.text(1), "Voice message.ogg");
    assert_eq!(room.chat.search("voice"), [1]);
}
