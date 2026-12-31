//! What email's guide says of a mailbox's bytes is what this crate seals: its forms and sizes stand
//! there as they are, and its worked example comes out here.
use abi::{encode, hex};
use conversations_contract::group_id;
use email_contract::{
    Bound, ENVELOPE, FILLING, FIRST_WORDS, File, Filling, ID, Keyring, LETTER_FORM, PART, PROGRAM,
    Person, SCHEME, file_weighs, item, words_weigh,
};
use mail::sealing::{KEY, Kept, RANDOM, To, WRAP, public_of};
use sha2::{Digest as _, Sha256};

use super::*;

const ADDRESS: &str = "support@example.org";

const GUIDE: &str = include_str!("../../../../app/email/README.md");

fn says(what: &str) {
    let guide = GUIDE.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(guide.contains(what), "email's guide does not say {what}");
}

fn grouped(number: u64) -> String {
    match number {
        0..=999 => number.to_string(),
        _ => format!("{},{:03}", grouped(number / 1000), number % 1000),
    }
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

#[test]
fn the_guide_says_what_every_piece_is_and_how_large() {
    let pieces = [
        (
            What::ToMailbox { key: 7 },
            "ToMailbox { key }",
            ", `u32 key`",
        ),
        (What::ToCarrier, "ToCarrier", ""),
        (What::Envelope, "Envelope", ""),
        (What::Body { part: 7 }, "Body { part }", ", `u32 part`"),
        (
            What::Why { attempt: 7 },
            "Why { attempt }",
            ", `u32 attempt`",
        ),
        (What::Filling, "Filling", ""),
    ];
    for (what, name, counted) in pieces {
        let begins = format!("| `{name}`");
        let mut rows = GUIDE.lines().map(str::trim);
        let row = rows.find(|row| row.starts_with(&begins)).expect(name);
        let form = format!("| the byte {}{counted} |", encode(&what)[0]);
        assert!(row.ends_with(&form), "{row} is not {form}");
    }
    says(&format!(
        "`text \"{SCHEME}\", bytes net, text \"{PROGRAM}\", text address, 32 bytes id`"
    ));
    says(&format!(
        "at most {} bytes: `person from`",
        grouped(ENVELOPE as u64)
    ));
    says(&format!(
        "Sealed it is at most {} bytes",
        grouped(FILLING as u64)
    ));
    says(&format!("`Sealing.form` names `{LETTER_FORM}`"));
    says(&format!("at most {FIRST_WORDS} characters"));
    says(&format!("cut in parts of {} bytes", grouped(PART as u64)));
    says(&format!("at most {} bytes", grouped(LARGEST)));

    let nothing = file_weighs(0);
    says(&format!(
        "{} for each of `text` and its files",
        grouped(nothing)
    ));
    let [file, words] = [file_weighs(1), words_weigh(1)].map(|weighs| weighs - nothing);
    assert_eq!(
        [file_weighs(57), words_weigh(25)],
        [nothing + file, nothing + words]
    );
    says(&format!("{file} for every 57 bytes of a file"));
    says(&format!("{words} for every 25 bytes of `text`"));
}

#[test]
fn the_guides_example_comes_out_here() {
    let place = crate::place(1);
    says(&format!("`{place}`"));
    says(&format!("posted in: `{}`", hex(&group_id(b"pond", &place))));
    let secret = [2; KEY];
    let ring = Keyring {
        mailbox: 1,
        secrets: [(1, secret)].into(),
    };
    assert_eq!(Keyring::of_blocks(&ring.blocks()), Some(ring.clone()));
    says(&format!("carries the key: `{}`", hex(&encode(&ring))));
    let public = public_of(secret);
    says(&format!("public half: `{}`", sha256(&public)));
    says(&format!(
        "brought by: `{}`",
        crate::keys::earlier_key(1, secret)
    ));

    let mina = Person {
        name: "Mina Park".into(),
        address: "mina@example.com".into(),
    };
    let ours = Person {
        name: String::new(),
        address: ADDRESS.into(),
    };
    let letter = Letter {
        from: ours,
        to: vec![mina],
        cc: Vec::new(),
        subject: "Re: Invoice".into(),
        text: "It is in your account.".into(),
        answers: Some("a1@example.com".into()),
        refers: vec!["a1@example.com".into()],
        files: Vec::new(),
    };
    let id = [1; ID];
    says(&format!("its name in the mailbox: `{}`", item(&id)));
    let to_mailbox = What::ToMailbox { key: 1 };
    let bound = Bound::of(b"pond", PROGRAM, ADDRESS, id, to_mailbox).bytes();
    says(&format!("wrapped to key 1: `{}`", hex(&bound)));
    let kept = Kept {
        network: b"pond",
        program: PROGRAM,
        address: ADDRESS,
        mail: id,
    };
    let to = To::Mailbox {
        key: 1,
        public: &public,
    };
    let mut random = [3; RANDOM];
    random[KEY..].copy_from_slice(&[4; WRAP]);
    let made = kept.mail(to, &written_here(&letter), encode(&letter), &random);
    let made = made.unwrap();
    says(&format!("draws: `{}`", sha256(&made.sealed.content)));
    let sealed = hex(&made.sealed.envelope);
    says(&format!("`sealed.envelope`: `{sealed}`"));
    let parts: Vec<String> = made.parts.iter().map(|part| hex(part)).collect();
    says(&format!("part of its body: `{}`", parts.join("` `")));

    let value = |blank: &str, value: &str| (blank.to_owned(), value.to_owned());
    let filling = Filling {
        app: "example/bookings".into(),
        words: "Table booked".into(),
        to: "mina@example.com".into(),
        blanks: vec![
            value("guest", "Mina Park"),
            value("day", "Saturday 9 January"),
            value("time", "7 pm"),
        ],
    };
    let filling = encode(&filling);
    says(&format!("Its `Filling`: `{}`", hex(&filling)));
    let sealed = kept.seal(&[3; KEY], What::Filling, &filling).unwrap();
    says(&format!("`filling`, that sealed: `{}`", hex(&sealed)));

    let page = "<p>It is in your <b>account</b>.</p>";
    says(&format!("Laid out as the page `{page}`"));
    let files = encode(&vec![File::page(page.into())]);
    says(&format!("where it had an empty one: `{}`", hex(&files)));
}
