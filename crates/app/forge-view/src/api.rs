//! The programs this view speaks to, by the methods in `view_wire::methods`:
//! forge (its own) and chat (the discussion threads).
use view::Ended;
use view::prelude::*;

/// The forge program's two methods (`forge::Forge` the program, apart from
/// this view's `Forge`). Chat is read by its typed asks (`chat_contract::ask`).
pub type Ask = Query<forge_contract::Contract>;
pub type SubmitForge = Submit<forge_contract::Contract>;

/// Sends `op` and says how it ended, once that is known ([`Host::ended`]).
pub(crate) async fn submitted(host: Host, op: forge_contract::Op) -> Ended {
    let answer = host.ask::<SubmitForge>(op).await;
    host.ended(forge_contract::PROGRAM, answer).await
}
