//! A packet the program filling a protocol role on another network sent, as crosspond hands it on:
//! the row crosspond keeps while it runs, and the run.
use abi::AccountNumber;
use program::crosspond::Delivered;
use program::{Error, MessageId, MockChain};

const ANY_PACKET: [u8; 32] = [7; 32];
const RUNNING_FOR: u8 = 3;
const MESSAGE: u64 = u64::MAX;

pub fn run(
    chain: &MockChain,
    link: u64,
    role: &str,
    account: AccountNumber,
    op: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    let roles = chain.env(abi::role::CROSSPOND).roles;
    let crosspond = roles.get(abi::role::CROSSPOND).unwrap().clone();
    let fills = roles.get(role).unwrap().clone();
    let row = store::Map::<(String, u64), ()>::new("replies/").key(&(crosspond.clone(), MESSAGE));
    let running = abi::encode(&((link, MESSAGE), ANY_PACKET, RUNNING_FOR, role));
    let host = chain.host(&crosspond);
    host.borrow_mut().state.insert(row.clone(), running);
    let delivered = Delivered {
        via: Some(role.to_owned()),
        op,
    };
    let id = MessageId {
        program: crosspond,
        seq: MESSAGE,
    };
    let ran = chain.submit_message(id, account, fills, &delivered);
    host.borrow_mut().state.remove(&row);
    ran
}
