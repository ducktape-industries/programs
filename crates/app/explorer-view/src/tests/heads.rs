//! What a new head does to the page on show: it is read and drawn where the page tells of the
//! chain, and does nothing where no word of the page moved.
use super::access::{seated, waiting};
use super::*;

fn draws(cx: &mut TestAppContext, height: u64, time: u64) -> u64 {
    let before = cx.renders();
    cx.host().stream::<ChainHeads>().send(Head {
        height,
        time,
        id: [(height as u8).wrapping_add(100); 32],
    });
    cx.run_until_parked();
    cx.renders() - before
}

#[test]
fn a_head_neither_reads_nor_draws_a_page_that_tells_nothing_of_the_chain() {
    let (mut cx, tip) = ready();
    let asked = cx.host().requests::<ChainFacts>().len();
    let mut height = 12;
    for tab in ["explorer-tab-accounts", "explorer-tab-programs"] {
        cx.simulate_click(tab);
        cx.run_until_parked();
        for _ in 0..2 {
            height += 1;
            *tip.borrow_mut() = height;
            assert_eq!(draws(&mut cx, height, T0 + height * 1000), 0, "{tab}");
        }
    }
    assert_eq!(cx.host().requests::<ChainFacts>().len(), asked);
    cx.simulate_click("explorer-tab-overview");
    cx.run_until_parked();
    assert!(cx.has_text("16"), "{:?}", cx.texts());
    *tip.borrow_mut() = 17;
    assert!(draws(&mut cx, 17, T0 + 17_000) > 0);
    assert!(cx.has_text("17"), "{:?}", cx.texts());
}

#[test]
fn the_chain_is_read_only_while_something_draws_the_page() {
    let (mut cx, tip) = ready();
    let read = |cx: &TestAppContext| {
        let facts = cx.host().requests::<ChainFacts>().len();
        (cx.host().requests::<ChainStatus>().len(), facts)
    };
    let before = read(&cx);
    cx.simulate_drawn(false);
    *tip.borrow_mut() = 13;
    draws(&mut cx, 13, T0 + 13_000);
    assert_eq!(read(&cx), before);
    *tip.borrow_mut() = 15;
    cx.simulate_drawn(true);
    cx.run_until_parked();
    assert!(cx.has_text("15"), "{:?}", cx.texts());
    *tip.borrow_mut() = 16;
    draws(&mut cx, 16, T0 + 16_000);
    assert!(cx.has_text("16"), "{:?}", cx.texts());
}

#[test]
fn a_transactions_page_is_drawn_again_only_as_its_age_reads_otherwise() {
    const HOUR: u64 = 3_600_000;
    let (mut cx, _) = ready();
    cx.simulate_click("explorer-tx-11-0");
    cx.run_until_parked();
    let at = T0 + 11_000;
    assert_eq!(draws(&mut cx, 13, at + 2 * HOUR), 1);
    assert!(cx.has_text("2h ago"), "{:?}", cx.texts());
    assert_eq!(draws(&mut cx, 14, at + 2 * HOUR + 1000), 0);
    assert_eq!(draws(&mut cx, 15, at + 3 * HOUR), 1);
    assert!(cx.has_text("3h ago"), "{:?}", cx.texts());
}

#[test]
fn an_accounts_page_is_drawn_again_only_as_an_age_or_its_day_reads_otherwise() {
    const DAY: u64 = 24 * 3_600_000;
    let (mut cx, _) = ready();
    cx.simulate_click("explorer-tab-accounts");
    cx.run_until_parked();
    cx.simulate_click("explorer-account-3");
    cx.run_until_parked();
    assert!(draws(&mut cx, 13, T0 + 40 * DAY) > 0);
    assert_eq!(draws(&mut cx, 14, T0 + 40 * DAY + 1000), 0);
    assert!(draws(&mut cx, 15, T0 + 41 * DAY) > 0);
}

#[test]
fn a_change_an_account_scheduled_counts_down_while_programs_is_open() {
    let (mut cx, _) = seated(Some(6), [0x66; 32], false, waiting(), Vec::new(), 1000);
    assert!(
        cx.has_text("validators can cancel for 12 min"),
        "{:?}",
        cx.texts()
    );
    draws(&mut cx, 112, T0 + 112_000);
    assert!(
        cx.has_text("validators can cancel for 10 min"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_block_moves_each_devices_age_in_its_own_row() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let signed_from_both = || {
        let mut blocks = chain(12);
        let op = renamed("design", "from the phone");
        blocks[5].txs.push(tx(0xd4, ADAS_PHONE, "chat", op));
        blocks
    };
    index(&cx, signed_from_both);
    serve(&cx, signed_from_both);
    accounts(&cx, vec![ada_with_a_phone(), scout(), forge(), gone()]);
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_input("explorer-search", "ada");
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    let ages = |cx: &TestAppContext| {
        let mut texts = cx.texts();
        texts.retain(|text| text.starts_with("last used"));
        texts
    };
    assert_eq!(ages(&cx), ["last used 1s ago", "last used 7s ago"]);
    draws(&mut cx, 13, T0 + 13_000);
    assert_eq!(ages(&cx), ["last used 2s ago", "last used 8s ago"]);
}

#[test]
fn the_epoch_counts_on_past_the_one_it_was_read_in() {
    let (mut cx, tip) = ready();
    let left = |cx: &TestAppContext| {
        let texts = cx.texts();
        let left = texts.iter().find(|text| text.starts_with("Next in"));
        left.cloned().unwrap_or_else(|| panic!("{texts:?}"))
    };
    let was = left(&cx);
    for height in [18, 19, 23, 32] {
        *tip.borrow_mut() = height;
        draws(&mut cx, height, T0 + height * 1000);
        let says = left(&cx);
        assert!(
            !says.contains(" 0 "),
            "at block {height}: {says}, was {was}"
        );
    }
}
