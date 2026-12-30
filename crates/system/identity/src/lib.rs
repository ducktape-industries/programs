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

mod agreed;
mod ahead;
mod announced;
mod asking;
mod blocks;
mod card;
mod computers;
mod confirming;
mod devices;
mod entrusted;
mod ephemeral;
mod finding;
mod groups;
mod guards;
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

use ::program::BlobId;

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{To, Value, field};
    let account = |number: &AccountNumber| field("account", Value::Account(*number));
    let key = |key: &Vec<u8>| field("key", Value::Key(key.clone()));
    let optional = |text: &Option<String>| Value::Text(text.clone().unwrap_or_else(|| "—".into()));
    let party = |party: &Party| match party {
        Party::Account(number) => Value::Account(*number),
        Party::Program(program) => Value::Program(program.clone()),
    };
    let answers = |ownership: &Ownership| match ownership {
        Ownership::Owner => Value::text("its manager"),
        Ownership::Listed(parties) => Value::List(
            std::iter::once(Value::text("its manager"))
                .chain(parties.iter().map(party))
                .collect(),
        ),
        Ownership::Anyone => Value::text("anyone"),
    };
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
    let picture_shown = |picture: &Option<BlobId>| match picture {
        Some(blob) => Value::Hash(blob.digest().to_vec()),
        None => Value::text("—"),
    };
    let scheme = |scheme: &abi::Scheme| field("scheme", Value::text(format!("{scheme:?}")));
    let (title, fields) = match op {
        Op::SetStatus {
            account: number,
            text,
        } => (
            match text.as_deref().map(str::trim) {
                None | Some("") => "Clear custom status".into(),
                Some(_) => "Set custom status".into(),
            },
            vec![account(number), field("status", optional(text))],
        ),
        Op::Create { name, scheme: s } => (
            format!("Create · {name}"),
            vec![field("name", Value::text(name)), scheme(s)],
        ),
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
        Op::SetName {
            account: number,
            name,
        } => (
            format!("Set name · {name}"),
            vec![account(number), field("name", Value::text(name))],
        ),
        Op::SetProfile {
            account: number,
            avatar: picture,
            bio,
        } => (
            "Set profile".into(),
            vec![
                account(number),
                field("avatar", picture_shown(picture)),
                field("bio", optional(bio)),
            ],
        ),
        Op::SetAvatar {
            account: number,
            avatar: picture,
        } => (
            "Set picture".into(),
            vec![account(number), field("avatar", picture_shown(picture))],
        ),
        Op::SetLook {
            account: number,
            look,
            picture,
        } => (
            format!("Set look · {look:?}"),
            vec![account(number), field("picture", picture_shown(picture))],
        ),
        Op::SetStandIns { faces } => (
            "Set the faces of accounts with no picture".into(),
            vec![field("faces", Value::text(faces.len().to_string()))],
        ),
        Op::SetBio {
            account: number,
            bio,
        } => (
            "Set bio".into(),
            vec![
                account(number),
                field("bio", Value::text(bio.as_deref().unwrap_or("—"))),
            ],
        ),
        Op::Suspend { account: number } => ("Suspend".into(), vec![account(number)]),
        Op::Resume { account: number } => ("Resume".into(), vec![account(number)]),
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
        } => (
            "Set who it answers".into(),
            vec![account(number), field("answers", answers(ownership))],
        ),
        Op::AnswerParty {
            account: number,
            party: asked,
            answered,
        } => (
            match answered {
                true => "Answer one more".into(),
                false => "Stop answering".into(),
            },
            vec![account(number), field("party", party(asked))],
        ),
        Op::NarrowTo {
            account: number,
            party: asked,
        } => (
            "Answer only whom it is told".into(),
            vec![account(number), field("party", party(asked))],
        ),
        Op::SetScript {
            account: number,
            script,
        } => (
            "Set script".into(),
            match script {
                Some(script) => vec![
                    account(number),
                    field("calls", Value::Program(script.calls.clone())),
                    field("config", Value::text(&script.config)),
                ],
                None => vec![account(number), field("script", Value::text("—"))],
            },
        ),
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
        Op::NodeAccount { key, active } => (
            "Node account".into(),
            vec![
                field("key", Value::Key(key.clone())),
                field("acts", Value::Text(active.to_string())),
            ],
        ),
        Op::NodeInvited {
            key, name, invite, ..
        } => (
            format!("Node by invite · {name}"),
            vec![
                field("key", Value::Key(key.clone())),
                field("invite", Value::Key(invite.clone())),
            ],
        ),
        Op::AddEphemeralKey {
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
        Op::RemoveEphemeralKey { key } => (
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
        Op::ActFor {
            account: person,
            program,
            op,
        } => (
            "Act as someone who let you".into(),
            vec![
                field("as", Value::Account(*person)),
                field(
                    "op",
                    Value::Op {
                        to: To::Program(program.clone()),
                        op: op.clone(),
                    },
                ),
            ],
        ),
        Op::UseEntrusted {
            account: person,
            by,
            op,
        } => (
            "Use what someone was let do".into(),
            vec![
                field("as", Value::Account(*person)),
                field("by", Value::Account(*by)),
                field("op", Value::text(op)),
            ],
        ),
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
        } => {
            let ops = ops.iter().map(|WholeOp { program, op }| Value::Op {
                to: To::Program(program.clone()),
                op: op.clone(),
            });
            (
                "Do what someone agreed to ahead".into(),
                vec![
                    field("as", Value::Account(*person)),
                    field("asked by", Value::Account(*by)),
                    field("ops", Value::List(ops.collect())),
                ],
            )
        }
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
