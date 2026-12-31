//! A mail that comes and a letter that goes, asked the way `worker.js` asks: what the door is told
//! opens to the mailbox alone, and what Cloudflare is given is what was written.
use email_contract::{
    Carrier as Connected, Envelope, File, Filling, Letter as Written, NotWritten, OpenMailbox,
    PART, Person, Place, Sealed, SealedWith, Sealing, Sender, Signed, Slip, Statement, Under, What,
    Writing, asked_path, examples,
};
use mail::sealing::{KEY, Kept, SLIP_RANDOM, To, WRAP, public_of, slip};

use super::*;

const SECRET: [u8; KEY] = [3; KEY];
const ADDRESS: &str = "support@example.org";
const NETWORK: &str = "pond";
const PROGRAM: &str = "ducktape-industries/email";
const MAIL: &str = "Authentication-Results: mx.cloudflare.net; dkim=pass header.d=example.com;\r\n \
    dmarc=pass header.from=example.com policy.dmarc=reject; spf=pass\r\n\
    From: Dana <dana@example.com>\r\nTo: support@example.org\r\nSubject: The build\r\n\
    Message-ID: <first@example.com>\r\nDate: Sun, 27 Dec 2026 10:00:00 +0000\r\n\r\n\
    We need a demo account.\r\n";

fn asks(words: Value, bytes: Vec<u8>) -> Answer {
    let mut asked = json!({ "seed": "ab".repeat(32), "network": NETWORK, "program": PROGRAM });
    let asked_words = asked.as_object_mut().unwrap();
    asked_words.extend(words.as_object().unwrap().clone());
    answer(asked.to_string().as_bytes(), bytes)
}

fn connected() -> Connected {
    let keys = asks(json!({ "does": "keys" }), Vec::new()).words;
    let key = |name: &str| abi::unhex(keys[name].as_str().unwrap()).unwrap();
    Connected {
        domain: "example.org".into(),
        service: "example-mail".into(),
        signs: key("signs").try_into().unwrap(),
        opens: key("opens"),
    }
}

fn open() -> Sealing {
    Sealing {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        mailbox: 4,
        to: email_contract::To::Key {
            key: 2,
            public: public_of(SECRET),
        },
    }
}

fn comes(open: Option<Sealing>, mail: &str) -> Answer {
    let open = abi::encode(&open);
    let asked = json!({ "does": "came", "address": "Support@Example.org", "open": open.len() });
    let random: Vec<u8> = (0..RANDOM).map(|at| at as u8).collect();
    asks(asked, [&random[..], &open[..], mail.as_bytes()].concat())
}

fn statement(answer: &Answer) -> (Said, Vec<u8>) {
    let (signed, rest) = unframed::<Signed>(&answer.bytes).unwrap();
    let key = ed25519_dalek::VerifyingKey::from_bytes(&connected().signs).unwrap();
    let signature = ed25519_dalek::Signature::from_slice(&signed.signature).unwrap();
    let under = [b"\x15ducktape-email/said/1".as_slice(), &signed.statement].concat();
    key.verify_strict(&under, &signature).unwrap();
    let statement: Statement = abi::decode(&signed.statement).unwrap();
    assert_eq!(statement.network, NETWORK.as_bytes());
    assert_eq!(statement.program, PROGRAM);
    (statement.said, rest.to_vec())
}

fn came(mail: &str) -> (Sealed, Place, Envelope, Vec<u8>) {
    let (address, sealed, place, parts) = said_of(comes(Some(open()), mail));
    assert_eq!(address, ADDRESS);
    let kept = here(sealed.id);
    let content = kept.content(SECRET, &sealed).unwrap();
    let envelope = kept.envelope(&content, &sealed).unwrap();
    let parts: Vec<_> = parts.chunks(PART + 16).collect();
    let body = kept.body(&content, &parts).unwrap();
    (sealed, place, envelope, body)
}

