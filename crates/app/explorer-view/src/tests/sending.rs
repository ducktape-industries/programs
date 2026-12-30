//! An op sent from a program's page: typed or linked in as JSON, hex or base64, read by the
//! program's own schema and words, and submitted to it as exactly those bytes.
use super::*;
use crate::sending::{Spelled, spelled};
use identity::Identity;
use view::methods::{BlobGet, Submit};

pub(super) const SET_MANAGER: &str = r#"{"set_manager":{"account":21,"manager":17}}"#;

fn set_manager() -> identity::Op {
    identity::Op::SetManager {
        account: 21,
        manager: 17,
    }
}

fn leb(mut value: usize, into: &mut Vec<u8>) {
    loop {
        let low = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            into.push(low);
            return;
        }
        into.push(low | 0x80);
    }
}

fn identity_code() -> Vec<u8> {
    let schema = borsh::to_vec(&::program::schema::interface::<Identity>()).unwrap();
    let name = ::program::schema::SECTION;
    let mut section = Vec::new();
    leb(name.len(), &mut section);
    section.extend_from_slice(name.as_bytes());
    section.extend_from_slice(&schema);
    let mut module = ::program::section::MODULE.to_vec();
    module.push(::program::section::CUSTOM);
    leb(section.len(), &mut module);
    module.extend(section);
    module
}

