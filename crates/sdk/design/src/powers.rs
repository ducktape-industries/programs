//! What a program may do on a computer, in the words its owner is asked with and shown it by. No network
//! words them its own way, since a person says yes to them.
use abi::role::halo::Capability;

use crate::say;

fn power(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => say!(use_the_internet),
        Capability::Secrets => say!(keep_sealed_keys_there),
        Capability::Process => say!(run_commands_in_a_sandbox),
        Capability::Workdir => say!(keep_a_folder_of_its_own),
        Capability::Shell => say!(run_any_command_as_you),
        Capability::Screen => say!(see_your_screen),
        Capability::Input => say!(move_the_mouse_and_type),
        Capability::Loopback => say!(talk_to_apps_that_run_there),
        Capability::Command => say!(start_commands_you_approve),
        Capability::Counts => say!(see_what_other_apps_ask_there),
        Capability::Submit => say!(write_to_the_network_as_it),
        Capability::Lane => say!(take_connections_there),
        Capability::Other(_) => say!(do_what_has_no_name_yet),
    }
}

/// Every one of them, however many: a person says yes to them all.
pub fn powers(grants: &[Capability]) -> String {
    let each: Vec<&str> = grants.iter().copied().map(power).collect();
    match each.as_slice() {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [powers @ .., last] => {
            let powers = powers.join(", ");
            say!(powers_and_last, powers, last)
        }
    }
}
