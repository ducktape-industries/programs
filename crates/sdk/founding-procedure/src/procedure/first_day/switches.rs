//! What a founder turns on and off with the workspace the pack recommends, and the end of the link that
//! carries it. Each press is the founder's own vote on motions carried out one by one: what stands
//! already is refused alone and the rest is done, so one press turns a thing on the first time and again.

use abi::role;
use borsh::BorshSerialize;
use conversations_contract::parse_message;
use crosspond_contract::{Decision, Op as Crosspond};
use identity_contract as identity;
use programs_contract::Op::LetUpdate;
use release_contract as release;
use serde_json::{Value, json};
use valset_contract as valset;

use super::super::call;
use super::super::pack::Recommended;
use super::screen::{
    Press, Whether, asked, button, column, fence, link, quiet, read, switch, text, when,
};
use super::{CROSSPOND, Day, PUSH};
use crate::port::{Port, Refused};

const MESSAGING: &str = "crosspond/messaging";

#[derive(Clone, Copy)]
pub struct Switches<'a> {
    network: &'a str,
    founder: u64,
    linked: Recommended,
    /// release's own account, which installs what comes.
    installer: u64,
}

pub fn reach(linked: Recommended) -> Crosspond {
    Crosspond::Reach {
        network: linked.network,
        origin: linked.origin.to_owned(),
    }
}

fn part(role: &str, op: &impl BorshSerialize) -> Value {
    let op = abi::hex(&abi::encode(op));
    json!({ "role": { "role": role, "op": op, "with": [] } })
}

fn voted<const N: usize>(parts: [Value; N]) -> Value {
    json!({ "vote": { "together": parts.as_slice() } })
}

impl<'a> Switches<'a> {
    /// None where the pack recommends nobody.
    pub async fn of(port: &impl Port, day: Day<'a>) -> Result<Option<Self>, Refused> {
        let Some(linked) = day.linked else {
            return Ok(None);
        };
        let of_program = identity::ask::OfProgram {
            program: release::PROGRAM.to_owned(),
        };
        let account = call::asked(port, identity::PROGRAM, of_program).await?;
        let installer = account.ok_or_else(|| say!(no_account_for_releases).to_owned())?;
        Ok(Some(Self {
            network: day.network,
            founder: day.founder,
            linked,
            installer,
        }))
    }

