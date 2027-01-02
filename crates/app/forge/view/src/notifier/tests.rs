//! Forge's notifier against a fake host: which change an address belongs to, and nothing posted.
use super::*;
use view::methods::{ItemOf, NotifyPost, TitleAsked};
use view::testing::TestNotifier;

#[test]
fn it_answers_which_change_an_address_belongs_to_and_posts_no_notice() {
    let mut cx = TestNotifier::<ForgeItems>::new();
    let asks = cx.host().stream::<WatchItemsOfAsks>();
    cx.start();
    assert_eq!(cx.host().requests::<NotifySeenAll>().len(), 1);
    asks.send(TitleAsked::Open {
        ask: 3,
        items: vec!["web:7/2".into(), "web".into()],
    });
    cx.run_until_parked();
    let named = |address: &str, item: &str| ItemOf {
        address: address.into(),
        item: item.into(),
    };
    let answer = ItemsOfAnswer {
        ask: 3,
        rows: vec![named("web:7/2", "web/change/7"), named("web", "web")],
    };
    assert_eq!(cx.host().requests::<AnswerItemsOf>(), [answer]);
    assert!(cx.host().requests::<NotifyPost>().is_empty());
}
