use super::*;
use std::{cell::Cell, rc::Rc};
use view::methods::{BlobBody, OpPut, Putting};
use view::testing::{FakeHost, TestAppContext};
pub(super) fn session(account: u64) -> Session {
    Session {
        connected: true,
        chain_id: "duckpond#725bcad1".into(),
        signer: format!("key-{account}"),
        account: Some(account),
        endpoint: "test".into(),
    }
}
pub(super) fn player(account: u64) -> town::Player {
    model::transition(account, None, 0, model::Event::Joined)
        .unwrap()
        .and_then(|write| write.player)
        .unwrap()
}
pub(super) fn reset(players: Vec<town::Player>, tick: u64, at: u64) -> SessionItem {
    SessionItem::Reset {
        tick,
        state: players
            .into_iter()
            .map(|p| SessionEntry {
                key: town::player_key(p.account),
                value: town::encode_player(p).unwrap(),
            })
            .collect(),
        at_micros: at,
    }
}
pub(super) fn prepare_host(host: &FakeHost) {
    host.handle::<HostMethods>(|_| {
        Ok(Hosted {
            level: 26,
            kinds: Vec::new(),
        })
    });
    host.handle::<Query<blobs::Blobs>>(|_| {
        Ok(blobs::Reply::Held(Some(blobs::Holding {
            bundle: 1,
            len: 1,
            kind: "artifact".into(),
            since: 1,
        })))
    });
    // Session-only fixtures explicitly refuse the independent directory; an
    // unhandled typed query is a harness error, not a simulated empty village.
    host.refuse::<Query<identity::Identity>>(
        "fixture_unavailable",
        "directory not in this fixture",
    );
    host.refuse::<Query<harness::Harness>>("fixture_unavailable", "directory not in this fixture");
    let next = Rc::new(Cell::new(0));
    host.handle::<SessionSendInput>(move |_| {
        let seq = next.get();
        next.set(seq + 1);
        Ok(Queued {
            key: vec![7; 32],
            seq,
        })
    });
}
fn on_a_network_with_no_page() -> TestAppContext {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    cx.host()
        .handle::<Query<blobs::Blobs>>(|_| Ok(blobs::Reply::Held(None)));
    let _ = cx.host().stream::<OpPut>();
    cx.open::<Town>();
    cx.host().stream::<HostVisible>().send(true);
    cx
}

#[test]
fn a_network_that_holds_no_page_is_given_this_views_once() {
    let mut cx = on_a_network_with_no_page();
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    let asked = cx.host().requests::<OpPut>();
    let [put] = &asked[..] else {
        panic!("one put: {}", asked.len());
    };
    let [page] = &put.blobs[..] else {
        panic!("one page: {}", put.blobs.len());
    };
    assert_eq!(page.kind, "artifact");
    let BlobBody::Bytes(bytes) = &page.body else {
        panic!("the view carries the page");
    };
    assert!(bytes.starts_with(b"<!doctype html>"));
    assert!(cx.has_text("Connecting to Town…"));
    cx.host()
        .stream::<OpPut>()
        .send(Putting::Held(vec![[7; 32]]));
    cx.run_until_parked();
    assert!(!cx.has_text("Connecting to Town…"));
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpPut>().len(), 1);
}

#[test]
fn someone_signed_out_is_told_why_there_is_no_page_yet() {
    let mut cx = on_a_network_with_no_page();
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session(98)
    });
    cx.run_until_parked();
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert!(cx.has_text(
        "Town's page could not be opened: this network does not hold it yet. Sign in, and Town \
         puts it there."
    ));
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpPut>().len(), 1);
}

/// Seat agents at chosen feet, as assemble_village seats the live roster.
pub(super) fn residents_at(cx: &mut TestAppContext, town: &Entity<Town>, at: &[(u64, i32, i32)]) {
    cx.update(town, |this, _, cx| {
        this.runtime.stay.residents = at
            .iter()
            .map(|&(account, x, y)| village_ui::Resident {
                key: village::Key::Agent(account),
                feet: village::Point::new(x, y),
                name: format!("agent · #{account}"),
            })
            .collect();
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn someone_who_does_not_see_the_field_is_told_what_it_is_and_the_way_to_an_agent() {
    let page = include_str!("../web/index.html");
    let field = page.lines().find(|line| line.contains("id=\"game\""));
    let field = field.expect("the field");
    for said in [
        "role=\"application\" tabindex=\"0\"",
        "aria-label=\"A village walked by eye. ",
    ] {
        assert!(field.contains(said), "{said}");
    }
    assert!(page.contains("<div id=\"told\" role=\"status\">"));
    assert!(include_str!("../web/game.js").contains("Nearest agent: "));
}

#[test]
fn the_page_says_what_its_connection_tells_it_and_keeps_no_clock() {
    let page = include_str!("../web/game.js");
    for clock in ["setTimeout", "setInterval", "Date.now", "performance.now"] {
        assert!(!page.contains(clock), "{clock}");
    }
}
