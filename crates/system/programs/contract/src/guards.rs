//! Which of programs' ops count, so that an account with a guard (`identity_role::by_guard`) does them only
//! signed by one: what changes the code under a name, and who may.
use crate::Op;

#[allow(deprecated)]
pub fn counts(op: &Op) -> bool {
    match op {
        Op::Schedule { .. }
        | Op::ScheduleOver { .. }
        | Op::ScheduleOverIn { .. }
        | Op::ScheduleAfter { .. }
        | Op::ScheduleTold { .. }
        | Op::ScheduleTogether { .. }
        | Op::Own { .. }
        | Op::OwnNamespace { .. }
        | Op::LetUpdate { may: true, .. } => true,
        Op::Cancel { .. } | Op::Fold | Op::LetUpdate { may: false, .. } => false,
    }
}
