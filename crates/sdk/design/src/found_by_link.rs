//! What whoever agrees to have a network found by its short link reads first: what the servers it is found
//! through keep of it, who can look that up, until when, and who then sees its computer's address, unless
//! its computers say that they tell nobody. No network words these its own way, since a person says yes
//! to them.
use abi::role::halo::REMEMBERED_DAYS;

use crate::say;

/// Each server by its address.
pub fn agreed_to_with_a_short_link(servers: &[String], shows_its_address: bool) -> Vec<String> {
    let named = servers.join(", ");
    let mut told = vec![
        say!(
            servers_keep_name_and_keys,
            count = servers.len(),
            servers = named
        ),
        say!(anyone_with_the_link_finds_it).to_owned(),
        say!(kept_until_voted_off_or_unseen, days = REMEMBERED_DAYS),
    ];
    if shows_its_address {
        told.push(say!(public_links_show_the_address).to_owned());
    }
    told
}
