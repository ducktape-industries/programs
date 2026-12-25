use crate::TaskId;

pub const TASK: &str = "task";

pub fn resource(task: TaskId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(crate::PROGRAM, TASK, &task.to_string())
}

pub fn task_talked_in<E>(
    program: &str,
    tail: &[&str],
    is_same: impl Fn(&str, &str) -> Result<bool, E>,
) -> Result<Option<TaskId>, E> {
    if is_same(program, crate::PROGRAM)? {
        return Ok(tail.first().and_then(|number| number.parse().ok()));
    }
    if !is_same(program, conversations_contract::PROGRAM)? {
        return Ok(None);
    }
    let Some((at, _)) = conversations_contract::link::of(tail) else {
        return Ok(None);
    };
    let is_a_tasks = at.resource.kind == TASK && is_same(&at.resource.program, crate::PROGRAM)?;
    Ok(at.resource.id.parse().ok().filter(|_| is_a_tasks))
}
