//! The words Account shows, once for both designs, as the Expo app keeps
//! them in `src/account/words.ts`: what an account is, a key's name, whom
//! an agent answers, an agent's standing, why a form did not go, the
//! network's name, and every sentence both designs show. Pure: nothing here
//! reads the state or writes.
use identity_contract::view::Removal;
use identity_contract::{Category, Holder, Kind, NamedOp, Op, Ownership, Party, Standing};
use view::accounts::{Names, Principal};
use view::design::capital;
use view::methods::{PersonCheck, Session};
use view::{HelpSection, Words};

use crate::queries::Key;
use crate::rings::Step;
use crate::state::Problem;

/// The name identity's description calls this row by.
pub(crate) const INVITE_SOMEONE: Words = crate::sentences::invite_someone;

pub(crate) const HELP: &[HelpSection] = &[HelpSection {
    title: crate::sentences::inviting_someone.english(),
    says: &[crate::sentences::press_your_name_and_invite.english()],
}];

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

pub(crate) const CREATE_AGENT: FormWords = FormWords {
    prompt: crate::sentences::name_new_agent,
    empty: crate::sentences::enter_agent_name,
    verb: crate::sentences::create_agent,
    busy: crate::sentences::creating,
};

pub(crate) const ADD_KEY: FormWords = FormWords {
    prompt: crate::sentences::paste_agents_key_request,
    empty: Words::as_is(""),
    verb: crate::sentences::add_key,
    busy: crate::sentences::adding,
};

pub(crate) fn rename_field(agent: &str) -> String {
    say!(rename_agent, agent)
}
pub(crate) const RENAME: FormWords = FormWords {
    prompt: crate::sentences::new_name,
    empty: crate::sentences::enter_agents_new_name,
    verb: crate::sentences::save,
    busy: crate::sentences::renaming,
};
pub(crate) const RENAME_ACCOUNT: FormWords = FormWords {
    empty: crate::sentences::enter_account_name,
    ..RENAME
};

pub(crate) fn person_field(agent: &str) -> String {
    say!(add_someone_agent_answers, agent)
}
pub(crate) const ADD_PERSON: FormWords = FormWords {
    prompt: crate::sentences::name_account_number_or_program,
    empty: crate::sentences::enter_name_account_number_or,
    verb: crate::sentences::add,
    busy: crate::sentences::adding,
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

pub(crate) fn asked_about(name: &str) -> String {
    say!(ask_me_about_name, name)
}

pub(crate) fn owners(network: &str) -> String {
    say!(owners_of_network, network)
}

pub(crate) fn not_in_use(to: Holder, name: &str) -> String {
    match to {
        Holder::Account(_) => say!(name_is_stopped_or_moved, name),
        Holder::Owners => say!(network_names_no_owners).into(),
    }
}

/// Each program once, with the ops of it: `Forge: Squash merge, Merge ask · Task: Set status`.
pub(crate) fn ops(ops: &[NamedOp]) -> String {
    let of_one = ops.chunk_by(|one, next| one.program == next.program);
    let said = of_one.map(|ops| {
        let named: Vec<String> = ops.iter().map(|op| capital(&op.spoken().0)).collect();
        let (_, program) = ops[0].spoken();
        format!("{program}: {}", named.join(", "))
    });
    said.collect::<Vec<_>>().join(" · ")
}

pub(crate) fn act(op: &NamedOp) -> String {
    let (op, program) = op.spoken();
    say!(op_in_program, op = capital(&op), program)
}

pub(crate) fn renamed(name: &str) -> String {
    say!(renamed_name, name)
}

pub(crate) fn created(name: &str) -> String {
    say!(created_name, name)
}

pub(crate) fn removed(removal: Removal, key: &str) -> String {
    match removal {
        Removal::Agrees { .. } => say!(agreed_to_remove_key, key),
        Removal::Kept | Removal::Now | Removal::Agreed { .. } => say!(removed_key, key),
    }
}

pub(crate) fn answers_party(party: &Party, names: &Names, answered: bool) -> String {
    let name = party_name(party, names);
    match answered {
        true => say!(added_name, name),
        false => say!(removed_name, name),
    }
}

pub(crate) fn standing_changed(op: &identity_contract::Op) -> &'static str {
    match op {
        identity_contract::Op::Suspend { .. } => say!(suspended),
        identity_contract::Op::Resume { .. } => say!(active_again),
        identity_contract::Op::Revoke { .. } => say!(revoked),
        _ => say!(saved),
    }
}

pub(crate) fn policy_changed(op: &ownership_contract::Op) -> &'static str {
    match op {
        ownership_contract::Op::Create { .. } => say!(policy_created),
        ownership_contract::Op::Retire { .. } => say!(policy_removed),
        ownership_contract::Op::Switch { .. } => say!(items_moved),
        _ => say!(saved),
    }
}

pub(crate) fn runs_badge(kind: &Kind) -> Option<String> {
    view::design::runs_itself(kind).map(capital)
}

pub(crate) fn key_for(number: u64, created: bool) -> String {
    let asks = say!(on_agents_machine_sign_key, number);
    match created {
        true => say!(created_account_number_asks, number, asks),
        false => asks,
    }
}

pub(crate) fn who_answers(agent: &str) -> String {
    say!(who_agent_answers, agent)
}

pub(crate) fn account(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => account(*number),
        Party::Program(_) => say!(program).into(),
    }
}

