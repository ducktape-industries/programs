//! The blobs role's suite on this second program.
use program::{MockHost, Origin};

use super::*;

struct Founded;

impl conformance::blobs::Fixture for Founded {
    type Program = Cellar;

    fn host(&self) -> MockHost {
        MockHost::default()
    }

    fn keeps_in(&self, host: &MockHost, storage: Storage, copies: u32) {
        let run_by = Origin::Program(storage.program.clone());
        let the_vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        let title = Some("Somewhere".to_owned());
        let storages = vec![storage];
        for (by, op) in [
            (run_by, Op::Offer { title }),
            (the_vote, Op::KeepIn { storages, copies }),
        ] {
            let env = conformance::env(&MockHost::role(abi::role::BLOBS), 1, by, None);
            Cellar::execute(&host.exec(env), op).unwrap();
        }
    }
}

#[test]
fn fills_the_blobs_role() {
    conformance::blobs::run(&Founded);
}

#[test]
fn answers_what_the_blobs_role_is_asked() {
    conformance::answers::<blobs_role::Contract, Cellar>();
}
