//! The `identity` program's `ducktape.warning` module: what an identity op takes away, in the words the person is asked with
//! before their key signs it.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use describe::{Description, Value};
use identity_contract::{AccountNumber, Op};

use crate::sentences::PACK;

/// Where in a sentence an account or a key stands, which the app draws by the name it knows it by.
const DRAWN: &str = "\u{fffc}";

describe::export!(Op, warning);

pub fn warning(op: &Op) -> Description {
    match op {
        Op::RemoveKey { account, key } => said(|| {
            [
                around(
                    say!(a_key_of_who_stops_signing, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                around(
                    say!(key_can_no_longer_sign, key = DRAWN),
                    &[Value::Key(key.clone())],
                ),
            ]
        }),
        Op::Revoke { account } => revoked(std::slice::from_ref(account)),
        Op::RevokeMany { accounts } => revoked(accounts),
        Op::Suspend { account } => said(|| {
            [
                around(
                    say!(who_stops_until_resumed, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                vec![Value::text(say!(it_does_nothing_until_then))],
            ]
        }),
        Op::SetScript {
            account,
            script: None,
        } => said(|| {
            [
                around(
                    say!(who_stops_running, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                vec![Value::text(say!(no_program_acts_for_it))],
            ]
        }),
        Op::SetScript {
            script: Some(_), ..
        }
        | Op::Create { .. }
        | Op::CreateAgent { .. }
        | Op::AddKey { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::Resume { .. }
        | Op::SetOwnership { .. }
        | Op::AnswerParty { .. }
        | Op::SetBio { .. }
        | Op::NarrowTo { .. }
        | Op::SetManager { .. }
        | Op::SetStatus { .. }
        | Op::SetLook { .. }
        | Op::SetStandIns { .. }
        | Op::AddReaderKey { .. }
        | Op::Foreign { .. }
        | Op::PublishDeviceEntry { .. }
        | Op::RetireDeviceEntry { .. }
        | Op::ForeignCard { .. }
        | Op::Crossed { .. }
        | Op::Recrossed { .. }
        | Op::FoundDeviceGroup { .. }
        | Op::CommitDeviceGroup { .. }
        | Op::PublishDeviceKeyPackages { .. }
        | Op::SetAccountMlsKey { .. }
        | Op::ShareSecret { .. }
        | Op::PublishRecoveryKey { .. }
        | Op::SealToRecoveryKey { .. }
        | Op::NodeAccount { .. }
        | Op::ResourceAccount { .. }
        | Op::NodeInvited { .. }
        | Op::Invite { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
        | Op::CreateInvited { .. }
        | Op::AddKeyInvited { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::CarryOn
        | Op::Block { .. } => Description::default(),
    }
}

fn revoked(accounts: &[AccountNumber]) -> Description {
    let count = accounts.len();
    let who = accounts.iter();
    let who = who.flat_map(|account| [Value::text(", "), Value::Account(*account)]);
    let who: Vec<Value> = who.skip(1).collect();
    said(|| {
        let stops = match count {
            1 => say!(who_stops_for_good, who = DRAWN),
            _ => say!(accounts_stop_for_good, count, who = DRAWN),
        };
        [
            around(stops, &who),
            vec![Value::text(say!(every_key_is_dropped))],
        ]
    })
}

fn said(lines: impl Fn() -> [Vec<Value>; 2]) -> Description {
    let each = PACK.in_each(lines);
    let each = each
        .iter()
        .map(|(language, lines)| (*language, lines.as_slice()));
    Description::warning(&each.collect::<Vec<_>>())
}

fn around(sentence: String, drawn: &[Value]) -> Vec<Value> {
    let mut line = Vec::new();
    for (at, words) in sentence.split(DRAWN).enumerate() {
        if at > 0 {
            line.extend_from_slice(drawn);
        }
        if !words.is_empty() {
            line.push(Value::text(words));
        }
    }
    line
}

sentence::sentences!();
