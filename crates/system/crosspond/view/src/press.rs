//! What a press changes: the op it sends, what it is called on the page and in the vote that asks for it,
//! and where the reader is led once it is kept. Whoever holds this network's links sends it themselves;
//! where no person does, the same op is put to the validators' vote. Another program's op goes to whichever
//! fills its role, so this screen waits for no version of it.
use crosspond_contract::{Decision, LinkId, NetworkId, Op, Position, Usable};
use ducklink::NetworkLink;
use forge_sync_contract::{Shared, Wish};
use futures::future::Either;
use setting_view::{Votes, came, run, sends};
use validators_role::{Motion, act::Propose};
use view::Ended;
use view::host::is_declined;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use vote_view::open::Vote;

use crate::reads::{Decides, MESSAGES, REPOSITORIES};
use crate::{Links, Over, Place, words};

const CROSSPOND: &str = crosspond_contract::PROGRAM;

/// The network a change is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Of {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// `connects` where it asks to connect, and not for one app more.
    Accept {
        of: Of,
        asked: u64,
        roles: Vec<String>,
        connects: bool,
    },
    Decline {
        of: Of,
        asked: u64,
        roles: Vec<String>,
        connects: bool,
    },
    Turn {
        of: Of,
        role: String,
        on: bool,
    },
    Direct {
        of: Of,
        may: bool,
    },
    Disconnect(Of),
    KeepOut(Of),
    LetAskAgain(Of),
    TakeBack(Of),
    Remove(Of),
    Door(Position),
    Connect {
        of: Of,
        address: String,
        roles: Vec<String>,
        why: String,
    },
    Share {
        of: Of,
        repos: Shared,
        asked: Option<u64>,
    },
    DontShare {
        of: Of,
        repo: String,
        asked: u64,
    },
    Copy {
        of: Of,
        link: LinkId,
        repo: String,
        local: String,
    },
    TryAgain(Of),
    Fetch {
        local: String,
    },
}

fn crosspond(op: Op) -> (&'static str, Vec<u8>) {
    (CROSSPOND, abi::encode(&op))
}

fn decided(of: &Of, decision: Decision) -> (&'static str, Vec<u8>) {
    crosspond(Op::Decide {
        network: of.network,
        decision,
    })
}

fn copying(op: forge_sync_contract::Op) -> (&'static str, Vec<u8>) {
    (REPOSITORIES, abi::encode(&op))
}

impl Change {
    /// The id of what is pressed for it.
    pub(crate) fn id(&self) -> String {
        match self {
            Change::Accept { .. } => "crosspond-accept".into(),
            Change::Decline { .. } => "crosspond-decline".into(),
            Change::Turn { role, .. } => format!("crosspond-app-{role}"),
            Change::Direct { .. } => "crosspond-direct".into(),
            Change::Disconnect(_) => "crosspond-disconnect-yes".into(),
            Change::KeepOut(_) => "crosspond-keep-out-yes".into(),
            Change::LetAskAgain(of) => format!("crosspond-ask-again-{}", abi::hex(&of.network)),
            Change::TakeBack(_) => "crosspond-take-back".into(),
            Change::Remove(_) => "crosspond-remove".into(),
            Change::Door(_) => "crosspond-door-save".into(),
            Change::Connect { .. } => "crosspond-connect-ask".into(),
            Change::Share { asked: None, .. } => "crosspond-share-yes".into(),
            Change::Share { .. } => "crosspond-wish-yes".into(),
            Change::DontShare { .. } => "crosspond-wish-no".into(),
            Change::Copy { .. } => "crosspond-copy-yes".into(),
            Change::TryAgain(_) => "crosspond-try-again".into(),
            Change::Fetch { local } => format!("crosspond-fetch-{local}"),
        }
    }

