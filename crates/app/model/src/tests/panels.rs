//! What is left of the accounts, as a phone shows it.
use super::availability::{report, status_row, window};
use super::*;
use notifier_trait::{Panel, PanelFrame, PanelMark, PanelPiece, PanelsFor};

fn panels(chain: &MockChain) -> Vec<Panel> {
    let of = PanelsFor {
        account: 1,
        rows: 3,
    };
    let asked = chain.query_as(Origin::Root, PROGRAM, &Query::Panels(of));
    let Reply::Panels(made) = asked.unwrap() else {
        panic!("Panels answers panels");
    };
    made.iter().map(|panel| panel.read().unwrap()).collect()
}

fn pieces(piece: PanelPiece) -> Vec<PanelPiece> {
    let held = match &piece {
        PanelPiece::Group(group) => group.of.clone(),
        PanelPiece::Ring { of, .. } => of.iter().cloned().collect(),
        PanelPiece::Fits(of) => of.iter().take(1).cloned().collect(),
        _ => Vec::new(),
    };
    let held = held.iter().flat_map(|held| pieces(held.read().unwrap()));
    let held: Vec<PanelPiece> = held.collect();
    [piece].into_iter().chain(held).collect()
}

fn drawn(panel: &Panel, frame: PanelFrame) -> Vec<PanelPiece> {
    let mut drawn = panel.drawn.0.iter().map(|drawn| drawn.read().unwrap());
    let drawn = drawn.find(|drawn| drawn.frame == frame).unwrap();
    pieces(drawn.piece.read().unwrap())
}

#[test]
fn pressing_the_accounts_on_a_phone_opens_their_tab_in_agents() {
    let roles = MockHost::roles_with(agents_trait::NAME, harness_contract::PROGRAM);
    let roles = MockHost::roles_and(roles, harness_provider_trait::NAME, PROGRAM);
    let tab = ducklink::path(harness_contract::PROGRAM, &["accounts"]);
    let own = ducklink::path(PROGRAM, &[]);
    for (offered, link) in [(true, tab), (false, own)] {
        let chain = with_agents(roles.clone(), offered);
        say(&chain, OWNER_KEY, NODE, "a");
        let panel = panels(&chain).remove(0);
        assert_eq!(panel.link, link);
    }
}

#[test]
fn what_is_left_is_drawn_for_every_size_and_an_empty_account_says_when_it_is_full() {
    let chain = chain();
    assert!(panels(&chain).is_empty());
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    let unread = panels(&chain).remove(0);
    assert_eq!(unread.link, ducklink::path(PROGRAM, &[]));
    assert!(unread.drawn.0.is_empty(), "no provider has said yet");
    chain.at(2, 10);
    report(&chain, NODE, "a", vec![window("five_hour", 1_000_000, 30)]);
    report(&chain, OTHER, "b", vec![window("five_hour", 250_000, 90)]);
    let panel = panels(&chain).remove(0);
    assert_eq!(panel.count.as_deref(), Some("1/2"));
    let rows = panel.rows.iter().map(|row| row.read().unwrap());
    let rows = rows.map(|row| (row.text, row.mark, row.line.0, row.at.0));
    let row = |name: &str, mark, left: &str, fills| (name.into(), mark, left.into(), Some(fills));
    let expected = [
        row("b", PanelMark::Works, "75%", 90),
        row("a", PanelMark::Waits, "0%", 30),
    ];
    assert_eq!(rows.collect::<Vec<_>>(), expected);
    assert_eq!(panel.drawn.0.len(), 6);
    let small = drawn(&panel, PanelFrame::Small);
    let average = small.iter().find_map(|piece| match piece {
        PanelPiece::Ring { part, .. } => Some(*part),
        _ => None,
    });
    assert_eq!(average, Some(375_000));
    let large = drawn(&panel, PanelFrame::Large).into_iter();
    let bars = large.clone().filter_map(|piece| match piece {
        PanelPiece::Bar { part, .. } => Some(part),
        _ => None,
    });
    assert_eq!(bars.collect::<Vec<_>>(), [750_000, 0]);
    let fills = large.filter_map(|piece| match piece {
        PanelPiece::Time { at, .. } => Some(at),
        _ => None,
    });
    assert_eq!(fills.collect::<Vec<_>>(), [90, 30]);
}

