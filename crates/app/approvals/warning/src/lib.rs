//! The `approvals` program's `ducktape.warning` module: which of its ops count, and so take the guard of an
//! account that has one. None takes away what the words on the card, its describe module's, don't say.
use approvals_contract::Op;
use describe::Description;

describe::export!(Op, warning, counts = approvals_contract::counts);

pub fn warning(_: &Op) -> Description {
    Description::default()
}
