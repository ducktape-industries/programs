//! What an op names that a program keeps: a room is called as chat calls it now, and a press opens
//! it beside the request.
use approvals::Approval;
use view::methods::{Changes, Description, LinkPlace, LinkVisit, ProgramDescribe, Value};
use view::prelude::{Query as Asks, Role};
use view::testing::TestAppContext;

use super::{Book, ORTHORY, archive, asked, field, hosting, one, page, press, shows, sign_in};
use crate::Requests;

const BUILDS: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/builds";

fn archiving(n: u64, room: &str) -> Approval {
    asked(n, "Archive a quiet room", one(archive(room, true)))
}

fn said(room: &str) -> String {
    format!("#{room}")
}

fn told(bytes: &[u8]) -> Option<Description> {
    let ::chat::Op::SetChannelArchived { channel_id, .. } = abi::decode(bytes).ok()? else {
        return None;
    };
    let said = said(&channel_id);
    Some(Description {
        title: format!("Archive a channel · {said}"),
        fields: vec![field(
            "channel",
            Value::Item {
                program: ::chat::PROGRAM.into(),
                path: vec![channel_id],
                said,
            },
        )],
    })
}

fn named_by_chat(cx: &TestAppContext, name: fn(&str) -> Option<String>) {
    cx.host().handle::<Asks<::chat::Chat>>(move |query| {
        let ::chat::Query::LinkPreviews(asked) = query else {
            panic!("unexpected chat query: {query:?}");
        };
        let named = |path: Vec<String>| {
            let name = name(&path[0]);
            (path, name)
        };
        let labels = asked.paths.into_iter().map(named).collect();
        Ok(::chat::Reply::LinkPreviews(page(labels)))
    });
}

fn listed(book: &Book, name: fn(&str) -> Option<String>) -> TestAppContext {
    let mut cx = hosting(book);
    cx.host()
        .handle::<ProgramDescribe>(|(_, bytes)| Ok(told(&bytes)));
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    named_by_chat(&cx, name);
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

fn says_id(cx: &TestAppContext, room: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(&said(room)))
}

#[test]
fn a_room_is_called_by_its_name_and_a_press_opens_it() {
    let book = Book::of(vec![archiving(3, "builds")]);
    let mut cx = listed(&book, |_| Some("#Old builds".to_owned()));
    assert!(
        cx.has_text("Archive a channel · channel #Old builds"),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "approval-waiting-3");
    let texts = cx.texts();
    assert!(cx.has_text("Archive a channel"), "{texts:?}");
    assert!(cx.has_text("#Old builds"), "{texts:?}");
    assert!(!says_id(&cx, "builds"), "{texts:?}");
    let item = "approval-item-3-0";
    assert_eq!(cx.interactivity(item).role, Some(Role::Link));
    press(&mut cx, item);
    assert_eq!(cx.host().visited(LinkPlace::Beside), [BUILDS]);
}

#[test]
fn a_room_chat_does_not_name_keeps_the_words_its_op_was_told_in() {
    let book = Book::of(vec![archiving(3, "builds")]);
    let mut cx = listed(&book, |_| None);
    press(&mut cx, "approval-waiting-3");
    assert!(cx.has_text("#builds"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-verb-0"));
}

#[test]
fn a_room_that_was_renamed_is_called_anew_at_the_next_read() {
    let book = Book::of(vec![archiving(3, "builds")]);
    let mut cx = listed(&book, |_| Some("#Old builds".to_owned()));
    named_by_chat(&cx, |_| Some("#Attic".to_owned()));
    book.ask(archiving(4, "releases"));
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    let texts = cx.texts();
    let says = |name: &str| texts.iter().any(|text| text.contains(name));
    assert!(says("#Attic") && !says("#Old builds"), "{texts:?}");
}

#[test]
fn requests_that_differ_in_the_room_alone_are_one_row_that_names_each() {
    let rooms = [(3, "alpha"), (4, "beta"), (5, "gamma")];
    let book = Book::of(rooms.map(|(n, room)| archiving(n, room)).into());
    let mut cx = listed(&book, |id| Some(format!("#{} room", id.to_uppercase())));
    assert!(shows(&cx, "approval-alike-3"), "{:?}", cx.texts());
    let rooms = "#ALPHA room, #BETA room, #GAMMA room";
    assert!(cx.has_text(rooms), "{:?}", cx.texts());
    press(&mut cx, "approval-alike-3");
    for room in ["#ALPHA room", "#BETA room", "#GAMMA room"] {
        assert!(cx.has_text(room), "{room}: {:?}", cx.texts());
    }
}
