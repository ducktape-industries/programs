//! What a view that names its reads hears: the blocks that wrote them, with those keys alone, and
//! every block where one of them declares no table.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::Map;

use crate::methods::{Capability, Change, Changes};
use crate::testing::TestAppContext;
use crate::{Context, IntoElement, ParentElement, Render, View, Window};

const PRICES: Map<String, u64> = Map::new("price/");
const STOCK: Map<String, u64> = Map::new("stock/");
const SALES: Map<String, u64> = Map::new("sale/");

pub struct Shop;
impl program::Program for Shop {
    const NAME: &'static str = "shop";
    type Op = ();
    type Query = Asked;
    type Reply = Said;

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, ::program::Ask)]
#[ask(Shop)]
pub enum Asked {
    #[ask(Said::Count(u64))]
    #[reads(PRICES)]
    Price { item: String },
    #[ask(Said::Count(u64))]
    Undeclared { item: String },
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub enum Said {
    Count(u64),
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf<const DECLARED: bool> {
    heard: Vec<String>,
}

impl<const DECLARED: bool> View for Shelf<DECLARED> {
    const NAME: &'static str = "Shelf";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let item = String::new();
        let price = ask::Price { item: item.clone() };
        let undeclared = ask::Undeclared { item };
        let reads: &[&dyn program::Reads] = match DECLARED {
            true => &[&price, &STOCK],
            false => &[&price, &undeclared],
        };
        cx.follow_reads::<Shop>(reads, |view, change, cx| {
            view.heard.push(match change {
                Ok(Some(change)) => keys(&change),
                Ok(None) => "everything".to_owned(),
                Err(refusal) => refusal.code,
            });
            cx.notify();
        })
        .detach();
    }
}

impl<const DECLARED: bool> Render for Shelf<DECLARED> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::div().child(self.heard.join(" "))
    }
}

fn keys(change: &Change) -> String {
    let named = change.keys.iter().map(|key| String::from_utf8_lossy(key));
    named.collect::<Vec<_>>().join("+")
}

fn wrote(height: u64, keys: &[Vec<u8>]) -> Option<Change> {
    Some(Change {
        height,
        keys: keys.to_vec(),
    })
}

fn tea() -> [Vec<u8>; 3] {
    let tea = "tea".to_owned();
    [PRICES.key(&tea), SALES.key(&tea), STOCK.key(&tea)]
}

#[test]
fn a_view_that_names_its_reads_hears_the_blocks_that_wrote_them_with_those_keys_alone() {
    let mut cx = TestAppContext::new();
    let node = cx.host().stream::<Changes<Shop>>();
    cx.open::<Shelf<true>>();
    cx.run_until_parked();
    let [price, sale, stock] = tea();
    node.send(wrote(1, &[price.clone(), sale.clone()]));
    node.send(wrote(2, &[sale]));
    node.send(None);
    node.send(wrote(3, &[price.clone(), stock.clone()]));
    cx.run_until_parked();
    let read = |key: &[u8]| String::from_utf8_lossy(key).into_owned();
    let (price, stock) = (read(&price), read(&stock));
    let heard = format!("{price} everything {price}+{stock}");
    assert!(cx.has_text(&heard), "{heard}: {:?}", cx.texts());
    assert_eq!(node.subscriptions(), 1, "one feed carries them");
}

#[test]
fn a_read_that_declares_no_table_is_told_every_block() {
    let mut cx = TestAppContext::new();
    let node = cx.host().stream::<Changes<Shop>>();
    cx.open::<Shelf<false>>();
    cx.run_until_parked();
    let [_, sale, _] = tea();
    node.send(wrote(1, std::slice::from_ref(&sale)));
    cx.run_until_parked();
    assert!(cx.has_text(&String::from_utf8_lossy(&sale)));
}
