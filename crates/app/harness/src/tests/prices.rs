//! SetPrice: what a model costs is a row at the time it holds from, kept with where it was read and
//! who set it, and a price set anew at that time takes its place.
use super::*;
use crate::{ModelPrice, Price};

const SOURCE: &str = "https://example.com/pricing";

fn price(input: u64) -> Price {
    Price {
        input,
        output: input * 5,
        cache_read: input / 20,
        cache_write: input * 2,
    }
}

fn set(chain: &MockChain, from: u64, price: Option<Price>, source: &str) -> Result<Vec<u8>, Error> {
    let set = Op::SetPrice {
        provider: PROVIDER.into(),
        model: MODEL.into(),
        from,
        price,
        source: source.into(),
    };
    chain.submit(signed(ADA), PROGRAM, &set)
}

fn prices(chain: &MockChain) -> Vec<ModelPrice> {
    let query = Query::Prices {
        page: PageRequest::every(),
    };
    let Reply::Prices(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("harness answers what models cost");
    };
    page.items
}

#[test]
fn a_change_of_price_is_a_row_beside_the_one_before() {
    let world = world();
    let chain = &world.chain;
    assert_eq!(prices(chain), []);
    chain.at(2, 7_000);
    set(chain, 0, Some(price(4_000_000)), SOURCE).unwrap();
    set(chain, 90_000, Some(price(5_000_000)), SOURCE).unwrap();
    let told = prices(chain);
    let rows: Vec<(u64, u64)> = (told.iter())
        .map(|row| (row.from, row.price.input))
        .collect();
    assert_eq!(rows, [(0, 4_000_000), (90_000, 5_000_000)]);
    assert_eq!((told[0].source.as_str(), told[0].set_at), (SOURCE, 7_000));
    assert_eq!(told[0].by, Principal::Account(world.ada));
    let costs = |time| ModelPrice::at(&told, PROVIDER, MODEL, time).map(|row| row.price.input);
    assert_eq!(costs(89_999), Some(4_000_000));
    assert_eq!(costs(90_000), Some(5_000_000));
}

#[test]
fn a_price_set_again_takes_the_place_of_the_one_there_and_null_takes_it_off() {
    let world = world();
    let chain = &world.chain;
    set(chain, 0, Some(price(4_000_000)), SOURCE).unwrap();
    set(chain, 0, Some(price(3_000_000)), SOURCE).unwrap();
    assert_eq!(prices(chain).len(), 1);
    assert_eq!(prices(chain)[0].price, price(3_000_000));
    set(chain, 0, None, "").unwrap();
    assert_eq!(prices(chain), []);
    let gone = set(chain, 0, None, "").unwrap_err();
    assert_eq!(gone.code, ::program::code::NOT_FOUND);
}

#[test]
fn a_price_says_where_it_was_read() {
    let world = world();
    let refused = set(&world.chain, 0, Some(price(4_000_000)), " ").unwrap_err();
    assert_eq!(refused.code, ::program::code::INVALID_INPUT);
    assert_eq!(prices(&world.chain), []);
}