fn said_of(answer: Answer) -> (String, Sealed, Place, Vec<u8>) {
    assert_eq!(answer.words, json!({}));
    let (said, parts) = statement(&answer);
    let Said::CameTo {
        address,
        sealed,
        place,
    } = said
    else {
        panic!("{said:?}");
    };
    (address, sealed, place, parts)
}

fn here<'a>(mail: [u8; 32]) -> Kept<'a> {
    Kept {
        network: NETWORK.as_bytes(),
        program: PROGRAM,
        address: ADDRESS,
        mail,
    }
}

fn person(name: &str, address: &str) -> Person {
    Person {
        name: name.into(),
        address: address.into(),
    }
}

fn written() -> Written {
    Written {
        from: person("", ADDRESS),
        to: vec![person("Dana", "dana@example.com")],
        cc: vec![person("", "lee@example.com")],
        subject: "Re: The build".into(),
        text: "Here it is.".into(),
        answers: Some("first@example.com".into()),
        refers: vec!["first@example.com".into()],
        files: vec![File {
            name: "account.txt".into(),
            content_type: "text/plain".into(),
            bytes: b"demo".to_vec(),
        }],
    }
}

fn handed(letter: &Written, carrier: &[u8]) -> Vec<u8> {
    let kept = here([5; 32]);
    let public = public_of(SECRET);
    let to = To::Mailbox {
        key: 2,
        public: &public,
    };
    let envelope = Envelope {
        from: letter.from.clone(),
        sender: Sender::Us,
        to: letter.to.clone(),
        subject: letter.subject.clone(),
        first_words: letter.text.clone(),
        files: 1,
    };
    let body = abi::encode(letter);
    let made = kept.mail(to, &envelope, body, &[9; RANDOM]).unwrap();
    let to_carrier = kept.wrap(carrier, What::ToCarrier, &made.content, [8; WRAP]);
    let handed = Handed {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        address: ADDRESS.into(),
        thread: 7,
        sealed: made.sealed,
        to_carrier: to_carrier.unwrap(),
    };
    let parts: Vec<_> = made.parts.iter().map(Vec::as_slice).collect();
    framed(&handed, &parts)
}

#[test]
fn a_mail_is_sealed_to_its_mailbox_as_it_came_and_signed_for() {
    let (sealed, place, envelope, body) = came(MAIL);
    assert_eq!(sealed.key, 2);
    assert_eq!(body, MAIL.as_bytes());
    assert_eq!(envelope.from, person("Dana", "dana@example.com"));
    assert_eq!(envelope.sender, Sender::Confirmed);
    assert_eq!(envelope.subject, "The build");
    assert_eq!(envelope.first_words, "We need a demo account.");
    assert_eq!(place.thread, None);
    assert!(place.own.is_some());
}

#[test]
fn a_mail_sent_again_is_the_same_one_and_another_of_its_message_id_is_not() {
    let (first, ..) = came(MAIL);
    let again = format!("Received: from relay.example.com; a minute later\r\n{MAIL}");
    assert_eq!(came(&again).0.id, first.id);
    let forged = MAIL.replace("a demo account", "your password");
    assert_ne!(came(&forged).0.id, first.id);
}

#[test]
fn a_sender_is_confirmed_by_the_topmost_result_alone() {
    let below = MAIL.replace("dmarc=pass", "dmarc=fail");
    let forged = format!(
        "{}Authentication-Results: mx.cloudflare.net; dmarc=pass\r\n\r\nhello",
        below.split("From:").next().unwrap()
    );
    let quoted = MAIL.replace(
        "spf=pass",
        "spf=pass smtp.mailfrom=\"a; dmarc=pass\"@b.example",
    );
    let another = MAIL.replace("mx.cloudflare.net", "mx.example.com");
    let alone_in_quotes = MAIL
        .replace("dmarc=pass", "spf=pass smtp.mailfrom=\"a; dmarc=pass")
        .replace("policy.dmarc=reject", "\"@b.example");
    for mail in [&below, &forged, &quoted, &alone_in_quotes, &another] {
        assert_eq!(came(mail).2.sender, Sender::NotConfirmed, "{mail}");
    }
}

