//! What a founder turns on and off with the network the pack recommends. Each is a link alone on its line:
//! the program that does the thing draws the switch in its place and knows what a press sends
//! (crosspond-contract's `offered`). Here too is how phone notices stand that come through that network.

use crosspond_contract::Op as Crosspond;
use crosspond_contract::offered::{CHANNEL, MESSAGES, Offered};
use forge_sync_contract::{self as forge_sync, CODE, copy_name};
use release_contract as release;
use serde_json::{Value, json};

use super::super::call;
use super::super::pack::Recommended;
use super::screen::{Whether, asked, quiet, read, text, when};
use super::{CROSSPOND, FORGE_SYNC, PUSH};
use crate::port::{Port, Refused};

pub struct Switches<'a> {
    network: &'a str,
    linked: Recommended,
    /// Where the page about each holds its switch.
    pub updates: String,
    pub chat: String,
    /// For the source of that network's apps, where it lets every network copy it.
    pub code: Option<Code>,
}

pub struct Code {
    pub switch: String,
    /// What the copy is called in Forge.
    pub copy: String,
}

pub fn reach(linked: Recommended) -> Crosspond {
    Crosspond::Reach {
        network: linked.network,
        origin: linked.origin.to_owned(),
    }
}

/// Whether both programs answer for a switch of theirs. Not so on a network an earlier pack founded, whose
/// founding this one goes on with.
pub async fn are_known(port: &impl Port) -> Result<bool, Refused> {
    let (path, reader) = (Vec::new(), 0);
    let of_updates = release::ask::LinkActions {
        path: path.clone(),
        reader,
    };
    let of_chat = crosspond_contract::ask::LinkActions { path, reader };
    let updates = call::asked_where_known(port, release::PROGRAM, of_updates).await?;
    let chat = call::asked_where_known(port, CROSSPOND, of_chat).await?;
    Ok(updates.and(chat).is_some())
}

pub async fn is_known_for_code(port: &impl Port) -> Result<bool, Refused> {
    let of_code = forge_sync::ask::LinkActions {
        path: Vec::new(),
        reader: 0,
    };
    let code = call::asked_where_known(port, FORGE_SYNC, of_code).await?;
    Ok(code.is_some())
}

impl<'a> Switches<'a> {
    pub fn of(chain: &str, network: &'a str, linked: Recommended) -> Option<Self> {
        let offered = Offered {
            network: linked.network,
            origin: linked.origin.to_owned(),
        };
        let [id, scheme, authority] = offered.path()?;
        let to = |program: &str, what: &str| {
            ducklink::mint(chain, program, &[what, &id, &scheme, &authority])
        };
        let code = match linked.code {
            Some(repo) => Some(Code {
                switch: ducklink::mint(chain, FORGE_SYNC, &[CODE, &id, &scheme, &authority, repo])?,
                copy: copy_name(linked.name, repo),
            }),
            None => None,
        };
        Some(Self {
            network,
            linked,
            updates: to(release::PROGRAM, release::FROM)?,
            chat: to(CROSSPOND, CHANNEL)?,
            code,
        })
    }

    pub fn linked(&self) -> &'static str {
        self.linked.name
    }

    fn id(&self) -> String {
        abi::hex(&self.linked.network)
    }

    pub fn followed(&self) -> Value {
        let query = json!({ "followed": { "network": self.id(), "channel": release::STABLE } });
        asked(release::PROGRAM, query, "/followed")
    }

    pub fn messages_role(&self) -> Value {
        let query = json!({ "role_from": { "network": self.id(), "role": MESSAGES } });
        asked(CROSSPOND, query, "/role_from")
    }

    /// How phone notices stand, for the line of the list that asks `queries` and is ticked as they are on.
    /// Somebody who switched the sender off leaves the route behind it, which is how a stop is told from
    /// what was never approved.
    pub fn phone_notices(&self, queries: &mut Value) -> (Whether, Vec<Value>) {
        let (network, linked) = (self.network, self.linked.name);
        let tie = json!({ "linked_with": { "network": self.id() } });
        let reaching = json!({ "reaching": { "network": self.id() } });
        queries["/waking"] = asked(PUSH, json!("waking"), "/waking");
        queries["/route"] = asked(PUSH, json!("routed"), "/routed");
        queries["/asked"] = asked(PUSH, json!("route_asked"), "/route_asked");
        queries["/tie"] = asked(CROSSPOND, tie, "/linked_with");
        queries["/reaching"] = asked(CROSSPOND, reaching, "/reaching");
        let (on, routed) = (Whether::answered("/waking"), Whether::answered("/route"));
        let by_linked = Whether::is("/waking/through", &self.id());
        let failed = Whether::answered("/reaching/why");
        let for_a_link = Whether::is("/asked/stands", "for_a_link").so;
        let for_its_answer = Whether::there("/asked/stands/for_its_answer").so;
        let ended = Whether::there("/asked/stands/ended").so;
        let unasked = Whether::answered("/asked").not;
        let untouched = vec![on.not.clone(), routed.not, unasked.clone()];
        let nothing_comes = json!({ "$or": [routed.so.clone(), unasked] });
        let while_open = vec![on.not.clone(), nothing_comes];
        let switched_off = vec![on.not.clone(), routed.so, Whether::answered("/tie/open").so];
        let not_made = vec![for_a_link.clone(), failed.so];
        let parts = vec![
            when(untouched, text(say!(phone_notices_about, network, linked))),
            when(by_linked.so, text(say!(phone_notices_on, linked))),
            when(
                vec![on.so.clone(), by_linked.not],
                text(say!(phone_notices_on_already)),
            ),
            when(while_open, text(say!(phone_notices_stopped))),
            when(switched_off, text(say!(phone_notices_start_again))),
            when(
                vec![for_a_link, failed.not],
                quiet(&say!(phone_notices_wait, network, linked)),
            ),
            when(
                not_made.clone(),
                text(say!(phone_notices_cannot_connect, linked)),
            ),
            when(not_made, text(read("/reaching/why"))),
            when(for_its_answer, quiet(&say!(phone_notices_asked, linked))),
            when(ended.clone(), text(say!(phone_notices_failed))),
            when(ended, text(read("/asked/stands/ended/why"))),
        ];
        (on, parts)
    }
}
