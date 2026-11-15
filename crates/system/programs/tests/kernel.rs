//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use programs::{Query, Reply};

#[test]
fn every_kernel_entry_is_the_bytes_of_programs_own() {
    for height in [0, 9] {
        assert_eq!(
            abi::encode(&kernel::programs::Read::At(height)),
            abi::encode(&Query::At(height))
        );
        assert_eq!(
            abi::encode(&kernel::programs::Read::Hooks(height)),
            abi::encode(&Query::Hooks(height))
        );
        assert_eq!(
            abi::encode(&kernel::programs::Read::Renames(height)),
            abi::encode(&Query::Renames(height))
        );
    }
    assert_eq!(
        abi::encode(&kernel::programs::Read::Roles),
        abi::encode(&Query::Roles)
    );
    let hooks = vec!["owner/p".to_owned()];
    assert_eq!(
        abi::encode(&kernel::programs::Reply::Hooks(hooks.clone())),
        abi::encode(&Reply::Hooks(hooks))
    );
    let renames = vec![("owner/p".to_owned(), "owner/q".to_owned())];
    assert_eq!(
        abi::encode(&kernel::programs::Reply::Renames(renames.clone())),
        abi::encode(&Reply::Renames(renames))
    );
    assert_eq!(
        abi::encode(&kernel::programs::Reply::Programs(Vec::new())),
        abi::encode(&Reply::Programs(Vec::new()))
    );
    assert_eq!(
        abi::encode(&kernel::programs::Reply::Roles(abi::Roles::default())),
        abi::encode(&Reply::Roles(abi::Roles::default()))
    );
}