#[test]
fn a_sender_is_confirmed_only_by_the_domain_of_the_address_shown() {
    let writer = "From: Dana <dana@example.com>\r\n";
    let bank = "From: The Bank <help@bank.example>\r\n";
    let both = "From: Dana <dana@example.com>, The Bank <help@bank.example>\r\n";
    let written_so = |from: &str| came(&MAIL.replace(writer, from)).2;
    let of_two = [format!("{writer}{bank}"), format!("{bank}{writer}")];
    for from in of_two.iter().map(String::as_str).chain([both]) {
        let shown = written_so(from);
        let is_the_one_checked = shown.from.address == "dana@example.com";
        assert_eq!(
            shown.sender == Sender::Confirmed,
            is_the_one_checked,
            "{from}"
        );
    }
    assert_eq!(written_so(bank).sender, Sender::NotConfirmed);
    let capitals = written_so("From: Dana <dana@Example.COM>\r\n");
    assert_eq!(capitals.sender, Sender::Confirmed);
    assert_eq!(written_so("").sender, Sender::NotConfirmed);
}

#[test]
fn an_address_nobody_has_and_a_door_of_another_network_take_no_mail() {
    assert_eq!(comes(None, MAIL).words, json!({ "nobody": true }));
    let elsewhere = Sealing {
        network: b"other".to_vec(),
        ..open()
    };
    let why = "the door is ducktape-industries/email on other, \
        and this carrier is set up for ducktape-industries/email on pond";
    assert_eq!(comes(Some(elsewhere), MAIL).words, json!({ "error": why }));
}

#[test]
fn a_mail_goes_under_the_key_the_door_names_and_to_the_one_an_older_door_does() {
    let key = thing_keys::ThingKey::new(SECRET);
    let sealing = Sealing {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        mailbox: 4,
        to: email_contract::To::Under(Under {
            bound_to: "email".into(),
            version: 6,
            scheme: thing_keys::SCHEME.into(),
            public: key.public(),
        }),
    };
    let (_, sealed, _, _) = said_of(comes(Some(sealing), MAIL));
    let content_key = sealed.under_a_key().expect("it is under a key");
    let at = thing_keys::At {
        network: NETWORK.as_bytes(),
        bound_to: "email",
        kind: "mailbox",
        id: "4",
        version: content_key.version,
    };
    let content = key.decrypt(&at, &sealed.item(), &content_key.bytes);
    let content = content.unwrap().try_into().unwrap();
    let envelope = here(sealed.id).envelope(&content, &sealed).unwrap();
    assert_eq!(envelope.subject, "The build");

    let older = abi::encode(&Some(OpenMailbox {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        mailbox: 4,
        key: 2,
        public: public_of(SECRET),
    }));
    let asked = json!({
        "does": "came", "address": ADDRESS, "open": older.len(), "older": true,
    });
    let answer = asks(asked, [&[1; RANDOM][..], &older, MAIL.as_bytes()].concat());
    let (_, sealed, _, _) = said_of(answer);
    assert!(here(sealed.id).content(SECRET, &sealed).is_ok());
}

