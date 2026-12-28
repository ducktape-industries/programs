//! Every sentence and status word the members screens show, once: the desk
//! and the phone both read them from here, and neither types one. Expo
//! types them inline in `app/(tabs)/members/index.tsx` and `[number].tsx`;
//! each cites its line. Where the two trees say a thing differently, each
//! word is named for where it shows.
use view::design;

pub(crate) const MEMBERS: &str = "Members";
pub(crate) const FILTER: &str = "Filter";
pub(crate) const CLOSE_FILTER: &str = "Close filter";
pub(crate) const FILTER_LABEL: &str = "Filter members";
pub(crate) const FILTER_HINT: &str = "Filter by name or number";
pub(crate) const READING_ROSTER: &str = "Reading the roster";
pub(crate) const ACCOUNT: &str = "Account";
pub(crate) const NO_ACCOUNTS: &str = "No accounts";
pub(crate) const NO_ACCOUNTS_WHY: &str = "People and agents show here once they join.";
pub(crate) const NOTHING_MATCHES: &str = "Nothing matches";
pub(crate) const NOTHING_MATCHES_YET: &str = "Nothing matches so far";
pub(crate) const ALL: &str = "All";
pub(crate) const YOU: &str = "you";
pub(crate) const ACTIVE: &str = "active";
pub(crate) const USER: &str = "User";
pub(crate) const AGENT: &str = "Agent";
pub(crate) const MANAGED_BY: &str = "managed by";
pub(crate) const PROGRAM: &str = "Program";
pub(crate) const VALIDATOR: &str = "Validator";
pub(crate) const RESIDENT: &str = "Resident";
pub(crate) const OPEN_DM: &str = "Open DM";
pub(crate) const EXPLORER: &str = "Explorer";
pub(crate) const DEVICES: &str = "Devices";
pub(crate) const MANAGES: &str = "Manages";
pub(crate) const RECENT_ACTIVITY: &str = "Recent activity";
pub(crate) const NO_DEVICES: &str = "No devices";
pub(crate) const READING_ACCOUNT: &str = "Reading the account";
pub(crate) const READING_ACTIVITY: &str = "Reading the activity";
pub(crate) const NO_ACTIVITY: &str = "No activity recorded.";
pub(crate) const NO_ACCOUNT_WHY: &str = "No account has this number.";
pub(crate) const RESIZE_LIST: &str = "Resize the member list";
pub(crate) const CHOOSE_MEMBER: &str = "Choose a member";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const NEWEST_FIRST: &str = "newest first";
pub(crate) const MANAGED_IN_SETTINGS: &str =
    "Its manager renames, suspends or revokes it, and keeps its keys, in Account → Agents.";
pub(crate) const MANAGED_IN_AGENTS: &str = "Its manager renames, suspends or revokes it in Agents, and changes its photo in Account → Agents.";

pub(crate) fn managed_where(harnessed: bool) -> &'static str {
    match harnessed {
        true => MANAGED_IN_AGENTS,
        false => MANAGED_IN_SETTINGS,
    }
}

pub(crate) const LEFT_UNREAD: &str =
    "More accounts match than could be read. Type more of the name.";

pub(crate) fn no_match(is_filtered: bool, only: Option<&str>) -> String {
    match (is_filtered, only.map(str::to_lowercase)) {
        (false, Some(group)) => format!("No {group} on this network yet."),
        (true, Some(group)) => format!("No {group} have this name or number."),
        (_, None) => "No account has this name or number.".to_owned(),
    }
}

pub(crate) fn accounts(count: u64) -> String {
    design::plural(count, "account", "accounts")
}

pub(crate) fn counted(label: &str, count: Option<u64>) -> String {
    match count {
        Some(count) => format!("{label} {count}"),
        None => label.to_owned(),
    }
}

pub(crate) fn matching(found: usize, goes_on: bool) -> String {
    match (found, goes_on) {
        (1, false) => "1 account matches".to_owned(),
        (found, false) => format!("{found} accounts match"),
        (found, true) => format!("{found} or more accounts match"),
    }
}

pub(crate) const DEVICE_KEY: &str = "this device’s key";

pub(crate) fn device_key(short: &str) -> String {
    format!("Key {}", design::spelled(short))
}

pub(crate) const STATUS_SAVED: &str = "Status saved";
pub(crate) const STATUS_CLEARED: &str = "Status cleared";

pub(crate) fn account_title(number: u64) -> String {
    format!("Account {number}")
}

pub(crate) fn no_account(number: u64) -> String {
    format!("No account #{number}")
}

pub(crate) fn block(place: &str) -> String {
    format!("block {place}")
}

pub(crate) fn open_in_explorer(frame: &str) -> String {
    format!("Open {frame} in Explorer")
}

pub(crate) fn account(number: u64) -> String {
    format!("account {number}")
}

pub(crate) fn account_on(number: u64, network: &str) -> String {
    format!("{} on {network}", account(number))
}

pub(crate) fn devices(count: usize) -> String {
    design::plural(count as u64, "device", "devices")
}

pub(crate) fn agent(number: u64) -> String {
    format!("{} · {AGENT}", account(number))
}

pub(crate) fn device(index: usize) -> String {
    format!("Device {}", index + 1)
}

pub(crate) fn added(at: u64) -> String {
    format!("added {}", design::day(at))
}

pub(crate) const POLICIES: &str = "Policies";
pub(crate) const READING_POLICIES: &str = "Reading its policies";
pub(crate) const NO_POLICIES: &str = "Owns no policies.";
pub(crate) const RETIRED: &str = "Retired";
pub(crate) const GROUP_MEMBERS: &str = "Members";
pub(crate) const NO_GROUP_MEMBERS: &str = "No one is in this group.";
pub(crate) const READING_GROUP: &str = "Reading the group";
pub(crate) const NO_GROUP: &str = "Ownership holds no group by this number.";
pub(crate) const MANAGER: &str = "Managed by";

pub(crate) fn group_title(id: u64) -> String {
    format!("Group #{id}")
}

pub(crate) fn policy_title(id: u64) -> String {
    format!("Policy #{id}")
}
