//! What one person and one agent say to each other, encrypted: who says what there and under which key,
//! what stands of it for whom, and what the agent still says in the clear.
use std::cell::Cell;
use std::rc::Rc;

use ::program::live::{Grant, key as grant_key};
use ::program::{BlobId, Error, HashKind, Sibling};
use conversations_contract::PostedFile;
use encryption_role::{KEY_BEHIND, Key, NO_KEY, Noted, Sealed};
use messaging_trait::Messaging;
use sealed_posts_trait::{AgentWords, EncryptedWord, Kept, SealedPosts};
use sealed_words::{Holds, Part as Piece, Text};

use super::attachments::held;
use super::*;
use crate::{Block, Conversations};

const TALK: &str = "dm-1-10";
const ANSWERER: Principal = Principal::Account(AGENT);

/// A direct conversation of Ada and the agent, whose key is at the version that stands beside it.
fn talk() -> (Talk, Rc<Cell<u32>>) {
    let mut chat = Talk::default();
    assert_eq!(chat.open_dm(1, AGENT), TALK);
    let newest = Rc::new(Cell::new(1));
    let version = newest.clone();
    let answer: Sibling = Box::new(move |_, asked| {
        let encryption_role::Query::Key { thing } = abi::decode(asked).unwrap() else {
            panic!("only a key is asked about");
        };
        assert_eq!(thing, room(TALK));
        Ok(abi::encode(&encryption_role::Reply::Key(Some(Key {
            version: version.get(),
            is_current: true,
            bound_to: ROOMS.into(),
            public: None,
        }))))
    });
    let mut store = chat.store.borrow_mut();
    (store.siblings).insert(KEEPS_KEYS.into(), answer);
    drop(store);
    (chat, newest)
}

fn sealed(said: &str, version: u32) -> Sealed {
    Sealed {
        version,
        bytes: said.as_bytes().to_vec(),
    }
}

fn part(item: &str, said: &str, version: u32) -> String {
    let text = Text::new(item, [7; 32], said.as_bytes());
    let blank = Piece::blank(Holds::Words, &text, false).unwrap();
    let part = Piece {
        sealed: Some(sealed(said, version)),
        ..blank
    };
    part.token()
}

fn noticed(item: &str, said: &str) -> String {
    let text = Text::new(item, [7; 32], said.as_bytes());
    let blank = Piece::blank(Holds::Words, &text, true).unwrap();
    let part = Piece {
        sealed: Some(sealed(said, 1)),
        notice: Some(Some(sealed("in short", 1))),
        ..blank
    };
    part.token()
}

fn asked(message_id: &str) -> String {
    part(&format!("1/{message_id}"), "the hospital is at 3", 1)
}

fn post_with(message_id: &str, words: String, files: Vec<PostedFile>) -> Op {
    Op::PostSealed {
        at: at(TALK, None),
        message_id: message_id.into(),
        words,
        files,
        in_timeline: false,
    }
}

fn says(message_id: &str) -> Op {
    post_with(message_id, asked(message_id), Vec::new())
}

fn answers(chat: &mut Talk, who: &Principal, message_id: &str, words: String) -> Result<(), Error> {
    let ctx = chat.next(who);
    let post = || {
        let (at, files) = (room(TALK), Vec::new());
        <Conversations as SealedPosts>::post(&ctx, at, message_id.into(), words, files)
    };
    (chat.store).attempt(post)
}

fn page(chat: &Talk, after: u64, limit: u32) -> Option<AgentWords> {
    let reads = chat.reads();
    <Conversations as SealedPosts>::agent_words(&reads, room(TALK), (after, limit), None).unwrap()
}

fn said(chat: &Talk) -> Vec<EncryptedWord> {
    page(chat, 0, 20).unwrap().said
}

fn words(chat: &Talk) -> Vec<Kept> {
    said(chat).into_iter().map(|word| word.words).collect()
}

fn clear(text: &str) -> Kept {
    Kept::Clear(text.into())
}

