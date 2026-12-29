//! What outlives the blocks a node keeps: an account's rows open on what activity recorded, and
//! the count of what an account sent one program opens those, however far under the others.
use super::phone::{click, opened_over, shows};
use super::*;

fn opened(path: &str, touch: bool, prepare: impl FnOnce(&TestAppContext)) -> TestAppContext {
    if touch {
        return opened_over(path, prepare);
    }
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    prepare(&cx);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send(path.to_owned());
    cx.run_until_parked();
    cx
}

fn keeps_only_the_newest(cx: &TestAppContext) {
    cx.host().handle::<ChainFacts>(|ask| {
        let mut listed = rig::facts_page(&chain(12), &ask);
        listed.blocks.retain(|block| block.height >= 12);
        listed.listed_from = Some(12);
        Ok(listed)
    });
    cx.host().handle::<ChainBlock>(|_| Ok(None));
    cx.host().handle::<ChainTx>(|_| Ok(None));
}

#[test]
fn an_accounts_row_whose_block_is_gone_opens_what_is_kept_of_it() {
    for touch in [false, true] {
        let mut cx = opened("account/3", touch, keeps_only_the_newest);
        click(&mut cx, "explorer-tx-11-0");
        for said in ["Used chat", "Accepted", "Ada", "chat", "11"] {
            shows(&cx, said);
        }
        shows(&cx, say!(older_transaction_is_kept_as));
        assert!(cx.find("explorer-no-tx").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_link_to_a_transaction_older_than_the_nodes_blocks_says_it_is_kept_no_longer() {
    for path in ["tx/11/0", "account/5/tx/11/0"] {
        for touch in [false, true] {
            let cx = opened(path, touch, keeps_only_the_newest);
            shows(&cx, say!(transaction_no_longer_kept));
            shows(&cx, &crate::words::unindexed(12));
            assert!(!cx.has_text(say!(transaction_not_found)), "{path}");
        }
    }
}

#[test]
fn a_transaction_whose_record_is_refused_says_why_and_asks_again() {
    for touch in [false, true] {
        let mut cx = opened("account/3/tx/11/0", touch, |cx| {
            keeps_only_the_newest(cx);
            cx.host()
                .refuse::<Query<Activity>>("wrong_state", "The records are being moved");
        });
        shows(&cx, "The records are being moved");
        assert!(!cx.has_text(say!(transaction_no_longer_kept)));
        index(&cx, || chain(12));
        click(&mut cx, "explorer-retry");
        shows(&cx, say!(older_transaction_is_kept_as));
    }
}

fn one_to_chat_among_many() -> Vec<Block> {
    let mut blocks = chain(12);
    let to_identity = |seed: u8| tx(seed, ADA, "identity", Vec::new());
    blocks[0].txs = (0..60).map(to_identity).collect();
    blocks[1].txs = vec![tx(100, ADA, "chat", renamed("design", "first"))];
    blocks[11].txs = Vec::new();
    blocks[12].txs = (110..180).map(to_identity).collect();
    blocks
}

#[test]
fn a_count_opens_what_it_counted_however_far_under_the_others() {
    for touch in [false, true] {
        let mut cx = opened("account/3", touch, |cx| {
            index(cx, one_to_chat_among_many);
            serve(cx, one_to_chat_among_many);
        });
        click(&mut cx, "explorer-used-chat");
        assert!(cx.find("explorer-tx-1-0").is_some(), "{:?}", cx.texts());
        assert!(cx.find("explorer-tx-12-0").is_none(), "{:?}", cx.texts());
        assert!(
            cx.reading().is_empty(),
            "it was counted: {:?}",
            cx.reading()
        );
        let asked = cx.host().requests::<Query<Activity>>().into_iter();
        let asked = asked.filter(|query| matches!(query, activity::Query::SentTo { .. }));
        assert_eq!(asked.count(), 1);
        click(&mut cx, "explorer-tx-1-0");
        shows(&cx, "Ada");
    }
}

#[test]
fn a_program_an_account_sent_nothing_says_so() {
    for touch in [false, true] {
        let cx = opened("account/5/to/chat", touch, |_| ());
        shows(&cx, say!(no_activity_recorded));
        assert!(cx.reading().is_empty(), "{:?}", cx.reading());
    }
}

#[test]
fn a_phones_row_of_an_op_nothing_describes_says_its_program_once() {
    let cx = opened("", true, |_| ());
    let texts = cx.texts();
    let named = texts.iter().filter(|text| text.contains("mystery"));
    assert_eq!(named.count(), 1, "{texts:?}");
    shows(&cx, "4 bytes");
}
