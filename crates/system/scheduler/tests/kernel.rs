//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use scheduler::{Query, Reply};

#[test]
fn every_kernel_entry_is_the_bytes_of_scheduler_s_own() {
    let due = kernel::scheduler::Read::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    let query = Query::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    assert_eq!(abi::encode(&due), abi::encode(&query));
    assert_eq!(
        abi::encode(&kernel::scheduler::Read::Entry { id: 6 }),
        abi::encode(&Query::Entry { id: 6 })
    );
    let page = kernel::scheduler::Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    let reply = Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    assert_eq!(abi::encode(&page), abi::encode(&reply));
    assert_eq!(
        abi::encode(&kernel::scheduler::Reply::Entry(None)),
        abi::encode(&Reply::Entry(None))
    );
}
