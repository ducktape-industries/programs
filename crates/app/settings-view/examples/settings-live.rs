//! `cargo run -p settings-view --features examples --example settings-live`: Account in the real app
//! over a fake node where the dev account manages an agent.

fn main() {
    rig::run("programs", |net| {
        net.person("ada");
        net.submit(
            net.me(),
            identity::PROGRAM,
            &identity::Op::MakeAgent {
                name: "deploy-bot".into(),
                manager: None,
                changes: Vec::new(),
            },
        )
        .map(drop)
    })
}
