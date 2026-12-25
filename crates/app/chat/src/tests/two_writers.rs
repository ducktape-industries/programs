//! One room changed by two at once, in either order: what each changed in a text stands, and what is
//! one line or one choice is as the later of them left it.
use super::channels::{
    archive, is_member, membership, meta_of, posting, remove_meta, rename, set_meta,
};
use super::*;

const RULES: &str = "rules";
const DESCRIPTION: &str = "description";
const BEGAN: &str = "Be brief.\nAnswer in English.";

fn over(key: &str, value: Option<&str>, over: Option<&str>) -> Op {
    Op::SetChannelMetaOver {
        channel_id: "general".into(),
        key: key.into(),
        value: value.map(Into::into),
        over: over.map(Into::into),
    }
}

fn stands(chat: &Chat, key: &str) -> Option<String> {
    meta_of(chat, "general").remove(key)
}

fn written(ops: [Op; 2]) -> Option<String> {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, over(RULES, Some(BEGAN), None));
    for (who, op) in [ADA, BO].iter().zip(ops) {
        chat.ok(who, op);
    }
    stands(&chat, RULES)
}

#[test]
fn what_two_changed_in_one_room_text_stands_whichever_comes_first() {
    let texts = [
        "Be brief.\nAnswer in Korean.",
        "Be kind.\nAnswer in English.",
    ];
    for [first, second] in [texts, [texts[1], texts[0]]] {
        let both = written([first, second].map(|text| over(RULES, Some(text), Some(BEGAN))));
        assert_eq!(both.as_deref(), Some("Be kind.\nAnswer in Korean."));
    }
}

#[test]
fn words_two_wrote_in_one_place_of_a_room_text_both_stand_the_earlier_first() {
    let texts = [
        "Be brief.\nAnswer in Korean.",
        "Be brief.\nAnswer in French.",
    ];
    let both = written(texts.map(|text| over(RULES, Some(text), Some(BEGAN))));
    let both = both.expect("a text");
    let [korean, french] = ["Korean", "French"].map(|word| both.find(word).expect("a word"));
    assert!(korean < french, "{both}");

    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, over(RULES, Some("Be brief."), None));
    chat.ok(&BO, over(RULES, Some("Be kind."), None));
    let both = stands(&chat, RULES);
    assert_eq!(both.as_deref(), Some("Be brief.\nBe kind."));
}

#[test]
fn a_room_text_sent_twice_or_written_alike_by_both_is_written_once() {
    let next = "Be brief.\nAnswer in Korean.";
    let alike = over(RULES, Some(next), Some(BEGAN));
    assert_eq!(written([alike.clone(), alike]).as_deref(), Some(next));
}

#[test]
fn a_text_cleared_beside_an_edit_keeps_what_the_edit_put_in() {
    let cleared = over(RULES, None, Some(BEGAN));
    let changed = over(RULES, Some("Be brief.\nAnswer in Korean."), Some(BEGAN));
    for ops in [[&cleared, &changed], [&changed, &cleared]] {
        let left = written(ops.map(Clone::clone));
        assert_eq!(left.as_deref(), Some("Answer in Korean."));
    }
}

#[test]
fn a_text_cleared_twice_leaves_no_key() {
    for value in [None, Some("")] {
        let cleared = over(RULES, value, Some(BEGAN));
        assert_eq!(written([cleared.clone(), cleared]), None);
    }
}

#[test]
fn two_who_write_two_texts_of_a_room_both_stand() {
    let ops = [
        over(RULES, Some("Be brief."), None),
        over(DESCRIPTION, Some("Plans for spring"), None),
    ];
    for order in [[0, 1], [1, 0]] {
        let mut chat = Chat::with_channel(PostPolicy::Open);
        for (who, at) in [ADA, BO].iter().zip(order) {
            chat.ok(who, ops[at].clone());
        }
        assert_eq!(stands(&chat, RULES).as_deref(), Some("Be brief."));
        let description = stands(&chat, DESCRIPTION);
        assert_eq!(description.as_deref(), Some("Plans for spring"));
    }
}

#[test]
fn the_metadata_ops_of_older_apps_do_what_they_did() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, over(RULES, Some("Be brief."), None));
    chat.ok(&BO, set_meta(RULES, "Be kind."));
    assert_eq!(stands(&chat, RULES).as_deref(), Some("Be kind."));
    chat.ok(&BO, remove_meta(RULES));
    assert_eq!(stands(&chat, RULES), None);
}

#[test]
fn two_who_rename_a_room_leave_the_later_name() {
    for [first, second] in [["plans", "spring"], ["spring", "plans"]] {
        let mut chat = Chat::with_channel(PostPolicy::Open);
        chat.ok(&ADA, rename(first));
        chat.ok(&BO, rename(second));
        assert_eq!(chat.channel().name, second);
    }
}

#[test]
fn two_who_change_two_things_of_a_room_both_stand() {
    let changes = [
        archive(true),
        posting(PostPolicy::MembersOnly),
        rename("plans"),
        over(DESCRIPTION, Some("Plans for spring"), None),
    ];
    for turn in 0..changes.len() {
        let mut chat = Chat::with_channel(PostPolicy::Open);
        for at in 0..changes.len() {
            chat.ok(&ADA, changes[(turn + at) % changes.len()].clone());
        }
        let room = chat.channel();
        assert!(room.archived, "{room:?}");
        assert_eq!(room.post_policy, PostPolicy::MembersOnly);
        assert_eq!(room.name, "plans");
        assert!(stands(&chat, DESCRIPTION).is_some());
    }
}

#[test]
fn two_who_seat_or_unseat_one_member_do_it_once() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    let lines = |chat: &Chat| {
        let sent = chat.sent().into_iter();
        sent.filter(|op| matches!(op, conversations::Op::Relay { .. }))
            .count()
    };
    chat.ok(&ADA, membership(CY, true));
    chat.ok(&BO, membership(CY, true));
    assert!(is_member(&chat, "general", CY));
    assert_eq!(lines(&chat), 1);
    chat.ok(&ADA, membership(CY, false));
    chat.ok(&ADA, membership(CY, false));
    assert!(!is_member(&chat, "general", CY));
    assert_eq!(lines(&chat), 0);
}
