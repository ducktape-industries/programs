//! Which of workspace's ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! only signed by one: those that open something of a computer to an agent.
use crate::{Op, Reach};

pub fn counts(op: &Op) -> bool {
    match op {
        Op::Reach { reach, .. } => match reach {
            Some(Reach::Unconfined) => true,
            Some(Reach::Confined { opened }) => !opened.is_empty(),
            Some(Reach::Full { opened, connect }) => !opened.is_empty() || !connect.is_empty(),
            None => false,
        },
        Op::ChangeReach { open, connect, .. } => !open.is_empty() || !connect.is_empty(),
        Op::Answer { .. }
        | Op::Events(_)
        | Op::End { .. }
        | Op::Expire { .. }
        | Op::Claim { .. }
        | Op::Rejoin { .. }
        | Op::Act { .. }
        | Op::Withdraw { .. }
        | Op::Lost { .. }
        | Op::Unroutable { .. }
        | Op::Hear
        | Op::CarryOn
        | Op::Stopped { .. }
        | Op::RouteTo { .. }
        | Op::RouteAsking { .. } => false,
    }
}