#[test]
fn asking_by_the_trait_is_the_same_post_with_the_same_requirements_on_who_sends_it() {
    use ::program::within::Sealed as By;
    use deeds_trait::Deeds;
    use sealed_posts_trait::Op as Ask;

    let (mut chat, _) = talk();
    let op = Ask::Post {
        at: room(TALK),
        message_id: "m-1".into(),
        words: asked("m-1"),
        files: Vec::new(),
    };
    let call = By::of::<Ask>(&op).bytes();
    let own = abi::encode(&says("m-1"));
    let reads = chat.reads();
    assert_eq!(
        Conversations::in_its_own(&reads, call.clone()).unwrap(),
        Some(own.clone())
    );
    let back = |op| Conversations::by_trait(&reads, sealed_posts_trait::NAME, op).unwrap();
    assert_eq!(
        Conversations::deeds(&reads, own.clone()).unwrap(),
        [deeds_trait::Deed::Says {
            at: at(TALK, None),
            message_id: "m-1".into(),
            links: Vec::new(),
        }]
    );
    assert_eq!(back(own), Some(call.clone()));
    let mut nested = says("m-1");
    if let Op::PostSealed { at, .. } = &mut nested {
        *at = super::at(TALK, Some(1));
    }
    assert_eq!(back(abi::encode(&nested)), None);
    assert_eq!(back(abi::encode(&post(TALK, "m-1", "hello", None))), None);
    assert!(crate::describe_by_trait(&call).is_some());

    let send =
        |ctx: &::program::ExecCtx| sealed_posts_trait::take::<Conversations>(ctx, op.clone());
    let env = Env {
        time: 1000,
        ..chat.env(Origin::Root, None)
    };
    let on_behalf = chat.store.sent_for(1, 5, env);
    let ctx = chat.store.exec(on_behalf);
    assert_eq!(chat.store.refused(|| send(&ctx)).code, code::UNAUTHORIZED);
    let ctx = chat.next(&BO);
    assert_eq!(chat.store.refused(|| send(&ctx)).code, code::UNAUTHORIZED);
    let ctx = chat.next(&ADA);
    chat.store.attempt(|| send(&ctx)).unwrap();
    assert_eq!(words(&chat), [Kept::Sealed(asked("m-1"))]);
}

#[test]
fn what_both_say_stands_encrypted_and_shows_nobody_a_word() {
    let (mut chat, _) = talk();
    assert_eq!(page(&chat, 0, 20), None, "nothing encrypted was said yet");
    chat.ok(&ADA, says("m-1"));
    let noted = noticed("10/7/0", "noted");
    answers(&mut chat, &ANSWERER, "a-1", noted.clone()).unwrap();

    let all = page(&chat, 0, 20).unwrap();
    assert_eq!((all.person, all.agent, all.since), (1, AGENT, 0));
    let told: Vec<_> = (all.said.iter())
        .map(|word| (word.message_id.as_str(), &word.author, &word.words))
        .collect();
    let (hers, its) = (Kept::Sealed(asked("m-1")), Kept::Sealed(noted));
    assert_eq!(told, [("m-1", &ADA, &hers), ("a-1", &ANSWERER, &its)]);
    let later = page(&chat, all.said[0].seq, 20).unwrap().said;
    assert_eq!(later, all.said[1..]);

    for word in &all.said {
        let row = crate::state::message(&chat.reads(), &key(TALK), word.seq).unwrap();
        assert_eq!(row.blocks, [Block::paragraph(crate::SEALED)]);
        assert_eq!(crate::worded::text(&chat.reads(), &row).unwrap(), "");
    }
}

