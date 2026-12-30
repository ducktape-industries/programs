//! The `activity` program: the frames each account acted in, newest first, and how many it sent
//! each program and each day, as the kernel tells its hooks. Every frame, by signing key too, is
//! the node's to list (`chain.blocks`, `/v1/activity`); views list what an account did from here.
mod by_trait;
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod tool_answer;
mod upgrade;

pub use activity_contract::*;
pub use program::Activity;

pub fn describe(op: &Op) -> describe::Description {
    match op {
        Op::CarryOn => describe::Description {
            title: "Move activity's older rows on by a page".into(),
            fields: Vec::new(),
        },
        Op::Tool(tool) => describe::Description {
            title: tool_answer::titled(tool),
            fields: Vec::new(),
        },
    }
}
