//! What the card says of an op before it goes: whose new versions come here, and whether they wait for a yes.
use confirming_trait::{Confirming as _, Words, in_language};
use crosspond_role::{Query as Asked, Reply as Told, Unlinked};

use super::*;
use crate::NetworkId;

pub(super) const OFFERED: NetworkId = [3; 32];
const UNHEARD_OF: NetworkId = [4; 32];
/// As if crosspond kept no offers, which its role leaves to it.
const NEVER_ASKED: NetworkId = [5; 32];

/// What the founding's offer calls a network that no link is open to.
pub(super) fn offers(asked: Asked) -> Result<Vec<u8>, Error> {
    let network = match asked {
        Asked::Unlinked { network } if network != NEVER_ASKED => network,
        asked => return Err(Error::new(code::UNSUPPORTED, format!("{asked:?}"))),
    };
    let offered = (network == OFFERED).then(|| {
        Open::of(&Unlinked {
            name: "harbor".into(),
            why: None,
        })
    });
    Ok(abi::encode(&Told::Unlinked(offered)))
}

fn said(op: &Op) -> Words {
    let host = host();
    let sending = confirming_trait::Sending {
        op: abi::encode(op),
        by: Some(HOLDER),
        once_approved: false,
        block_time: None,
    };
    let said = Release::words(&host.query(base()), sending).unwrap();
    in_language(&said, "en").unwrap().clone()
}

fn follows(network: NetworkId, auto: bool) -> Op {
    Op::FollowNetwork {
        network,
        channel: STABLE.into(),
        auto,
        ring: None,
    }
}

#[test]
fn a_network_to_follow_is_named_before_any_link_to_it_stands() {
    let by_themselves = said(&follows(OFFERED, true));
    let title = "New versions of apps from harbor go in here by themselves";
    assert_eq!(by_themselves.title, title);
    assert!(by_themselves.is_whole & by_themselves.facts.is_empty());
    let waits = said(&follows(OFFERED, false));
    assert_eq!(waits.title, "New versions of apps come here from harbor");
    assert_eq!(waits.follows, ["Each goes in once it is approved here."]);
    for (network, id) in [
        (UNHEARD_OF, "04040404…0404"),
        (NEVER_ASKED, "05050505…0505"),
    ] {
        let unnamed = said(&follows(network, false));
        assert!(unnamed.title.ends_with(id), "{}", unnamed.title);
    }
}

#[test]
fn a_channel_dropped_over_a_link_names_the_network_at_its_other_end() {
    let words = said(&Op::Unfollow {
        link: LINK,
        channel: "early".into(),
    });
    let called = format!("No new versions of apps come from upstream-{LINK} any more");
    assert_eq!(words.title, called);
    let facts: Vec<&str> = words.facts.iter().map(|fact| fact.value.as_str()).collect();
    assert_eq!(facts, ["early"]);
}