#[test]
fn the_notice_of_an_answer_carries_the_words_made_for_it() {
    let (mut chat, _) = talk();
    chat.ok(&ADA, says("m-1"));
    let two = [part("10/7/0", "a table", 1), noticed("10/7/1", "noted")].concat();
    answers(&mut chat, &ANSWERER, "a-1", two).unwrap();
    let [asked, answered] = said(&chat).try_into().unwrap();
    let carried = |word: &EncryptedWord| {
        let row = crate::state::message(&chat.reads(), &key(TALK), word.seq).unwrap();
        crate::worded::sealed(&chat.reads(), &row).unwrap()
    };
    assert_eq!(carried(&asked), None, "nobody is told in words of a post");
    let carried = carried(&answered).unwrap();
    assert_eq!(carried.form, Noted::FORM);
    let noted: Noted = abi::decode(&carried.message).unwrap();
    let of = (noted.kind.as_str(), noted.id.as_str(), noted.item.as_str());
    assert_eq!(of, (KIND, TALK, "10/7/1"));
    assert_eq!(noted.sealed, sealed("in short", 1));
}

#[test]
fn the_first_encrypted_post_ends_what_the_person_says_there_in_the_clear() {
    let (mut chat, _) = talk();
    chat.ok(
        &ADA,
        Op::PrepareLive {
            resource: room(TALK),
        },
    );
    let types = |chat: &Talk| {
        let grant = grant_key(&crate::typing_room(&room(TALK)), Some(1));
        let grant: Option<Grant> = chat.reads().record(grant).unwrap();
        !grant.unwrap_or_default().publish.is_empty()
    };
    let is_sealed = |chat: &Talk, message_id: &str| {
        let read = <Conversations as Messaging>::message(&chat.reads(), message_id.into(), None);
        read.unwrap().unwrap().place.unwrap().sealed
    };
    chat.ok(&ADA, post(TALK, "o-1", "before", None));
    let sealed_only = |chat: &Talk| {
        let resource = room(TALK);
        chat.ask(Query::SealedOnly { resource }) == Reply::SealedOnly(true)
    };
    assert!(types(&chat) && !is_sealed(&chat, "o-1") && !sealed_only(&chat));

    chat.ok(&ADA, says("m-1"));
    assert!(!types(&chat) && is_sealed(&chat, "o-1") && sealed_only(&chat));
    let before = said(&chat)[0].seq;
    let rewrites = Op::Edit {
        resource: room(TALK),
        seq: before,
        blocks: parse_message("the hospital is at 3"),
        base_rev: None,
    };
    let in_the_clear = [
        post(TALK, "o-2", "the hospital is at 3", None),
        post(TALK, "o-3", "the hospital is at 3", Some(before)),
        rewrites,
    ];
    for op in in_the_clear {
        assert_eq!(chat.refused(&ADA, op), code::WRONG_STATE);
    }
    assert_eq!(words(&chat), [clear("before"), Kept::Sealed(asked("m-1"))]);
    chat.ok(&ADA, says("m-2"));
    let since = page(&chat, 0, 20).unwrap().since;
    assert_eq!(
        since, before,
        "the newest from before, whatever is said since"
    );
}

#[test]
fn the_agent_posts_in_the_clear_there_at_the_top_level_and_over_nothing_encrypted() {
    let (mut chat, _) = talk();
    chat.ok(&ADA, says("m-1"));
    answers(&mut chat, &ANSWERER, "a-1", part("10/7/0", "noted", 1)).unwrap();
    chat.ok(&ANSWERER, post(TALK, "o-1", "the build is red", None));
    let [_, encrypted, open] = said(&chat).try_into().unwrap();
    assert_eq!(open.words, clear("the build is red"));
    let row = crate::state::message(&chat.reads(), &key(TALK), open.seq).unwrap();
    let shown = crate::worded::text(&chat.reads(), &row).unwrap();
    assert_eq!(shown, "the build is red");

    let rewrites = |seq| Op::Edit {
        resource: room(TALK),
        seq,
        blocks: parse_message("the build is green"),
        base_rev: None,
    };
    chat.ok(&ANSWERER, rewrites(open.seq));
    assert_eq!(said(&chat)[2].words, clear("the build is green"));
    let in_a_thread = post(TALK, "o-2", "in a thread", Some(open.seq));
    for op in [rewrites(encrypted.seq), in_a_thread] {
        assert_eq!(chat.refused(&ANSWERER, op), code::WRONG_STATE);
    }
    for seq in [encrypted.seq, open.seq] {
        let resource = room(TALK);
        chat.ok(&ANSWERER, Op::Delete { resource, seq });
    }
    assert_eq!(words(&chat)[1..], [Kept::Deleted, Kept::Deleted]);
    let at = (key(TALK), encrypted.seq);
    assert!(!crate::agent_words::AGENT_WORDS.has(&chat.reads(), &at));
}

