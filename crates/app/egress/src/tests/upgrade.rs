//! What an upgrade leaves of the rows earlier builds kept.
use super::*;

#[test]
fn an_upgrade_lets_go_of_who_said_they_serve_and_keeps_each_service() {
    let chain = chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let let_go = ["node/", "serving/", "served/"];
    for prefix in let_go {
        run().set(format!("{prefix}one").into_bytes(), vec![1]);
    }
    moves::walked(run, crate::upgrade::MOVES);
    for prefix in let_go {
        assert!(run().scan(::program::Range::prefix(prefix)).is_empty());
    }
    assert!(crate::state::SERVICES.has(&run(), &SERVICE.to_owned()));
}
