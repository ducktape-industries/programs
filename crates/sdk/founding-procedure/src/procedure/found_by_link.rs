//! Whether the new network opens from anywhere by its short link: asked once, where it lists a server
//! that would keep it for that, and off unless the founder turns it on.

use abi::founding::{Choice, Input, InputKind, LATER, Reply};
use halo_contract::{self as halo, Coordinator};

use super::call::{self, Batch};
use super::network::{HALO, Vote, moved, voted};
use crate::port::{Port, Refused};

pub(super) const ON: &str = "on";

/// The servers the founder has keep the network, by key; none where they turned nothing on.
#[derive(Default)]
pub struct Through(Vec<Vec<u8>>);

impl Through {
    pub fn vote(self, batch: &mut Batch) -> Option<Vote> {
        if self.0.is_empty() {
            return None;
        }
        let op = halo::Op::OpenByLink { through: self.0 };
        let motion = moved(abi::role::HALO, &op);
        Some(voted(
            batch,
            motion,
            say!(turn_on_the_short_link).to_owned(),
        ))
    }
}

/// `before` where the founder answered in a founding that stopped after it: their vote stands.
pub async fn ask(port: &impl Port, network: &str, before: bool) -> Result<Through, Refused> {
    if before {
        return Ok(Through::default());
    }
    let has_the_choice = call::known(port, HALO, halo::ask::OpensByLink).await?;
    if has_the_choice.is_none() {
        return Ok(Through::default());
    }
    let listed = call::asked(port, HALO, halo::ask::Coordinators).await?.list;
    if listed.is_empty() {
        return Ok(Through::default());
    }
    match turns_it_on(port, network, &listed).await? {
        true => {
            let keys = listed.into_iter().map(|server| server.key);
            Ok(Through(keys.collect()))
        }
        false => Ok(Through::default()),
    }
}

async fn turns_it_on(
    port: &impl Port,
    network: &str,
    listed: &[Coordinator],
) -> Result<bool, Refused> {
    let servers: Vec<String> = listed.iter().map(|server| server.at.clone()).collect();
    let kept = design::kept_for_a_link(&servers).join("\n");
    let opens = say!(link_then_opens_it_anywhere, network);
    let choices = vec![
        Choice {
            id: LATER.to_owned(),
            title: say!(no_link_for_now).to_owned(),
            caption: say!(link_can_be_turned_on_later).to_owned(),
            chosen: true,
        },
        Choice {
            id: ON.to_owned(),
            title: say!(turn_on_the_short_link).to_owned(),
            caption: String::new(),
            chosen: false,
        },
    ];
    loop {
        let input = Input {
            title: say!(open_it_by_a_short_link).to_owned(),
            caption: format!("{opens}\n\n{kept}"),
            kind: InputKind::Choose {
                choices: choices.clone(),
                many: false,
            },
        };
        let Reply::Chosen(ids) = call::answered(port, input).await? else {
            continue;
        };
        match ids.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [ON] => return Ok(true),
            [LATER] => return Ok(false),
            _ => {}
        }
    }
}