#[test]
fn a_letter_is_what_was_written_and_its_answer_names_its_thread() {
    let handed = handed(&written(), &connected().opens);
    let took = asks(
        json!({ "does": "took", "path": "/letter/41/2" }),
        Vec::new(),
    );
    assert_eq!(
        took.words,
        json!({ "letter": { "mail": 41, "attempt": 2 } })
    );
    let said = Said::Took {
        mail: 41,
        attempt: 2,
    };
    assert_eq!(statement(&took).0, said);

    let opened = asks(json!({ "does": "letter" }), handed.clone());
    let message = &opened.words["message"];
    let references = message["headers"]["References"].as_str().unwrap();
    let (ours, before) = references.split_once(' ').unwrap();
    assert_eq!(before, "<first@example.com>");
    assert_eq!(
        *message,
        json!({
            "from": ADDRESS,
            "to": [{ "email": "dana@example.com", "name": "Dana" }],
            "cc": ["lee@example.com"],
            "subject": "Re: The build",
            "text": "Here it is.",
            "headers": { "In-Reply-To": "<first@example.com>", "References": references },
            "attachments": [{
                "filename": "account.txt",
                "type": "text/plain",
                "disposition": "attachment",
                "size": 4,
            }],
        })
    );
    assert_eq!(opened.bytes, b"demo");

    let answer = MAIL.replace(
        "Date:",
        &format!("References: {ours} <second@x.example>\r\nDate:"),
    );
    let (_, place, ..) = came(&answer);
    assert_eq!((place.thread, place.refers.len()), (Some(7), 1));
    let guessed = answer.replace("<thread.7.", "<thread.8.");
    assert_eq!(came(&guessed).1.thread, None);

    let head = opened.words["handed"].as_u64().unwrap() as usize;
    let went = json!({
        "does": "went",
        "letter": { "mail": 41, "attempt": 2 },
        "how": { "sent": "<first@example.com>" },
    });
    let (said, _) = statement(&asks(went, handed[..head].to_vec()));
    let how = Outcome::Sent {
        own: came(MAIL).1.own,
    };
    let mail = 41;
    assert_eq!(
        said,
        Said::Went {
            mail,
            attempt: 2,
            how
        }
    );
}

#[test]
fn a_letter_with_a_page_goes_as_one_with_its_pictures_in_it() {
    let picture = File {
        name: "chart.png".into(),
        content_type: "image/png".into(),
        bytes: b"chart".to_vec(),
    };
    let page = "<p>Here it is.</p><img src=\"cid:picture-1\">";
    let mut letter = written();
    letter.files.push(File::page(page.into()));
    letter.files.push(picture.standing("picture-1"));
    let handed = handed(&letter, &connected().opens);
    let opened = asks(json!({ "does": "letter" }), handed);
    let message = &opened.words["message"];
    assert_eq!(message["text"], "Here it is.");
    assert_eq!(message["html"], page);
    assert_eq!(
        message["attachments"],
        json!([
            {
                "filename": "account.txt",
                "type": "text/plain",
                "disposition": "attachment",
                "size": 4,
            },
            {
                "filename": "chart.png",
                "type": "image/png",
                "disposition": "inline",
                "contentId": "picture-1",
                "size": 5,
            },
        ])
    );
    assert_eq!(opened.bytes, b"demochart");
}

#[test]
fn why_a_letter_was_refused_opens_to_its_readers() {
    let handed = handed(&written(), &connected().opens);
    let went = json!({
        "does": "went",
        "letter": { "mail": 41, "attempt": 2 },
        "how": { "refused": "no such person" },
    });
    let (said, _) = statement(&asks(went, handed.clone()));
    let Said::Went {
        how: Outcome::Refused { why },
        ..
    } = said
    else {
        panic!("{said:?}");
    };
    let (letter, _) = unframed::<Handed>(&handed).unwrap();
    let kept = here(letter.sealed.id);
    let content = kept.content(SECRET, &letter.sealed).unwrap();
    let why = kept.open(&content, What::Why { attempt: 2 }, &why).unwrap();
    assert_eq!(why, b"no such person");
}

#[test]
fn a_letter_to_other_keys_or_from_another_address_is_not_opened() {
    let to_another = handed(&written(), &public_of([1; KEY]));
    let as_another = Written {
        from: person("", "owner@example.org"),
        ..written()
    };
    let as_another = handed(&as_another, &connected().opens);
    for handed in [to_another, as_another, b"not a letter".to_vec()] {
        let opened = asks(json!({ "does": "letter" }), handed);
        assert_eq!(opened.words, json!({ "message": null, "handed": 0 }));
    }
    let went = json!({
        "does": "went",
        "letter": { "mail": 41, "attempt": 1 },
        "how": "not_opened",
    });
    let (said, _) = statement(&asks(went, Vec::new()));
    let how = Outcome::NotOpened;
    assert!(matches!(said, Said::Went { how: said, .. } if said == how));
}

