//! `cargo run -p node-view --features examples --example node-live`: Nodes in the real app over a
//! fake node whose validators are a computer the dev account claimed and one
//! bob did, beside a resident; the dev account votes, and the
//! resident's promotion waits.
use valset::{Motion, Op};

fn main() {
    rig::run(halo_contract::PROGRAM, |net| {
        net.seat::<halo::Halo>(halo::PROGRAM);
        let me = net.me();
        net.claims_the_validator(me)?;
        net.submit(me, valset::PROGRAM, &Op::Vote(Motion::Door { open: true }))?;
        let enroll = |host: &str| Op::Enroll {
            address: Some(format!("{host}:4000")),
            halo: format!("{host}:9100"),
            invite: None,
        };
        let bob = net.person("bob");
        let vps = net.agent(bob, "validator vps")?;
        net.submit(vps, valset::PROGRAM, &enroll("10.0.0.3"))?;
        let seat = Motion::Promote {
            key: net.key_of(vps),
        };
        net.submit(me, valset::PROGRAM, &Op::Vote(seat))?;
        let ada = net.person("ada");
        net.submit(ada, valset::PROGRAM, &enroll("10.0.0.2"))?;
        let promote = Motion::Promote {
            key: net.key_of(ada),
        };
        net.submit(me, valset::PROGRAM, &Op::Vote(promote))
            .map(drop)
    })
}
