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
        ..Default::default()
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
    host.handle::<Query<blobs_role::Contract>>(|_| {
        Ok(blobs_role::Reply::Held(Some(blobs_role::Holding {
            bundle: 1,
            len: 1,
            kind: "artifact".into(),
            since: 1,
        })))
    });
    // Session-only fixtures explicitly refuse the independent directory; an
    // unhandled typed query is a harness error, not a simulated empty village.
    host.refuse::<Query<identity_role::Contract>>(
        "fixture_unavailable",
        "directory not in this fixture",
    );
    host.never::<Query<agents_trait::Asked>>();
    host.never::<Query<rooms_trait::Asked>>();
    door::tests::open_and_run(host);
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
        .handle::<Query<blobs_role::Contract>>(|_| Ok(blobs_role::Reply::Held(None)));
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
        "Town's page could not be opened: this network does not hold it yet. Create an account, \
         and Town puts it there."
    ));
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpPut>().len(), 1);
}

#[test]
fn a_page_that_was_refused_is_asked_for_again_with_a_press() {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    cx.host()
        .refuse::<Query<blobs_role::Contract>>("unavailable", "the node is catching up");
    cx.open::<Town>();
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    assert!(cx.has_text("Town's page could not be opened: the node is catching up"));
    prepare_host(&cx.host());
    cx.simulate_click("town-page-retry");
    cx.run_until_parked();
    assert!(cx.find("town-page-refused").is_none());
    assert!(cx.find("town-phaser").is_some());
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

fn colour_of(page: &str, rule: &str, property: &str) -> [f64; 3] {
    let rule = format!("{rule} {{ ");
    let rule = page.lines().find_map(|line| line.strip_prefix(&rule));
    let rule = rule.unwrap_or_else(|| panic!("no such rule for {property}"));
    let mut values = rule.split("; ").filter_map(|one| one.split_once(": #"));
    let (_, hex) = values
        .find(|(name, _)| *name == property)
        .unwrap_or_else(|| panic!("no {property} in {rule}"));
    [0, 2, 4].map(|at| {
        let part = u8::from_str_radix(&hex[at..at + 2], 16).expect("a colour in hex");
        f64::from(part) / 255.
    })
}

fn stands_out(one: [f64; 3], other: [f64; 3]) -> f64 {
    let light = |colour: [f64; 3]| {
        let [red, green, blue] = colour.map(|part| match part <= 0.04045 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[test]
fn the_pages_words_and_its_held_arrows_stand_out_from_what_they_lie_on() {
    let page = include_str!("../web/index.html");
    let paper = colour_of(page, "#dialogue", "background");
    let hint = stands_out(colour_of(page, "#dialogue small", "color"), paper);
    assert!(hint >= 4.5, "the hint under what is said: {hint}");
    let drawn = colour_of(page, "button", "color");
    for button in ["button", "button:hover"] {
        let words = stands_out(drawn, colour_of(page, button, "background"));
        assert!(words >= 4.5, "the words of a {button}: {words}");
    }
    let held = colour_of(page, "#walkpad button[data-held=\"true\"]", "background");
    let arrow = stands_out(drawn, held);
    assert!(arrow >= 3., "an arrow held: {arrow}");
}

#[test]
fn the_page_says_what_its_connection_tells_it_and_keeps_no_clock() {
    let page = include_str!("../web/game.js");
    for clock in ["setTimeout", "setInterval", "Date.now", "performance.now"] {
        assert!(!page.contains(clock), "{clock}");
    }
}