const APP: &str = "example/bookings";

fn booked() -> Filling {
    let words = examples::wording();
    let mut blanks = words.examples();
    blanks[0].1 = "Lee Min".into();
    Filling {
        app: APP.into(),
        words: words.name,
        to: " Lee@Example.com".into(),
        blanks,
    }
}

fn readers_key() -> thing_keys::ThingKey {
    thing_keys::ThingKey::new(SECRET)
}

fn slipped(opens: Vec<u8>, filling: &Filling) -> Slip {
    let with = SealedWith {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        address: ADDRESS.into(),
        mailbox: 4,
        under: Under {
            bound_to: "email".into(),
            version: 6,
            scheme: thing_keys::SCHEME.into(),
            public: readers_key().public(),
        },
        opens,
    };
    slip(&with, filling, &[9; SLIP_RANDOM]).unwrap()
}

fn asked_for(slip: Slip) -> ToWrite {
    ToWrite {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        address: ADDRESS.into(),
        apps: vec![APP.into()],
        words: examples::wording(),
        slip,
    }
}

fn wrote(letter: &ToWrite) -> (Writing, Vec<u8>) {
    let id = letter.slip.id;
    let asked = json!({ "does": "wrote", "path": asked_path(4, &id) });
    let answer = asks(asked, abi::encode(&Some(letter)));
    assert_eq!(answer.words, json!({}));
    let (said, parts) = statement(&answer);
    let Said::Wrote {
        mailbox: 4,
        id: of,
        how,
    } = said
    else {
        panic!("{said:?}");
    };
    assert_eq!(of, id);
    (how, parts)
}

#[test]
fn a_letter_an_app_asked_for_is_its_approved_words_and_goes_as_any_other() {
    let opens = connected().opens;
    let asked = asked_for(slipped(opens, &booked()));
    let (how, parts) = wrote(&asked);
    let Writing::Written {
        envelope,
        body,
        size,
    } = how
    else {
        panic!("{how:?}");
    };
    let ToWrite { slip, .. } = asked.clone();
    let handed = Handed {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        address: ADDRESS.into(),
        thread: 7,
        sealed: Sealed {
            id: slip.id,
            key: slip.key,
            content: slip.content,
            envelope,
            body,
            size,
        },
        to_carrier: slip.to_carrier,
    };
    let opened = asks(json!({ "does": "letter" }), framed(&handed, &[&parts]));
    let message = &opened.words["message"];
    assert_eq!(
        message["from"],
        json!({ "email": ADDRESS, "name": "Maru Kitchen" })
    );
    assert_eq!(message["to"], json!(["lee@example.com"]));
    assert_eq!(
        message["subject"],
        "Your table on Saturday 9 January is booked"
    );
    let text = message["text"].as_str().unwrap();
    assert!(
        text.starts_with("Hello Lee Min,\n\nyour table is booked for Saturday 9 January at 7 pm."),
        "{text}"
    );

    let at = thing_keys::At {
        network: NETWORK.as_bytes(),
        bound_to: "email",
        kind: "mailbox",
        id: "4",
        version: 6,
    };
    let sealed = &handed.sealed;
    let content = readers_key().decrypt(&at, &sealed.item(), &sealed.content);
    let content = content.unwrap().try_into().unwrap();
    let shown = here(slip.id).envelope(&content, sealed).unwrap();
    assert_eq!((shown.sender, shown.files), (Sender::Us, 0));
    assert_eq!(shown.to, [person("", "lee@example.com")]);
    assert!(shown.first_words.starts_with("Hello Lee Min, your table"));
    assert_eq!(wrote(&asked), (written_as(&handed.sealed), parts));
}

