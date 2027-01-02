//! The `workspace` program's `ducktape.warning` module: what an op opens to an agent on a person's computer,
//! in the words the app asks them with before their key signs it. It names the agent and each folder,
//! whichever app or agent wants it. And which of its ops count, and so take the guard of an account that has
//! one.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use describe::{DRAWN, Description, Value, around};
use identity_role::AccountNumber;
use workspace_contract::{Op, Opened, Reach};

use crate::sentences::PACK;

describe::export!(Op, warning, counts = workspace_contract::counts);

pub fn warning(op: &Op) -> Description {
    match op {
        Op::Reach { node, agent, reach } => match reach {
            Some(Reach::Unconfined) => asked(node, *agent, || {
                vec![say!(it_can_do_all_you_can).to_owned()]
            }),
            Some(Reach::Confined { opened }) => opens(node, *agent, opened, &[], || {
                vec![say!(replace_with_network).to_owned()]
            }),
            Some(Reach::Full { opened, connect }) => opens(node, *agent, opened, connect, || {
                vec![say!(replace_isolated).to_owned()]
            }),
            None => Description::default(),
        },
        Op::ChangeReach {
            node,
            agent,
            open,
            close,
            connect,
            disconnect,
        } => opens(node, *agent, open, connect, || {
            let folders = close.iter().map(|path| say!(remove_path, path));
            let ports = disconnect.iter().map(u16::to_string);
            folders
                .chain(ports.map(|port| say!(remove_port, port)))
                .collect()
        }),
        #[allow(deprecated)]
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
        | Op::RouteAsking { .. } => Description::default(),
    }
}

fn opens(
    node: &[u8],
    agent: AccountNumber,
    opened: &[Opened],
    ports: &[u16],
    before: impl Fn() -> Vec<String>,
) -> Description {
    if opened.is_empty() && ports.is_empty() {
        return Description::default();
    }
    asked(node, agent, || {
        let folders = opened.iter().map(|open| match open.writable {
            true => say!(it_can_read_and_change, path = &open.path),
            false => say!(it_can_read, path = &open.path),
        });
        let ports = ports.iter().map(u16::to_string);
        let ports = ports.map(|port| say!(it_can_connect_to_port, port));
        let mut lines = before();
        lines.extend(folders.chain(ports));
        lines
    })
}

fn asked(node: &[u8], agent: AccountNumber, can: impl Fn() -> Vec<String>) -> Description {
    let (agent, computer) = ([Value::Account(agent)], [Value::Key(node.to_vec())]);
    Description::warning(PACK.in_each(|| {
        let ask = around(say!(let_agent_do_this, agent = DRAWN), &agent);
        let each = can().into_iter().map(|can| vec![Value::text(can)]);
        let ends = around(say!(that_computer_is, computer = DRAWN), &computer);
        [ask].into_iter().chain(each).chain([ends]).collect()
    }))
}

sentence::sentences!();
