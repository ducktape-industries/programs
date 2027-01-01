//! What a card says of an op of this program before it goes (the `confirming` trait): which network it is
//! about, and what that one may use here from then on.
use ::program::{Error, QueryCtx};
use confirming_trait::{
    Confirming, Fact, Said, Sending, Words, in_each, in_language, listed, words_of,
};
use sentence::kit::spoken;

use crate::program::Crosspond;
use crate::queries::{name_of_network, newest_confirmed};
use crate::rules::connecting::Address;
use crate::rules::deciding::opened_as;
use crate::rules::open_to;
use crate::sentences::PACK;
use crate::state::{CALLED_HERE, KNOCKS, LINKS, OFFERED, REQUESTS};
use crate::{Decision, Greeting, LinkId, NetworkId, Op, Position};

impl Confirming for Crosspond {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        Ok(match op {
            Op::Reach { network, .. } if open_to(ctx, network)?.is_some() => {
                let other = Other::of(ctx, &network)?;
                in_each(&PACK, || {
                    let title = say!(leaves_the_connection, network = other.name);
                    other.named(title).follows(say!(it_is_open_already))
                })
            }
            // Whoever answers at `origin`, only what that network's own validators signed opens the link.
            Op::Reach { network, .. } | Op::Link { network } => {
                let other = Other::of(ctx, &network)?;
                let offer = OFFERED.get(ctx, &network)?;
                let roles = offer.map(|offer| offer.ports).unwrap_or_default();
                in_each(&PACK, || connects(&other, &roles))
            }
            Op::ConnectWith {
                address,
                roles,
                why,
            } => {
                let Ok(Address { network, name, .. }) = Address::read(&address) else {
                    return Ok(Vec::new());
                };
                let other = match CALLED_HERE.get(ctx, &network)? {
                    Some(name) => Other { name, id: None },
                    None => Other::by_its_own_word(name, &network),
                };
                in_each(&PACK, || {
                    let reads = Fact::new(say!(what_its_people_read), &why);
                    connects(&other, &roles)
                        .follows(say!(it_connects_once_they_say_yes))
                        .facts((!why.is_empty()).then_some(reads))
                })
            }
            Op::Accept { network, roles, .. } => {
                let other = Other::of(ctx, &network)?;
                let asks_to_connect = KNOCKS.has(ctx, &network);
                in_each(&PACK, || match asks_to_connect {
                    true => connects(&other, &roles),
                    false => {
                        let (network, what) = (&other.name, titles_of(&roles));
                        other.named(say!(lets_network_use_what, network, what))
                    }
                })
            }
            Op::Decide { network, decision } => {
                let other = Other::of(ctx, &network)?;
                decides(ctx, &sending, &other, decision)
            }
            Op::Decline { network, .. } => {
                let other = Other::of(ctx, &network)?;
                let asks_to_connect = KNOCKS.has(ctx, &network);
                let request = REQUESTS.get(ctx, &network)?;
                let roles = request.map(|request| request.roles).unwrap_or_default();
                in_each(&PACK, || match asks_to_connect {
                    true => {
                        let title = say!(turns_down_network, network = other.name);
                        other.named(title).follows(say!(it_is_kept_out))
                    }
                    false => other
                        .named(say!(turns_down_more, network = other.name))
                        .fact(say!(asks_for), titles_of(&roles)),
                })
            }
            Op::Refuse { network } => {
                let other = Other::of(ctx, &network)?;
                let is_connected = newest_confirmed(ctx, network)?.is_some();
                in_each(&PACK, || {
                    let title = say!(keeps_network_out, network = other.name);
                    let words = other.named(title).follows(say!(it_is_kept_out));
                    match is_connected {
                        true => words.follows(say!(everything_stops_both_ways)),
                        false => words,
                    }
                })
            }
            Op::Close { link } => {
                let Some(row) = LINKS.get(ctx, &link)? else {
                    return Ok(Vec::new());
                };
                let other = Other::of(ctx, &row.network)?;
                in_each(&PACK, || {
                    let title = say!(closes_a_link, network = other.name, n = link);
                    other.named(title).follows(say!(nothing_goes_over_it))
                })
            }
            Op::CloseAll => in_each(&PACK, || Words::of(say!(ends_every_connection))),
            Op::SetDoor { door } => stands_open(ctx, &sending, door),
            Op::Door { door } => stands_open(ctx, &sending, opened_as(door)),
            Op::OpenDoor { roles, greeting } => {
                stands_open(ctx, &sending, Position::Open { roles, greeting })
            }
            _ => Vec::new(),
        })
    }
}

/// A network as the card names it. What it goes by here is its own; a name it gave itself may be anyone's,
/// so its id stands beside that one.
struct Other {
    name: String,
    id: Option<String>,
}