#[test]
fn an_account_in_short_says_since_when_the_oldest_answer_of_it_is_open() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let open_since = || {
        let page = PageRequest::default();
        let asked = chain.query(PROGRAM, &Query::InShort { page });
        let Reply::InShort(accounts) = asked.unwrap() else {
            panic!("InShort answers the accounts in short");
        };
        let account = accounts.items[0].read().unwrap();
        account.open_since.0
    };
    let ends = |call| {
        let done = Report::Answer(Answer::Output(b"turned".to_vec()), evidence(Use::Completed));
        node_says(&chain, NODE, &on_attempt(&chain, call, done)).unwrap();
    };
    assert_eq!(open_since(), None);
    for (height, time) in [(2, 10), (3, 20), (4, 30)] {
        chain.at(height, time);
        ask(&chain, HARNESS, None);
    }
    assert_eq!(open_since(), Some(10));
    ends(2);
    assert_eq!(open_since(), Some(10), "a later one ended");
    chain.at(5, 40);
    let lost = Report::Answer(Answer::Lost("restarted".into()), evidence(Use::None));
    node_says(&chain, NODE, &on_attempt(&chain, 1, lost)).unwrap();
    assert_eq!(
        open_since(),
        Some(30),
        "one given out again is open since then, and hides none that is older"
    );
    ends(3);
    assert_eq!(open_since(), Some(40));
    chain.at(6, 50);
    ends(1);
    assert_eq!(open_since(), None);
}

#[test]
fn an_account_in_short_says_how_much_is_used_of_the_window_it_runs_out_of_first() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    chain.at(2, 10);
    let of_five_hours = |used, reset| window("five_hour", used, reset);
    report(&chain, NODE, "a", vec![of_five_hours(1_000_000, 30)]);
    let of_a_week = window("seven_day", 600_000, 90);
    report(
        &chain,
        OTHER,
        "b",
        vec![of_five_hours(250_000, 40), of_a_week],
    );
    let page = PageRequest::default();
    let asked = chain.query(PROGRAM, &Query::InShort { page });
    let Reply::InShort(accounts) = asked.unwrap() else {
        panic!("InShort answers the accounts in short");
    };
    let accounts = accounts.items.iter().map(|account| account.read().unwrap());
    let said: Vec<_> = accounts
        .map(|account| (account.account, account.state, account.used, account.fills))
        .collect();
    let expected = [
        (
            "anthropic/a".to_owned(),
            Standing::Full,
            Some(1_000_000),
            Some(30),
        ),
        (
            "anthropic/b".to_owned(),
            Standing::Ready,
            Some(600_000),
            Some(90),
        ),
    ];
    assert_eq!(said, expected);
}

#[test]
fn what_is_left_is_asked_again_as_a_window_says_otherwise_and_not_at_each_answer() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    chain.at(2, 10);
    let of_five_hours = |used| vec![window("five_hour", used, 90)];
    report(&chain, NODE, "a", of_five_hours(250_000));
    let (_, standing) = chain.stand(|| panels(&chain));
    let answered = |id: u64, windows: Vec<UsageWindow>| {
        let deliver = id.to_be_bytes().to_vec();
        request(&chain, HARNESS, None, Delivery::Events { deliver }, None);
        let end = Report::End {
            events: 0,
            end: End::Complete(answered_with(200)),
            evidence: Evidence {
                windows,
                ..evidence(Use::Completed)
            },
        };
        chain.at(2 + id, 10);
        node_says(&chain, NODE, &on_attempt(&chain, id, end)).unwrap();
    };
    answered(1, of_five_hours(250_000));
    answered(2, Vec::new());
    assert_eq!(status_row(&chain).observations.successful_uses, 2);
    let moved = chain.moved(&standing);
    assert!(moved.is_empty(), "each answer said the same: {moved:?}");
    answered(3, of_five_hours(260_000));
    assert!(!chain.moved(&standing).is_empty());
}
