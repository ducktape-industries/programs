//! What the view says that depends on what it shows.
use ownership_contract::{Op, Scope};
use view::accounts::Names;

use crate::edit::{Form, Problem};
use crate::kinds::Kinds;

pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) fn team_title(id: u64) -> String {
    say!(group_id, id)
}

pub(crate) fn policy_title(id: u64) -> String {
    say!(policy_id, id)
}

pub(crate) fn acts_on(verb: &str, whom: &str) -> String {
    format!("{verb} {whom}")
}

/// Where a default applies: "Everything", "Everything in Chat", "Chat messages".
pub(crate) fn scope(scope: &Scope, kinds: &Kinds, names: &Names) -> String {
    match scope {
        Scope::Global => say!(everything).to_owned(),
        Scope::Program(program) => {
            let program = names.program_title(program).unwrap_or(program);
            say!(everything_in_program, program)
        }
        Scope::Kind(name) => match kinds.named(name) {
            Some(kind) => kind.called().to_owned(),
            None => name.clone(),
        },
    }
}

pub(crate) fn changed(op: &Op) -> &'static str {
    match op {
        Op::Create { .. } => say!(policy_created),
        Op::Retire { .. } => say!(policy_removed),
        Op::Switch { .. } => say!(items_moved),
        _ => say!(saved),
    }
}

/// Why a form's last write stopped, `empty` where nothing was typed.
pub(crate) fn problem(form: &Form, empty: &str) -> Option<String> {
    form.problem().map(|problem| match problem {
        Problem::Empty => empty.to_owned(),
        Problem::NoSuchAccount => say!(no_account_or_program_has).to_owned(),
        Problem::SeveralAccounts => say!(more_than_one_account_has).to_owned(),
        Problem::Refused(said) => said.clone(),
    })
}