pub(crate) fn listed(party_listed: &Party, agent: u64) -> String {
    let said = party(party_listed);
    match *party_listed == Party::Account(agent) {
        true => say!(party_this_agent, party = said),
        false => said,
    }
}

pub(crate) fn party_name(party: &Party, names: &Names) -> String {
    match party {
        Party::Account(number) => names.member(&Principal::Account(*number)),
        Party::Program(program) => program.clone(),
    }
}

pub(crate) fn party_id(party: &Party) -> String {
    match party {
        Party::Account(number) => number.to_string(),
        Party::Program(program) => format!("program-{program}"),
    }
}

pub(crate) fn account_keys(number: u64, keys: usize) -> String {
    format!("{} · {}", account(number), keys_count(keys))
}

pub(crate) fn keys_count(keys: usize) -> String {
    say!(count_of_keys, keys)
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
    removal: Removal,
    this_device: bool,
) -> (Option<&'static str>, Option<String>) {
    match removal {
        Removal::Kept => (None, None),
        Removal::Now if this_device => (
            Some(say!(remove_and_sign_out)),
            Some(say!(this_device_signs_with_this).into()),
        ),
        Removal::Now => (Some(say!(remove)), None),
        Removal::Agrees { agreed, needed } => (
            Some(say!(agree_to_remove)),
            Some(say!(agreed_of_needed_of_your, agreed = agreed - 1, needed)),
        ),
        Removal::Agreed { agreed, needed } => (
            None,
            Some(say!(this_device_agreed_to_remove, agreed, needed)),
        ),
    }
}

fn check(check: PersonCheck) -> &'static str {
    match check {
        PersonCheck::Face => as_is!("Face ID"),
        PersonCheck::Finger => as_is!("Touch ID"),
        PersonCheck::Passkey => say!(passkey),
    }
}

pub(crate) fn approve_with(by: PersonCheck) -> String {
    say!(approve_with_check, check = check(by))
}

pub(crate) fn use_here(by: PersonCheck) -> String {
    say!(use_check_on_this_device, check = check(by))
}

pub(crate) fn what_takes(by: PersonCheck, on: bool) -> String {
    match on {
        true => say!(approving_takes_your_check, check = check(by)),
        false => say!(approving_would_take_your_check, check = check(by)),
    }
}

/// Why the reader is asked to sign `op`, which gives their account the key of a device, or makes a key
/// that it has already one that approves.
pub(crate) fn let_this_device_approve(op: &[u8]) -> String {
    let label = match abi::decode::<Op>(op) {
        Ok(Op::AddGuard { label, .. }) => label,
        _ => None,
    };
    let what = match label {
        Some(device) => say!(let_device_approve_as_you, device),
        None => say!(let_another_device_approve).to_owned(),
    };
    format!("{what}\n{}", say!(it_asks_for_your_face_each_time))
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

pub(crate) fn removal_pending(removal: Removal) -> Option<String> {
    let (agreed, needed) = match removal {
        Removal::Agrees { agreed, needed } => (agreed - 1, needed),
        Removal::Agreed { agreed, needed } => (agreed, needed),
        Removal::Kept | Removal::Now => return None,
    };
    let under_way = agreed > 0;
    under_way.then(|| say!(removal_pending_agreed_of_needed, agreed, needed))
}

pub(crate) fn answers(ownership: &Ownership) -> String {
    match ownership {
        Ownership::Owner => say!(only_me_in_text).into(),
        Ownership::Anyone => say!(anyone_in_text).into(),
        Ownership::Listed(_) => {
            let people = ownership.accounts().count() as u64;
            let programs = ownership.programs().count() as u64;
            let people_words = say!(people, people);
            let program_words = say!(programs, programs);
            match (people, programs) {
                (_, 0) => people_words,
                (0, _) => program_words,
                _ => format!("{people_words}, {program_words}"),
            }
        }
    }
}

pub(crate) fn standing(standing: Standing) -> &'static str {
    match standing {
        Standing::Active => say!(active),
        Standing::Suspended => say!(suspended_in_text),
        Standing::Revoked => say!(revoked_in_text),
    }
}

pub(crate) fn problem_text(problem: &Problem, empty: &str) -> String {
    match problem {
        Problem::Empty => empty.to_owned(),
        Problem::NotAKeyRequest => say!(that_isnt_key_request_for).into(),
        Problem::NoSuchAccount => say!(no_account_or_program_has).into(),
        Problem::SeveralAccounts => say!(more_than_one_account_has).into(),
        Problem::NotAPicture => say!(that_file_isnt_picture_this).into(),
        Problem::Refused(said) => said.clone(),
    }
}

pub(crate) fn network(session: &Session) -> Option<&str> {
    Some(view::design::network_called(&session.chain_id)).filter(|name| !name.is_empty())
}

pub(crate) fn rings(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Called => (say!(only_what_calls_me), say!(tag_direct_message_call_to)),
        Step::Answers => (say!(answers_too), say!(also_each_answer_in_thread)),
        Step::Everything => (
            say!(everything_i_listen_to),
            say!(also_every_message_in_rooms),
        ),
    }
}

pub(crate) fn running(network: &str) -> String {
    say!(running_network, network)
}

pub(crate) fn runs(others: usize, new: u64) -> String {
    let with = match others {
        0 => say!(you_run_this_network).to_owned(),
        others => say!(you_and_others_run, others),
    };
    let reports = match new {
        0 => say!(no_report_is_new).to_owned(),
        new => say!(reports_are_new, new),
    };
    format!("{with} {reports}")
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
