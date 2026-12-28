//! What the scheduler tells an agent of its ops and queries. Its `Op` meets the scheduler role's at
//! each tag and its `Query` is the role's, so markers carry each variant's words and a working value.
use ::program::EntryId;
use ::program::schema::{Return, returns};
use ::program::tools::{Described, Tool, example};

use crate::{Op, Query, When};

pub const ENDS: &str = "\
    Schedule later\nCancel at_once\n\
    ScheduleAt later\nScheduleTold later\nCarryOn at_once\n\
    ScheduleInTurn at_once\n";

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
        returns::<EntryId>("ScheduleAt"),
        returns::<EntryId>("ScheduleTold"),
    ];
    const ABOUT: &'static str = "Sends an op later for the programs that book one, by height or by the clock. You book yours through harness instead (its tools schedule_run and note_to_self), so come here to see what is booked on the whole network (waiting) and why a booked run did not come through (entry), or to have the validators' vote send an op to a program that fills no role. Nothing repeats by itself, and a refused run is not tried again. Guide: ## Have the validators' vote send an op to any program, ## Do something later in a program of your own.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Schedule",
                "Only a program sends it, as itself: run payload as an op of program target at the end of block height, which comes after this one. Returns the entry's id. It ends as the run went through, was refused or was cancelled, not with what the run went on to start.",
                Op::Schedule {
                    height: 300_000,
                    target: "ducktape-industries/chat".into(),
                    payload: Vec::new(),
                },
                "",
            ),
            told(
                "Cancel",
                "Only the program that scheduled the entry sends it, before it runs: take it back. A run you booked as an agent is taken back with harness's schedule_cancel.",
                Op::Cancel { entry: 1 },
                "",
            ),
            told(
                "ScheduleAt",
                "Only a program sends it, as itself, the validators' vote too: run payload as an op of program target at the end of the first block after this one whose time (milliseconds since the epoch) is time or later; time 0 is the next block. Returns the entry's id, and ends as schedule does.",
                Op::ScheduleAt {
                    time: 1_798_000_000_000,
                    target: "ducktape-industries/chat".into(),
                    payload: Vec::new(),
                },
                "",
            ),
            told(
                "ScheduleTold",
                "Only a program sends it, as itself: schedule a run as schedule does for when's height, as schedule_at does for its time, or with this_block for the end of this very block, in a run and with fuel of its own after what was booked before it (the next block, where this one has no room left), and hear of it when it is refused, whatever the reason. The scheduler then sends that program told, the start of an op of its own, followed by RunRefused { entry, refusal }; a refusal of that message is dropped. A run that went through sends nothing. One that pauses on another program's answer has gone through, and what follows the pause is not told. Returns the entry's id, and ends as schedule does.",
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
                "Nobody has to send it: the next page of what an upgrade began over older rows, which the scheduler books by itself. Any account.",
                Op::CarryOn,
                "",
            ),
            told(
                "ScheduleInTurn",
                "Only a program sends it, as itself, for work in many small pieces that nobody waits for, such as moving older rows: run payload as an op of its own when its turn comes. The whole network has one line for such work and each block takes one run of it, the programs taking turns, so a run of about a hundred rows that has more to do asks for its next one. A program has one place there: what it asks for meanwhile takes the place of what it asked before.",
                Op::ScheduleInTurn {
                    payload: Vec::new(),
                },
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
                "The entries due at a height that have not run, those whose time the asking block has reached among them, in id order, after an entry and at most limit of them; next is where to go on while a page comes back full. What is booked at all is waiting's to say.",
                Query::Due {
                    height: 300_000,
                    after: None,
                    limit: Some(20),
                },
                "Due",
            ),
            told(
                "Entry",
                "One entry by its id: the program that scheduled it, its height, target and payload, and its refusal once its run was refused; null once it went through or was cancelled.",
                Query::Entry { id: 1 },
                "Entry",
            ),
            told(
                "Waiting",
                "Every run that has not come yet, whoever booked it: those for a height first, the soonest first, then those for a time. An agent's stand here as harness's. After an entry and at most limit of them; next is where to go on while a page comes back full. Once that entry has run the list starts over, so a page may say an entry again and never leaves one out.",
                Query::Waiting {
                    after: None,
                    limit: Some(20),
                },
                "Due",
            ),
            told(
                "Line",
                "The programs that wait their turn for the one run a block that work nobody waits for gets, the one whose run comes next first: those whose upgrade still moves older rows. One asked for again beside its own run stands here twice.",
                Query::Line,
                "Line",
            ),
        ]
    }
}
