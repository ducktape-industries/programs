use abi::{Outcome, Receipt, reason};

pub fn assert_failure(name: &str, receipt: &Receipt) {
    let Outcome::Rejected(error) = &receipt.outcome else {
        panic!("rollback prerequisite: script must reject")
    };
    assert_eq!(receipt.program, "script");
    let children: Vec<_> = receipt
        .nested
        .iter()
        .filter(|r| r.program == "files")
        .collect();
    let completed = match name {
        "files-fail.star" => {
            assert_eq!(error.reason, reason::INVALID_INPUT);
            assert!(
                error.sentence.contains("error: fail: after child writes"),
                "rollback prerequisite: intended explicit failure"
            );
            assert_eq!(children.len(), 2, "rollback prerequisite: two file writes");
            &children[..]
        }
        "files-fuel-fail.star" => {
            assert_eq!(
                error.reason,
                reason::TRAP,
                "rollback prerequisite: fuel trap"
            );
            assert_eq!(error.sentence, "the run spent its fuel");
            assert_eq!(children.len(), 1, "rollback prerequisite: one file write");
            &children[..]
        }
        "access-deny-fail.star" => {
            assert_eq!(error.reason, reason::INVALID_INPUT);
            assert_eq!(
                children.len(),
                2,
                "rollback prerequisite: write then denial"
            );
            let Outcome::Rejected(denial) = &children[1].outcome else {
                panic!("rollback prerequisite: protected file must reject")
            };
            assert_eq!(denial.reason, reason::UNAUTHORIZED);
            assert_eq!(
                denial.sentence,
                "[Account(23), Program(\"script\")] may not act on files's /shared/a"
            );
            assert!(error.sentence.contains(&denial.sentence));
            &children[..1]
        }
        _ => panic!("unknown rollback case"),
    };
    for child in completed {
        let Outcome::Applied { output } = &child.outcome else {
            panic!("rollback prerequisite: file write must complete")
        };
        let _: abi::BlobId = abi::decode(output).expect("file Commit snapshot reply");
    }
}
