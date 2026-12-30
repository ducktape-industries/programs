//! Which of connect's ops count, so that an account with a guard (`identity_role::by_guard`) does them
//! only signed by one: the yes that lets a product act as an agent the person manages.
use crate::Op;

#[allow(deprecated)]
pub fn counts(op: &Op) -> bool {
    match op {
        Op::Approve { .. } => true,
        Op::Request(_)
        | Op::Issue(_)
        | Op::Refresh { .. }
        | Op::Act { .. }
        | Op::Disconnect { .. }
        | Op::Revoke { .. }
        | Op::Reader { .. }
        | Op::OpenLanes
        | Op::Decline { .. }
        | Op::Send { .. }
        | Op::Handed { .. }
        | Op::Brought { .. }
        | Op::Beside
        | Op::CarryOn => false,
    }
}
