//! What an op names that a program keeps: a room is called as chat calls it now, and as its signer
//! read it once the request is signed. A press opens it beside the request.
use approvals::{Approval, Called, Op};
use view::host::Error;
use view::methods::{
    Changes, Description, LinkPlace, LinkVisit, NamedSubmit, OpBulk, ProgramDescribe, Submitted,
    Value,
};
use view::prelude::{Query as Asks, Role};
use view::testing::TestAppContext;

use super::{
    Book, EDDY, ORTHORY, account, archive, asked, field, hosting, one, page, press, shows, sign_in,
};
use crate::Requests;

const BUILDS: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/builds";

pub(super) fn archiving(n: u64, room: &str) -> Approval {
    asked(n, "Archive a quiet room", one(archive(room, true)))
}

fn said(room: &str) -> String {
    format!("#{room}")
}

pub(super) fn told(bytes: &[u8]) -> Option<Description> {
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

pub(super) fn named_by_chat(cx: &TestAppContext, name: fn(&str) -> Option<String>) {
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
    lists(&mut cx);
    cx
}

fn lists(cx: &mut TestAppContext) {
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(cx, ORTHORY);
    cx.run_until_parked();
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

const HISTORY: &str = "approval-tab-history";
const SIGNED: &str = "approval-answered-3-at-43";

fn room_called(name: &str) -> Vec<Called> {
    vec![Called {
        program: ::chat::PROGRAM.into(),
        path: vec!["builds".into()],
        name: name.into(),
    }]
}

pub(super) fn recorded(body: &[u8]) -> Op {
    abi::decode(body).expect("an op of approvals")
}

fn says(cx: &TestAppContext, name: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(name))
}

#[test]
fn a_signed_request_calls_a_room_as_its_signer_read_it() {
    let book = Book::of(vec![archiving(3, "builds")]);
    let mut cx = listed(&book, |_| Some("#Old builds".to_owned()));
    press(&mut cx, "approval-waiting-3");
    named_by_chat(&cx, |_| Some("#Attic".to_owned()));
    press(&mut cx, "approval-verb-0");
    let sent = cx.host().requests::<OpBulk>().remove(0);
    let called = room_called("#Old builds");
    assert_eq!(recorded(&sent[1].body), Op::RanAs { n: 3, called });
    assert!(shows(&cx, "approval-signature"), "{:?}", cx.texts());
    assert!(says(&cx, "#Old builds") && !says(&cx, "#Attic"));
    let mut later = listed(&book, |_| Some("#Attic".to_owned()));
    press(&mut later, HISTORY);
    press(&mut later, SIGNED);
    assert!(shows(&later, "approval-signature"), "{:?}", later.texts());
    assert!(says(&later, "#Old builds") && !says(&later, "#Attic"));
}

#[test]
fn a_record_sent_after_its_op_ran_calls_a_room_as_it_was_before() {
    let book = Book::of(vec![archiving(3, "builds")]);
    book.refuse(3, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = listed(&book, |_| Some("#Old builds".to_owned()));
    press(&mut cx, "approval-waiting-3");
    named_by_chat(&cx, |_| Some("#Attic".to_owned()));
    cx.host().handle::<NamedSubmit>(|call| {
        Ok(match call.target == approvals::PROGRAM {
            true => Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: Error::new("unavailable", "the node is restarting"),
            },
            false => view::testing::applied(Vec::new()),
        })
    });
    press(&mut cx, "approval-verb-0");
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    assert!(says(&cx, "#Attic"), "{:?}", cx.texts());
    press(&mut cx, "approval-verb-0");
    let last = cx.host().requests::<NamedSubmit>().pop();
    let called = room_called("#Old builds");
    let last = last.map(|call| recorded(&call.body));
    assert_eq!(last, Some(Op::RanAs { n: 3, called }));
}

fn eddy_as(number: u64, name: &str) -> Option<identity::Account> {
    let mut account = account(number)?;
    if number == EDDY {
        account.card.name = name.into();
    }
    Some(account)
}

fn naming_eddy(book: &Book, name: &'static str) -> TestAppContext {
    let mut cx = hosting(book);
    cx.host().handle::<ProgramDescribe>(|_| {
        Ok(Some(Description {
            title: "Let someone in".into(),
            fields: vec![field("who", Value::Account(EDDY))],
        }))
    });
    cx.host()
        .handle::<Asks<identity::Identity>>(move |query| match query {
            identity::Query::Guards { .. } => Ok(identity::Reply::Guards(page(Vec::new()))),
            identity::Query::Faces { accounts } => Ok(identity::Reply::Faces(
                (accounts.into_iter())
                    .map(|number| eddy_as(number, name).map(|account| account.face().into()))
                    .collect(),
            )),
            other => panic!("unexpected identity query: {other:?}"),
        });
    lists(&mut cx);
    cx
}

#[test]
fn a_signed_request_calls_an_account_as_its_signer_read_it() {
    let book = Book::of(vec![archiving(3, "builds")]);
    let mut cx = naming_eddy(&book, "eddy");
    press(&mut cx, "approval-waiting-3");
    press(&mut cx, "approval-verb-0");
    let eddy = Called {
        program: identity::PROGRAM.into(),
        path: vec![EDDY.to_string()],
        name: "eddy".into(),
    };
    assert_eq!(book.called.borrow().get(&3), Some(&vec![eddy]));
    let mut later = naming_eddy(&book, "edward");
    press(&mut later, HISTORY);
    press(&mut later, SIGNED);
    assert!(shows(&later, "approval-signature"), "{:?}", later.texts());
    assert!(says(&later, "eddy") && !says(&later, "edward"));
}
