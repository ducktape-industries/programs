//! A host older than the explorer's ranges: it refuses `chain.facts` and `chain.txs`, and the
//! explorer reads the same lists from whole blocks (`chain.blocks`).
use super::*;
use view::methods::{BlockList, BlockPage};

fn held() -> Vec<Block> {
    let mut blocks = chain(12);
    blocks.last_mut().unwrap().txs = (0..3)
        .map(|_| tx(0, ADA, "chat", post("design", "on an older host")))
        .collect();
    blocks
}

fn sparse() -> Vec<Block> {
    let mut blocks = chain(60);
    for block in &mut blocks {
        block.txs.clear();
    }
    blocks[3].txs = (0..2)
        .map(|seed| tx(seed, ADA, "chat", post("design", "far below")))
        .collect();
    blocks
}

fn older_host(cx: &mut TestAppContext, tip: u64, held: fn() -> Vec<Block>) {
    node(cx, Rc::new(RefCell::new(tip)));
    index(cx, held);
    serve(cx, held);
    let host = cx.host();
    let unknown = view::methods::refusal::UNKNOWN_REQUEST;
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
    let mut cx = TestAppContext::new();
    older_host(&mut cx, 12, held);
    cx.open::<Explorer>();
    cx.run_until_parked();
    assert!(cx.find("explorer-block-12").is_some());
    cx.simulate_click("explorer-block-12");
    cx.run_until_parked();
    for position in 0..3 {
        let row = format!("explorer-tx-12-{position}");
        assert!(cx.find(&row).is_some(), "{row}");
    }
    assert!(!cx.host().requests::<ChainBlocks>().is_empty());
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
