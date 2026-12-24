//! A working value of each compute op, as `#[tool_op]` names them: what an agent edits rather than
//! build one from the schema.
use crate::{
    Alive, Body, End, Event, Kept, KeptFile, KeptFiles, Migrating, Offer, Op, Outcome, Told, Want,
    stream,
};

const NODE: [u8; 32] = [0xab; 32];
const RUN: u64 = 7;

pub(crate) fn offer() -> Op {
    let offer = Offer {
        read: Vec::new(),
        toolchains: vec![("rust-1.96.1".into(), "/opt/toolchains/rust-1.96.1".into())],
        connect: Some(Vec::new()),
    };
    Op::Offer {
        node: NODE.to_vec(),
        offer: Some(offer),
    }
}

pub(crate) fn run() -> Op {
    let body = Body {
        command: vec!["true".into()],
        ..Body::default()
    };
    Op::Run {
        body: body.written(),
        want: Want::default(),
        every: 32_000,
        keep: "/shared/jobs/J-1-x/runs/r1".into(),
        deliver: vec![2],
        wait: None,
        unclaimed: None,
    }
}

pub(crate) fn cancel() -> Op {
    Op::Cancel { id: RUN }
}

pub(crate) fn events() -> Op {
    Op::Events(vec![Event {
        id: RUN,
        seq: 0,
        data: Told::Alive(Alive {
            run: RUN,
            log: None,
        })
        .event(),
    }])
}

pub(crate) fn kept() -> Op {
    let kept = Kept {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        changes: Vec::new(),
        outputs: Vec::new(),
    };
    Op::Kept {
        id: RUN,
        events: 1,
        kept,
    }
}

pub(crate) fn kept_files() -> Op {
    let script = KeptFile {
        path: "/shared/jobs/J-1-x/runs/r1/out/run.sh".into(),
        size: 0,
        chunks: Vec::new(),
        exec: true,
    };
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: vec![script],
        outputs: Vec::new(),
    };
    Op::KeptFiles {
        id: RUN,
        events: 1,
        kept,
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        id: RUN,
        events: 1,
        end: End::Complete(stream::end()),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { id: RUN }
}

pub(crate) fn requeue() -> Op {
    Op::Requeue {
        id: RUN,
        why: "this node's halo holds this run no more: the halo restarted while it ran".into(),
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        rows: Migrating::Offers { after: None },
        limit: 64,
    }
}

pub(crate) fn at_once() -> Op {
    Op::AtOnce {
        node: NODE.to_vec(),
        runs: Some(4),
    }
}

pub(crate) fn fill() -> Op {
    Op::Fill {
        node: NODE.to_vec(),
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn stopped() -> Op {
    Op::Stopped {
        id: RUN,
        assigned: 4_096,
    }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: NODE.to_vec(),
        limit: 64,
    }
}

pub(crate) fn check() -> Op {
    Op::Check(forge_ci_contract::runner::Asked::Withdrawn {
        check: 42,
        at: Some("@ducktape-industries/compute/run/7".into()),
    })
}
