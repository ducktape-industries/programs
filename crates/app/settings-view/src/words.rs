//! The words Account shows, once for both designs, as the Expo app keeps
//! them in `src/account/words.ts`: what an account is, a key's name, whom
//! an agent answers, an agent's standing, why a form did not go, the
//! network's name, and every sentence both designs show. Pure: nothing here
//! reads the state or writes.
use identity_contract::view::Removal;
use identity_contract::{Category, Kind, Ownership, Party, Standing};
use view::accounts::{Names, Principal};
use view::methods::Session;

use crate::queries::Key;
use crate::rings::Step;
use crate::state::Problem;

pub(crate) struct FormWords {
    pub(crate) prompt: &'static str,
    pub(crate) empty: &'static str,
    pub(crate) verb: &'static str,
    pub(crate) busy: &'static str,
}

pub(crate) const ACCOUNT_NAME: &str = "Account name";
pub(crate) const CREATE_ACCOUNT: FormWords = FormWords {
    prompt: "Name the new account",
    empty: "Enter an account name.",
    verb: "Create account",
    busy: "Creating",
};

pub(crate) const AGENT_NAME: &str = "Agent name";
pub(crate) const CREATE_AGENT: FormWords = FormWords {
    prompt: "Name the new agent",
    empty: "Enter an agent name.",
    verb: "Create agent",
    busy: "Creating",
};

pub(crate) const KEY_REQUEST: &str = "Agent key request";
pub(crate) const ADD_KEY: FormWords = FormWords {
    prompt: "Paste an agent's key request",
    empty: "",
    verb: "Add key",
    busy: "Adding",
};

pub(crate) fn rename_field(agent: &str) -> String {
    format!("Rename {agent}")
}
pub(crate) const RENAME: FormWords = FormWords {
    prompt: "New name",
    empty: "Enter the agent's new name.",
    verb: "Save",
    busy: "Renaming",
};

pub(crate) fn person_field(agent: &str) -> String {
    format!("Add someone {agent} answers")
}
pub(crate) const ADD_PERSON: FormWords = FormWords {
    prompt: "Name, account number or program",
    empty: "Enter a name, an account number or a program.",
    verb: "Add",
    busy: "Adding",
};

pub(crate) const READING: &str = "Reading your account";
pub(crate) const NO_ACCOUNT: &str = "No account";
pub(crate) const NO_KEY: &str = "No host key is selected. Sign in with a key to create an account.";
pub(crate) const UNREGISTERED: &str = "Unregistered key";
pub(crate) const NO_ACCOUNT_YET: &str = "no account yet";
pub(crate) const AGENT_KEY: &str = "a key of an agent";
pub(crate) const KEYS: &str = "Keys";
pub(crate) const KEY: &str = "this key";
pub(crate) const COPY_KEY: &str = "Copy key";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const VALIDATOR: &str = "Validator";
pub(crate) const CREATE_ACCOUNT_TITLE: &str = "Create an account";
pub(crate) const CREATE_ACCOUNT_WHY: &str =
    "Your key isn't linked to an account yet. An account gives you a name others see.";
pub(crate) const AGENTS_HELP: &str =
    "Agents act as accounts you manage. You answer for what they do.";
pub(crate) const CREATE_AGENT_TITLE: &str = "Connect an external agent";
pub(crate) const CONNECT_WHY: &str = "An agent another machine runs with its own key. To have this network run one, create it in Agents.";
pub(crate) const ADD_A_KEY: &str = "Add a key…";
pub(crate) const RUN_ON_HARNESS: &str = "Run it on harness…";
pub(crate) const ADD_KEY_TITLE: &str = "Add a key to an agent";
pub(crate) const ADD_KEY_WHY: &str = "Paste the key request the agent's device shows.";
pub(crate) const WHO_IT_ANSWERS: &str = "Who it answers";
pub(crate) const ANYONE_WARNING: &str = "Anyone on the network can tell this agent what to do.";
pub(crate) const NOBODY_LISTED: &str =
    "Add people by name or account number, or a program by its name.";
