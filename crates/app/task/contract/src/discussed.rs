use crate::TaskId;

pub const TASK: &str = "task";

pub fn resource(task: TaskId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(crate::PROGRAM, TASK, &task.to_string())
}