fn written_as(sealed: &Sealed) -> Writing {
    Writing::Written {
        envelope: sealed.envelope.clone(),
        body: sealed.body.clone(),
        size: sealed.size,
    }
}

#[test]
fn an_app_gets_no_letter_but_its_own_in_the_words_that_stand() {
    let opens = || connected().opens;
    let whole = asked_for(slipped(opens(), &booked()));
    let with = |change: fn(&mut ToWrite)| {
        let mut asked = whole.clone();
        change(&mut asked);
        wrote(&asked)
    };
    let not = |why| (Writing::NotWritten { why }, Vec::new());
    let not_opened = || not(NotWritten::NotOpened);
    assert_eq!(
        with(|asked| asked.apps = vec!["example/spam".into()]),
        not_opened()
    );
    assert_eq!(
        with(|asked| asked.words.name = "Other".into()),
        not_opened()
    );
    assert_eq!(
        with(|asked| asked.address = "sales@example.org".into()),
        not_opened()
    );
    let to_another = asked_for(slipped(public_of([1; KEY]), &booked()));
    assert_eq!(wrote(&to_another), not_opened());

    let filled = |change: fn(&mut Filling)| {
        let mut filling = booked();
        change(&mut filling);
        wrote(&asked_for(slipped(opens(), &filling))).0
    };
    let nobody = filled(|filling| filling.to = "nobody".into());
    assert_eq!(nobody, not(NotWritten::NoAddress).0);
    let link = filled(|filling| filling.blanks[0].1 = "win at spam.example".into());
    let left_out = filled(|filling| filling.blanks.truncate(1));
    for how in [link, left_out] {
        let is_not_filled = matches!(
            how,
            Writing::NotWritten {
                why: NotWritten::NotFilled { .. }
            }
        );
        assert!(is_not_filled, "{how:?}");
    }
}

#[test]
fn a_letter_sealed_before_its_app_got_another_name_is_written() {
    let sealed_before = asked_for(slipped(connected().opens, &booked()));
    let mut asked = sealed_before.clone();
    asked.apps.push("example/tables".into());
    let (how, parts) = wrote(&asked);
    assert!(matches!(how, Writing::Written { .. }), "{how:?}");
    assert_eq!((how, parts), wrote(&sealed_before));
}

#[test]
fn nothing_is_written_where_no_letter_waits() {
    let path = asked_path(4, &[1; 32]);
    let asked = json!({ "does": "wrote", "path": path });
    let nothing = json!({ "nothing": true });
    let none = abi::encode(&None::<ToWrite>);
    assert_eq!(asks(asked.clone(), none).words, nothing);
    let another = Some(asked_for(slipped(connected().opens, &booked())));
    assert_eq!(asks(asked, abi::encode(&another)).words, nothing);
}

#[test]
fn a_long_thread_keeps_its_own_name_and_its_nearest_mails() {
    let ids = (0..200).map(|at| format!("{at}.{}@example.com", "a".repeat(20)));
    let long = Written {
        refers: ids.chain(["bad id\r\nBcc: x@y.example".into()]).collect(),
        ..written()
    };
    let opened = asks(
        json!({ "does": "letter" }),
        handed(&long, &connected().opens),
    );
    let line = opened.words["message"]["headers"]["References"].as_str();
    let line = line.unwrap();
    assert!(
        line.len() <= 2048 && line.starts_with("<thread.7."),
        "{line}"
    );
    assert!(line.ends_with(&format!("<199.{}@example.com>", "a".repeat(20))));
}

#[test]
fn a_seed_too_short_to_keep_a_secret_is_refused() {
    let asked = json!({ "does": "keys", "seed": "abcd", "network": NETWORK, "program": PROGRAM });
    let answer = answer(asked.to_string().as_bytes(), Vec::new());
    assert!(answer.words["error"].as_str().unwrap().contains("SEED"));
}
