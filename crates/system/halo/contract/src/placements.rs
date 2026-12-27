use crate::tables::{ACCEPTS, GRANTS, OPEN_SLOTS, OWNER_GRANTS, PLACED_FOR, UNRUNNABLE};

pub fn slots_key(program: &str) -> Vec<u8> {
    PLACED_FOR.key(&program.to_owned())
}

pub fn open_slots_key(program: &str) -> Vec<u8> {
    OPEN_SLOTS.key(&program.to_owned())
}

/// The rows `SlotOf` answers from for any node: one moves whenever a slot of `program` starts or
/// stops running somewhere.
pub fn rows_of_running(program: &str) -> Vec<Vec<u8>> {
    vec![
        slots_key(program),
        GRANTS.key(&program.to_owned()),
        ACCEPTS.prefix().into(),
        OWNER_GRANTS.prefix().into(),
        UNRUNNABLE.prefix().into(),
    ]
}
