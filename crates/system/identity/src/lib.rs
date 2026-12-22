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
mod devices;
mod groups;
mod invites;
mod program;
mod recovery;
mod rules;
#[cfg(test)]
mod tests;
pub mod view;
mod warning;

pub use ::program::{AccountNumber, Ownership, Party};
pub use crosspond_contract::LinkId;
pub use identity_contract::*;
pub use program::Identity;
pub use rules::account_key;
pub use warning::warning;

pub use store::{PageRequest, PageResponse};

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let account = |number: &AccountNumber| field("account", Value::Account(*number));
    let optional = |text: &Option<String>| Value::Text(text.clone().unwrap_or_else(|| "—".into()));
    let answers = |ownership: &Ownership| match ownership {
        Ownership::Owner => Value::text("its manager"),
        Ownership::Listed(parties) => Value::List(
            std::iter::once(Value::text("its manager"))
                .chain(parties.iter().map(|party| match party {
                    Party::Account(number) => Value::Account(*number),
                    Party::Program(program) => Value::Program(program.clone()),
                }))
                .collect(),
        ),
        Ownership::Anyone => Value::text("anyone"),
    };
    let scheme = |scheme: &abi::Scheme| field("scheme", Value::text(format!("{scheme:?}")));
    let (title, fields) = match op {
        Op::SetStatus {
            account: number,
            text,
        } => (
            "Set custom status".into(),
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
            avatar,
            bio,
        } => (
            "Set profile".into(),
            vec![
                account(number),
                field(
                    "avatar",
                    avatar.map_or_else(
                        || Value::text("—"),
                        |blob| Value::Hash(blob.digest().to_vec()),
                    ),
                ),
                field("bio", optional(bio)),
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
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<AccountNumber>, open: &str| {
                bound.map_or_else(|| Value::text(open), Value::Account)
            };
            (
                "Migrate".into(),
                vec![
                    field("height", Value::Text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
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
        Op::Index { limit } => (
            "Index".into(),
            vec![field("limit", Value::Text(limit.to_string()))],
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
        Op::NodeAccount { key, active } => (
            "Node account".into(),
            vec![
                field("key", Value::Key(key.clone())),
                field("acts", Value::Text(active.to_string())),
            ],
        ),
    };
    describe::Description { title, fields }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Create",
            "CreateAgent",
            "AddKey",
            "RemoveKey",
            "SetName",
            "SetProfile",
            "Suspend",
            "Resume",
            "Revoke",
            "SetOwnership",
            "SetScript",
            "-",
            "Migrate",
            "SetManager",
            "SetStatus",
            "RevokeMany",
            "AddReaderKey",
            "Index",
            "Foreign",
            "PublishDeviceEntry",
            "RetireDeviceEntry",
            "ForeignCard",
            "FoundDeviceGroup",
            "CommitDeviceGroup",
            "PublishDeviceKeyPackages",
            "SetAccountMlsKey",
            "ShareSecret",
            "NodeAccount",
            "Invite",
            "WithdrawInvite",
            "CreateInvited",
            "AddKeyInvited",
            "PublishRecoveryKey",
            "SealToRecoveryKey",
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "OfKey",
            "OfProgram",
            "Profile",
            "Profiles",
            "Runs",
            "Get",
            "Generation",
            "Resolve",
            "List",
            "Managed",
            "Answers",
            "Hears",
            "Narrowed",
            "Status",
            "RemovalAgreements",
            "ReadsAs",
            "ReaderKeys",
            "OfForeign",
            "ForeignNamed",
            "Device",
            "Devices",
            "Removals",
            "Founder",
            "LinkPreviews",
            "Being",
            "HomeCard",
            "DeviceGroup",
            "AccountLeaves",
            "DeviceGroupCommits",
            "DeviceGroupWelcome",
            "DeviceKeyPackages",
            "DeviceGroupChain",
            "SharedSecret",
            "Departed",
            "Departures",
            "Invite",
            "Invites",
            "DeviceEntry",
            "DeviceEntries",
            "GroupsWithout",
            "RecoveryKeys",
            "RecoveryKeysToSeal",
            "RecoverySeals",
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Number",
            "Profile",
            "Profiles",
            "Account",
            "Generation",
            "Resolved",
            "Accounts",
            "Answers",
            "Hears",
            "Narrowed",
            "Status",
            "RemovalAgreements",
            "ReaderKeys",
            "Numbers",
            "Device",
            "Devices",
            "Removals",
            "LinkPreviews",
            "Being",
            "HomeCard",
            "DeviceGroup",
            "AccountLeaves",
            "Sealed",
            "Welcome",
            "KeyPackages",
            "Departed",
            "SharedSecret",
            "Departures",
            "Invites",
            "Programs",
            "RecoveryKeys",
            "RecoverySeals",
        ]
    );
}