    pub fn linked(&self) -> &'static str {
        self.linked.name
    }

    fn id(&self) -> String {
        abi::hex(&self.linked.network)
    }

    fn tie(&self) -> Value {
        let query = json!({ "linked_with": { "network": self.id() } });
        asked(CROSSPOND, query, "/linked_with")
    }

    fn reaching(&self) -> Value {
        let query = json!({ "reaching": { "network": self.id() } });
        asked(CROSSPOND, query, "/reaching")
    }

    pub fn followed(&self) -> Value {
        let query = json!({ "followed": { "network": self.id(), "channel": release::STABLE } });
        asked(release::PROGRAM, query, "/followed")
    }

    fn reached(&self) -> Value {
        part(role::CROSSPOND, &reach(self.linked))
    }

    fn decided(&self, decision: Decision) -> Value {
        let decides = Crosspond::Decide {
            network: self.linked.network,
            decision,
        };
        part(role::CROSSPOND, &decides)
    }

    fn unfollowed(&self) -> Value {
        let unfollows = release::Op::UnfollowNetwork {
            network: self.linked.network,
            channel: release::STABLE.to_owned(),
        };
        part(release::ROLE, &unfollows)
    }

    /// release refuses to follow while its role is shut to that network, and programs to let it install
    /// before it follows, so the order is theirs.
    fn updates_on(&self) -> Value {
        let taken = Decision::Take {
            role: release::ROLE.to_owned(),
            welcome: None,
        };
        let follows = release::Op::FollowNetwork {
            network: self.linked.network,
            channel: release::STABLE.to_owned(),
            auto: true,
            ring: Some(self.founder),
        };
        let lets_it = LetUpdate {
            account: self.installer,
            may: true,
        };
        voted([
            self.reached(),
            self.decided(taken),
            part(release::ROLE, &follows),
            part(role::PROGRAMS, &lets_it),
        ])
    }

    pub fn updates(&self) -> String {
        let (network, linked) = (self.network, self.linked.name);
        let queries = json!({ "/updates": self.followed(), "/reaching": self.reaching() });
        let followed = Whether::answered("/updates");
        let comes = Whether::is("/updates/state", "following");
        let ended = Whether::is("/updates/state", "link_closed");
        let refused = Whether::there("/updates/state/refused");
        let failed = Whether::answered("/reaching/why");
        let alone = Whether::there("/updates/auto");
        let connecting = vec![
            followed.so.clone(),
            comes.not,
            ended.not.clone(),
            refused.not,
            failed.not,
        ];
        let not_made = vec![followed.so, ended.not, failed.so];
        let stands = vec![
            when(followed.not, text(say!(it_is_off))),
            when(
                vec![comes.so.clone(), alone.so],
                text(say!(updates_are_on, linked)),
            ),
            when(
                vec![comes.so, alone.not],
                text(say!(updates_wait_for_you, linked)),
            ),
            when(connecting, text(say!(connecting_to, linked))),
            when(
                not_made.clone(),
                text(say!(could_not_connect, network, linked)),
            ),
            when(not_made, text(read("/reaching/why"))),
            when(refused.so.clone(), text(say!(updates_were_refused, linked))),
            when(refused.so, text(read("/updates/state/refused/why"))),
            when(ended.so, text(say!(connection_has_ended, linked))),
        ];
        let on = Press {
            label: say!(turn_on),
            variant: "secondary",
            program: valset::PROGRAM,
            op: self.updates_on(),
            title: &say!(turn_updates_on, linked),
            message: &say!(turning_updates_on, network, linked),
        };
        let off = Press {
            label: say!(turn_off),
            variant: "secondary",
            program: valset::PROGRAM,
            op: voted([self.unfollowed()]),
            title: &say!(turn_updates_off, linked),
            message: &say!(turning_updates_off, network, linked),
        };
        let card = switch(&say!(updates_from, linked), stands, [on, off]);
        fence(queries, vec![card])
    }

    pub fn chat(&self) -> String {
        let (network, linked) = (self.network, self.linked.name);
        let role_from = json!({ "role_from": { "network": self.id(), "role": MESSAGING } });
        let queries = json!({
            "/chat": asked(CROSSPOND, role_from, "/role_from"),
            "/tie": self.tie(),
            "/reaching": self.reaching(),
        });
        let (open, decided) = (
            Whether::answered("/chat/open"),
            Whether::there("/chat/decided"),
        );
        let (tied, tie_open) = (Whether::answered("/tie"), Whether::answered("/tie/open"));
        let (sought, failed) = (
            Whether::answered("/reaching"),
            Whether::answered("/reaching/why"),
        );
        let waits = json!({ "$and": [open.not.clone(), decided.so] });
        let ended = vec![waits.clone(), tied.so, tie_open.not, sought.not];
        let still_comes = json!({ "$or": [tied.not, tie_open.so, sought.so] });
        let connecting = vec![waits.clone(), still_comes, failed.not];
        let not_made = vec![waits, failed.so];
        let stands = vec![
            when(vec![open.not, decided.not], text(say!(it_is_off))),
            when(open.so, text(say!(chat_is_on, linked))),
            when(connecting, text(say!(connecting_to, linked))),
            when(
                not_made.clone(),
                text(say!(could_not_connect, network, linked)),
            ),
            when(not_made, text(read("/reaching/why"))),
            when(ended, text(say!(connection_has_ended, linked))),
        ];
        let greeting = parse_message(&say!(shared_channel_greeting, network, linked));
        let taken = Decision::Take {
            role: MESSAGING.to_owned(),
            welcome: Some(chat_contract::pond_welcome(greeting)),
        };
        let on = Press {
            label: say!(turn_on),
            variant: "secondary",
            program: valset::PROGRAM,
            op: voted([self.reached(), self.decided(taken)]),
            title: &say!(turn_chat_on, linked),
            message: &say!(turning_chat_on, network, linked),
        };
        let role = MESSAGING.to_owned();
        let off = Press {
            label: say!(turn_off),
            variant: "secondary",
            program: valset::PROGRAM,
            op: voted([self.decided(Decision::StopTaking { role })]),
            title: &say!(turn_chat_off, linked),
            message: say!(turning_chat_off),
        };
        let card = switch(&say!(chat_with, linked), stands, [on, off]);
        fence(queries, vec![card])
    }

    /// release keeps a follow whose link ended and goes on with it over the next one, so the end takes the
    /// follow back too, or a later press for chat alone would bring the updates with it.
    pub fn end(&self) -> String {
        let linked = self.linked.name;
        let queries = json!({ "/tie": self.tie(), "/updates": self.followed() });
        let open = Whether::answered("/tie/open");
        let followed = Whether::answered("/updates");
        let ends = button(Press {
            label: &say!(end_the_connection, linked),
            variant: "secondary",
            program: valset::PROGRAM,
            op: voted([self.unfollowed(), self.decided(Decision::Part)]),
            title: &say!(end_the_connection_sure, linked),
            message: &say!(ending_the_connection_stops, network = self.network, linked),
        });
        let parts = vec![
            when(open.so, text(say!(connected_to, linked))),
            when(open.not, text(say!(not_connected_to, linked))),
            when(followed.so, text(say!(updates_end_too, linked))),
            ends,
        ];
        fence(queries, vec![column("sm", parts)])
    }

    /// Somebody who switched the sender off leaves the route behind it, which is how a stop is told from
    /// what was never asked for.
    pub fn phone_notices(&self, request: &str) -> String {
        let (network, linked) = (self.network, self.linked.name);
        let queries = json!({
            "/waking": asked(PUSH, json!("waking"), "/waking"),
            "/route": asked(PUSH, json!("routed"), "/routed"),
            "/asked": asked(PUSH, json!("route_asked"), "/route_asked"),
            "/tie": self.tie(),
            "/reaching": self.reaching(),
        });
        let (on, routed) = (Whether::answered("/waking"), Whether::answered("/route"));
        let by_linked = Whether::is("/waking/through", &self.id());
        let failed = Whether::answered("/reaching/why");
        let for_a_link = Whether::is("/asked/stands", "for_a_link").so;
        let for_its_answer = Whether::there("/asked/stands/for_its_answer").so;
        let ended = Whether::there("/asked/stands/ended").so;
        let stopped = vec![on.not, routed.so];
        let mut switched_off = stopped.clone();
        switched_off.push(Whether::answered("/tie/open").so);
        let not_made = vec![for_a_link.clone(), failed.so];
        let parts = vec![
            when(by_linked.so, text(say!(phone_notices_on, linked))),
            when(
                vec![on.so, by_linked.not],
                text(say!(phone_notices_on_already)),
            ),
            when(stopped, text(say!(phone_notices_stopped))),
            when(switched_off, text(say!(phone_notices_start_again))),
            when(
                vec![for_a_link, failed.not],
                quiet(&say!(phone_notices_wait, network, linked)),
            ),
            when(
                not_made.clone(),
                text(say!(phone_notices_cannot_connect, network, linked)),
            ),
            when(not_made, text(read("/reaching/why"))),
            when(
                for_its_answer,
                quiet(&say!(phone_notices_asked, network, linked)),
            ),
            when(ended.clone(), text(say!(phone_notices_failed))),
            when(ended, text(read("/asked/stands/ended/why"))),
            link(say!(see_the_request), request),
        ];
        fence(queries, vec![column("sm", parts)])
    }
}
