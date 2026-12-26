//! What the scheduler tells an agent of its ops and queries. Its `Op` meets the scheduler role's at
//! each tag and its `Query` is the role's, so markers carry each variant's words and a working value.
use ::program::EntryId;
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{Op, Query, When};

pub const ENDS: &str = "\
    Schedule later\nCancel at_once\nMigrate at_once\nIndex at_once\n\
    ScheduleAt later\nScheduleTold later\nCarryOn at_once\n";

pub struct Ops;

pub struct Queries;

fn told<T: borsh::BorshSerialize>(
    variant: &'static str,
    description: &'static str,
    value: T,
    reply: &'static str,
) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply,
        deprecated: None,
    }
}

impl Described for Ops {
    const RETURNS: &'static [Return] = &[
        returns::<EntryId>("Schedule"),
        returns::<bool>("Index"),
        returns::<EntryId>("ScheduleAt"),
        returns::<EntryId>("ScheduleTold"),
    ];
    const ABOUT: &'static str = "Lets programs do things later; an agent books its own later ops through harness instead. Runs an op as this block ends, at a later height, or at the first block whose time has reached a moment: a program schedules one, may cancel it before it runs, and the kernel runs each due entry at the end of its block, or of the first block after it that can. A run that applied leaves nothing here; one that was refused stays, with its receipt.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Schedule",
                "From a program, as itself: run payload as an op of program target at the end of block height, which comes after this one. Returns the entry's id; the end says whether the run went through, was refused or was cancelled, not what it went on to start.",
                Op::Schedule {
                    height: 300_000,
                    target: "ducktape-industries/chat".into(),
                    payload: Vec::new(),
                },
                "",
            ),
            told(
                "Cancel",
                "From the program that scheduled the entry, before it runs: take it back.",
                Op::Cancel { entry: 1 },
                "",
            ),
            told(
                "Migrate",
                "Refused: the scheduler follows each program rename as the programs role lands it. An entry not yet run is read, run and cancelled under the ids its scheduler and its target run under now, and one that ran keeps the ids it ran with, so there is nothing to migrate.",
                Op::Migrate {
                    height: 300_000,
                    first: None,
                    last: None,
                },
                "",
            ),
            told(
                "Index",
                "Does nothing and returns true: a program's rename needs no index of the entries that name it. Anyone.",
                Op::Index { limit: 500 },
                "",
            ),
            told(
                "ScheduleAt",
                "From a program, as itself: run payload as an op of program target at the end of the first block after this one whose time (milliseconds since the epoch) is time or later, however many blocks that takes; its entry's height is the first block it could run in. Returns the entry's id, and ends as Schedule does.",
                Op::ScheduleAt {
                    time: 1_798_000_000_000,
                    target: "ducktape-industries/chat".into(),
                    payload: Vec::new(),
                },
                "",
            ),
            told(
                "ScheduleTold",
                "From a program, as itself: schedule a run as Schedule does for when's height, as ScheduleAt does for its time, or with ThisBlock for the end of this very block, in a run and with fuel of its own after what was booked before it (the next block, where this one has no room left), and hear of it when it is refused, whatever the reason (the target's own refusal, a trap, no fuel left). The scheduler then sends the program that scheduled it told followed by RunRefused { entry, refusal }, right after the run, so told is the start of an op of its own; a refusal of that message is dropped. A run that applied sends nothing: what it did speaks for it. What is refused is the run up to its first wait: a run that pauses on another program's answer has applied, and what follows the pause is not told. Returns the entry's id, and ends as Schedule does.",
                Op::ScheduleTold {
                    when: When::Height(300_000),
                    target: "ducktape-industries/chat".into(),
                    payload: Vec::new(),
                    told: vec![12],
                },
                "",
            ),
            told(
                "CarryOn",
                "The next page of what the scheduler's rows from earlier builds need. An upgrade starts it and the scheduler books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone.",
                Op::CarryOn,
                "",
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Due",
                "The entries due at a height that have not run, those whose time the asking block has reached among them, in id order, after an entry and at most limit of them; next is where to go on while a page comes back full.",
                Query::Due {
                    height: 300_000,
                    after: None,
                    limit: Some(20),
                },
                "Due",
            ),
            told(
                "Entry",
                "One entry: the program that scheduled it, its height, target and payload, and its receipt once its run was refused; null once it applied or was cancelled.",
                Query::Entry { id: 1 },
                "Entry",
            ),
            told(
                "Waiting",
                "Every entry that has not run, whenever it is due: those booked for a height first, the soonest first, then those booked for a time. A program whose upgrade still moves its older rows books its next page for the next block, so while that goes on it stands among the first with that program as its scheduler. After an entry and at most limit of them; next is where to go on while a page comes back full, and once that entry has run or was cancelled the list starts over, so a page may say an entry again and never leaves one out.",
                Query::Waiting {
                    after: None,
                    limit: Some(20),
                },
                "Due",
            ),
        ]
    }
}
