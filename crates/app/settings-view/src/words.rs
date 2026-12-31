//! The words both designs use for the reader, their keys and their forms.
use identity_role::{Category, Kind};
use view::Words;
use view::methods::Session;

use crate::queries::{Goes, Key};
use crate::state::Problem;

pub(crate) struct FormWords {
    pub(crate) prompt: Words,
    pub(crate) empty: Words,
    pub(crate) verb: Words,
    pub(crate) busy: Words,
}

pub(crate) const CREATE_ACCOUNT: FormWords = FormWords {
    prompt: crate::sentences::name_new_account,
    empty: crate::sentences::enter_account_name,
    verb: crate::sentences::create_account,
    busy: crate::sentences::creating,
};

pub(crate) const RENAME_ACCOUNT: FormWords = FormWords {
    prompt: crate::sentences::new_name,
    empty: crate::sentences::enter_account_name,
    verb: crate::sentences::save,
    busy: crate::sentences::renaming,
};

pub(crate) const READING: Words = crate::sentences::reading_your_account;
pub(crate) const THIS_DEVICE: Words = crate::sentences::this_device;

pub(crate) fn zoomed(zoom: f32) -> String {
    format!("{:.0}%", zoom * 100.)
}

pub(crate) fn key_actions(key: &str) -> String {
    say!(key_actions_for_key, key)
}

pub(crate) fn acts_on(verb: &str, whom: &str) -> String {
    format!("{verb} {whom}")
}

pub(crate) fn renamed(name: &str) -> String {
    say!(renamed_name, name)
}

/// What removing a key came to: whether the account still has it, none where that could not be read.
pub(crate) fn removed(key: &str, stays: Option<bool>) -> String {
    match stays {
        Some(true) => say!(key_goes_once_another_asks, key),
        Some(false) => say!(removed_key, key),
        None => say!(saved).into(),
    }
}

pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) fn what(kind: &Kind) -> String {
    match kind {
        Kind::User => say!(person).into(),
        Kind::Program {
            category: Category::Agent,
            ..
        } => say!(agent).into(),
        Kind::Program {
            category: Category::Resource,
            ..
        } => say!(resource).into(),
        Kind::Program {
            category: Category::Computer,
            ..
        } => say!(computer).into(),
        Kind::Program {
            category: Category::Other(_),
            ..
        } => say!(account).into(),
        Kind::System(program) => say!(program_program, program),
        Kind::Foreign { .. } => say!(person_on_linked_network).into(),
    }
}

pub(crate) fn removal(
    goes: Goes,
    this_device: bool,
) -> (Option<&'static str>, Option<&'static str>) {
    match goes {
        Goes::Never => (None, None),
        Goes::Now if this_device => (
            Some(say!(remove_and_sign_out)),
            Some(say!(this_device_signs_with_this)),
        ),
        Goes::Now => (Some(say!(remove)), None),
        Goes::MayWait => (Some(say!(remove)), Some(say!(older_key_may_have_to_wait))),
    }
}

pub(crate) fn key_label(label: Option<&str>, index: usize) -> String {
    match label {
        Some(label) => label.to_owned(),
        None => say!(device_index, index = index + 1),
    }
}

pub(crate) fn about(number: u64, kind: &Kind) -> String {
    match kind {
        Kind::User => account(number),
        Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => {
            format!("{} · {}", account(number), what(kind))
        }
    }
}

pub(crate) fn scheme_name(scheme: abi::Scheme) -> &'static str {
    match scheme {
        abi::Scheme::Ed25519 => "Ed25519",
        abi::Scheme::Secp256k1 => "secp256k1",
        abi::Scheme::Secp256r1 => "P-256",
        abi::Scheme::Bls12381 => "BLS12-381",
        abi::Scheme::MlDsa65 => "ML-DSA-65",
        abi::Scheme::SlhDsaSha2_192s => "SLH-DSA-SHA2-192s",
    }
}

pub(crate) fn key_details(key: &Key) -> String {
    let added = key
        .added_at
        .map(|at| say!(added_at, at = view::design::day(at)));
    let signs = key.scheme.map(|scheme| scheme_name(scheme).to_owned());
    let short = view::design::short_hex(&abi::hex(&key.key));
    added
        .into_iter()
        .chain(signs)
        .chain([short])
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A line that holds a key: as it is drawn, and as it is read, the key in letters.
pub(crate) struct KeyLine {
    pub(crate) drawn: String,
    pub(crate) read: String,
}

pub(crate) fn lone_key_details(key: &Key) -> KeyLine {
    let short = view::design::short_hex(&abi::hex(&key.key));
    let fingerprint = view::design::fingerprint(&key.key);
    KeyLine {
        read: say!(
            key_short_fingerprint_fingerprint,
            short = view::design::spelled(&short),
            fingerprint = view::design::spelled(&fingerprint)
        ),
        drawn: say!(short_fingerprint_fingerprint, short, fingerprint),
    }
}

pub(crate) fn signs_with(key: &Key) -> KeyLine {
    let short = view::design::short_hex(&abi::hex(&key.key));
    let letters = view::design::spelled(&short);
    match key.scheme.map(scheme_name) {
        Some(scheme) => KeyLine {
            drawn: format!("{scheme} · {short}"),
            read: say!(scheme_key_letters, scheme, letters),
        },
        None => KeyLine {
            drawn: short,
            read: say!(key_letters, letters),
        },
    }
}

pub(crate) fn added(at: u64) -> String {
    say!(added_at, at = view::design::date(at))
}

pub(crate) fn fingerprint(key: &[u8]) -> KeyLine {
    let fingerprint = view::design::fingerprint(key);
    KeyLine {
        read: say!(
            fingerprint_fingerprint,
            fingerprint = view::design::spelled(&fingerprint)
        ),
        drawn: say!(fingerprint_fingerprint, fingerprint),
    }
}

pub(crate) fn problem_text(problem: &Problem, empty: &str) -> String {
    match problem {
        Problem::Empty => empty.to_owned(),
        Problem::NotAPicture => say!(that_file_isnt_picture_this).into(),
        Problem::Refused(said) => said.clone(),
    }
}

pub(crate) fn network(session: &Session) -> Option<&str> {
    Some(view::design::network_called(&session.chain_id)).filter(|name| !name.is_empty())
}

pub(crate) fn running(network: &str) -> String {
    say!(running_network, network)
}

pub(crate) fn runs(others: usize) -> String {
    match others {
        0 => say!(you_run_this_network).to_owned(),
        others => say!(you_and_others_run, others),
    }
}

pub(crate) fn what_deleting_ends(network: &str) -> String {
    say!(ends_your_account_on_network, network)
}

pub(crate) fn delete_whom(name: &str) -> String {
    say!(delete_name, name)
}

pub(crate) fn type_to_confirm(name: &str) -> String {
    say!(type_name_to_confirm, name)
}

pub(crate) fn what_a_delete_takes(agents: usize) -> String {
    match agents {
        0 => say!(delete_takes_no_agent).to_owned(),
        agents => say!(delete_takes_agents, agents),
    }
}
