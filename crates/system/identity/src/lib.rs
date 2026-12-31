//! The `identity` program: accounts, and who acts as each. Everything that
//! acts is an account: a user (the keys they hold), a program account (the
//! keys it or its manager adds, and the script that runs its actions) and
//! a system account (the one the kernel registers as it admits a program). Who edits an
//! account is its key's list in the access program, owned by the user, the program account's
//! manager or the system account itself. A view links the types, rules and [`Identity`]
//! program as they are (`view.rs` is what a view shows of an account).
//!
//! It fills the kernel's identity role: [`Op`], [`Query`] and [`Reply`] are
//! `identity_contract`'s, and the kernel's own `RegisterProgram` and
//! `RenameProgram` reach `Program::kernel`. Who may do what, op by op:
//! `docs/roles.md` at the repository root.
#[macro_use(say)]
extern crate sentence as _;

mod acting;
mod agreed;
mod ahead;
mod announced;
mod asking;
mod blocks;
mod card;
mod computers;
mod confirming;
mod deeds;
mod described;
mod devices;
mod entrusted;
mod ephemeral;
mod finding;
mod groups;
mod guards;
mod guests;
mod invites;
mod kept;
mod let_in;
mod line;
mod operators;
mod program;
mod recovery;
mod refusals;
mod rules;
mod stand_ins;
#[cfg(test)]
mod tests;
mod upgrade;

pub use identity_contract::*;
pub use program::Identity;
pub use rules::account_key;

use std::collections::BTreeSet;