pub(crate) const WORKING: &str = "Working";
pub(crate) const SAVING: &str = "Saving";
pub(crate) const ADD: &str = "Add";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const RENAME_AGENT: &str = "Rename";
pub(crate) const REVOKE: &str = "Revoke";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const AGREE_TO_REMOVE: &str = "Agree to remove";
pub(crate) const THIS_DEVICE: &str = "This device";
pub(crate) const ADD_DEVICE: &str = "Add a device…";
pub(crate) const ADD_DEVICE_FROM_THE_ACCOUNT_MENU: &str = "Add a device from the account menu.";
pub(crate) const REMOVE_AND_SIGN_OUT: &str = "Remove and sign out";
pub(crate) const SIGNS_THIS_DEVICE_OUT: &str =
    "This device signs with this key. Removing it signs this device out of your account.";
pub(crate) const CHANGE_PHOTO: &str = "Change photo…";
pub(crate) const OPENING: &str = "Opening";
pub(crate) const REMOVE_PHOTO: &str = "Remove photo";
pub(crate) const REMOVING: &str = "Removing";
pub(crate) const PHOTO_TITLE: &str = "Change photo";
pub(crate) const PHOTO_HELP: &str = "Drag the picture to place it in the circle.";
pub(crate) const PHOTO_FRAME: &str = "Move the picture in the circle";
pub(crate) const ZOOM: &str = "Zoom";

pub(crate) fn zoomed(zoom: f32) -> String {
    format!("{:.0}%", zoom * 100.)
}

pub(crate) const SAVE: &str = "Save";
pub(crate) const SAVED: &str = "Saved";
pub(crate) const KEY_ADDED: &str = "Key added";
pub(crate) const PHOTO_SAVED: &str = "Photo changed";
pub(crate) const PHOTO_REMOVED: &str = "Photo removed";
pub(crate) const PHOTO_BY_KEYS: &str = "The arrow keys move the picture.";
pub(crate) const INVITE_MADE: &str = "Invite made";
pub(crate) const INVITE_WITHDRAWN: &str = "Invite withdrawn";
pub(crate) const ACCOUNT_DELETED: &str = "Account deleted";

pub(crate) fn key_actions(key: &str) -> String {
    format!("Key actions for {key}")
}

pub(crate) fn acts_on(verb: &str, whom: &str) -> String {
    format!("{verb} {whom}")
}

pub(crate) fn renamed(name: &str) -> String {
    format!("Renamed {name}")
}

pub(crate) fn created(name: &str) -> String {
    format!("Created {name}")
}

pub(crate) fn removed(removal: Removal, key: &str) -> String {
    match removal {
        Removal::Agrees { .. } => format!("Agreed to remove {key}"),
        Removal::Kept | Removal::Now | Removal::Agreed { .. } => format!("Removed {key}"),
    }
}

pub(crate) fn answers_party(party: &Party, names: &Names, answered: bool) -> String {
    let name = party_name(party, names);
    match answered {
        true => format!("Added {name}"),
        false => format!("Removed {name}"),
    }
}

pub(crate) fn standing_changed(op: &identity_contract::Op) -> &'static str {
    match op {
        identity_contract::Op::Suspend { .. } => "Suspended",
        identity_contract::Op::Resume { .. } => "Active again",
        identity_contract::Op::Revoke { .. } => "Revoked",
        _ => SAVED,
    }
}

pub(crate) fn policy_changed(op: &ownership_contract::Op) -> &'static str {
    match op {
        ownership_contract::Op::Create { .. } => "Policy created",
        ownership_contract::Op::Retire { .. } => "Policy removed",
        ownership_contract::Op::Switch { .. } => "Items moved",
        _ => SAVED,
    }
}

pub(crate) fn open_in(program: &str) -> String {
    format!("Open in {}", view::design::program_name(program))
}

pub(crate) fn runs_badge(kind: &Kind) -> Option<String> {
    let runs = view::design::runs(kind)?;
    Some(match kind {
        Kind::Program {
            script: Some(_), ..
        } => runs,
        _ => view::design::capital(&runs),
    })
}

