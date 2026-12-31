//! Words of two devices that wrote apart, joined: what either wrote is still there, what either took
//! away stays away, and a message only one of them still names is not gone on with.
use conversations_contract::message::Attachment;
use conversations_contract::{KeptFile, SealedFile};
use view::wire::TextRange;

use super::*;
use crate::composer::Upload;
use crate::composer::attachments::Sealing;

fn words(text: &str) -> Words {
    Words {
        text: text.into(),
        ..Words::default()
    }
}

fn mentions(text: &str, id: &str) -> Words {
    let end = text.len() as u32;
    let range = TextRange { start: 0, end };
    let id = id.into();
    Words {
        tokens: vec![TextToken { range, id }],
        ..words(text)
    }
}

fn file(name: &str) -> Attaching {
    let landed = Attachment {
        path: format!("/chat/room/{name}"),
        snapshot: [0; 32],
        name: name.into(),
        size: 1,
        content_type: "image/png".into(),
    };
    Attaching {
        id: 0,
        name: name.into(),
        original: name.into(),
        size: 1,
        content_type: "image/png".into(),
        upload: Upload::Landed(landed),
        open: None,
        file: None,
        sent: false,
        stopped: None,
        photo: None,
        again: None,
        sealing: Default::default(),
        handed: None,
        voice: None,
    }
}

fn pictured(text: &str, message: &str, names: &[&str]) -> Words {
    Words {
        message_id: Some(message.into()),
        files: names.iter().map(|name| file(name)).collect(),
        ..words(text)
    }
}

fn joined(account: Words, here: Words) -> Words {
    Words::merged(&Words::default(), account, here)
}

#[test]
fn words_that_hold_the_others_stand_for_both() {
    let (short, long) = (words("a question"), words("a question, asked whole"));
    let none = Words::default();
    assert_eq!(joined(short.clone(), long.clone()), long);
    assert_eq!(joined(long.clone(), short), long);
    assert_eq!(joined(long.clone(), none.clone()), long);
    assert_eq!(joined(none, long.clone()), long);
}

#[test]
fn words_written_apart_are_both_kept_and_a_name_in_the_later_ones_stays_one() {
    let joined = joined(mentions("@ada", "<@1>"), mentions("@bo", "<@2>"));
    assert_eq!(joined.text, "@ada\n\n@bo");
    let named = joined.tokens.iter().map(|token| {
        let named = &joined.text[token.range.range()];
        (named, token.id.as_str())
    });
    let named: Vec<(&str, &str)> = named.collect();
    assert_eq!(named, [("@ada", "<@1>"), ("@bo", "<@2>")]);
}

#[test]
fn pictures_of_one_message_stay_under_it_and_those_of_two_go_with_a_new_one() {
    let one = pictured("a", "m1", &["1.png"]);
    let more = pictured("a", "m1", &["1.png", "2.png"]);
    assert_eq!(joined(one.clone(), more.clone()), more);
    let joined = joined(one, pictured("a", "m2", &["3.png"]));
    assert_eq!(joined.files, [file("1.png"), file("3.png")]);
    assert_eq!(joined.message_id, None);
}

#[test]
fn a_message_the_account_no_longer_names_may_have_been_sent_so_it_is_not_gone_on_with() {
    let here = pictured("said since", "m1", &["1.png"]);
    let stands = joined(Words::default(), here.clone());
    assert_eq!(stands.message_id, None);
    assert_eq!((stands.text, stands.files), (here.text, here.files));
}

#[test]
fn the_account_shares_a_quote_as_one_choice_while_the_link_alone_still_reads() {
    let before = serde_json::json!({"text":"Yes", "quote":"7"});
    let base: Words = serde_json::from_value(before).unwrap();
    assert_eq!(base.quote, Some(Quoting::Whole("7".into())));
    let part = Quoting::Part {
        link: "7".into(),
        words: "the invoice".into(),
    };
    let phone = Words {
        quote: Some(part.clone()),
        ..base.clone()
    };
    let kept = serde_json::to_value(&phone).unwrap();
    assert_eq!(kept["quote"], "7");
    assert_eq!(kept["quoted_words"], "the invoice");
    let there: Words = serde_json::from_value(kept).unwrap();
    let here = Words {
        text: "Yes, today".into(),
        ..base.clone()
    };
    let joined = Words::merged(&base, there, here);
    assert_eq!(joined.text, "Yes, today");
    assert_eq!(joined.quote, Some(part));
}

