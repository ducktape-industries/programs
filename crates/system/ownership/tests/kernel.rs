//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use ownership::Op;

#[test]
fn the_kernel_s_guard_is_the_bytes_of_ownership_s_own() {
    let guard = || abi::role::ownership::Guard {
        program: "owner/p".to_owned(),
        origin: abi::Origin::System,
        sender: None,
        writes: Vec::new(),
    };
    assert_eq!(
        abi::encode(&kernel::ownership::Ask::Guard(guard())),
        abi::encode(&Op::Guard(guard()))
    );
}