use described::{changed, done_as, node, used};

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let account = |number: &AccountNumber| field("account", Value::Account(*number));
    let key = |key: &Vec<u8>| field("key", Value::Key(key.clone()));
    let optional = |text: &Option<String>| Value::Text(text.clone().unwrap_or_else(|| "—".into()));
    let holder = |to: &Holder| match to {
        Holder::Account(number) => Value::Account(*number),
        Holder::Owners => Value::text("whoever owns the network"),
    };
    let named = |ops: &[NamedOp]| {
        let ops = ops.iter();
        let ops = ops.map(|named| {
            let (op, program) = named.spoken();
            Value::text(format!("{op} in {program}"))
        });
        Value::List(ops.collect())
    };
    let scheme = |scheme: &abi::Scheme| field("scheme", Value::text(format!("{scheme:?}")));
    let (title, fields) = match op {
        Op::SetStatus {
            account: number,
            text,
        } => changed(*number, &[Change::Status(text.clone())]),
        Op::Create { name, scheme: s } => (
            format!("Create · {name}"),
            vec![field("name", Value::text(name)), scheme(s)],
        ),
        Op::MakeAgent {
            name,
            manager,
            changes,
        } => {
            let named = field("name", Value::text(name));
            let manager = manager.map(|manager| field("manager", Value::Account(manager)));
            let changes = changes
                .iter()
                .flat_map(|change| described::change(change).1);
            let fields = std::iter::once(named).chain(manager).chain(changes);
            (format!("Create agent · {name}"), fields.collect())
        }
        Op::CreateAgent { name } => (
            format!("Create agent · {name}"),
            vec![field("name", Value::text(name))],
        ),
        Op::AddKey {
            scheme: s,
            label,
            consent,
        } => (
            "Add key".into(),
            vec![
                scheme(s),
                field("label", optional(label)),
                field("key", Value::Key(consent.key.clone())),
                account(&consent.account),
                field("expires at", Value::Time(consent.expires_at)),
            ],
        ),
        Op::RemoveKey {
            account: number,
            key,
        } => (
            "Remove key".into(),
            vec![account(number), field("key", Value::Key(key.clone()))],
        ),
        Op::SetAccount {
            account: number,
            changes,
        } => changed(*number, changes),
        Op::SetName {
            account: number,
            name,
        } => changed(*number, &[Change::Name(name.clone())]),
        Op::SetProfile {
            account: number,
            avatar,
            bio,
        } => {
            let changes = [Change::Avatar(*avatar), Change::Bio(bio.clone())];
            ("Set profile".into(), changed(*number, &changes).1)
        }
        Op::SetAvatar {
            account: number,
            avatar,
        } => changed(*number, &[Change::Avatar(*avatar)]),
        Op::SetLook {
            account: number,
            look,
            picture,
        } => {
            let (look, picture) = (*look, *picture);
            changed(*number, &[Change::Look { look, picture }])
        }
        Op::SetStandIns { faces } => (
            "Set the faces of accounts with no picture".into(),
            vec![field("faces", Value::text(faces.len().to_string()))],
        ),
        Op::AnswerGuestsBy { agent: Some(agent) } => (
            "Have one agent answer the people of other networks".into(),
            vec![account(agent)],
        ),
        Op::AnswerGuestsBy { agent: None } => (
            "Have every agent answer the people of other networks".into(),
            vec![],
        ),
        Op::SetBio {
            account: number,
            bio,
        } => changed(*number, &[Change::Bio(bio.clone())]),
        Op::Pause {
            account: number,
            paused: true,
        }
        | Op::Suspend { account: number } => ("Suspend".into(), vec![account(number)]),
        Op::Pause {
            account: number,
            paused: false,
        }
        | Op::Resume { account: number } => ("Resume".into(), vec![account(number)]),
        Op::Revoke { account: number } => ("Revoke".into(), vec![account(number)]),
        Op::RevokeMany { accounts } => (
            format!("Revoke {} accounts", accounts.len()),
            vec![field(
                "accounts",
                Value::List(accounts.iter().copied().map(Value::Account).collect()),
            )],
        ),
        Op::SetOwnership {
            account: number,
            ownership,
        } => changed(
            *number,
            &[Change::Answers(Answering::Whole(ownership.clone()))],
        ),
        Op::AnswerParty {
            account: number,
            party,
            answered,
        } => {
            let answers = Answering::One {
                party: party.clone(),
                answered: *answered,
            };
            changed(*number, &[Change::Answers(answers)])
        }
        Op::NarrowTo {
            account: number,
            party,
        } => changed(
            *number,
            &[Change::Answers(Answering::NarrowedTo(party.clone()))],
        ),
        Op::SetScript {
            account: number,
            script,
        } => changed(*number, &[Change::Script(script.clone())]),
        Op::SetManager {
            account: number,
            manager,
        } => (
            "Set manager".into(),
            vec![account(number), field("manager", Value::Account(*manager))],
        ),
        Op::AddReaderKey {
            account: number,
            scheme: s,
            key,
            label,
        } => (
            "Add reader key".into(),
            vec![
                account(number),
                scheme(s),
                field("key", Value::Key(key.clone())),
                field("label", optional(label)),
            ],
        ),
        Op::CarryOn => (
            "Move identity's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Foreign {
            link,
            account,
            name,
        } => (
            "Foreign account".into(),
            vec![
                field("link", Value::Text(link.to_string())),
                field("account", Value::Text(account.to_string())),
                field("name", Value::Text(name.clone())),
            ],
        ),
        Op::ForeignCard {
            link,
            account,
            card,
        } => (
            "Foreign card".into(),
            vec![
                field("link", Value::Text(link.to_string())),
                field("account", Value::Text(account.to_string())),
                field("name", Value::Text(card.name.clone())),
            ],
        ),
        Op::Crossed {
            link,
            account,
            card,
            pictured,
        }
        | Op::Recrossed {
            link,
            account,
            card,
            pictured,
        } => (
            "Foreign card".into(),
            vec![
                field("link", Value::Text(link.to_string())),
                field("account", Value::Text(account.to_string())),
                field(
                    "name",
                    Value::Text(card.read().map(|card| card.name).unwrap_or_default()),
                ),
                field("picture held", Value::Text(pictured.to_string())),
            ],
        ),
        Op::PublishDeviceEntry {
            kind,
            program,
            agreement_key,
            mls_signature_key,
            ..
        } => (
            "Publish device entry".into(),
            vec![
                field("program", Value::Program(program.clone())),
                field(
                    "kind",
                    Value::text(match kind {
                        DeviceKind::Person => "person",
                        DeviceKind::Node => "node",
                    }),
                ),
                field("agreement key", Value::Key(agreement_key.to_vec())),
                field("MLS signature key", Value::Key(mls_signature_key.to_vec())),
            ],
        ),
        Op::RetireDeviceEntry { program } => (
            "Retire device entry".into(),
            vec![field("program", Value::Program(program.clone()))],
        ),
        Op::FoundDeviceGroup {
            program,
            generation,
            ..
        } => (
            "Found device group".into(),
            vec![
                field("program", Value::Program(program.clone())),
                field("generation", Value::Text(generation.to_string())),
            ],
        ),
        Op::CommitDeviceGroup { program, .. } => (
            "Commit device group".into(),
            vec![field("program", Value::Program(program.clone()))],
        ),
        Op::PublishDeviceKeyPackages {
            program,
            key_packages,
            ..
        } => (
            "Publish device KeyPackages".into(),
            vec![
                field("program", Value::Program(program.clone())),
                field("KeyPackages", Value::Text(key_packages.len().to_string())),
            ],
        ),
        Op::SetAccountMlsKey {
            program,
            generation,
            epoch,
            mls_signature_key,
            ..
        } => (
            "Set account MLS key".into(),
            vec![
                field("program", Value::Program(program.clone())),
                field("generation", Value::Text(generation.to_string())),
                field("epoch", Value::Text(epoch.to_string())),
                field("MLS signature key", Value::Key(mls_signature_key.to_vec())),
            ],
        ),
        Op::ShareSecret {
            program,
            generation,
            epoch,
            ..
        } => (
            "Share secret".into(),
            vec![
                field("program", Value::Program(program.clone())),
                field("generation", Value::Text(generation.to_string())),
                field("epoch", Value::Text(epoch.to_string())),
            ],
        ),
        Op::Invite { key } => (
            "Invite a device".into(),
            vec![field("invite", Value::Key(key.clone()))],
        ),
        Op::InviteFor { key, minutes } => (
            "Invite a device".into(),
            vec![
                field("invite", Value::Key(key.clone())),
                field("minutes", Value::Text(minutes.to_string())),
            ],
        ),
        Op::InviteNode { key, owner } => (
            "Invite a computer".into(),
            (key.iter()
                .map(|key| field("invite", Value::Key(key.clone()))))
            .chain(owner.map(|owner| field("owner", Value::Account(owner))))
            .collect(),
        ),
        Op::WithdrawInvite { key } => (
            "Withdraw invite".into(),
            vec![field("invite", Value::Key(key.clone()))],
        ),
        Op::CreateInvited {
            name,
            scheme: s,
            invite,
            ..
        } => (
            format!("Create · {name}"),
            vec![
                field("name", Value::text(name)),
                scheme(s),
                field("invite", Value::Key(invite.clone())),
            ],
        ),
        Op::AddKeyInvited {
            scheme: s,
            label,
            consent,
            invite,
            ..
        } => (
            "Add key".into(),
            vec![
                scheme(s),
                field("label", optional(label)),
                field("key", Value::Key(consent.key.clone())),
                account(&consent.account),
                field("expires at", Value::Time(consent.expires_at)),
                field("invite", Value::Key(invite.clone())),
            ],
        ),
        Op::PublishRecoveryKey {
            scheme,
            sealing_key,
        } => (
            "Publish recovery key".into(),
            vec![
                field("sealed by", Value::text(scheme)),
                field("sealing key", Value::Key(sealing_key.clone())),
            ],
        ),
        Op::SealToRecoveryKey {
            key,
            program,
            generation,
            epoch,
            ..
        } => (
            "Seal to recovery key".into(),
            vec![
                field("key", Value::Key(key.clone())),
                field("program", Value::Program(program.clone())),
                field("generation", Value::Text(generation.to_string())),
                field("epoch", Value::Text(epoch.to_string())),
            ],
        ),
        Op::Block {
            account: number,
            blocked,
        } => (
            match blocked {
                true => "Block".into(),
                false => "Unblock".into(),
            },
            vec![account(number)],
        ),
        Op::SetComputer {
            key,
            to: Computer::Acts,
        }
        | Op::NodeAccount { key, active: true } => node(key, true),
        Op::SetComputer {
            key,
            to: Computer::Stopped,
        }
        | Op::NodeAccount { key, active: false } => node(key, false),
        Op::SetComputer {
            key,
            to: Computer::Invited { name, invite, .. },
        }
        | Op::NodeInvited {
            key, name, invite, ..
        } => (
            format!("Node by invite · {name}"),
            vec![
                field("key", Value::Key(key.clone())),
                field("invite", Value::Key(invite.clone())),
            ],
        ),
        Op::SetEphemeralKey {
            key,
            opens:
                Some(Opening {
                    place,
                    rights,
                    until,
                    proof: _,
                }),
        }
        | Op::AddEphemeralKey {
            key,
            place,
            rights,
            until,
            proof: _,
        } => (
            match rights {
                Rights::Read => "Let whoever has a link read this".into(),
                Rights::Other(_) => "Let whoever has a link do more with this than read it".into(),
            },
            vec![
                field(
                    &place.kind,
                    Value::Item {
                        program: place.program.clone(),
                        path: place.id.split('/').map(str::to_owned).collect(),
                        said: place.id.clone(),
                    },
                ),
                field("until", Value::Time(*until)),
                field("link", Value::Key(key.clone())),
            ],
        ),
        Op::AddGuard {
            scheme: _,
            label,
            consent,
            beside,
        } => (
            "Let a key approve for your account".into(),
            [
                key(&consent.key),
                field("label", optional(label)),
                account(&consent.account),
            ]
            .into_iter()
            .chain(beside.iter().map(key))
            .collect(),
        ),
        Op::SetGuards { keys, guards } => (
            match guards {
                true => "Let keys approve for your account".into(),
                false => "Let keys approve for your account no longer".into(),
            },
            keys.iter().map(key).collect(),
        ),
        Op::SetEphemeralKey { key, opens: None } | Op::RemoveEphemeralKey { key } => (
            "Close a link".into(),
            vec![field("link", Value::Key(key.clone()))],
        ),
        Op::ResourceAccount { kind, id, name } => (
            "Account of a resource".into(),
            vec![
                field("kind", Value::Text(kind.clone())),
                field("id", Value::Text(id.clone())),
                field("name", Value::Text(name.clone())),
            ],
        ),
        Op::Entrust {
            to,
            managed_by,
            ops,
        } => {
            let decides = managed_by.filter(|manager| *to != Holder::Account(*manager));
            let managed_by = decides.map(|manager| field("managed by", Value::Account(manager)));
            let fields = [field("who", holder(to))].into_iter().chain(managed_by);
            let programs: BTreeSet<String> = ops.iter().map(|op| op.program.clone()).collect();
            let programs = Value::List(programs.into_iter().map(Value::Program).collect());
            (
                "Let someone act as you".into(),
                fields
                    .chain([field("for", named(ops)), field("programs", programs)])
                    .collect(),
            )
        }
        Op::TakeBack { to, ops } => (
            "Take back what someone does as you".into(),
            vec![
                field("who", holder(to)),
                field(
                    "for",
                    match ops.is_empty() {
                        true => Value::text("everything they do as you"),
                        false => named(ops),
                    },
                ),
            ],
        ),
        Op::GiveBack {
            account: person,
            ops,
        } => (
            "Stop acting as someone who let you".into(),
            vec![
                field("as", Value::Account(*person)),
                field(
                    "for",
                    match ops.is_empty() {
                        true => Value::text("everything you do as them"),
                        false => named(ops),
                    },
                ),
            ],
        ),
        Op::ActAs {
            account: person,
            by,
            what: Doing::Ops(ops),
        } => done_as(*person, *by, ops),
        Op::ActFor {
            account: person,
            program,
            op,
        } => {
            let (program, op) = (program.clone(), op.clone());
            done_as(*person, None, &[WholeOp { program, op }])
        }
        Op::ActAs {
            account: person,
            by,
            what: Doing::Own(op),
        } => used(*person, *by, op),
        Op::UseEntrusted {
            account: person,
            by,
            op,
        } => used(*person, Some(*by), op),
        Op::AgreeAhead { others } => {
            let others = others.iter().copied().map(Value::Account);
            (
                "Turn on auto approvals".into(),
                vec![field("what comes from", Value::List(others.collect()))],
            )
        }
        Op::AgreeAheadTo { by } => (
            "Turn on auto approvals".into(),
            vec![field("what comes from", Value::Account(*by))],
        ),
        Op::AskMeAgain => ("Turn off auto approvals".into(), Vec::new()),
        Op::DoAgreed {
            account: person,
            by,
            ops,
        } => done_as(*person, Some(*by), ops),
        Op::AskToJoin { scheme: s, .. } => ("Ask to join an account".into(), vec![scheme(s)]),
        Op::StopAsking { request } => (
            "Stop asking to join an account".into(),
            vec![field("request", Value::Text(request.to_string()))],
        ),
        Op::AnswerAsking { request, .. } => (
            "Answer a device that asks to join".into(),
            vec![field("request", Value::Text(request.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

sentence::sentences!();