#[test]
fn a_picture_taken_off_and_a_quote_let_go_on_one_device_stay_so_beside_words_typed_on_the_other() {
    let base = Words {
        quote: Some(Quoting::Whole("7".into())),
        ..pictured("a", "m1", &["1.png", "2.png"])
    };
    let account = pictured("a", "m1", &["2.png", "3.png"]);
    let here = Words {
        text: "a line".into(),
        to_channel: true,
        ..base.clone()
    };
    let one = Words::merged(&base, account, here);
    assert_eq!(one.text, "a line");
    assert_eq!(one.files, [file("2.png"), file("3.png")]);
    assert_eq!((one.quote, one.to_channel), (None, true));
}

#[test]
fn a_draft_sent_here_leaves_the_words_gone_on_with_elsewhere_under_no_message_of_its_own() {
    let base = pictured("a", "m1", &["1.png"]);
    let account = pictured("a line", "m1", &["1.png"]);
    let stands = Words::merged(&base, account.clone(), Words::default());
    assert_eq!((stands.text, stands.files), (account.text, account.files));
    assert_eq!(stands.message_id, None);
}

#[test]
fn two_writes_over_one_row_are_told_apart_by_their_words() {
    let taken = Said::default().goes_on("mac", words("a"));
    let [one, same, other] = ["ab", "ab", "abc"].map(|text| taken.goes_on("mac", words(text)));
    assert_eq!(one, same);
    assert_ne!(one.writes_of("mac"), other.writes_of("mac"));
    let after = other.goes_on("phone", words("b"));
    assert_eq!(after.writes_of("mac"), other.writes_of("mac"));
    assert!(one.writes_of("mac") > taken.writes_of("mac"));
}

#[test]
fn a_file_sealed_on_one_device_can_be_opened_by_the_accounts_others() {
    let sealed = SealedFile {
        key: [7; 32],
        chunks: vec![[1; 32], [2; 32]],
        meta: Default::default(),
    };
    let mut words = pictured("", "m1", &["plan.png"]);
    words.files[0].sealing = Sealing::Done(sealed.clone().into());
    let told = serde_json::to_vec(&Said::default().goes_on("laptop", words)).unwrap();
    let read: Said = serde_json::from_slice(&told).unwrap();
    assert_eq!(read.words.files[0].sealed(), Some(&sealed));
}

#[test]
fn files_two_devices_sealed_apart_go_on_under_the_names_they_are_kept_by() {
    let sealed = |name: &str, message: &str| {
        let mut words = pictured("", message, &[name]);
        words.files[0].sealing = Sealing::Done(KeptFile {
            file: SealedFile {
                key: [7; 32],
                chunks: vec![[1; 32]],
                meta: Default::default(),
            },
            kept_as: Some(message.to_owned()),
        });
        words
    };
    let (account, here) = (sealed("map.png", "m1"), sealed("film.png", "m2"));
    let one = Words::merged(&Words::default(), account, here);
    assert_eq!(one.message_id, None);
    let kept = one.files.iter().filter_map(Attaching::kept);
    let names: Vec<_> = kept.map(|kept| kept.kept_as.as_deref()).collect();
    assert_eq!(names, [Some("m1"), Some("m2")]);
}

#[test]
fn a_draft_keeps_its_seal_from_either_device_until_it_is_empty() {
    let private = Words {
        only_sealed: true,
        ..words("the offer")
    };
    let open = words("the offer is 40");
    for result in [
        joined(private.clone(), open.clone()),
        joined(open.clone(), private.clone()),
    ] {
        assert!(result.only_sealed);
        assert_eq!(result.text, open.text);
    }
    let cleared = Words {
        text: String::new(),
        ..private
    }
    .alone();
    assert_eq!(cleared, Words::default());
    let old = serde_json::to_value(&open).unwrap();
    assert!(
        old.get("only_sealed").is_none(),
        "unchanged words keep their mark"
    );
    assert_eq!(serde_json::from_value::<Words>(old).unwrap(), open);
}
