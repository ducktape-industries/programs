//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use valset::{Query, Reply};

#[test]
fn every_kernel_entry_is_the_bytes_of_valset_s_own() {
    assert_eq!(
        abi::encode(&kernel::validators::Read::Validators),
        abi::encode(&Query::Validators)
    );
    assert_eq!(
        abi::encode(&kernel::validators::Read::Members),
        abi::encode(&Query::Members)
    );
    assert_eq!(
        abi::encode(&kernel::validators::Reply::Validators(vec![vec![1]])),
        abi::encode(&Reply::Validators(vec![vec![1]]))
    );
    assert_eq!(
        abi::encode(&kernel::validators::Reply::Members(Vec::new())),
        abi::encode(&Reply::Members(Vec::new()))
    );
}
