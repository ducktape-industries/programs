//! The `scheduler` program, bound to the scheduler role (`scheduler_contract`): a program
//! schedules a run of a target for this block's end, a later height or a block time, may cancel it before it runs, and the kernel
//! runs each entry at the end of its block and hands back the run's receipt, kept when it refuses.
mod in_turn;
mod kept;
mod program;
mod queues;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

pub use program::Scheduler;
pub use scheduler_contract::*;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let text = |n: u64| Value::Text(n.to_string());
    let due = |when: &When| match when {
        When::Height(height) => field("height", text(*height)),
        When::Time(time) => field("time", Value::Time(*time)),
        When::ThisBlock => field("height", Value::Text("this block's".into())),
        When::InTurn => field("height", Value::Text("when its turn comes".into())),
    };
    let (title, fields) = match op {
        Op::Schedule {
            height,
            target,
            payload,
        } => (
            format!("Schedule {target} at height {height}"),
            vec![field("payload", Value::count(payload.len() as u64))],
        ),
        Op::Cancel { entry } => (
            format!("Cancel entry {entry}"),
            vec![field("entry", text(*entry))],
        ),
        Op::CarryOn => (
            "Move the scheduler's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::ScheduleAt {
            time,
            target,
            payload,
        } => (
            format!("Schedule {target} at a time"),
            vec![
                field("time", Value::Time(*time)),
                field("payload", Value::count(payload.len() as u64)),
            ],
        ),
        Op::ScheduleTold {
            when,
            target,
            payload,
            told: _,
        } => (
            format!("Schedule {target}, and hear if it is refused"),
            vec![
                due(when),
                field("payload", Value::count(payload.len() as u64)),
            ],
        ),
        Op::ScheduleInTurn { payload } => (
            "Run an op of its own when its turn comes".to_owned(),
            vec![field("payload", Value::count(payload.len() as u64))],
        ),
        Op::Book {
            when,
            target,
            payload,
            told,
        } => (
            match told {
                Some(_) => format!("Schedule {target}, and hear if it is refused"),
                None => format!("Schedule {target}"),
            },
            vec![
                due(when),
                field("payload", Value::count(payload.len() as u64)),
            ],
        ),
    };
    describe::Description { title, fields }
}
