//! What the servers a network is found through keep of it, who can look that up, and until when: the
//! three things whoever agrees to be found by a link reads first. No network words them its own way,
//! since a person says yes to them.
use abi::role::halo::REMEMBERED_DAYS;

use crate::say;

/// Each server by its address.
pub fn kept_for_a_link(servers: &[String]) -> [String; 3] {
    let named = servers.join(", ");
    [
        say!(
            servers_keep_name_and_keys,
            count = servers.len(),
            servers = named
        ),
        say!(anyone_with_the_link_finds_it).to_owned(),
        say!(kept_until_voted_off_or_unseen, days = REMEMBERED_DAYS),
    ]
}
