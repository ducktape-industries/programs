//! Typing grants keep chat's public read and explicit post permissions.
use super::*;
use program::live::{Grant, key};

fn grant(chat: &Chat, id: &str, account: Option<u64>) -> Grant {
    chat.reads()
        .record(key(&crate::typing_room(id), account))
        .unwrap()
        .unwrap_or_default()
}

#[test]
fn typing_grants_follow_membership_policy_and_archive() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert!(!grant(&chat, "general", None).publish.is_empty());
    chat.ok(
        &ADA,
        Op::SetPostPolicy {
            channel_id: "general".into(),
            post_policy: PostPolicy::MembersOnly,
        },
    );
    assert!(grant(&chat, "general", None).publish.is_empty());
    assert!(!grant(&chat, "general", None).subscribe.is_empty());
    assert!(!grant(&chat, "general", Some(1)).publish.is_empty());
    chat.ok(
        &ADA,
        Op::SetMembership {
            channel_id: "general".into(),
            principal: BO,
            member: true,
        },
    );
    assert!(!grant(&chat, "general", Some(2)).publish.is_empty());
    chat.ok(
        &ADA,
        Op::SetChannelArchived {
            channel_id: "general".into(),
            archived: true,
        },
    );
    assert!(grant(&chat, "general", Some(2)).publish.is_empty());
    assert!(!grant(&chat, "general", Some(2)).subscribe.is_empty());
    chat.ok(
        &ADA,
        Op::SetMembership {
            channel_id: "general".into(),
            principal: BO,
            member: false,
        },
    );
    assert!(grant(&chat, "general", Some(2)).publish.is_empty());
    chat.ok(
        &ADA,
        Op::SetChannelArchived {
            channel_id: "general".into(),
            archived: false,
        },
    );
    assert!(!grant(&chat, "general", Some(1)).publish.is_empty());
    assert!(grant(&chat, "general", Some(2)).publish.is_empty());
    chat.ok(
        &ADA,
        Op::SetPostPolicy {
            channel_id: "general".into(),
            post_policy: PostPolicy::Open,
        },
    );
    assert!(
        chat.reads()
            .record::<Grant>(key(&crate::typing_room("general"), Some(2)))
            .unwrap()
            .is_none()
    );
    assert!(!grant(&chat, "general", None).publish.is_empty());
}

#[test]
fn direct_typing_is_visible_only_to_its_peers() {
    let mut chat = Chat::default();
    chat.ok(
        &ADA,
        Op::CreateDmChannel {
            counterpart: 2,
            name: "Direct".into(),
        },
    );
    chat.ok(
        &CY,
        Op::PrepareLive {
            channel_id: "dm-1-2".into(),
        },
    );
    let other = grant(&chat, "dm-1-2", None);
    assert!(other.publish.is_empty());
    assert!(other.subscribe.is_empty());
    for account in [1, 2] {
        let peer = grant(&chat, "dm-1-2", Some(account));
        assert!(!peer.publish.is_empty());
        assert!(!peer.subscribe.is_empty());
    }
}

#[test]
fn preparing_an_existing_room_does_not_change_membership_or_hearing() {
    let mut chat = Chat::with_channel(PostPolicy::MembersOnly);
    let ctx = chat.next(&ADA);
    program::live::revoke(&ctx, &crate::typing_room("general"), None);
    program::live::revoke(&ctx, &crate::typing_room("general"), Some(1));
    chat.ok(
        &CY,
        Op::PrepareLive {
            channel_id: "general".into(),
        },
    );
    assert!(!grant(&chat, "general", Some(1)).publish.is_empty());
    assert!(!crate::state::MEMBERS.has(&chat.reads(), &("general".into(), CY)));
    assert!(!crate::state::MEMBERS.has(&chat.reads(), &("general".into(), ADA)));
}

#[test]
fn arbitrary_channel_ids_map_to_distinct_bounded_live_rooms() {
    let short = crate::typing_room("general");
    let long = crate::typing_room(&"x".repeat(program::live::MAX_NAMESPACE + 1));
    assert_ne!(short, long);
    assert!(long.len() < program::live::MAX_NAMESPACE);
    assert_eq!(crate::typing_room("general"), short);
}
