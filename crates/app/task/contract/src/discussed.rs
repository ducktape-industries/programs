use crate::TaskId;

pub const TASK: &str = "task";

pub fn resource(task: TaskId) -> resource_trait::Resource {
    resource_trait::Resource::new(crate::PROGRAM, TASK, &task.to_string())
}

/// The task a link's tail names, and the message of its conversation where it names one.
pub fn linked(tail: &[String]) -> Option<resource_trait::before::Linked> {
    let (task, seq) = match tail {
        [task] => (task, None),
        [task, seq] => (task, Some(seq.parse().ok()?)),
        _ => return None,
    };
    let task: TaskId = task.parse().ok()?;
    Some(resource_trait::before::Linked {
        kind: TASK.to_owned(),
        id: task.to_string(),
        seq,
    })
}
