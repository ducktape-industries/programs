//! The door's own decisions: forms and links read and written, the address a
//! request names, the confirm code, and an answer framed as halo's door reads it.
use abi::role::halo::{Class, Event, HttpAnswer, HttpAsked, Lane, QUERY, SUBMIT};
use connect::LANE;
use program::MockHost;
use serde_json::json;

use crate::oauth::{confirm_code, drawn, sent_back};
use crate::wire::{Answer, Asked, decoded, encoded, escaped, framed};

#[test]
fn a_form_reads_back_what_was_encoded() {
    let value = "Eddy's agent & co/1+1=2 é";
    let form = format!("name={}&empty=&bare", encoded(value));
    let read = vec![
        ("name".to_owned(), value.to_owned()),
        ("empty".to_owned(), String::new()),
        ("bare".to_owned(), String::new()),
    ];
    assert_eq!(decoded(&form), read);
    let loose = vec![("a b".to_owned(), "+%zz".to_owned())];
    assert_eq!(decoded("a+b=%2B%zz"), loose);
}

fn door(headers: &[(&str, &str)]) -> Asked {
    let asked = HttpAsked {
        method: "get".into(),
        path: "/mcp".into(),
        query: "state=a%20b".into(),
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
            .collect(),
    };
    Asked::of(&asked, Vec::new())
}

#[test]
fn the_door_is_named_by_the_address_the_request_came_to() {
    let lane = "/v1/lane/ducktape-industries/connect/mcp/http";
    let public = door(&[("host", "pond.example.org")]);
    assert_eq!(public.base(), format!("https://pond.example.org{lane}"));
    assert_eq!(
        (public.method.as_str(), public.query[0].1.as_str()),
        ("GET", "a b")
    );
    let tunnelled = door(&[
        ("Host", "127.0.0.1:9100"),
        ("X-Forwarded-Host", "pond.example.org"),
        ("X-Forwarded-Proto", "https"),
    ]);
    assert_eq!(tunnelled.base(), format!("https://pond.example.org{lane}"));
}

#[test]
fn a_client_is_sent_back_with_only_what_it_has() {
    let back = sent_back(
        "https://claude.ai/cb?x=1",
        &[("code", "1.ab"), ("state", "")],
    );
    assert_eq!(back, "https://claude.ai/cb?x=1&code=1.ab");
    let denied = sent_back(
        "https://chatgpt.com/cb",
        &[("error", "access_denied"), ("state", "s 1")],
    );
    assert_eq!(
        denied,
        "https://chatgpt.com/cb?error=access_denied&state=s%201"
    );
}

#[test]
fn the_confirm_code_is_six_digits_of_fresh_randomness() {
    assert_eq!(confirm_code("0001e240ffff"), "123456");
    assert_eq!(confirm_code("000f4240ffff"), "000000");
}

#[test]
fn a_page_sent_again_draws_what_it_drew_and_a_changed_one_does_not() {
    let sent = |page: &str| vec![("page".to_owned(), page.to_owned())];
    let code = drawn(&[7; 32], "code", &sent("a1"));
    assert_eq!(code, drawn(&[7; 32], "code", &sent("a1")));
    assert_ne!(code, drawn(&[7; 32], "code", &sent("a2")));
    assert_ne!(code, drawn(&[7; 32], "confirm", &sent("a1")));
    assert_ne!(code, drawn(&[8; 32], "code", &sent("a1")));
}

#[test]
fn a_page_shows_no_markup_a_client_named() {
    assert_eq!(
        escaped("<b>\"Duet\" & 'co'</b>"),
        "&lt;b&gt;&quot;Duet&quot; &amp; &#39;co&#39;&lt;/b&gt;"
    );
}

#[test]
fn an_answer_is_framed_as_the_door_reads_it() {
    let bytes = framed(Answer::json(201, &json!({ "ok": true })).with("cache-control", "no-store"));
    let length = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let head: HttpAnswer = abi::decode(&bytes[4..4 + length]).unwrap();
    assert_eq!(head.status, 201);
    let named: Vec<&str> = head.headers.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(named, ["content-type", "cache-control"]);
    assert_eq!(&bytes[4 + length..], br#"{"ok":true}"#);
}

fn listed(name: &str) -> Lane {
    Lane {
        name: name.into(),
        id: 3,
        cap: Class::Client,
        enabled: true,
        pinned: false,
        since: 1,
    }
}

fn sent_on_loading(lane: Option<Lane>) -> Vec<Vec<u8>> {
    let placed = Event::Placed { id: 4 };
    let (ran, calls) = MockHost::default().run_placed::<crate::Door>(&placed, |call| {
        Ok(match call.target.as_str() {
            QUERY => abi::encode(&halo_contract::Reply::Lane(lane.clone())),
            _ => Vec::new(),
        })
    });
    ran.unwrap();
    (calls.into_iter())
        .filter(|call| call.target == SUBMIT)
        .map(|call| call.payload)
        .collect()
}

#[test]
fn a_door_that_loads_where_halo_lists_no_lane_for_it_has_connect_open_one() {
    let open = (
        connect::PROGRAM.to_owned(),
        abi::encode(&connect::Op::OpenLanes),
    );
    assert_eq!(sent_on_loading(None), [abi::encode(&open)]);
    assert!(sent_on_loading(Some(listed(LANE))).is_empty());
}
