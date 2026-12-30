//! A working value of each op and query, as its description shows it.
use crate::{Change, Entry, Holder, NOTICE, Op, PageRequest, Query, Scheduled, Step, Which};

const AT: u64 = 300_000;
// Gone by on every network in use: an op sent as the example stands is refused at once, naming
// Schedule, where a height to come would keep the change waiting for days.
const GONE_BY: u64 = 60;

fn chat() -> String {
    "ducktape-industries/chat".into()
}

fn set_chat() -> Change {
    Change::Set(Entry {
        program: chat(),
        code: abi::BlobId::Sha256([0; 32]),
        params: Vec::new(),
    })
}

fn runs_now() -> Option<abi::BlobId> {
    Some(abi::BlobId::Sha256([1; 32]))
}

fn set_chat_at_a_height() -> Scheduled {
    Scheduled {
        height: GONE_BY,
        change: set_chat(),
    }
}

pub fn cancel() -> Op {
    Op::Cancel {
        height: AT,
        program: chat(),
    }
}

pub fn own() -> Op {
    Op::Own {
        program: chat(),
        holder: Holder::Accounts(vec![17, 21]),
    }
}

pub fn schedule_over() -> Op {
    Op::ScheduleOver {
        scheduled: set_chat_at_a_height(),
        expected: runs_now(),
    }
}

pub fn let_update() -> Op {
    Op::LetUpdate {
        account: 41,
        may: true,
    }
}

pub fn schedule() -> Op {
    Op::Schedule {
        blocks: NOTICE,
        changes: vec![Step {
            change: set_chat(),
            expected: runs_now(),
            after: Vec::new(),
        }],
    }
}

pub fn scheduled() -> Query {
    Query::Scheduled {
        page: PageRequest::first(20),
    }
}

pub fn roles() -> Query {
    Query::Roles
}

pub fn program() -> Query {
    Query::Program(chat())
}

pub fn roster() -> Query {
    Query::Roster
}

pub fn sources() -> Query {
    Query::Sources
}

pub fn renames() -> Query {
    Query::Renames(AT)
}

pub fn sections() -> Query {
    Query::Sections {
        page: PageRequest::default(),
    }
}

pub fn may_update() -> Query {
    Query::MayUpdate { account: 41 }
}

pub fn filled() -> Query {
    Query::Filled
}

pub fn names() -> Query {
    Query::Names {
        names: vec![chat()],
        at_height: None,
    }
}

pub fn changes() -> Query {
    Query::Changes {
        of: Which::Waiting,
        page: PageRequest::first(20),
    }
}

pub fn carries() -> Query {
    Query::Carries {
        programs: vec![chat()],
        sections: vec!["ducktape.guide".to_owned()],
        page: PageRequest::first(20),
    }
}
