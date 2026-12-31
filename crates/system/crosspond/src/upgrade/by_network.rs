//! What each network may use here was kept in four tables of earlier builds: the links a role was ported
//! to, the roles taken from a network by its id, the roles each link that came by the door was given and
//! the door itself. This brings them to one list a network and one position of the door, in the block
//! this build lands, so that nothing is judged by half of each.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx};
use store::{Item, Map};

use crate::connect::allows_key;
use crate::queries::newest_confirmed;
use crate::rules::{deciding::opened_as, open_links, standing};
use crate::state::{ALLOWS, CHOSEN, LINKS, POSITION, WELCOMES, written_now};
use crate::{Allows, Answer, Door, LinkId, NetworkId};

pub(super) const OLDER: &[&str] = &["ports/", "takes/", "joined-roles/", "door"];

pub(crate) const PORTS: Map<String, Vec<LinkId>> = Map::new("ports/");
pub(crate) const TAKES: Map<(NetworkId, String), Option<Vec<u8>>> = Map::new("takes/");
pub(crate) const JOINED: Map<LinkId, Vec<String>> = Map::new("joined-roles/");
pub(crate) const DOOR: Item<Option<Door>> = Item::new("door");

pub(super) fn moved(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some(door) = DOOR.get(ctx)? {
        POSITION.put(ctx, &opened_as(door));
        ctx.delete(DOOR.key());
    }
    lists(ctx)
}

fn lists(ctx: &ExecCtx) -> Result<(), Error> {
    let mut lists: BTreeMap<NetworkId, Allows> = ALLOWS.all(ctx)?.into_iter().collect();
    for (id, row) in LINKS.all(ctx)? {
        let given = JOINED.get(ctx, &id)?.unwrap_or_default();
        JOINED.remove(ctx, &id);
        if row.closed {
            continue;
        }
        let list = lists.entry(row.network).or_default();
        for role in &given {
            if list.answer(role).is_none() {
                list.say(role, Answer::Door);
            }
        }
    }
    for (role, links) in PORTS.all(ctx)? {
        for id in links {
            if let Some(row) = LINKS.get(ctx, &id)?.filter(|row| !row.closed) {
                lists
                    .entry(row.network)
                    .or_default()
                    .say(&role, Answer::Named);
            }
        }
        PORTS.remove(ctx, &role);
    }
    for ((network, role), welcome) in TAKES.all(ctx)? {
        lists.entry(network).or_default().say(&role, Answer::Named);
        if let (Some(op), None) = (welcome, newest_confirmed(ctx, network)?) {
            WELCOMES.put(ctx, &(network, role.clone()), &op);
        }
        TAKES.remove(ctx, &(network, role));
    }
    for (network, list) in lists {
        if ALLOWS.get(ctx, &network)?.as_ref() == Some(&list) {
            continue;
        }
        ALLOWS.put(ctx, &network, &list);
        written_now(ctx, allows_key(&network));
        if !open_links(ctx, network)?.is_empty() {
            CHOSEN.insert(ctx, &network);
        }
    }
    standing::moved(ctx);
    Ok(())
}
