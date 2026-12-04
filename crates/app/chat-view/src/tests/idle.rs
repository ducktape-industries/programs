//! An open room hearing blocks that wrote elsewhere, with chat, conversations and identity standing
//! as a node stands them: no block, re-read word or return to the screen reads a listing again.
use super::*;

fn variant(debugged: String) -> String {
    debugged
        .split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn asked(cx: &TestAppContext) -> Vec<String> {
    let host = cx.host();
    let mut all = Vec::new();
    let mut add = |program: &str, each: Vec<String>| {
        all.extend(
            each.into_iter()
                .map(|query| format!("{program} {}", variant(query))),
        );
    };
    add(
        "chat",
        (host.requests::<Ask<::chat::Chat>>().iter())
            .map(|q| format!("{q:?}"))
            .collect(),
    );
    add(
        "conversations",
        (host
            .requests::<Ask<::conversations::Conversations>>()
            .iter())
        .map(|q| format!("{q:?}"))
        .collect(),
    );
    add(
        "identity",
        (host.requests::<Ask<Identity>>().iter())
            .map(|q| format!("{q:?}"))
            .collect(),
    );
    add(
        "ownership",
        (host.requests::<Ask<ownership::Ownership>>().iter())
            .map(|q| format!("{q:?}"))
            .collect(),
    );
    add(
        "harness",
        (host.requests::<Ask<harness::Harness>>().iter())
            .map(|q| format!("{q:?}"))
            .collect(),
    );
    all
}

const LISTINGS: [&str; 3] = ["identity List", "identity Narrowed", "conversations Saved"];

fn listings(read: &[String]) -> Vec<String> {
    (read.iter())
        .filter(|query| LISTINGS.contains(&query.as_str()))
        .cloned()
        .collect()
}

#[test]
fn an_idle_room_reads_no_listing_again() {
    let (mut cx, _view) = opened_with(|cx| {
        let _ = cx.host().stand::<::chat::Chat>();
        let _ = cx.host().stand::<::conversations::Conversations>();
    });
    let chat_changes = cx.host().stream::<Changes<::chat::Chat>>();
    let talk = cx
        .host()
        .stream::<Changes<::conversations::Conversations>>();
    let identity = cx.host().stand::<Identity>();
    let owned = cx.host().stream::<Changes<ownership::Ownership>>();
    let agents = cx.host().stream::<Changes<harness::Harness>>();
    let visible = cx.host().stream::<HostVisible>();
    cx.run_until_parked();
    let mut seen = asked(&cx).len();
    let mut height = 10;
    let mut play = |cx: &mut TestAppContext, send: &dyn Fn(u64)| {
        height += 1;
        send(height);
        cx.run_until_parked();
        let all = asked(cx);
        let read = all[seen..].to_vec();
        seen = all.len();
        read
    };
    let other = ::chat::room("random").key();
    let elsewhere = vec![
        conversations::tables::ROOTS.key(&(other.clone(), 0u64)),
        conversations::tables::HEADS.key(&other),
        conversations::tables::MESSAGES.key(&(other.clone(), 0u64)),
        conversations::tables::MESSAGE_IDS.key(&"elsewhere-1".to_owned()),
    ];
    let seated = chat::tables::MEMBERS.key(&("random".to_owned(), Principal::Account(9)));
    let keyed = [
        (
            "a message in another room",
            play(&mut cx, &|h| talk.send(block(h, elsewhere.clone()))),
        ),
        (
            "a message in the open room",
            play(&mut cx, &|h| talk.send(block(h, posted("general")))),
        ),
        (
            "a seat in another room",
            play(&mut cx, &|h| {
                chat_changes.send(block(h, vec![seated.clone()]))
            }),
        ),
        (
            "conversations' re-read word",
            play(&mut cx, &|_| talk.send(None)),
        ),
        (
            "chat's re-read word",
            play(&mut cx, &|_| chat_changes.send(None)),
        ),
    ];
    for (what, read) in keyed {
        assert_eq!(
            listings(&read),
            Vec::<String>::new(),
            "{what} read a listing again: {read:?}"
        );
    }
    let quiet = [
        (
            "conversations naming no key",
            play(&mut cx, &|h| talk.send(block(h, Vec::new()))),
        ),
        (
            "chat naming no key",
            play(&mut cx, &|h| chat_changes.send(block(h, Vec::new()))),
        ),
        (
            "identity moving no answer",
            play(&mut cx, &|_| identity.moved()),
        ),
        (
            "ownership",
            play(&mut cx, &|h| owned.send(block(h, Vec::new()))),
        ),
        (
            "harness",
            play(&mut cx, &|h| agents.send(block(h, Vec::new()))),
        ),
        ("going off screen", play(&mut cx, &|_| visible.send(false))),
    ];
    for (what, read) in quiet {
        assert_eq!(read, Vec::<String>::new(), "{what} read again");
    }
    let back = play(&mut cx, &|_| visible.send(true));
    assert_eq!(
        listings(&back),
        Vec::<String>::new(),
        "back on screen read a listing again: {back:?}"
    );
}
