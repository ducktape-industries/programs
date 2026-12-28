//! The locked files sealed posts attach: what keeps their chunks from the time they are attached to
//! their message's delete, over a network that lets go of whatever no program keeps.
use ::program::{BlobId, HashKind};
use conversations_contract::PostedFile;

use super::super::attachments::held;
use super::*;

const LIMIT: u64 = 8;

struct Attaching {
    chat: Talk,
    ada: Handset,
    bo: Handset,
}

type File = Vec<[u8; 32]>;

fn attaching() -> Attaching {
    let (mut chat, registry) = dm();
    let (ada, bo) = joined(&mut chat, &registry);
    let limit = files_contract::Reply::FileLimit(Some(LIMIT));
    let answer: Sibling = Box::new(move |_, _| Ok(abi::encode(&limit)));
    let files = files_contract::PROGRAM.to_owned();
    chat.store.borrow_mut().siblings.insert(files, answer);
    Attaching { chat, ada, bo }
}

fn seq(chat: &Talk) -> u64 {
    seq_of(chat, "look")
}

impl Attaching {
    /// Puts one chunk on the network, where whoever put it keeps it until `custody_ends`.
    fn put_as(&self, kind: &str, bytes: &[u8]) -> [u8; 32] {
        let uploads = self.chat.store.exec(MockHost::env("uploads"));
        let put = uploads.blob_put_on(HashKind::Sha256, kind, bytes.to_vec(), bytes.to_vec());
        match put.unwrap() {
            BlobId::Sha256(chunk) => chunk,
            BlobId::Sha1(_) => panic!("a chunk is named by sha256"),
        }
    }

    fn put(&self, chunks: &[&[u8]]) -> File {
        let chunks = chunks.iter();
        chunks.map(|bytes| self.put_as("chunk", bytes)).collect()
    }

    fn custody_ends(&self) {
        let uploads = self.chat.store.exec(MockHost::env("uploads"));
        uploads.blob_release_lines(Vec::new());
    }

    fn stands(&self, file: &File) -> bool {
        let mut chunks = file.iter();
        chunks.all(|chunk| held(&self.chat, &BlobId::Sha256(*chunk)))
    }

    fn keep(&mut self, kept_as: &str, file: &File) -> Result<(), Error> {
        let keep = Op::KeepFile {
            kept_as: kept_as.into(),
            chunks: file.clone(),
        };
        self.chat.from(&ADA, &self.ada.key, keep)
    }

    fn drop_as(&mut self, who: Principal, file: &File) {
        let key = match who == ADA {
            true => &self.ada.key,
            false => &self.bo.key,
        };
        let drop = Op::DropFile {
            kept_as: "draft".into(),
            chunks: file.clone(),
        };
        self.chat.from(&who, key, drop).unwrap();
    }

    fn post(&mut self, files: &[&File]) -> Result<(), Error> {
        let of_the_draft = files.iter().map(|file| ("draft", *file));
        self.post_kept(&of_the_draft.collect::<Vec<_>>())
    }

    fn post_kept(&mut self, files: &[(&str, &File)]) -> Result<(), Error> {
        let posted = |(kept_as, chunks): &(&str, &File)| PostedFile {
            chunks: (*chunks).clone(),
            kept_as: Some((*kept_as).to_owned()),
        };
        let post = Op::PostMlsFiles {
            at: at(ROOM, None),
            message_id: "look".into(),
            message: self.ada.say("look"),
            in_timeline: false,
            generation_id: None,
            files: files.iter().map(posted).collect(),
        };
        self.chat.from(&ADA, &self.ada.key, post)
    }

    fn delete(&mut self) {
        let delete = Op::Delete {
            resource: room(ROOM),
            seq: seq(&self.chat),
        };
        self.chat.ok(&ADA, delete);
    }
}

#[test]
fn a_posts_files_stand_until_it_is_deleted() {
    let mut a = attaching();
    let (map, film) = (a.put(&[b"map"]), a.put(&[b"fil", b"m"]));
    a.post(&[&map, &film]).unwrap();
    a.custody_ends();
    assert!(a.stands(&map) && a.stands(&film));
    let said = mls_posts(&a.chat, ROOM, seq(&a.chat) - 1);
    assert_eq!(a.bo.hear(&said[0].message), Ok(Some(b"look".to_vec())));
    a.delete();
    assert!(!held(&a.chat, &BlobId::Sha256(map[0])));
    for chunk in film {
        assert!(!held(&a.chat, &BlobId::Sha256(chunk)));
    }
}

#[test]
fn a_file_kept_for_a_draft_stands_until_it_is_taken_off_or_the_message_is_deleted() {
    let mut a = attaching();
    let (map, film) = (a.put(&[b"map"]), a.put(&[b"film"]));
    a.keep("draft", &map).unwrap();
    a.keep("draft", &film).unwrap();
    a.custody_ends();
    assert!(a.stands(&map) && a.stands(&film));

    a.drop_as(BO, &film);
    assert!(a.stands(&film), "what ada kept is hers alone to let go of");
    a.drop_as(ADA, &film);
    assert!(a.stands(&map) && !a.stands(&film));

    a.post(&[&map]).unwrap();
    a.drop_as(ADA, &map);
    assert!(a.stands(&map), "the message has it now");
    a.delete();
    assert!(!a.stands(&map));
}

#[test]
fn a_post_takes_over_each_file_by_the_name_it_was_kept_under_and_no_other() {
    let mut a = attaching();
    let (map, film) = (a.put(&[b"map"]), a.put(&[b"film"]));
    a.keep("on the phone", &map).unwrap();
    a.keep("on the laptop", &film).unwrap();
    a.keep("another draft", &film).unwrap();
    a.custody_ends();
    (a.post_kept(&[("on the phone", &map), ("on the laptop", &film)])).unwrap();
    a.delete();
    assert!(!a.stands(&map), "no name still keeps what was deleted");
    assert!(a.stands(&film), "the other draft still has it");
}

#[test]
fn a_file_the_network_does_not_take_is_refused_as_it_is_attached_and_as_it_is_posted() {
    let mut a = attaching();
    let too_large = a.put(&[b"half ", b"a map"]);
    let of_another_kind = vec![a.put_as("file", b"map")];
    let nowhere = vec![[0; 32]];
    let refused = [
        (too_large, code::CAPACITY),
        (of_another_kind, code::INVALID_INPUT),
        (nowhere, code::NOT_FOUND),
    ];
    for (file, why) in refused {
        assert_eq!(refusal(a.keep("draft", &file)), why);
        assert_eq!(refusal(a.post(&[&file])), why);
    }
    assert!(mls_posts(&a.chat, ROOM, 0).is_empty());
    let as_large_as_may_be = a.put(&[b"half", b"-map"]);
    a.post(&[&as_large_as_may_be]).unwrap();
}