    fn op(&self) -> (&'static str, Vec<u8>) {
        match self {
            Change::Accept {
                of, asked, roles, ..
            } => crosspond(Op::Accept {
                network: of.network,
                roles: roles.clone(),
                asked: Some(*asked),
            }),
            Change::Decline { of, asked, .. } => crosspond(Op::Decline {
                network: of.network,
                asked: *asked,
            }),
            Change::Turn { of, role, on: true } => decided(
                of,
                Decision::Take {
                    role: role.clone(),
                    welcome: None,
                },
            ),
            Change::Turn { of, role, .. } => {
                decided(of, Decision::StopTaking { role: role.clone() })
            }
            Change::Direct { of, may } => {
                let op = chat_contract::Op::LetDirect {
                    network: of.network,
                    may: *may,
                };
                (MESSAGES, abi::encode(&op))
            }
            Change::KeepOut(of) => crosspond(Op::Refuse {
                network: of.network,
            }),
            Change::Disconnect(of)
            | Change::LetAskAgain(of)
            | Change::TakeBack(of)
            | Change::Remove(of) => decided(of, Decision::Part),
            Change::Door(position) => crosspond(Op::SetDoor {
                door: position.clone(),
            }),
            Change::Connect {
                address,
                roles,
                why,
                ..
            } => crosspond(Op::ConnectWith {
                address: address.clone(),
                roles: roles.clone(),
                why: why.clone(),
            }),
            Change::Share { of, repos, asked } => copying(forge_sync_contract::Op::Share {
                network: of.network,
                repos: repos.clone(),
                asked: *asked,
            }),
            Change::DontShare { of, asked, .. } => copying(forge_sync_contract::Op::Decline {
                network: of.network,
                asked: *asked,
            }),
            Change::Copy {
                link, repo, local, ..
            } => copying(forge_sync_contract::Op::Mirror {
                local: local.clone(),
                link: *link,
                repo: repo.clone(),
            }),
            Change::TryAgain(of) => crosspond(Op::LookAgain {
                network: of.network,
            }),
            Change::Fetch { local } => copying(forge_sync_contract::Op::Sync {
                local: local.clone(),
            }),
        }
    }

    /// Whether anybody with an account sends it, since it decides nothing.
    fn is_anyones(&self) -> bool {
        matches!(self, Change::TryAgain(_) | Change::Fetch { .. })
    }

    /// Whether it takes a vote whoever holds the links: a copy makes a repository of this network's own.
    fn is_voted(&self) -> bool {
        matches!(self, Change::Copy { .. })
    }

    /// What it does, in a line.
    pub(crate) fn says(&self, apps: &[Usable]) -> String {
        let titles = |roles: &[String]| words::titles(roles.iter().map(String::as_str), apps);
        match self {
            Change::Accept {
                of,
                roles,
                connects: true,
                ..
            } => say!(
                let_name_connect_and_use,
                name = of.name,
                apps = titles(roles)
            ),
            Change::Accept { of, roles, .. } => {
                say!(let_name_use, name = of.name, apps = titles(roles))
            }
            Change::Decline {
                of, connects: true, ..
            }
            | Change::KeepOut(of) => say!(keep_name_out, name = of.name),
            Change::Decline { of, roles, .. } => {
                say!(dont_let_name_use, name = of.name, apps = titles(roles))
            }
            Change::Turn { of, role, on } => {
                let apps = words::titles([role.as_str()], apps);
                match on {
                    true => say!(let_name_use, name = of.name, apps),
                    false => say!(dont_let_name_use, name = of.name, apps),
                }
            }
            Change::Direct { of, may: true } => {
                say!(let_people_write_to_anyone, name = of.name)
            }
            Change::Direct { of, .. } => say!(dont_let_people_write_to_anyone, name = of.name),
            Change::Disconnect(of) => say!(disconnect_name, name = of.name),
            Change::LetAskAgain(of) => say!(let_name_ask_again, name = of.name),
            Change::TakeBack(of) => say!(take_back_the_request_to, name = of.name),
            Change::Remove(of) => say!(remove_name, name = of.name),
            Change::Door(Position::Shut) => say!(let_no_network_in_by_itself).to_owned(),
            Change::Door(Position::Ask) => say!(let_any_network_ask).to_owned(),
            Change::Door(Position::Open { roles, .. }) => {
                say!(let_any_network_in, apps = titles(roles))
            }
            Change::Connect { of, roles, .. } => {
                say!(ask_name_to_connect, name = of.name, apps = titles(roles))
            }
            Change::Share {
                of,
                repos: Shared::All,
                ..
            } => say!(let_name_copy_every_one, name = of.name),
            Change::Share {
                of,
                repos: Shared::These(repos),
                ..
            } => match repos.is_empty() {
                true => say!(share_none_with, name = of.name),
                false => say!(let_name_copy, name = of.name, repos = design::listed(repos)),
            },
            Change::DontShare { of, repo, .. } => say!(dont_let_name_copy, name = of.name, repo),
            Change::Copy {
                of, repo, local, ..
            } => say!(copy_repo_of_name, name = of.name, repo, local),
            Change::TryAgain(of) => say!(try_name_again, name = of.name),
            Change::Fetch { local } => say!(get_whats_new_in, local),
        }
    }

