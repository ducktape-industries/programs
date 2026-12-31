//! The recorded versions of the trait, and what words and blanks take and refuse.
use std::path::Path;

use program::within::{Within, record};

use crate::*;

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

fn blank(name: &str, most: u32, example: &str) -> Blank {
    Blank {
        name: name.into(),
        most,
        example: example.into(),
    }
}

fn booked() -> Wording {
    Wording {
        name: "Table booked".into(),
        whom: "the guest who booked".into(),
        sender: "Maru Kitchen".into(),
        subject: "Your table on {day} is booked".into(),
        text: "Hello {guest},\n\nyour table for {day} is booked.\nTo cancel: https://example.org/b/{code}".into(),
        blanks: vec![
            blank("guest", 40, "Mina Park"),
            blank("day", 30, "Saturday 9 January"),
            blank("code", 8, "K7Q2"),
        ],
    }
}

fn values(said: &[(&str, &str)]) -> Vec<(String, String)> {
    let said = said.iter();
    said.map(|(name, value)| ((*name).into(), (*value).into()))
        .collect()
}

#[test]
fn a_letter_is_its_words_with_each_blank_filled() {
    let words = booked();
    assert_eq!(words.check(), Ok(()));
    let said = values(&[("guest", "박미나"), ("code", "A1"), ("day", "1월 9일")]);
    let filled = words.filled(&said).unwrap();
    assert_eq!(filled.subject, "Your table on 1월 9일 is booked");
    assert_eq!(
        filled.text,
        "Hello 박미나,\n\nyour table for 1월 9일 is booked.\nTo cancel: https://example.org/b/A1"
    );
}

#[test]
fn a_letter_lacks_no_value_and_brings_none_its_words_have_no_blank_for() {
    let words = booked();
    let two = [("guest", "Mina"), ("day", "Monday")];
    assert_eq!(
        words.filled(&values(&two)),
        Err(NotFilled::Lacks {
            blank: "code".into()
        })
    );
    for more in ["note", "guest"] {
        let said = [&two[..], &[("code", "A1"), (more, "Buy now")]].concat();
        assert_eq!(
            words.filled(&values(&said)),
            Err(NotFilled::Unknown { blank: more.into() })
        );
    }
}

#[test]
fn a_blank_takes_one_line_that_everybody_sees_and_nothing_makes_a_link_of() {
    for fit in [
        "Mina Park",
        "박미나",
        "10 a.m.",
        "3.5 km",
        "No.5",
        "O'Brien & Sons",
        "J. R. Park",
        "김민수 외 3명",
        "👩‍🍳",
        "24/12",
    ] {
        assert_eq!(fits(fit, 40), Ok(()), "{fit}");
    }
    for (unfit, how) in [
        (" ", Unfit::Empty),
        ("Mina\nBuy now", Unfit::Broken),
        ("Mina\u{202e}kraP", Unfit::Hidden),
        ("Mi\u{200b}na", Unfit::Hidden),
        ("bit.ly/x", Unfit::Linked),
        ("BIT．LY", Unfit::Linked),
        ("bit\u{200d}.ly", Unfit::Linked),
        ("see www.example", Unfit::Linked),
        ("a@b", Unfit::Linked),
        ("tel://1", Unfit::Linked),
        ("St.John", Unfit::Linked),
    ] {
        assert_eq!(fits(unfit, 40), Err(how), "{unfit:?}");
    }
    assert_eq!(fits("Mina Park", 8), Err(Unfit::Long { most: 8 }));
}

#[test]
fn values_that_fit_alone_make_no_link_together() {
    let mut words = booked();
    words.subject = "For {guest}{day}".into();
    assert_eq!(words.check(), Ok(()));
    let said = values(&[("guest", "bit."), ("day", "ly"), ("code", "A1")]);
    assert_eq!(
        words.filled(&said),
        Err(NotFilled::Unfit {
            blank: "guest".into(),
            how: Unfit::Linked
        })
    );
}

#[test]
fn no_blank_says_where_a_link_of_the_words_leads() {
    for text in [
        "https://{guest}/{day}/{code}",
        "https://{guest}.example.org {day} {code}",
        "{guest}.com {day} {code}",
        "{guest}.{day} {code}",
        "write to {guest}@example.org {day} {code}",
        "https://example.org:80{guest}/{day} {code}",
    ] {
        let words = Wording {
            text: text.into(),
            ..booked()
        };
        let refused = words.check().unwrap_err();
        assert!(
            refused.contains("where a link in the text leads"),
            "{text}: {refused}"
        );
    }
}

#[test]
fn words_that_would_not_read_are_put_before_nobody() {
    type Spoils = fn(&mut Wording);
    let wrong: [(&str, Spoils); 9] = [
        ("the subject says nothing", |words| {
            words.subject = " ".into()
        }),
        ("a brace without", |words| words.text.push('{')),
        ("a brace without", |words| words.text.push_str("{a{b}}")),
        ("not among their blanks", |words| {
            words.text.push_str(" {table}")
        }),
        ("stands nowhere", |words| {
            words.blanks.push(blank("table", 3, "4"))
        }),
        ("two blanks are called", |words| {
            words.blanks.push(blank("day", 3, "4"))
        }),
        ("from 1 to 200", |words| words.blanks[0].most = 0),
        ("with their examples", |words| {
            words.blanks[2].example = "K7Q2-K7Q2".into()
        }),
        ("nobody would see", |words| words.sender.push('\u{202e}')),
    ];
    for (why, change) in wrong {
        let mut words = booked();
        change(&mut words);
        let refused = words.check().unwrap_err();
        assert!(refused.contains(why), "{why}: {refused}");
    }
}
