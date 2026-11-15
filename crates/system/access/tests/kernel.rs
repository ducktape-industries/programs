//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use access::Op;

#[test]
fn the_kernel_s_write_check_is_the_bytes_of_access_s_own() {
    let check = kernel::access::Ask::Check {
        program: "owner/p".to_owned(),
        actor: Vec::new(),
        needs: Vec::new(),
    };
    let op = Op::Check {
        program: "owner/p".to_owned(),
        actor: Vec::new(),
        needs: Vec::new(),
    };
    assert_eq!(abi::encode(&check), abi::encode(&op));
}
