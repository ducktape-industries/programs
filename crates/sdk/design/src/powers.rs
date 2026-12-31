//! What a program may do on a computer, in the words its owner is asked with and shown it by. No network
//! words them its own way, since a person says yes to them.
use abi::given::{Given, Servers};
use abi::role::halo::{Capability, Opened};

use crate::{program_name, say};

fn power(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => say!(use_the_internet),
        Capability::Secrets => say!(keep_sealed_keys_there),
        Capability::Process => say!(run_commands_in_a_sandbox),
        Capability::Confined => say!(run_commands_in_your_folders),
        Capability::Workdir => say!(keep_a_folder_of_its_own),
        Capability::Shell => say!(run_any_command_as_you),
        Capability::Screen => say!(see_your_screen),
        Capability::Input => say!(move_the_mouse_and_type),
        Capability::Loopback => say!(talk_to_apps_that_run_there),
        Capability::Command => say!(start_commands_you_approve),
        Capability::Counts => say!(see_what_other_apps_ask_there),
        Capability::Submit => say!(write_to_the_network_as_it),
        Capability::Upload => say!(put_files_on_the_network),
        Capability::Lane => say!(connect_with_other_computers),
        Capability::Abroad => say!(connect_outside_the_network),
        Capability::Other(_) => say!(do_what_has_no_name_yet),
    }
}

fn opens(folder: &Opened) -> String {
    let path = &folder.path;
    match (path.as_str(), folder.writable) {
        ("/", true) => say!(change_every_folder_there).to_owned(),
        ("/", false) => say!(read_every_folder_there).to_owned(),
        (_, true) => say!(change_what_is_in_folder, folder = path),
        (_, false) => say!(read_what_is_in_folder, folder = path),
    }
}

/// Every part of it, however many: a person says yes to them all.
pub fn powers(given: &Given) -> String {
    let mut each: Vec<String> = (given.powers.iter())
        .map(|each| power(*each).to_owned())
        .collect();
    if !given.targets.is_empty() {
        let apps: Vec<&str> = given.targets.iter().map(|app| program_name(app)).collect();
        each.push(say!(act_in_apps_as_it, apps = apps.join(", ")));
    }
    each.extend(given.folders.iter().map(opens));
    match given.servers.read() {
        Some(Servers::These(servers)) if servers.is_empty() => {}
        Some(Servers::These(servers)) => {
            each.push(say!(talk_to_servers_there, servers = servers.join(", ")));
        }
        Some(Servers::Every) => {}
        None => each.push(say!(do_what_has_no_name_yet).to_owned()),
    }
    match each.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [powers @ .., last] => {
            let powers = powers.join(", ");
            say!(powers_and_last, powers, last)
        }
    }
}