    /// What follows from it, for whoever is asked to agree and sees nothing but this.
    fn follows(&self) -> Vec<&'static str> {
        let on = |role: &str| {
            let next = (role == REPOSITORIES).then(|| say!(it_copies_what_is_picked_next));
            next.into_iter().chain([say!(each_can_be_turned_off)])
        };
        match self {
            Change::Accept { roles, .. } => {
                let copies = roles.iter().any(|role| role == REPOSITORIES);
                on(if copies { REPOSITORIES } else { "" }).collect()
            }
            Change::Turn { role, on: true, .. } => on(role).collect(),
            Change::Decline {
                connects: false, ..
            }
            | Change::Turn { .. } => vec![say!(it_isnt_asked_about_again)],
            Change::Decline { .. } | Change::KeepOut(_) => vec![say!(it_cant_connect_or_ask)],
            Change::Direct { may: true, .. } => vec![say!(direct_ones_that_are_open_stay)],
            Change::Disconnect(_) => vec![say!(everything_stops_both_ways)],
            Change::Door(_) => vec![say!(connected_ones_stay)],
            Change::Connect { .. } => vec![say!(nothing_opens_until_they_accept)],
            Change::Share { .. } => vec![say!(unticking_stops_new_versions)],
            Change::Copy { .. } => vec![say!(the_copy_is_read_only)],
            _ => Vec::new(),
        }
    }

    /// What a vote says of it. It is kept, and read by whoever is asked, so it stands in English whatever
    /// the reader's screen is in.
    fn note(&self, apps: &[Usable]) -> String {
        view::sentence::in_english(|| {
            let follows = self.follows().into_iter().map(str::to_owned);
            let lines: Vec<String> = [self.says(apps)].into_iter().chain(follows).collect();
            lines.join("\n")
        })
    }
}

/// A network as the page that shows an open vote about it knows it.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    pub(crate) of: &'a Of,
    pub(crate) link: Option<LinkId>,
    /// What it asks for, by the number an answer names: a vote on a request that is over decides nothing.
    pub(crate) asks: Option<(u64, &'a [String])>,
    pub(crate) wish: Option<&'a Wish>,
    /// What parting with it is called there: one op ends a link, a request and a no.
    pub(crate) parts: fn(Of) -> Change,
}

impl Seen<'_> {
    fn asked(&self, number: u64) -> Option<Vec<String>> {
        let asks = self.asks.filter(|(asked, _)| *asked == number);
        asks.map(|(_, roles)| roles.to_vec())
    }
}

