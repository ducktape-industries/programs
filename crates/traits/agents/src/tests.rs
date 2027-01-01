//! The recorded versions of the trait, each grown only at its end, and the newest the types here.
use std::path::Path;

use program::within::{Within, record};

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

#[test]
fn a_booked_time_is_read_with_either_end_still_on_the_previous_work_row() {
    use abi::open::{Later, Open};
    use store::standings::On;

    use crate::{AccountNumber, Address, AskedIn, PageRows, Stood, Work, Wrote};

    type Before = (
        u64,
        AccountNumber,
        Option<Address>,
        bool,
        Option<Stood>,
        bool,
        Option<String>,
        Option<AskedIn>,
        bool,
        Option<u64>,
        Option<On>,
        Option<String>,
        Vec<Wrote>,
    );
    let booked = Work {
        is_at_work: false,
        waits_on: Some(On::Words("2026-12-31 23:15 UTC".into())),
        booked_for: Later(Some(1_798_758_900_000)),
        ..Work::of(7, 1)
    };
    let next = Work::of(7, 2);
    let page = PageRows {
        items: vec![Open::of(&booked), Open::of(&next)],
        next: Some(vec![3]),
    };
    let old: PageRows<Open<Before>> = abi::decode(&abi::encode(&page)).unwrap();
    assert_eq!(old.next, page.next);
    let first = old.items[0].read().unwrap();
    assert_eq!(first.10, booked.waits_on);
    let second = old.items[1].read().unwrap();
    assert_eq!(second.0, next.conversation);
    let sent = PageRows {
        items: vec![Open::of(&first), Open::of(&second)],
        next: old.next,
    };
    let new: PageRows<Open<Work>> = abi::decode(&abi::encode(&sent)).unwrap();
    assert_eq!(
        new.items[0].read(),
        Some(Work {
            booked_for: Later(None),
            ..booked
        })
    );
    assert_eq!(new.items[1].read(), Some(next));
    assert_eq!(new.next, page.next);
}
