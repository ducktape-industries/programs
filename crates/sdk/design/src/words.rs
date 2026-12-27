//! What a person reads of an account beside its name, and in the place of a name it does not have, each in both
//! languages.
use identity_contract::{AccountNumber, Category, Kind, Standing};
use program::Principal;

use crate::{program_name, says};

/// The badge beside an account's name: "Agent · managed by Ada", or "Program · valset" for a system account. A user
/// wears none. `name_of` names the manager.
pub fn badge(kind: &Kind, name_of: impl FnOnce(AccountNumber) -> Option<String>) -> Option<String> {
    match kind {
        Kind::User => None,
        Kind::Program {
            manager,
            category: Category::Agent,
            ..
        } => Some(managed(says!("Agent", "에이전트"), name_of(*manager))),
        Kind::Program {
            manager,
            category: Category::Resource,
            ..
        } => Some(managed(says!("Resource", "리소스"), name_of(*manager))),
        Kind::Program {
            category: Category::Other(_),
            ..
        } => None,
        Kind::System(program) => Some(says!(
            format!("Program · {program}"),
            format!("프로그램 · {program}")
        )),
        Kind::Foreign { link, .. } => Some(says!(
            format!("Linked network · link {link}"),
            format!("연결된 네트워크 · 연결 {link}")
        )),
    }
}

pub fn runs(kind: &Kind) -> Option<String> {
    match kind {
        Kind::Program {
            category: Category::Agent,
            script,
            ..
        } => Some(match script {
            Some(script) => program_name(&script.calls).to_owned(),
            None => says!("external", "외부").into(),
        }),
        Kind::User | Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => None,
    }
}

fn managed(what: &str, manager_once_read: Option<String>) -> String {
    match manager_once_read {
        Some(manager) => says!(
            format!("{what} · managed by {manager}"),
            format!("{what} · 관리자 {manager}")
        ),
        None => what.to_owned(),
    }
}

pub fn runner_badge(
    kind: &Kind,
    name_of: impl FnOnce(AccountNumber) -> Option<String>,
) -> Option<String> {
    use Kind;
    match (runs(kind), kind) {
        (Some(runs), Kind::Program { manager, .. }) => Some(managed(
            &says!(format!("Agent · {runs}"), format!("에이전트 · {runs}")),
            name_of(*manager),
        )),
        _ => badge(kind, name_of),
    }
}

/// Why an account does not act, noted beside its name: "suspended" or "revoked". `None` while it acts.
pub fn note(kind: &Kind) -> Option<&'static str> {
    match kind {
        Kind::Program {
            standing: Standing::Suspended,
            ..
        } => Some(says!("suspended", "정지됨")),
        Kind::Program {
            standing: Standing::Revoked,
            ..
        } => Some(revoked()),
        Kind::User
        | Kind::System(_)
        | Kind::Foreign { .. }
        | Kind::Program {
            standing: Standing::Active,
            ..
        } => None,
    }
}

pub fn named(name: &str, kind: &Kind) -> String {
    match note(kind) {
        Some(note) => format!("{name} ({note})"),
        None => name.to_owned(),
    }
}

pub fn kind(kind: &Kind, name_of: impl FnOnce(AccountNumber) -> Option<String>) -> String {
    let what = runner_badge(kind, name_of).unwrap_or_else(|| says!("User", "사용자").into());
    match note(kind) {
        Some(note) => format!("{what} · {note}"),
        None => what,
    }
}

pub(crate) fn revoked() -> &'static str {
    says!("revoked", "폐기됨")
}

pub fn unnamed(principal: &Principal) -> String {
    match principal {
        Principal::Account(number) => says!(format!("account {number}"), format!("계정 {number}")),
        Principal::Root => says!("system", "시스템").into(),
    }
}

pub(crate) fn group(named: Option<&str>, number: u64) -> String {
    match named {
        Some(name) => says!(format!("{name} (group)"), format!("{name} (그룹)")),
        None => says!(format!("group #{number}"), format!("그룹 #{number}")),
    }
}
