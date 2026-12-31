//! A working value of each compute op, as `#[tool_op]` names them: what an agent edits rather than
//! build one from the schema.
use abi::open::{Later, Open};

use crate::{
    Alive, End, Event, InUse, Job, KeptFile, KeptFiles, Offer, Op, Outcome, Reads, RunInUse, Told,
    Want, stream,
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
    let body = Job {
        command: vec!["true".into()],
        ..Job::default()
    };
    Op::Run {
        body: body.written(),
        want: Want::default(),
        every: 32_000,
        keep: "/shared/shop/tests".into(),
        deliver: Vec::new(),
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

fn script() -> KeptFile {
    KeptFile {
        path: "/shared/shop/tests/out/run.sh".into(),
        size: 0,
        chunks: Vec::new(),
        exec: true,
    }
}

pub(crate) fn kept_part() -> Op {
    Op::KeptPart {
        id: RUN,
        assigned: 1200,
        files: vec![script()],
    }
}

pub(crate) fn kept_files() -> Op {
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: vec![script()],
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

pub(crate) fn at_once() -> Op {
    Op::AtOnce {
        node: NODE.to_vec(),
        runs: Some(4),
    }
}

pub(crate) fn keep_for_first() -> Op {
    Op::KeepForFirst {
        node: NODE.to_vec(),
        places: 1,
    }
}

pub(crate) fn allow_reads() -> Op {
    Op::AllowReads {
        account: Some(41),
        reads: Some(Reads::These(vec!["ducktape-industries/release".into()])),
    }
}

pub(crate) fn fill() -> Op {
    Op::Fill {
        node: NODE.to_vec(),
    }
}

pub(crate) fn disk_free() -> Op {
    Op::DiskFree {
        free: 1_400_000_000_000,
    }
}

pub(crate) fn uses() -> Op {
    let run = RunInUse {
        id: RUN,
        assigned: 4_096,
        cpu_us: Some(912_000_000),
        memory: Some(9_800_000_000),
        files_read: Some(21_000_000_000),
        memory_most: Some(31_000_000_000),
        ran_out_of_memory: false,
    };
    let used = InUse {
        cpu_us: Some(912_400_000),
        memory: Some(9_900_000_000),
        files_read: Some(21_000_000_000),
        disk: Some(148_000_000_000),
        disk_room: Some(52_000_000_000),
        disk_free: Some(1_400_000_000_000),
        runs: vec![Open::of(&run)],
        after: Later(Some(4_156)),
    };
    Op::Uses {
        used: Open::of(&used),
    }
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