impl Change {
    /// What an op that is voted on does to the network `seen`, or to who can connect at all where none is.
    fn read(role: &str, op: &[u8], seen: Option<Seen>) -> Option<Self> {
        match (role, seen) {
            (CROSSPOND, None) => match abi::decode(op).ok()? {
                Op::SetDoor { door } => Some(Change::Door(door)),
                _ => None,
            },
            (CROSSPOND, Some(seen)) => Self::read_crosspond(abi::decode(op).ok()?, seen),
            (REPOSITORIES, Some(seen)) => Self::read_copying(abi::decode(op).ok()?, seen),
            (MESSAGES, Some(Seen { of, .. })) => match abi::decode(op).ok()? {
                chat_contract::Op::LetDirect { network, may } if network == of.network => {
                    let of = of.clone();
                    Some(Change::Direct { of, may })
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn read_crosspond(op: Op, seen: Seen) -> Option<Self> {
        let Seen {
            of, link, parts, ..
        } = seen;
        let connects = link.is_none();
        let (network, change) = match op {
            Op::Accept {
                network,
                roles,
                asked,
            } => {
                if let Some(asked) = asked {
                    seen.asked(asked)?;
                }
                let accept = Change::Accept {
                    of: of.clone(),
                    asked: asked.unwrap_or_default(),
                    roles,
                    connects,
                };
                (network, accept)
            }
            Op::Decline { network, asked } => {
                let decline = Change::Decline {
                    of: of.clone(),
                    asked,
                    roles: seen.asked(asked)?,
                    connects,
                };
                (network, decline)
            }
            Op::Refuse { network } => (network, Change::KeepOut(of.clone())),
            Op::Decide { network, decision } => {
                let of = of.clone();
                let decided = match decision {
                    Decision::Take { role, .. } => Change::Turn { of, role, on: true },
                    Decision::StopTaking { role } => Change::Turn {
                        of,
                        role,
                        on: false,
                    },
                    Decision::Part => parts(of),
                };
                (network, decided)
            }
            Op::ConnectWith {
                address,
                roles,
                why,
            } => {
                let brings = NetworkLink::read(&address).ok()?.brings?;
                let of = of.clone();
                let connect = Change::Connect {
                    of,
                    address,
                    roles,
                    why,
                };
                (brings.genesis, connect)
            }
            _ => return None,
        };
        (network == of.network).then_some(change)
    }

    fn read_copying(op: forge_sync_contract::Op, seen: Seen) -> Option<Self> {
        use forge_sync_contract::Op;
        let Seen { of, link, wish, .. } = seen;
        let wished = |number: u64| wish.filter(|wish| wish.asked == number);
        match op {
            Op::Share {
                network,
                repos,
                asked,
            } if network == of.network => {
                if let Some(asked) = asked {
                    wished(asked)?;
                }
                let of = of.clone();
                Some(Change::Share { of, repos, asked })
            }
            Op::Decline { network, asked } if network == of.network => Some(Change::DontShare {
                of: of.clone(),
                repo: wished(asked)?.repo.clone(),
                asked,
            }),
            Op::Mirror {
                local,
                link: over,
                repo,
            } if link == Some(over) => Some(Change::Copy {
                of: of.clone(),
                link: over,
                repo,
                local,
            }),
            _ => None,
        }
    }
}

/// What an open vote does to the network `seen`, or to who can connect at all.
pub(crate) fn asked_by(vote: &Vote, seen: Option<Seen>) -> Vec<Change> {
    let motions = vote.motions();
    let changes = motions.iter().filter_map(|motion| match motion {
        Motion::Role { role, op } => Change::read(role, op, seen),
        _ => None,
    });
    changes.collect()
}

/// The network an open vote would connect this one with, by the name its link gives it.
pub(crate) fn connects_with(vote: &Vote) -> Option<Of> {
    let motions = vote.motions();
    motions.iter().find_map(|motion| {
        let Motion::Role { role, op } = motion else {
            return None;
        };
        let op = (role == CROSSPOND).then(|| abi::decode(op).ok())??;
        let Op::ConnectWith { address, .. } = op else {
            return None;
        };
        let link = NetworkLink::read(&address).ok()?;
        Some(Of {
            network: link.brings?.genesis,
            name: link.network.label,
        })
    })
}

/// Sends an op to whichever program fills `role`, and answers why it was not kept, or a refusal where the
/// reader declined it.
async fn sent(host: Host, role: &'static str, body: Vec<u8>) -> Result<Vec<String>, Error> {
    let target = host.seat(role).await?;
    let call = Call {
        target: target.clone(),
        body,
    };
    let answer = host.ask::<NamedSubmit>(call).await;
    match host.ended(&target, answer).await {
        Ended::Unsent(refusal) if is_declined(&refusal) => Err(refusal),
        ended => Ok(design::ended(&ended).into_iter().collect()),
    }
}

impl Links {
    /// Whether the reader says yes or no here, or can put it to a vote.
    pub(crate) fn decides(&self) -> bool {
        let decides = self.known.ready().map(|known| &known.decides);
        let is_theirs = matches!(decides, Some(Decides::Reader | Decides::Vote));
        self.has_an_account() & is_theirs
    }

    fn has_an_account(&self) -> bool {
        self.setting.reader.account.is_some()
    }

    /// Whether the reader can have it done, by themselves or by a vote they start.
    pub(crate) fn may(&self, change: &Change) -> bool {
        let is_open = change.is_anyones() | change.is_voted();
        self.decides() | (self.has_an_account() & is_open)
    }

    fn takes_a_vote(&self, change: &Change) -> bool {
        let decides = self.known.ready().map(|known| &known.decides);
        let votes = decides == Some(&Decides::Vote);
        change.is_voted() | (votes & !change.is_anyones())
    }

    pub(crate) fn does(&mut self, change: Change, cx: &mut Context<Self>) {
        let apps = self.known.ready().map(|known| known.every_app().to_vec());
        let apps = apps.unwrap_or_default();
        let says = change.says(&apps);
        let (role, op) = change.op();
        let (press, host) = (change.id(), cx.host());
        let (work, done, is_kept) = match self.takes_a_vote(&change) {
            true => {
                let motion = Motion::Role {
                    role: role.to_owned(),
                    op,
                };
                let (note, from) = (change.note(&apps), None);
                let votes = self.setting.votes.ready();
                (
                    Either::Left(sends(host, Propose { motion, note, from })),
                    self.setting.asked_for(&says),
                    votes.is_some_and(Votes::pass_at_once),
                )
            }
            false => (
                Either::Right(sent(host, role, op)),
                say!(done_says, says),
                true,
            ),
        };
        let landed =
            move |view: &mut Self, ended: Result<Vec<String>, Error>, cx: &mut Context<Self>| {
                if matches!(&ended, Ok(problems) if problems.is_empty()) {
                    view.goes_on_from(&change, is_kept, cx);
                }
                came(view, ended, done, cx);
            };
        run(self, press, work, landed, cx);
    }

    /// Where a press that landed leads. One that waits for a vote is shown on the page it was made on.
    fn goes_on_from(&mut self, change: &Change, is_kept: bool, cx: &mut Context<Self>) {
        let turns_on = match change {
            Change::Accept { roles, .. } => roles.iter().any(|role| role == REPOSITORIES),
            Change::Turn { role, on, .. } => *on & (role == REPOSITORIES),
            _ => false,
        };
        let shares_nothing = (self.uses.ready()).is_some_and(|uses| uses.shares_nothing());
        match change {
            Change::Connect { of, .. } => self.picks(Place::Network(of.network), cx),
            _ if is_kept & turns_on & shares_nothing => self.opens(Over::Share, cx),
            Change::Door(_) => {
                self.drafts.door = None;
                self.closes(cx);
            }
            _ => self.closes(cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HARBOR: NetworkId = [0x5b; 32];
    const RELEASE: &str = "crosspond/release";

    fn harbor() -> Of {
        Of {
            network: HARBOR,
            name: "harbor".into(),
        }
    }

    fn wish() -> Wish {
        Wish {
            asked: 4,
            repo: "core".into(),
            since: 0,
            approval: None,
        }
    }

    fn read(change: &Change, seen: Seen) -> Option<Change> {
        let (role, op) = change.op();
        Change::read(role, &op, Some(seen))
    }

    /// The page of a network that is connected and asks for app updates and a repository.
    fn seen<'a>(of: &'a Of, wish: &'a Wish, roles: &'a [String]) -> Seen<'a> {
        Seen {
            of,
            link: Some(3),
            asks: Some((7, roles)),
            wish: Some(wish),
            parts: Change::Disconnect,
        }
    }

    #[test]
    fn each_vote_reads_back_as_the_press_that_asked_for_it() {
        let (of, wish, roles) = (harbor(), wish(), vec![RELEASE.to_owned()]);
        let seen = seen(&of, &wish, &roles);
        let repos = Shared::These(vec!["core".into(), "programs".into()]);
        let changes = [
            Change::Accept {
                of: harbor(),
                asked: 7,
                roles: roles.clone(),
                connects: false,
            },
            Change::Decline {
                of: harbor(),
                asked: 7,
                roles: roles.clone(),
                connects: false,
            },
            Change::Turn {
                of: harbor(),
                role: MESSAGES.into(),
                on: true,
            },
            Change::Turn {
                of: harbor(),
                role: MESSAGES.into(),
                on: false,
            },
            Change::Direct {
                of: harbor(),
                may: true,
            },
            Change::Disconnect(harbor()),
            Change::KeepOut(harbor()),
            Change::Share {
                of: harbor(),
                repos: repos.clone(),
                asked: None,
            },
            Change::Share {
                of: harbor(),
                repos,
                asked: Some(4),
            },
            Change::DontShare {
                of: harbor(),
                repo: "core".into(),
                asked: 4,
            },
            Change::Copy {
                of: harbor(),
                link: 3,
                repo: "anvil".into(),
                local: "harbor-anvil".into(),
            },
        ];
        for change in changes {
            assert_eq!(read(&change, seen).as_ref(), Some(&change));
        }
        let door = Change::Door(Position::Shut);
        let (role, op) = door.op();
        assert_eq!(Change::read(role, &op, None), Some(door));
    }

    #[test]
    fn a_vote_about_another_network_or_a_request_that_is_over_is_not_this_pages() {
        let (of, wish, roles) = (harbor(), wish(), vec![RELEASE.to_owned()]);
        let seen = seen(&of, &wish, &roles);
        let other = Of {
            network: [6; 32],
            name: "cove".into(),
        };
        let accept = |of: Of, asked| Change::Accept {
            of,
            asked,
            roles: roles.clone(),
            connects: false,
        };
        let not_shown = [
            accept(other.clone(), 7),
            accept(harbor(), 6),
            Change::KeepOut(other.clone()),
            Change::DontShare {
                of: harbor(),
                repo: "core".into(),
                asked: 3,
            },
            Change::Copy {
                of: other,
                link: 9,
                repo: "anvil".into(),
                local: "anvil".into(),
            },
        ];
        for change in not_shown {
            assert_eq!(read(&change, seen), None, "{change:?}");
        }
    }
}