#[test]
fn words_in_the_clear_or_by_another_name_or_under_an_earlier_key_are_refused() {
    let (mut chat, newest) = talk();
    let early = answers(&mut chat, &ANSWERER, "a-0", part("10/7/0", "first", 1));
    assert_eq!(early.unwrap_err().code, code::WRONG_STATE);
    chat.ok(&ADA, says("m-1"));

    let half = format!("noted {}", part("1/m-2", "the rest", 1));
    let not_so = [
        "the hospital is at 3".into(),
        half,
        asked("m-1"),
        part("11/m-2", "a", 1),
    ];
    for words in not_so {
        let refused = chat.refused(&ADA, post_with("m-2", words, Vec::new()));
        assert_eq!(refused, code::INVALID_INPUT);
    }
    let of_another = answers(&mut chat, &ANSWERER, "a-1", part("11/7/0", "noted", 1));
    assert_eq!(of_another.unwrap_err().code, code::INVALID_INPUT);

    newest.set(2);
    assert_eq!(chat.refused(&ADA, says("m-2")), KEY_BEHIND);
    let behind = answers(&mut chat, &ANSWERER, "a-1", part("10/7/0", "noted", 1));
    assert_eq!(behind.unwrap_err().code, KEY_BEHIND);
    let anew = part("1/m-2", "make it 4", 2);
    chat.ok(&ADA, post_with("m-2", anew, Vec::new()));
}

#[test]
fn nothing_is_said_there_before_a_device_made_the_key() {
    let (mut chat, newest) = talk();
    newest.set(0);
    assert_eq!(chat.refused(&ADA, says("m-1")), NO_KEY);
    chat.ok(&ADA, post(TALK, "o-1", "still open", None));
}

#[test]
fn each_of_the_two_says_what_is_theirs_and_nobody_else_says_it_as_the_person() {
    let (mut chat, _) = talk();
    assert_eq!(chat.refused(&ANSWERER, says("m-1")), code::WRONG_STATE);
    const HELPER: u64 = 5;
    let env = Env {
        time: 1000,
        ..chat.env(Origin::Root, None)
    };
    let had_sent = chat.store.sent_for(1, HELPER, env);
    let ctx = chat.store.exec(had_sent);
    let refused = (chat.store).refused(|| Conversations::execute(&ctx, says("m-1")));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    chat.ok(&ADA, says("m-1"));
    let as_the_agent = answers(&mut chat, &ADA, "a-1", part("10/7/0", "noted", 1));
    assert_eq!(as_the_agent.unwrap_err().code, code::INVALID_INPUT);
    assert_eq!(chat.refused(&ANSWERER, says("m-2")), code::INVALID_INPUT);
    assert_eq!(chat.refused(&BO, says("m-2")), code::UNAUTHORIZED);
}

#[test]
fn a_file_there_comes_from_the_person_alone() {
    let (mut chat, _) = talk();
    chat.ok(&ADA, says("m-1"));
    let shown = PostedFile {
        chunks: vec![[3; 32]],
        kept_as: None,
    };
    let answer = post_with("a-1", part("10/7/0", "noted", 1), vec![shown]);
    assert_eq!(chat.refused(&ANSWERER, answer), code::INVALID_INPUT);
    assert_eq!(said(&chat).len(), 1);
}

