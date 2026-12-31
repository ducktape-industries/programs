//! A working value of each op and query, as its description shows it.
use crate::{
    Call, Callers, Capability, Class, Command, Given, Grants, LogLines, Op, Open, Opened, Query,
    Share, Which, node_label,
};

const COMPUTE: &str = "ducktape-industries/compute";

fn node_key() -> Vec<u8> {
    vec![7; 32]
}

pub fn open() -> Op {
    Op::Open {
        name: "files".into(),
        cap: Class::Member,
    }
}

pub fn claim() -> Op {
    Op::Claim { node: node_key() }
}

pub fn leave() -> Op {
    Op::Leave
}

pub fn lacks() -> Op {
    Op::Lacks {
        grants: vec![(
            Capability::Process,
            "bwrap is not on this computer's PATH".into(),
        )],
    }
}

pub fn beside() -> Op {
    Op::Beside {
        key: vec![0x0b; 32],
    }
}

pub fn lends() -> Op {
    Op::Lends {
        most: Open::of(&Share {
            cpu: Some(2400),
            memory: Some(128 << 30),
            disk: Some(900 << 30),
        }),
    }
}

pub fn log_read() -> Op {
    Op::LogRead {
        ask: 12,
        read: Ok(log_lines()),
    }
}

pub fn log_lines() -> Open<LogLines> {
    Open::of(&LogLines {
        text: "41 2026-12-31T03:12:07Z 9 program asked the provider: status 529\n42 2026-12-31T03:12:07Z 9 halo the run ended refused: overloaded\n".into(),
        older: Some(41),
    })
}

pub fn take_out() -> Op {
    Op::TakeOut { node: node_key() }
}

pub fn register_invited() -> Op {
    Op::RegisterInvited {
        name: "shed".into(),
        invite: vec![9; 32],
        proof: vec![0; 64],
    }
}

pub fn place() -> Op {
    Op::Place {
        node: node_key(),
        program: "ducktape-industries/workspace".into(),
        does: vec![Capability::Workdir, Capability::Confined],
        callers: Callers::Named(vec![17, 21]),
    }
}

pub fn place_within() -> Op {
    let gives = Given {
        powers: vec![Capability::Process, Capability::Submit, Capability::Upload],
        targets: vec!["blobs".into()],
        folders: vec![Opened {
            path: "/home/ada/toolchains".into(),
            writable: false,
        }],
        servers: Open::default(),
    };
    Op::PlaceWithin {
        node: node_key(),
        program: COMPUTE.into(),
        gives: Open::of(&gives),
        callers: Callers::Named(vec![17, 21]),
    }
}

pub fn approve_command_that_reaches() -> Op {
    Op::ApproveCommandThatReaches {
        node: node_key(),
        program: "ducktape-industries/acp".into(),
        name: "aside".into(),
        command: Command {
            file: "/home/ada/agents/aside/bin/aside".into(),
            words: Vec::new(),
            parts: Some("/home/ada/agents/aside/bin".into()),
            sha256: None,
            folder: "/home/ada/agents/aside/home".into(),
            connect: Vec::new(),
        },
        reaches: "192.168.1.9:22".into(),
    }
}

pub fn approve_command() -> Op {
    Op::ApproveCommand {
        node: node_key(),
        program: "ducktape-industries/acp".into(),
        name: "agy".into(),
        command: Command {
            file: "/home/ada/.local/bin/agy".into(),
            words: vec!["acp".into()],
            parts: None,
            sha256: None,
            folder: "/home/ada/agy".into(),
            connect: vec![53, 443],
        },
    }
}

pub fn permit() -> Op {
    Op::Permit {
        program: "ducktape-industries/workspace".into(),
        add: Grants {
            grants: vec![Capability::Workdir, Capability::Submit],
            targets: vec!["blobs".into()],
        },
        optional: vec![Capability::Confined, Capability::Upload],
    }
}

pub fn lane() -> Query {
    Query::Lane {
        name: "files".into(),
    }
}

pub fn node() -> Query {
    Query::Node { key: node_key() }
}

pub fn coordinators() -> Query {
    Query::Coordinators
}

pub fn opens_by_link() -> Query {
    Query::OpensByLink
}

pub fn other_key() -> Query {
    Query::Beside { key: node_key() }
}

pub fn commands() -> Query {
    Query::Commands {
        node: node_key(),
        after: None,
        limit: Some(20),
    }
}

pub fn slots() -> Query {
    Query::Slots {
        program: COMPUTE.into(),
        node: None,
        taking: Some(Call {
            labels: vec![node_label(&node_key())],
            caller: Some(21),
        }),
        after: None,
        limit: Some(20),
    }
}

pub fn permits() -> Query {
    Query::Permits {
        programs: vec![COMPUTE.into()],
        node: Some(node_key()),
    }
}

pub fn computers() -> Query {
    Query::Computers {
        which: Which::Of(40),
        after: None,
        limit: Some(20),
    }
}