impl Other {
    fn of(ctx: &QueryCtx, network: &NetworkId) -> Result<Other, Error> {
        let offered = || Ok::<_, Error>(OFFERED.get(ctx, network)?.map(|offer| offer.name));
        let called = match CALLED_HERE.get(ctx, network)? {
            Some(called) => Some(called),
            None => offered()?,
        };
        Ok(match called {
            Some(name) => Other { name, id: None },
            None => Other::by_its_own_word(name_of_network(ctx, network)?, network),
        })
    }

    fn by_its_own_word(name: String, network: &NetworkId) -> Other {
        let id = design::short_hex(&abi::hex(network));
        match name.is_empty() {
            true => Other { name: id, id: None },
            false => Other { name, id: Some(id) },
        }
    }

    fn named(&self, title: String) -> Words {
        let id = self.id.as_ref().map(|id| Fact::new(say!(its_id), id));
        Words::of(title).facts(id)
    }
}

fn connects(other: &Other, roles: &[String]) -> Words {
    let title = say!(connects_with_network, network = other.name);
    other.named(title).facts([may_use(roles)])
}

fn decides(ctx: &QueryCtx, sending: &Sending, other: &Other, decision: Decision) -> Vec<Said> {
    let network = &other.name;
    match decision {
        Decision::Take { role, welcome } => {
            let nobody_yet = abi::encode(&LinkId::default());
            let greeting = welcome.map(|op| Greeting {
                role: role.clone(),
                op: [op, nobody_yet].concat(),
            });
            let greets = Greets::of(ctx, sending, greeting);
            in_each(&PACK, || {
                let what = title_of(&role);
                let words = other.named(say!(turns_on_what, what, network));
                greets.said_after(words)
            })
        }
        Decision::StopTaking { role } => in_each(&PACK, || {
            let what = title_of(&role);
            other.named(say!(turns_off_what, what, network))
        }),
        Decision::Part => in_each(&PACK, || {
            let title = say!(ends_the_connection, network);
            other.named(title).follows(say!(everything_stops_both_ways))
        }),
    }
}

fn stands_open(ctx: &QueryCtx, sending: &Sending, door: Position) -> Vec<Said> {
    match door {
        Position::Shut => in_each(&PACK, || {
            Words::of(say!(no_network_connects_by_itself)).follows(say!(connected_ones_stay))
        }),
        Position::Ask => in_each(&PACK, || Words::of(say!(any_network_may_ask))),
        Position::Open { roles, greeting } => {
            let greets = Greets::of(ctx, sending, greeting);
            in_each(&PACK, || {
                let opens = Words::of(say!(any_network_connects_by_itself));
                greets.said_after(opens.facts([may_use(&roles)]))
            })
        }
    }
}

/// What the program of a role does first for a network that comes in, in that program's own words. None
/// where nothing greets it.
struct Greets(Option<Vec<Said>>);

impl Greets {
    fn of(ctx: &QueryCtx, sending: &Sending, greeting: Option<Greeting>) -> Greets {
        Greets(greeting.map(|Greeting { role, op }| {
            let sending = Sending {
                op,
                by: None,
                ..sending.clone()
            };
            let env = ctx.env();
            let program = env.roles.get(&role);
            program.map_or_else(Vec::new, |program| words_of(ctx, program, sending))
        }))
    }

    fn said_after(&self, words: Words) -> Words {
        let Some(said) = &self.0 else {
            return words;
        };
        let Some(greets) = in_language(said, spoken().language()) else {
            return words.in_part();
        };
        let first = std::iter::once(greets.title_as_sentence());
        let words = (first.chain(greets.follows.iter().cloned())).fold(words, Words::follows);
        let words = words.facts(greets.facts.iter().cloned());
        match greets.is_whole {
            true => words,
            false => words.in_part(),
        }
    }
}

fn may_use(roles: &[String]) -> Fact {
    Fact::new(say!(may_use_here), titles_of(roles))
}

fn titles_of(roles: &[String]) -> String {
    let titles: Vec<String> = roles.iter().map(|role| title_of(role)).collect();
    match titles.is_empty() {
        true => say!(nothing_yet).to_owned(),
        false => listed(&titles),
    }
}

/// What people call the app of a role ([`crate::lets::IN_WORDS`]), in the language spoken.
pub(crate) fn title_of(role: &str) -> String {
    let title = match role {
        "crosspond/messaging" => say!(messages),
        "crosspond/forge-sync" => say!(repositories),
        "crosspond/release" => say!(app_updates),
        "push" => say!(phone_notifications),
        "crosspond/profile" => say!(logo),
        protocol => protocol,
    };
    title.to_owned()
}
