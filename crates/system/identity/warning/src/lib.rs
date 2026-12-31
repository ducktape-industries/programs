//! The `identity` program's `ducktape.warning` module: what an identity op takes away or gives away, in the words the person
//! is asked with before their key signs it.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use describe::{DRAWN, Description, Value, around};
use identity_contract::{AccountNumber, Change, Holder, NamedOp, Op, Opening, Rights};

use validators_role::VOTE;

use crate::sentences::PACK;

describe::export!(Op, warning, counts = identity_contract::counts);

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
        Op::Pause {
            account,
            paused: true,
        }
        | Op::Suspend { account } => said(|| {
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
        } => runs_no_more(*account),
        Op::SetAccount { account, changes } if ends_without_a_script(changes) => {
            runs_no_more(*account)
        }
        Op::SetEphemeralKey {
            opens: Some(Opening { rights, .. }),
            ..
        }
        | Op::AddEphemeralKey { rights, .. } => said(|| {
            let does = match rights {
                Rights::Read => say!(link_lets_anyone_read),
                Rights::Other(_) => say!(link_lets_anyone_do_more),
            };
            [
                vec![Value::text(does)],
                vec![Value::text(say!(nobody_here_sees_who_read))],
            ]
        }),
        Op::AddGuard {
            consent, beside, ..
        } => guards(std::iter::once(&consent.key).chain(beside).collect()),
        Op::SetGuards { keys, guards: true } => guards(keys.iter().collect()),
        Op::SetGuards {
            keys,
            guards: false,
        } => said(|| {
            let count = keys.len();
            [
                around(
                    say!(keys_can_no_longer_approve_as_you, count, keys = DRAWN),
                    &by_key(keys),
                ),
                vec![Value::text(say!(after_the_last_any_key_does))],
            ]
        }),
        Op::Entrust {
            to,
            managed_by,
            ops,
        } => entrusted(*to, *managed_by, ops),
        Op::AgreeAhead { others } if !others.is_empty() => {
            agreed_ahead(others, || say!(any_other_agent_still_asks))
        }
        Op::AgreeAheadTo { by } => agreed_ahead(&[*by], || say!(this_adds_nobody_else)),
        Op::SetScript {
            script: Some(_), ..
        }
        | Op::Create { .. }
        | Op::MakeAgent { .. }
        | Op::CreateAgent { .. }
        | Op::AddKey { .. }
        | Op::SetName { .. }
        | Op::SetAccount { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::Pause { paused: false, .. }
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
        | Op::SetComputer { .. }
        | Op::NodeInvited { .. }
        | Op::Invite { .. }
        | Op::InviteFor { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
        | Op::SetEphemeralKey { opens: None, .. }
        | Op::RemoveEphemeralKey { .. }
        | Op::CreateInvited { .. }
        | Op::AddKeyInvited { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::CarryOn
        | Op::TakeBack { .. }
        | Op::GiveBack { .. }
        | Op::ActAs { .. }
        | Op::ActFor { .. }
        | Op::UseEntrusted { .. }
        | Op::AgreeAhead { .. }
        | Op::AskMeAgain
        | Op::DoAgreed { .. }
        | Op::Block { .. } => Description::default(),
    }
}

fn guards(keys: Vec<&Vec<u8>>) -> Description {
    let count = keys.len();
    let keys = by_key(keys);
    said(|| {
        [
            around(say!(keys_can_approve_as_you, count, keys = DRAWN), &keys),
            vec![Value::text(say!(only_keys_like_this_do_from_now_on))],
            vec![Value::text(say!(losing_them_all_is_for_good))],
        ]
    })
}

/// Whether the last word these changes say of a script is that there is none.
fn ends_without_a_script(changes: &[Change]) -> bool {
    let mut scripts = changes.iter().filter_map(|change| match change {
        Change::Script(script) => Some(script),
        _ => None,
    });
    scripts.next_back() == Some(&None)
}

fn runs_no_more(account: AccountNumber) -> Description {
    said(|| {
        [
            around(
                say!(who_stops_running, who = DRAWN),
                &[Value::Account(account)],
            ),
            vec![Value::text(say!(no_program_acts_for_it))],
        ]
    })
}

fn revoked(accounts: &[AccountNumber]) -> Description {
    let count = accounts.len();
    let who = by_name(accounts);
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

fn by_name(accounts: &[AccountNumber]) -> Vec<Value> {
    one_by_one(accounts.iter().map(|account| Value::Account(*account)))
}

fn by_key<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> Vec<Value> {
    one_by_one(keys.into_iter().map(|key| Value::Key(key.clone())))
}

/// Each a part of its line, since an app cuts a part that is long and never leaves one out.
fn one_by_one(named: impl Iterator<Item = Value>) -> Vec<Value> {
    let named = named.flat_map(|one| [Value::text(", "), one]);
    named.skip(1).collect()
}

fn agreed_ahead(others: &[AccountNumber], whose_not: fn() -> &'static str) -> Description {
    let who = by_name(others);
    said(|| {
        [
            around(say!(requests_from_who_need_no_yes, who = DRAWN), &who),
            vec![Value::text(say!(it_is_whatever_you_can_do))],
            vec![Value::text(say!(some_of_it_stays_done))],
            vec![Value::text(whose_not())],
            vec![Value::text(say!(your_keys_stay_yours))],
        ]
    })
}

fn entrusted(to: Holder, managed_by: Option<AccountNumber>, ops: &[NamedOp]) -> Description {
    let votes = ops.iter().any(|named| named.op == VOTE);
    let programs: BTreeSet<String> = ops.iter().map(|named| named.program.clone()).collect();
    said(|| {
        let (head, decides) = match to {
            Holder::Account(who) => {
                let decides = managed_by.map(|manager| match manager == who {
                    true => vec![Value::text(say!(it_decides_itself_what_it_does))],
                    false => {
                        let says = say!(manager_decides_what_it_does, manager = DRAWN);
                        around(says, &[Value::Account(manager)])
                    }
                });
                let head = say!(who_can_do_this_as_you, who = DRAWN);
                (around(head, &[Value::Account(who)]), decides)
            }
            Holder::Owners => {
                let decides = Value::text(say!(who_changes_the_owners_decides));
                let head = Value::text(say!(owners_can_do_this_as_you));
                (vec![head], Some(vec![decides]))
            }
        };
        let named = ops.iter().map(|named| {
            let (op, program) = named.spoken();
            Value::text(say!(op_in_program, op, program))
        });
        let covers = around(
            say!(this_covers_ops_and_nothing_else, ops = DRAWN),
            &one_by_one(named),
        );
        let reaches = votes.then(|| vec![Value::text(say!(a_vote_reaches_everything))]);
        let ends = vec![Value::text(say!(it_stops_once_taken_back))];
        let programs = programs.iter().cloned().map(Value::Program);
        let exactly = around(
            say!(exact_names_of_programs, programs = DRAWN),
            &one_by_one(programs),
        );
        let lines = [
            Some(head),
            Some(covers),
            reaches,
            decides,
            Some(ends),
            Some(exactly),
        ];
        lines.into_iter().flatten().collect::<Vec<_>>()
    })
}

fn said<L: AsRef<[Vec<Value>]>>(lines: impl Fn() -> L) -> Description {
    Description::warning(PACK.in_each(|| lines().as_ref().to_vec()))
}

sentence::sentences!();
