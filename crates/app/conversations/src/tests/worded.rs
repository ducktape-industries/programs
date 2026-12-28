//! Each reason's words, and how a message's author and first line take their place.
use crate::attributed::{CHANNEL, DIRECT, HERE, LISTEN, THREAD, WATCH};
use crate::worded::{Told, body};
use notifications_contract::Reason;

fn said(by: Option<&str>, text: &str) -> Told {
    Told {
        by: by.map(str::to_owned),
        text: text.into(),
    }
}

#[test]
fn a_reason_alone_is_told_in_its_own_words() {
    let told = [
        (Reason::Mention, "Mentioned you"),
        (Reason::Assignment, "Assigned to you"),
        (Reason::Authorship, "Yours"),
        (Reason::Ownership, "Yours"),
        (Reason::Credit, "Credited to you"),
        (Reason::Result, "A result for you"),
        (Reason::Report, "A report for you"),
        (Reason::Defined(DIRECT.into()), "Sent you a message"),
        (
            Reason::Defined(THREAD.into()),
            "Replied in a thread you are in",
        ),
        (
            Reason::Defined(LISTEN.into()),
            "New in a conversation you listen to",
        ),
        (
            Reason::Defined(WATCH.into()),
            "New in a conversation you watch",
        ),
        (
            Reason::Defined(CHANNEL.into()),
            "Called everyone in the room",
        ),
        (Reason::Defined(HERE.into()), "Called everyone here"),
        (Reason::Defined("requester".into()), "requester"),
    ];
    for (reason, words) in told {
        assert_eq!(body(&reason, None), words, "{reason:?}");
    }
}

#[test]
fn a_persons_message_is_told_by_its_author_and_its_first_line() {
    let posted = said(Some("ada"), "the deploy is live\nreadback below");
    assert_eq!(
        body(&Reason::Mention, Some(&posted)),
        "ada: the deploy is live"
    );
    let bare = said(Some("ada"), "");
    assert_eq!(body(&Reason::Mention, Some(&bare)), "ada: Mentioned you");
}

#[test]
fn a_system_accounts_message_is_told_as_its_update_alone() {
    let thread = Reason::Defined(THREAD.into());
    let update = said(None, "Merged into main");
    assert_eq!(body(&thread, Some(&update)), "Merged into main");
    let bare = said(None, "");
    assert_eq!(body(&thread, Some(&bare)), "Replied in a thread you are in");
}

#[test]
fn a_reason_with_no_words_says_nothing_whoever_said_it() {
    let posted = said(Some("ada"), "hello");
    assert_eq!(body(&Reason::Defined(String::new()), Some(&posted)), "");
}
