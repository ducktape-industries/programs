// Lands: the first height at or after the one asked where a scheduled change lands, as a client
// and the kernel ask it; a cancelled change lands nowhere.

use super::*;

fn lands(store: &MockHost, from: u64) -> Option<u64> {
    match Programs::query(&store.query(env(1, Origin::Root)), Query::Lands(from)).unwrap() {
        Reply::Lands(lands) => lands,
        other => panic!("{other:?}"),
    }
}

fn kernel_lands(store: &MockHost, from: u64) -> Option<u64> {
    let read = abi::kernel::Read::Programs(abi::kernel::programs::Read::Lands(from));
    let reply = Programs::kernel_read(&store.query(env(1, Origin::Root)), read).unwrap();
    match abi::decode(&reply).unwrap() {
        abi::kernel::programs::Reply::Lands(lands) => lands,
        other => panic!("{other:?}"),
    }
}

#[test]
fn lands_names_the_first_change_at_or_after_the_height_asked() {
    let (store, code) = founded();
    assert_eq!(lands(&store, 2), None);
    schedule(&store, 9, Change::Set(entry("o/later", code))).unwrap();
    schedule(&store, 5, Change::Set(entry("o/sooner", code))).unwrap();
    assert_eq!(lands(&store, 2), Some(5));
    assert_eq!(lands(&store, 5), Some(5));
    assert_eq!(lands(&store, 6), Some(9));
    assert_eq!(lands(&store, 10), None);
    assert_eq!(kernel_lands(&store, 2), Some(5));
    assert_eq!(kernel_lands(&store, 6), Some(9));
}

#[test]
fn a_cancelled_change_lands_nowhere() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    cancel(&store, 5, "o/new").unwrap();
    assert_eq!(lands(&store, 2), None);
}

#[test]
fn lands_is_asked_and_answered_under_the_kernels_tags() {
    let asked = abi::encode(&Query::Lands(7));
    let read = abi::encode(&abi::kernel::programs::Read::Lands(7));
    assert_eq!(asked, read);
    let answered = abi::encode(&Reply::Lands(Some(9)));
    let reply = abi::encode(&abi::kernel::programs::Reply::Lands(Some(9)));
    assert_eq!(answered, reply);
}