pub(crate) fn key_for(number: u64, created: bool) -> String {
    let asks = format!(
        "On the agent's machine, sign a key request for account {number}, then paste it here."
    );
    match created {
        true => format!("Created account {number}. {asks}"),
        false => asks,
    }
}

pub(crate) fn who_answers(agent: &str) -> String {
    format!("Who {agent} answers")
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => account(*number),
        Party::Program(_) => "program".into(),
    }
}

pub(crate) fn listed(party_listed: &Party, agent: u64) -> String {
    let said = party(party_listed);
    match *party_listed == Party::Account(agent) {
        true => format!("{said}, this agent"),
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
    view::design::plural(keys as u64, "key", "keys")
}

pub(crate) fn what(kind: &Kind) -> String {
    match kind {
        Kind::User => "Person".into(),
        Kind::Program {
            category: Category::Agent,
            ..
        } => "Agent".into(),
        Kind::Program {
            category: Category::Resource,
            ..
        } => "Resource".into(),
        Kind::Program {
            category: Category::Other(_),
            ..
        } => "Account".into(),
        Kind::System(program) => format!("Program · {program}"),
        Kind::Foreign { .. } => "Person on a linked network".into(),
    }
}

pub(crate) fn removal(
    removal: Removal,
    this_device: bool,
) -> (Option<&'static str>, Option<String>) {
    match removal {
        Removal::Kept => (None, None),
        Removal::Now if this_device => (
            Some(REMOVE_AND_SIGN_OUT),
            Some(SIGNS_THIS_DEVICE_OUT.into()),
        ),
        Removal::Now => (Some(REMOVE), None),
        Removal::Agrees { agreed, needed } => (
            Some(AGREE_TO_REMOVE),
            Some(format!(
                "{} of {needed} of your devices agreed to remove it",
                agreed - 1
            )),
        ),
        Removal::Agreed { agreed, needed } => (
            None,
            Some(format!(
                "This device agreed to remove it · {agreed} of {needed}"
            )),
        ),
    }
}

pub(crate) fn key_label(label: Option<&str>, index: usize) -> String {
    match label {
        Some(label) => label.to_owned(),
        None => format!("Device {}", index + 1),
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
        .map(|at| format!("Added {}", view::design::day(at)));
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
        read: format!(
            "Key {}. Fingerprint {}",
            view::design::spelled(&short),
            view::design::spelled(&fingerprint)
        ),
        drawn: format!("{short} · fingerprint {fingerprint}"),
    }
}

pub(crate) fn signs_with(key: &Key) -> KeyLine {
    let short = view::design::short_hex(&abi::hex(&key.key));
    let letters = view::design::spelled(&short);
    match key.scheme.map(scheme_name) {
        Some(scheme) => KeyLine {
            drawn: format!("{scheme} · {short}"),
            read: format!("{scheme}, key {letters}"),
        },
        None => KeyLine {
            drawn: short,
            read: format!("Key {letters}"),
        },
    }
}

pub(crate) fn added(at: u64) -> String {
    format!("Added {}", view::design::date(at))
}

pub(crate) fn fingerprint(key: &[u8]) -> KeyLine {
    let fingerprint = view::design::fingerprint(key);
    KeyLine {
        read: format!("Fingerprint {}", view::design::spelled(&fingerprint)),
        drawn: format!("Fingerprint {fingerprint}"),
    }
}

pub(crate) fn removal_pending(removal: Removal) -> Option<String> {
    let (agreed, needed) = match removal {
        Removal::Agrees { agreed, needed } => (agreed - 1, needed),
        Removal::Agreed { agreed, needed } => (agreed, needed),
        Removal::Kept | Removal::Now => return None,
    };
    let under_way = agreed > 0;
    under_way.then(|| format!("Removal pending · {agreed} of {needed}"))
}

pub(crate) fn answers(ownership: &Ownership) -> String {
    match ownership {
        Ownership::Owner => "only me".into(),
        Ownership::Anyone => "anyone".into(),
        Ownership::Listed(_) => {
            let people = ownership.accounts().count() as u64;
            let programs = ownership.programs().count() as u64;
            let people_words = view::design::plural(people, "person", "people");
            let program_words = view::design::plural(programs, "program", "programs");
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
        Standing::Active => "active",
        Standing::Suspended => "suspended",
        Standing::Revoked => "revoked",
    }
}

pub(crate) fn problem_text(problem: &Problem, empty: &str) -> String {
    match problem {
        Problem::Empty => empty.to_owned(),
        Problem::NotAKeyRequest => "That isn’t a key request for one of your agents.".into(),
        Problem::NoSuchAccount => "No account or program has that name or number.".into(),
        Problem::SeveralAccounts => {
            "More than one account has that name. Add it by its number.".into()
        }
        Problem::NotAPicture => "That file isn’t a picture this app can open.".into(),
        Problem::Refused(said) => said.clone(),
    }
}

pub(crate) fn network(session: &Session) -> Option<&str> {
    session
        .chain_id
        .split('#')
        .next()
        .filter(|name| !name.is_empty())
}

pub(crate) fn only_by_address(network: Option<&str>) -> String {
    let network = network.unwrap_or("this network");
    format!("It works only on a device that already opened {network} by its address.")
}

pub(crate) fn made_before_a_server(network: Option<&str>) -> String {
    let network = network.unwrap_or("this network");
    format!("It was made before {network} named a server. Make another one now.")
}

pub(crate) const YOUR_AGENTS: &str = "Your agents";
pub(crate) const STANDING: &str = "Standing";
pub(crate) const STANDING_WHY: &str =
    "Suspend stops it acting until you resume it. Revoke stops it for good.";

pub(crate) const NOTIFICATIONS: &str = "Notifications";
pub(crate) const READING_NOTIFICATIONS: &str = "Reading what rings you";
pub(crate) const WHAT_RINGS: &str = "What rings your phone and raises a banner on your computers. The rest waits for you in the app.";
pub(crate) const WHAT_STAYS_QUIET: &str =
    "A room you turned off stays quiet whatever you choose here.";

pub(crate) fn rings(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Called => (
            "Only what calls me",
            "A tag, a direct message, a call to everyone in a room, or something asked of me",
        ),
        Step::Answers => (
            "Answers too",
            "Also each answer in a thread, page or task I took part in, tagged or not",
        ),
        Step::Everything => (
            "Everything I listen to",
            "Also every message in the rooms I set to All, and every @here",
        ),
    }
}

pub(crate) const REPORTS: &str = "Reports";
pub(crate) const BLOCKED_ACCOUNTS: &str = "Blocked accounts";
pub(crate) const DELETE_ACCOUNT: &str = "Delete account";
pub(crate) const WHAT_A_DELETE_LEAVES: &str =
    "Your name and what you posted stay: every node of the network keeps a copy for good.";

pub(crate) fn running(network: &str) -> String {
    format!("Running {network}")
}

pub(crate) fn runs(others: usize, new: u64) -> String {
    let with = match others {
        0 => "You run this network.".to_owned(),
        1 => "You and 1 other run this network.".to_owned(),
        others => format!("You and {others} others run this network."),
    };
    match new {
        0 => format!("{with} No report is new."),
        1 => format!("{with} 1 report is new."),
        new => format!("{with} {new} reports are new."),
    }
}

pub(crate) fn what_deleting_ends(network: &str) -> String {
    format!("Ends your account on {network} for good, with the agents it manages.")
}

pub(crate) fn delete_whom(name: &str) -> String {
    format!("Delete {name}?")
}

pub(crate) fn type_to_confirm(name: &str) -> String {
    format!("Type {name} to confirm")
}

pub(crate) fn what_a_delete_takes(agents: usize) -> String {
    let takes = "This can’t be undone. Your keys stop working on every device";
    match agents {
        0 => format!("{takes}, and your picture, bio and status are removed."),
        1 => format!(
            "{takes}, your picture, bio and status are removed, and the agent you manage ends with you."
        ),
        agents => format!(
            "{takes}, your picture, bio and status are removed, and the {agents} agents you manage end with you."
        ),
    }
}
