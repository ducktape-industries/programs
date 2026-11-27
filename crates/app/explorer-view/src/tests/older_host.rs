//! A host older than the explorer's ranges: it refuses `chain.facts` and `chain.txs`, and the
//! explorer reads the same lists from whole blocks (`chain.blocks`).
use super::*;
use view::methods::{BlockList, BlockPage, HostMethods, Hosted, Method};

const OLDER: &str = "This app is older than this view. Update the app to see everything.";

fn held() -> Vec<Block> {
    let mut blocks = chain(12);
    blocks.last_mut().unwrap().txs = (0..3)
        .map(|_| tx(0, ADA, "chat", renamed("design", "on an older host")))
        .collect();
    blocks
}

fn sparse() -> Vec<Block> {
    let mut blocks = chain(60);
    for block in &mut blocks {
        block.txs.clear();
    }
    blocks[3].txs = (0..2)
        .map(|seed| tx(seed, ADA, "chat", renamed("design", "far below")))
        .collect();
    blocks
}

fn older_host(cx: &mut TestAppContext, tip: u64, held: fn() -> Vec<Block>) {
    node(cx, Rc::new(RefCell::new(tip)));
    index(cx, held);
    serve(cx, held);
    let host = cx.host();
    let unknown = view::methods::refusal::UNKNOWN_REQUEST;
    let older: Vec<String> = view::methods::ALL
        .iter()
        .filter(|kind| ![ChainFacts::KIND, ChainTxs::KIND].contains(*kind))
        .map(|kind| (*kind).to_owned())
        .collect();
    host.handle::<HostMethods>(move |()| {
        Ok(Hosted {
            level: view::wire::WIRE_LEVEL - 1,
            kinds: older.clone(),
        })
    });
    host.refuse::<ChainFacts>(unknown, "no such method");
    host.refuse::<ChainTxs>(unknown, "no such method");
    host.handle::<ChainBlocks>(move |page: BlockPage| {
        let below = page.before.unwrap_or(u64::MAX);
        let blocks = held()
            .into_iter()
            .rev()
            .filter(|block| block.height < below)
            .take(page.limit as usize)
            .collect();
        Ok(BlockList {
            blocks,
            listed_from: Some(0),
        })
    });
}

#[test]
fn an_older_host_shows_the_window_and_a_blocks_transactions_from_whole_blocks() {
    for touch in [false, true] {
        an_older_host_opens_a_block(touch);
    }
}

fn an_older_host_opens_a_block(touch: bool) {
    let mut cx = TestAppContext::new();
    older_host(&mut cx, 12, held);
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    assert!(cx.find("explorer-block-12").is_some());
    cx.simulate_click("explorer-block-12");
    cx.run_until_parked();
    for position in 0..3 {
        let row = format!("explorer-tx-12-{position}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
    assert!(!cx.host().requests::<ChainBlocks>().is_empty());
    assert!(cx.host().requests::<ChainFacts>().is_empty());
    assert!(cx.host().requests::<ChainTxs>().is_empty());
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
}

#[test]
fn a_host_that_says_nothing_of_what_it_answers_falls_back_when_it_refuses_a_range() {
    let mut cx = TestAppContext::new();
    older_host(&mut cx, 12, held);
    cx.host().refuse::<HostMethods>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.methods`",
    );
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-block-12");
    cx.run_until_parked();
    for position in 0..3 {
        let row = format!("explorer-tx-12-{position}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
    assert!(!cx.host().requests::<ChainFacts>().is_empty());
}

#[test]
fn an_older_host_pages_a_programs_sparse_transactions_down_to_the_block_that_holds_them() {
    let mut cx = TestAppContext::new();
    older_host(&mut cx, 60, sparse);
    cx.open::<Explorer>();
    cx.run_until_parked();
    for key in [
        "explorer-tab-programs",
        "explorer-program-chat",
        "explorer-program-txs",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    for position in 0..2 {
        let row = format!("explorer-tx-3-{position}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
}
