//! Code on computers follows the record, so an answer names the rows it was read from and a change writes one
//! of them.
use conformance::heard_to_change;

use super::*;

#[test]
fn whoever_follows_the_record_hears_a_change() {
    let page = PageRequest::default();
    let of_one = Query::LiveNotices {
        recipient: 1,
        page: page.clone(),
    };
    for query in [Query::Head, Query::Changes { page }, of_one] {
        let chain = chain();
        heard_to_change::<Attribution>(chain.host(PROGRAM), &chain.env(PROGRAM), &query, || {
            report(&chain, update("t", 1, vec![owner(1)], Vec::new())).unwrap();
        });
    }
}
