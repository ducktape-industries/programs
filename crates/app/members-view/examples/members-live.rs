//! `cargo run -p members-view --features examples --example members-live`: Members in the real app
//! over a fake node with a few people, an agent and a resident node.
use valset::{Motion, Op};

fn main() {
    rig::run(identity::PROGRAM, |net| {
        let ada = net.person("ada");
        net.person("bob");
        net.submit(
            net.me(),
            identity::PROGRAM,
            &identity::Op::CreateAgent {
                name: "reviewer".into(),
            },
        )?;
        net.claims_the_validator(net.me())?;
        net.submit(
            net.me(),
            valset::PROGRAM,
            &Op::Vote(Motion::Door { open: true }),
        )?;
        net.submit(
            ada,
            valset::PROGRAM,
            &Op::Enroll {
                address: Some("10.0.0.2:4000".into()),
                halo: "10.0.0.2:9100".into(),
                invite: None,
            },
        )?;
        Ok(())
    })
}
