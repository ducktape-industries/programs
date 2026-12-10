//! A working value of each compute op, as `#[tool_op]` names them: what an agent edits rather than
//! build one from the schema.
use crate::{
    End, Event, Kept, KeptFile, KeptFiles, Migrating, Offer, Op, Outcome, PageRequest, Want,
    stream_end,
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

pub(crate) fn writes() -> Op {
    Op::Writes {
        node: NODE.to_vec(),
        write: vec!["/private/var/folders/ab/cdef/T".into()],
    }
}

pub(crate) fn run() -> Op {
    Op::Run {
        body: br#"{"command":["true"],"keep":{"outputs":"files"}}"#.to_vec(),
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
        data: b"event: alive\ndata: {\"run\": 7}\n".to_vec(),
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
        end: End::Complete(stream_end()),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { id: RUN }
}

pub(crate) fn requeue() -> Op {
    Op::Requeue {
        id: RUN,
        why: "this node loaded compute's guest again while this run ran: its halo restarted or compute's code changed".into(),
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        rows: Migrating::Offers { after: None },
        limit: 64,
    }
}

pub(crate) fn hand_out() -> Op {
    Op::HandOut {
        page: PageRequest::first(100),
    }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: NODE.to_vec(),
        limit: 64,
    }
}
