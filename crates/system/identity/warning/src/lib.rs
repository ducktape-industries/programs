//! The `identity` program's `ducktape.warning` module: what an identity op takes away or gives away, in the words the person
//! is asked with before their key signs it.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use describe::{DRAWN, Description, Value, around};
use identity_contract::{
    AccountNumber, Answering, Change, Doing, Holder, NamedOp, Op, Opening, Ownership, Party, Rights,
};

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
        Op::AddReaderKey { account, key, .. } => said(|| {
            [
                around(
                    say!(a_key_reads_as_who, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                around(
                    say!(reader_key_cannot_sign, key = DRAWN),
                    &[Value::Key(key.clone())],
                ),
                vec![Value::text(say!(remove_it_to_stop_future_reads))],
            ]
        }),
        Op::AddKey { consent, .. } | Op::AddKeyInvited { consent, .. } => said(|| {
            [
                around(
                    say!(another_key_signs_as_who, who = DRAWN),
                    &[Value::Account(consent.account)],
                ),
                around(
                    say!(key_on_the_consent, key = DRAWN),
                    &[Value::Key(consent.key.clone())],
                ),
                vec![Value::text(say!(remove_the_new_key))],
            ]
        }),
        Op::PublishRecoveryKey { sealing_key, .. } => said(|| {
            [
                vec![Value::text(say!(a_key_can_open_recovery_copies))],
                around(
                    say!(stop_new_copies, key = DRAWN),
                    &[Value::Key(sealing_key.clone())],
                ),
            ]
        }),
        Op::SetManager { account, manager } => said(|| {
            [
                around(
                    say!(who_changes_hands, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                if account == manager {
                    vec![Value::text(say!(only_a_vote_can_give_it_back))]
                } else {
                    around(
                        say!(manager_can_give_it_back, manager = DRAWN),
                        &[Value::Account(*manager)],
                    )
                },
                vec![Value::text(say!(signing_keys_stay))],
            ]
        }),
        Op::Invite { .. } | Op::InviteFor { .. } => said(|| {
            [
                vec![Value::text(say!(invite_lets_someone_in))],
                vec![Value::text(say!(withdraw_the_unused_invite))],
            ]
        }),
        Op::InviteNode { key, owner } => said(|| {
            [
                match owner {
                    Some(owner) => around(
                        say!(invite_a_computer_for_who, who = DRAWN),
                        &[Value::Account(*owner)],
                    ),
                    None => vec![Value::text(say!(invite_a_computer))],
                },
                vec![Value::text(if key.is_some() {
                    say!(your_computer_joins_at_once)
                } else {
                    say!(the_owner_must_accept)
                })],
                vec![Value::text(say!(withdraw_the_unused_invite))],
            ]
        }),
        Op::ActAs {
            account,
            what: Doing::Ops(ops),
            ..
        }
        | Op::DoAgreed { account, ops, .. } => carried(
            *account,
            ops.iter().map(|op| Value::Program(op.program.clone())),
        ),
        Op::ActFor {
            account, program, ..
        } => carried(*account, std::iter::once(Value::Program(program.clone()))),
        Op::Pause {
            account,
            paused: false,
        }
        | Op::Resume { account } => said(|| {
            [
                around(
                    say!(who_acts_again, who = DRAWN),
                    &[Value::Account(*account)],
                ),
                vec![Value::text(say!(pause_it_in_settings))],
            ]
        }),
        Op::SetAccount { account, changes } => changing(Value::Account(*account), changes),
        Op::MakeAgent { name, changes, .. } => changing(Value::text(name), changes),
        Op::SetScript { account, script } => {
            changing(Value::Account(*account), &[Change::Script(script.clone())])
        }
        Op::SetOwnership { account, ownership } => changing(
            Value::Account(*account),
            &[Change::Answers(Answering::Whole(ownership.clone()))],
        ),
        Op::AnswerParty {
            account,
            party,
            answered,
        } => changing(
            Value::Account(*account),
            &[Change::Answers(Answering::One {
                party: party.clone(),
                answered: *answered,
            })],
        ),
        Op::NarrowTo { account, party } => changing(
            Value::Account(*account),
            &[Change::Answers(Answering::NarrowedTo(party.clone()))],
        ),
        Op::AnswerGuestsBy { agent } => said(|| match agent {
            Some(agent) => [
                around(
                    say!(who_alone_answers_guests, who = DRAWN),
                    &[Value::Account(*agent)],
                ),
                vec![Value::text(say!(guests_may_have_it_do_what_it_may))],
            ],
            None => [
                vec![Value::text(say!(every_agent_answers_guests))],
                vec![Value::text(say!(guests_may_have_each_do_what_it_may))],
            ],
        }),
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
        Op::Create { .. }
        | Op::CreateAgent { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::SetBio { .. }
        | Op::SetStatus { .. }
        | Op::SetLook { .. }
        | Op::SetStandIns { .. }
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
        | Op::SealToRecoveryKey { .. }
        | Op::NodeAccount { .. }
        | Op::ResourceAccount { .. }
        | Op::SetComputer { .. }
        | Op::NodeInvited { .. }
        | Op::WithdrawInvite { .. }
        | Op::SetEphemeralKey { opens: None, .. }
        | Op::RemoveEphemeralKey { .. }
        | Op::CreateInvited { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::CarryOn
        | Op::TakeBack { .. }
        | Op::GiveBack { .. }
        | Op::ActAs {
            what: Doing::Own(_),
            ..
        }
        | Op::UseEntrusted { .. }
        | Op::AgreeAhead { .. }
        | Op::AskMeAgain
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

fn carried(account: AccountNumber, programs: impl Iterator<Item = Value>) -> Description {
    let programs = one_by_one(programs);
    said(|| {
        [
            around(say!(acting_as_who, who = DRAWN), &[Value::Account(account)]),
            around(say!(sent_to_programs, programs = DRAWN), &programs),
        ]
    })
}

fn party(party: &Party) -> Value {
    match party {
        Party::Account(number) => Value::Account(*number),
        Party::Program(name) => Value::Program(name.clone()),
    }
}

fn changing(who: Value, changes: &[Change]) -> Description {
    let script = changes.iter().rev().find_map(|change| match change {
        Change::Script(script) => Some(script),
        _ => None,
    });
    let answers = changes
        .iter()
        .filter_map(|change| match change {
            Change::Answers(Answering::Whole(Ownership::Anyone)) => Some(None),
            Change::Answers(Answering::Whole(Ownership::Listed(list))) if !list.is_empty() => {
                Some(Some(one_by_one(list.iter().map(party))))
            }
            Change::Answers(
                Answering::One {
                    party: p,
                    answered: true,
                }
                | Answering::NarrowedTo(p),
            ) => Some(Some(vec![party(p)])),
            _ => None,
        })
        .collect::<Vec<_>>();
    let grants_nothing = script.is_none() && answers.is_empty();
    if grants_nothing {
        return Description::default();
    }
    said(|| {
        let who = std::slice::from_ref(&who);
        let mut lines = Vec::new();
        match script {
            Some(Some(script)) => {
                lines.push(around(say!(who_runs_under_a_program, who = DRAWN), who));
                lines.push(around(
                    say!(program_can_act, program = DRAWN),
                    &[Value::Program(script.calls.clone())],
                ));
            }
            Some(None) => {
                lines.push(around(say!(who_stops_running, who = DRAWN), who));
                lines.push(vec![Value::text(say!(no_program_acts_for_it))]);
            }
            None => {}
        }
        if !answers.is_empty() {
            lines.push(around(say!(who_takes_requests, who = DRAWN), who));
            for parties in &answers {
                lines.push(match parties {
                    None => vec![Value::text(say!(anyone_can_ask))],
                    Some(parties) => around(say!(these_can_ask, these = DRAWN), parties),
                });
            }
            lines.push(vec![Value::text(say!(change_it_in_agent_settings))]);
        }
        lines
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