pub(super) fn signed_in(touch: bool) -> (TestAppContext, view::testing::StreamSender<HostRoute>) {
    let mut cx = TestAppContext::new();
    let routes = cx.host().stream::<HostRoute>();
    let session = cx.host().stream::<HostSession>();
    node(&mut cx, Rc::new(RefCell::new(12)));
    respond(&mut cx);
    let code = crate::state::blob_ref(&entry("identity", 0xcd).code);
    cx.host()
        .handle::<BlobGet>(move |id| Ok((id == code).then(identity_code)));
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.open::<Explorer>();
    session.send(Session {
        chain_id: "testkit#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
    }
    (cx, routes)
}

fn linked_and_sent(touch: bool) {
    let (mut cx, routes) = signed_in(touch);
    routes.send(format!("program/identity/send/{SET_MANAGER}"));
    cx.run_until_parked();
    assert!(cx.has_text("Send an op to identity"), "{:?}", cx.texts());
    let said = identity::describe(&set_manager()).title;
    assert!(cx.has_text(&said), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    cx.simulate_click("explorer-send-submit");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        vec![set_manager()]
    );
    assert!(cx.find("explorer-send").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_linked_op_reads_in_its_programs_words_and_sends_as_those_bytes() {
    linked_and_sent(false);
}

#[test]
fn a_linked_op_sends_from_the_phones_sheet() {
    linked_and_sent(true);
}

fn copied_send_link(touch: bool) {
    let (mut cx, routes) = signed_in(touch);
    let copied = Rc::new(RefCell::new(Vec::new()));
    let seen = copied.clone();
    cx.host().handle::<ClipboardWrite>(move |text| {
        seen.borrow_mut().push(text);
        Ok(())
    });
    routes.send("program/identity".into());
    cx.run_until_parked();
    cx.simulate_click("explorer-send-open");
    cx.run_until_parked();
    assert!(cx.find("explorer-send-link").is_none(), "no op, no link");
    if touch {
        cx.assert_steady_sheet("explorer-send-sheet");
    }
    use base64::Engine as _;
    let bytes = abi::encode(&set_manager());
    let spellings = [
        r#"{ "set_manager": { "account": 21, "manager": 17 } }"#.to_owned(),
        abi::hex(&bytes),
    ];
    for (times, spelling) in (1..).zip(&spellings) {
        cx.simulate_input("explorer-send-op", spelling);
        cx.run_until_parked();
        if touch {
            cx.assert_steady_sheet("explorer-send-sheet");
        }
        cx.simulate_click("explorer-send-link");
        cx.run_until_parked();
        assert_eq!(cx.answers(), [(times, "Link copied")]);
    }
    let base = "duck://testkit-0a1b2c3d/explorer/program/identity/send/";
    assert_eq!(
        *copied.borrow(),
        [
            format!(
                "{base}%7B%22set_manager%22%3A%7B%22account%22%3A21%2C%22manager%22%3A17%7D%7D"
            ),
            format!(
                "{base}{}",
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes)
            ),
        ]
    );
    for link in copied.borrow().iter() {
        let tail = ducklink::Link::parse(link).unwrap().tail.join("/");
        routes.send(tail);
        cx.run_until_parked();
        cx.simulate_click("explorer-send-submit");
        cx.run_until_parked();
    }
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        vec![set_manager(), set_manager()]
    );
}

#[test]
fn a_link_whose_base64_would_read_as_hex_spells_the_bytes_in_hex() {
    let (mut cx, routes) = signed_in(false);
    let copied = Rc::new(RefCell::new(Vec::new()));
    let seen = copied.clone();
    cx.host().handle::<ClipboardWrite>(move |text| {
        seen.borrow_mut().push(text);
        Ok(())
    });
    routes.send("program/identity".into());
    cx.run_until_parked();
    cx.simulate_click("explorer-send-open");
    cx.run_until_parked();
    cx.simulate_input("explorer-send-op", "00");
    cx.run_until_parked();
    cx.simulate_click("explorer-send-link");
    cx.run_until_parked();
    let link = copied.borrow()[0].clone();
    assert_eq!(
        link,
        "duck://testkit-0a1b2c3d/explorer/program/identity/send/0x00"
    );
    let tail = ducklink::Link::parse(&link).unwrap().tail;
    assert_eq!(spelled(&tail[3]), Ok(Spelled::Bytes(vec![0])));
}

#[test]
fn an_op_too_long_for_a_route_has_no_link() {
    let (mut cx, routes) = signed_in(false);
    routes.send("program/identity".into());
    cx.run_until_parked();
    cx.simulate_click("explorer-send-open");
    cx.run_until_parked();
    let long = identity::Op::SetStatus {
        account: 15,
        text: Some("a".repeat(300)),
    };
    cx.simulate_input("explorer-send-op", &abi::hex(&abi::encode(&long)));
    cx.run_until_parked();
    assert!(cx.find("explorer-send-submit").is_some());
    assert!(cx.find("explorer-send-link").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_form_copies_a_link_that_opens_it_with_the_same_op() {
    copied_send_link(false);
}

#[test]
fn the_phones_sheet_copies_the_same_link() {
    copied_send_link(true);
}

#[test]
fn a_typed_op_reads_as_hex_or_base64_as_well() {
    use base64::Engine as _;
    let (mut cx, routes) = signed_in(false);
    routes.send("program/identity".into());
    cx.run_until_parked();
    let bytes = abi::encode(&set_manager());
    let spellings = [
        abi::hex(&bytes),
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes),
    ];
    for spelling in spellings {
        cx.simulate_click("explorer-send-open");
        cx.run_until_parked();
        cx.simulate_input("explorer-send-op", &spelling);
        cx.run_until_parked();
        cx.simulate_click("explorer-send-submit");
        cx.run_until_parked();
    }
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        vec![set_manager(), set_manager()]
    );
    assert!(cx.host().requests::<BlobGet>().is_empty());
}

#[test]
fn an_op_that_does_not_fit_names_its_field_and_sends_nothing() {
    let (mut cx, routes) = signed_in(false);
    routes.send(r#"program/identity/send/{"set_manager":{"account":21}}"#.into());
    cx.run_until_parked();
    let named = cx
        .texts()
        .iter()
        .any(|text| text.contains("field manager is missing"));
    assert!(named, "{:?}", cx.texts());
    let Some(view::wire::Node::Container(submit)) = cx.find("explorer-send-submit") else {
        panic!("no Send in {:?}", cx.texts());
    };
    let control = submit.interactivity.as_ref().expect("Send is a control");
    assert!(control.on_click.is_none(), "Send can be pressed");
    assert_eq!(control.aria.disabled, Some(true));
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
}

#[test]
fn an_op_is_told_apart_by_how_it_starts() {
    assert_eq!(spelled("0x0a0b"), Ok(Spelled::Bytes(vec![10, 11])));
    assert_eq!(spelled("0a0b"), Ok(Spelled::Bytes(vec![10, 11])));
    assert_eq!(spelled("CgsM"), Ok(Spelled::Bytes(vec![10, 11, 12])));
    assert_eq!(spelled("-_-_"), Ok(Spelled::Bytes(vec![0xfb, 0xff, 0xbf])));
    assert!(matches!(spelled(" {\"a\": 1} "), Ok(Spelled::Json(_))));
    assert!(spelled("{nope").is_err());
    assert!(spelled("not an op!").is_err());
}

#[test]
fn a_send_link_names_its_program_and_op() {
    use crate::sending::linked;
    assert_eq!(
        linked("program/identity/send/0a0b"),
        Some(("identity".into(), "0a0b".into()))
    );
    assert_eq!(
        linked("program/ducktape-industries/fleet/send"),
        Some(("ducktape-industries/fleet".into(), String::new()))
    );
    assert_eq!(linked("program/identity"), None);
}

#[test]
fn a_sends_answer_is_told_even_when_its_form_has_gone() {
    let (mut cx, routes) = signed_in(false);
    cx.host().never::<Submit<Identity>>();
    routes.send(format!("program/identity/send/{SET_MANAGER}"));
    cx.run_until_parked();
    cx.simulate_click("explorer-send-submit");
    cx.run_until_parked();
    routes.send("program/chat/send".into());
    cx.run_until_parked();
    assert!(cx.has_text("Send an op to chat"), "{:?}", cx.texts());
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    let said = identity::describe(&set_manager()).title;
    assert!(cx.has_text(&format!("Sent: {said}")), "{:?}", cx.texts());
    assert!(cx.has_text("Send an op to chat"), "{:?}", cx.texts());
    assert!(
        cx.find("explorer-send-problem").is_none(),
        "{:?}",
        cx.texts()
    );
}
