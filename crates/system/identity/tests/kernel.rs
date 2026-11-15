//! The kernel's entries for this role carry the bytes its own interface carried, so below the
//! kernel activation the host sends them as this program's `Op` and `Query`.
use abi::kernel;
use identity::{Op, Query, Reply};

#[test]
fn every_kernel_entry_is_the_bytes_of_identity_s_own() {
    let program = "owner/p".to_owned();
    let register = kernel::identity::Ask::RegisterProgram {
        program: program.clone(),
    };
    let op = Op::RegisterProgram {
        program: program.clone(),
    };
    assert_eq!(abi::encode(&register), abi::encode(&op));
    let rename = kernel::identity::Ask::RenameProgram {
        from: program.clone(),
        to: "owner/q".to_owned(),
    };
    let op = Op::RenameProgram {
        from: program.clone(),
        to: "owner/q".to_owned(),
    };
    assert_eq!(abi::encode(&rename), abi::encode(&op));
    assert_eq!(
        abi::encode(&kernel::identity::Read::Account(vec![7])),
        abi::encode(&Query::OfKey { key: vec![7] })
    );
    assert_eq!(
        abi::encode(&kernel::identity::Read::OfProgram(program.clone())),
        abi::encode(&Query::OfProgram {
            program: program.clone()
        })
    );
    let runs = kernel::identity::Read::Runs {
        program: program.clone(),
        account: 3,
    };
    let query = Query::Runs {
        program: program.clone(),
        account: 3,
    };
    assert_eq!(abi::encode(&runs), abi::encode(&query));
    assert_eq!(
        abi::encode(&kernel::identity::Reply::Account(Some(3))),
        abi::encode(&Reply::Number(Some(3)))
    );
}