#[test]
fn nothing_encrypted_is_said_there_in_a_thread_or_by_anothers_name() {
    let (mut chat, _) = talk();
    chat.ok(&ADA, says("m-1"));
    let first = said(&chat)[0].seq;
    let post = |at: Address, in_timeline: bool, by: u64| Op::PostSealed {
        at,
        message_id: "m-2".into(),
        words: part(&format!("{by}/m-2"), "and on Friday", 1),
        files: Vec::new(),
        in_timeline,
    };
    let refused = [
        post(at(TALK, Some(first)), false, 1),
        post(at(TALK, None), true, 1),
        post(at(TALK, None), false, AGENT),
    ];
    for op in refused {
        assert_eq!(chat.refused(&ADA, op), code::INVALID_INPUT);
    }
    chat.ok(&ADA, post(at(TALK, None), false, 1));
    assert_eq!(said(&chat).len(), 2);
}

#[test]
fn two_people_say_nothing_to_an_agent_there() {
    let (mut chat, _) = talk();
    let dm = chat.open_dm(1, 2);
    let to_bo = Op::PostSealed {
        at: at(&dm, None),
        message_id: "m-1".into(),
        words: part("1/m-1", "hello", 1),
        files: Vec::new(),
        in_timeline: false,
    };
    assert_eq!(chat.refused(&ADA, to_bo), code::INVALID_INPUT);
    let asked = Query::EncryptedWords {
        resource: room(&dm),
        after: 0,
        limit: 20,
    };
    assert_eq!(chat.ask(asked), Reply::EncryptedWords(None));
}

#[test]
fn a_line_of_status_is_nobodys_words_and_ends_no_page() {
    let (mut chat, _) = talk();
    let told = Op::Notify {
        at: at(TALK, None),
        message_id: "n-1".into(),
        notice: crate::Notice {
            kind: "change".into(),
            group: "g".into(),
            subject: "s".into(),
            link: None,
            status: crate::message::Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        },
        by: None,
        text: None,
    };
    chat.ok(&ANSWERER, told);
    chat.ok(&ADA, says("m-1"));
    let page = page(&chat, 0, 1).unwrap().said;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].message_id, "m-1");
}

#[test]
fn what_a_post_to_an_agent_attaches_stands_until_it_is_deleted() {
    for by_trait in [false, true] {
        attachment_is_kept_until_deletion(by_trait);
    }
}

fn attachment_is_kept_until_deletion(by_trait: bool) {
    let (mut chat, _) = talk();
    let limit = files_trait::Reply::Limit(None);
    let answer: Sibling = Box::new(move |_, _| Ok(abi::encode(&limit)));
    let files = MockHost::role(files_trait::NAME);
    chat.store.borrow_mut().siblings.insert(files, answer);
    let uploads = chat.store.exec(MockHost::env("uploads"));
    let put = uploads.blob_put_on(HashKind::Sha256, "chunk", b"shot".to_vec(), b"up".to_vec());
    let shot = put.unwrap();
    let BlobId::Sha256(chunk) = shot else {
        panic!("a chunk is named by sha256")
    };
    let (kept_as, chunks) = ("another-draft".to_owned(), vec![chunk]);
    let keep = Op::KeepFile {
        kept_as: kept_as.clone(),
        chunks: chunks.clone(),
    };
    chat.ok(&ADA, keep);
    uploads.blob_release_lines(Vec::new());
    let shown = PostedFile {
        chunks,
        kept_as: Some(kept_as),
    };
    let words = [asked("m-1"), part("1/m-1/files", "what opens it", 1)].concat();
    if by_trait {
        let call = sealed_posts_trait::Op::Post {
            at: room(TALK),
            message_id: "m-1".into(),
            words,
            files: vec![shown],
        };
        let ctx = chat.next(&ADA);
        chat.store
            .attempt(|| sealed_posts_trait::take::<Conversations>(&ctx, call))
            .unwrap();
    } else {
        chat.ok(&ADA, post_with("m-1", words, vec![shown]));
    }
    assert!(held(&chat, &shot));
    let seq = said(&chat)[0].seq;
    let resource = room(TALK);
    chat.ok(&ADA, Op::Delete { resource, seq });
    assert!(!held(&chat, &shot));
}
