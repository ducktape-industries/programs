//! What stands in memory at once while the largest mail is sealed and the largest letter is opened. A
//! Worker has 128 MB for it, for the files of a letter beside it and for what Cloudflare copies.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use email_cloudflare::{Answer, answer};
use email_contract::{
    Envelope, File, Handed, LARGEST, Letter, Person, Sealing, Sender, Under, What, framed,
};
use mail::sealing::{KEY, Kept, RANDOM, To, WRAP, public_of};
use serde_json::{Value, json};

struct Counting;
thread_local! {
    static STANDS: Cell<usize> = const { Cell::new(0) };
    static MOST: Cell<usize> = const { Cell::new(0) };
}

fn comes(bytes: usize) {
    let _ = STANDS.try_with(|stands| {
        stands.set(stands.get() + bytes);
        let _ = MOST.try_with(|most| most.set(most.get().max(stands.get())));
    });
}

fn goes(bytes: usize) {
    let _ = STANDS.try_with(|stands| stands.set(stands.get().saturating_sub(bytes)));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        comes(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        goes(layout.size());
        unsafe { System.dealloc(ptr, layout) }
    }
    /// What grows may stand twice while it is moved; what shrinks stays where it is.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        match size > layout.size() {
            true => {
                comes(size);
                goes(layout.size());
            }
            false => goes(layout.size() - size),
        }
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

const NETWORK: &str = "pond";
const PROGRAM: &str = "ducktape-industries/email";
const ADDRESS: &str = "support@example.org";
const SECRET: [u8; KEY] = [3; KEY];
const HEAD: &str =
    "From: Dana <dana@example.com>\r\nTo: support@example.org\r\nSubject: The build\r\n";
const FILE: &str = "MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"cut\"\r\n\r\n\
    --cut\r\nContent-Type: text/plain\r\n\r\nHere it is.\r\n\
    --cut\r\nContent-Type: application/zip\r\nContent-Transfer-Encoding: base64\r\n\
    Content-Disposition: attachment; filename=\"build.zip\"\r\n\r\n";

fn asks(words: Value, bytes: Vec<u8>) -> Answer {
    let mut asked = json!({ "seed": "ab".repeat(32), "network": NETWORK, "program": PROGRAM });
    let asked_words = asked.as_object_mut().unwrap();
    asked_words.extend(words.as_object().unwrap().clone());
    answer(asked.to_string().as_bytes(), bytes)
}

/// The answer, and the most that stood at once for it in MiB, what was asked about among it.
fn most_for(words: Value, bytes: Vec<u8>) -> (Answer, usize) {
    let before = STANDS.get() - bytes.capacity();
    MOST.set(STANDS.get());
    let answer = asks(words, bytes);
    (answer, (MOST.get() - before) >> 20)
}

fn person(name: &str, address: &str) -> Person {
    Person {
        name: name.into(),
        address: address.into(),
    }
}

fn largest(head: &str, line: &str, end: &str) -> String {
    let room = LARGEST as usize - head.len() - end.len();
    [head, &line.repeat(room / line.len()), end].concat()
}

#[test]
fn the_largest_mail_stands_twice_as_it_came_and_as_it_goes() {
    let key = thing_keys::ThingKey::new(SECRET);
    let open = abi::encode(&Some(Sealing {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        mailbox: 4,
        to: email_contract::To::Under(Under {
            bound_to: PROGRAM.into(),
            version: 2,
            scheme: thing_keys::SCHEME.into(),
            public: key.public(),
        }),
    }));
    let words = format!("{HEAD}Content-Type: text/plain; charset=utf-8\r\n\r\n");
    let page = format!("{HEAD}Content-Type: text/html; charset=utf-8\r\n\r\n");
    let line = "<p>a line <img src=\"https://example.com/a.png\"></p>\r\n";
    let file = format!("{HEAD}{FILE}");
    let base64 = format!("{}\r\n", "QUJD".repeat(19));
    for mail in [
        largest(&words, "a line of a long mail\r\n", ""),
        largest(&page, line, ""),
        largest(&file, &base64, "\r\n--cut--\r\n"),
    ] {
        let asked = json!({ "does": "came", "address": ADDRESS, "open": open.len() });
        let bytes = [&[7; RANDOM][..], &open, mail.as_bytes()].concat();
        let (answer, most) = most_for(asked, bytes);
        assert_eq!(answer.words, json!({}));
        assert!(answer.bytes.len() > mail.len());
        assert!(most < 55, "{most} MiB");
    }
}

#[test]
fn the_largest_letter_stands_twice_and_once_more_while_it_is_read() {
    let letter = Letter {
        from: person("", ADDRESS),
        to: vec![person("Dana", "dana@example.com")],
        cc: Vec::new(),
        subject: "The build".into(),
        text: "Here it is.".into(),
        answers: None,
        refers: Vec::new(),
        files: vec![File {
            name: "build.zip".into(),
            content_type: "application/zip".into(),
            bytes: vec![5; LARGEST as usize - 1024],
        }],
    };
    let envelope = Envelope {
        from: letter.from.clone(),
        sender: Sender::Us,
        to: letter.to.clone(),
        subject: letter.subject.clone(),
        first_words: letter.text.clone(),
        files: 1,
    };
    let kept = Kept {
        network: NETWORK.as_bytes(),
        program: PROGRAM,
        address: ADDRESS,
        mail: [5; 32],
    };
    let public = public_of(SECRET);
    let to = To::Mailbox {
        key: 2,
        public: &public,
    };
    let body = abi::encode(&letter);
    let made = kept.mail(to, &envelope, body, &[9; RANDOM]).unwrap();
    let keys = asks(json!({ "does": "keys" }), Vec::new()).words;
    let opens = abi::unhex(keys["opens"].as_str().unwrap()).unwrap();
    let to_carrier = kept.wrap(&opens, What::ToCarrier, &made.content, [8; WRAP]);
    let handed = Handed {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        address: ADDRESS.into(),
        thread: 7,
        sealed: made.sealed,
        to_carrier: to_carrier.unwrap(),
    };
    let parts: Vec<_> = made.parts.iter().map(Vec::as_slice).collect();
    let (answer, most) = most_for(json!({ "does": "letter" }), framed(&handed, &parts));
    assert_eq!(answer.bytes, letter.files[0].bytes);
    assert!(most < 80, "{most} MiB");
}
