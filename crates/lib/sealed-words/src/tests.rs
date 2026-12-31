use super::*;

const SALTED: [u8; SALT] = [7; SALT];

fn text(item: &str, said: &str) -> Text {
    Text::new(item, SALTED, said.as_bytes())
}

fn sealed(bytes: &[u8]) -> Sealed {
    Sealed {
        version: 3,
        bytes: [&[0; 41][..], bytes].concat(),
    }
}

fn part(text: &Text) -> Part {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    Part {
        sealed: Some(sealed(&text.bytes)),
        ..blank
    }
}

fn token(item: &str, said: &str) -> String {
    part(&text(item, said)).token()
}

fn file() -> File {
    File {
        name: "plan.pdf".into(),
        media: "application/pdf".into(),
        size: 3,
        key: [5; 32],
        chunks: vec![[11; 32]],
        meta: BTreeMap::new(),
    }
}

fn files() -> (Text, String) {
    let text = files_text("21/m-1/files", SALTED, &[file()]);
    let blank = Part::blank(Holds::Files, &text, false).unwrap();
    let part = Part {
        sealed: Some(sealed(&text.bytes)),
        ..blank
    };
    (text, part.token())
}

#[test]
fn words_open_where_they_stand_and_the_text_around_them_stays() {
    let texts = [text("21/12/1", "one"), text("21/12/2", "둘")];
    let [one, two] = texts.each_ref().map(|text| part(text).token());
    let whole = format!("before {one} between {two} after");
    assert_eq!(open(&whole, &held(&texts)), "before one between 둘 after");
    assert_eq!(length(&whole), "before one between 둘 after".len());
}

#[test]
fn a_part_opens_with_the_text_that_was_encrypted_and_no_other() {
    let mine = token("21/12/1", "one");
    let said_otherwise = held(&[text("21/12/1", "two")]);
    let of_another_name = held(&[text("21/12/2", "one")]);
    let salted_otherwise = held(&[Text::new("21/12/1", [8; SALT], b"one")]);
    for other in [said_otherwise, of_another_name, salted_otherwise] {
        assert_eq!(open(&mine, &other), mine);
    }
}

#[test]
fn a_text_with_no_salt_is_no_part() {
    let short = Text {
        item: "21/12/1".into(),
        bytes: vec![1; SALT - 1],
    };
    assert_eq!(Part::blank(Holds::Words, &short, false), None);
    assert_eq!(held(&[short]), Held::new());
}

#[test]
fn what_reads_as_no_part_stays_as_it_stands() {
    let whole = token("21/12/1", "one");
    let more = whole.replace(ENDS, ":AAAA:AAAA]]");
    let unnamed = whole.replace("21/12/1", "21//1");
    let unchecked = whole.replacen(':', ":AA", 2);
    for broken in ["[[sealed:", "[[sealed:21/1]]", "[[sealed:21/1:AAAA:AAAA]]"] {
        assert_eq!(parts(broken), []);
        assert!(!is_sealed(broken));
    }
    for broken in [&more, &unnamed, &unchecked] {
        assert_eq!(open(broken, &held(&[text("21/12/1", "one")])), *broken);
    }
}

#[test]
fn a_part_inside_encrypted_words_is_not_opened() {
    let inner = text("21/12/1", "inner");
    let outer = text("21/12/2", &part(&inner).token());
    let both = held(&[inner.clone(), outer.clone()]);
    assert_eq!(open(&part(&outer).token(), &both), part(&inner).token());
}

#[test]
fn a_text_is_whole_only_with_every_part_and_whatever_its_words_look_like() {
    let quoted = token("8/m-1", "quoted");
    let (one, other) = (text("8/m-2", &quoted), text("8/m-3", "Friday"));
    let said = format!("{} on {}", part(&one).token(), part(&other).token());
    assert_eq!(whole(&said, &held([&one])), None);
    let opened = format!("{quoted} on Friday");
    assert_eq!(whole(&said, &held([&one, &other])), Some(opened));
}

#[test]
fn a_broken_opening_before_a_part_hides_nothing() {
    let whole = format!("[[sealed: {}", token("21/12/1", "one"));
    assert_eq!(
        open(&whole, &held(&[text("21/12/1", "one")])),
        "[[sealed: one"
    );
}

#[test]
fn blank_parts_are_filled_in_their_order_and_a_notice_comes_after_its_part() {
    let (one, two) = (text("21/12/1", "one"), text("21/12/2", "two"));
    let blanks = [
        Part::blank(Holds::Words, &one, true).unwrap(),
        Part::blank(Holds::Words, &two, false).unwrap(),
    ];
    let whole = blanks.each_ref().map(Part::token).join(" and ");
    assert!(!is_sealed(&whole));
    let mut answers = [1, 2, 3].map(|at| sealed(&[at])).into_iter();
    let whole = filled(&whole, &mut || answers.next()).unwrap();
    let of: Vec<_> = (parts(&whole).into_iter())
        .map(|part| (part.sealed.unwrap(), part.notice.flatten()))
        .collect();
    let [first, notice, second] = [1, 2, 3].map(|at| sealed(&[at]));
    assert_eq!(of, [(first, Some(notice)), (second, None)]);
    assert_eq!(filled(&blanks[0].token(), &mut || None), None);
    assert_eq!(filled(&whole, &mut || None).as_deref(), Some(&*whole));
}

#[test]
fn a_text_is_cut_where_it_attaches_files() {
    let (attached, token_of_them) = files();
    let said = token("21/m-1", "read it");
    let whole = said.clone() + &token_of_them;
    assert!(has_files(&whole) & is_sealed(&whole));
    let held = held(&[attached]);
    let parts = parted(&whole, &held);
    assert_eq!(parts, [Said::Text(said.clone()), Said::Files(vec![file()])]);
    assert_eq!(open(&token_of_them, &held), token_of_them);
    assert_eq!(without_files(&whole, " (a file)"), said + " (a file)");
}

#[test]
fn whoever_holds_no_key_is_shown_one_word_for_parts_that_touch() {
    let (one, two) = (token("21/12/1", "one"), token("21/12/2", "two"));
    let whole = format!("{one}{two} and {one}");
    assert_eq!(hidden(&whole, "(encrypted)"), "(encrypted) and (encrypted)");
}

#[test]
fn a_copied_part_is_shut() {
    let copied = format!("look: {}{}", token("21/12/1", "one"), files().1);
    let shut = shut(&copied);
    assert_eq!(parts(&shut), []);
    assert_ne!(shut, copied);
}

#[test]
fn text_beside_a_part_is_not_sealed() {
    let one = token("21/12/1", "one");
    assert!(is_sealed(&format!("{one}\n{one}")));
    assert!(!is_sealed(&format!("{one} said")));
    assert!(!is_sealed("said"));
}

#[test]
fn a_text_is_as_long_as_it_opens_however_it_was_encrypted() {
    let said = "see you at 3";
    let text = Text::new("18/m-1", [3; 32], said.as_bytes());
    let key = thing_keys::ThingKey::new([7; thing_keys::KEY]);
    let at = thing_keys::At {
        network: b"pond",
        bound_to: "acme/keys",
        kind: "room",
        id: "dm-18-21",
        version: 1,
    };
    let by_a_device = key.encrypt(&at, &text.item, &text.bytes, [1; thing_keys::NONCE]);
    let random = [2; thing_keys::RANDOM];
    let by_a_computer = thing_keys::seal_to(&key.public(), &at, &text.item, &text.bytes, random);
    for bytes in [by_a_device, by_a_computer] {
        let sealed = Sealed {
            version: 1,
            bytes: bytes.unwrap(),
        };
        let part = Part::blank(Holds::Words, &text, false).expect("it has a salt");
        let sealed = Some(sealed);
        assert_eq!(length(&Part { sealed, ..part }.token()), said.len());
    }
}
