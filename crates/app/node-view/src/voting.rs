//! The vote, for a reader whose seated key votes for a validator (valset's
//! `Voices`): the motions that wait, the programs role's scheduled changes and
//! who made each, and the presses that vote on them. A program is changed
//! in Explorer's Programs; this list stays here, in valset's view, which
//! only the vote changes, so an account's change is seen where no
//! account can hide it. A press the reader's uncast voices would carry
//! to the quorum enacts, so it waits for a yes first
//! ([`Voting::confirming`]). The words for a motion are here, pure, so
//! each is a unit test.
use abi::hex;
use halo_contract as halo;
use programs_contract::{Change, Entry, Pending};
use valset_contract::{Contract as Valset, Motion, Op, Voted};
use view::methods::Submitted;
use view::prelude::*;

use crate::Nodes;
use crate::queries::{self, Motions, Names, Node, Schedule};
use crate::web::{self, Web};

#[derive(Default)]
pub(crate) struct Voting {
    pub(crate) signer: Option<Vec<u8>>,
    pub(crate) voices: Vec<Vec<u8>>,
    pub(crate) hearing: Option<Task<()>>,
    pub(crate) motions: Reread<Motions>,
    pub(crate) roster: Reread<Vec<Entry>>,
    pub(crate) scheduled: Reread<Schedule>,
    pub(crate) web: Reread<Web>,
    pub(crate) confirming: Vec<Motion>,
    pub(crate) busy: bool,
    pub(crate) outcome: Option<Result<String, String>>,
    pub(crate) pressed_on: Option<Vec<u8>>,
}

impl Voting {
    pub(crate) fn votes(&self) -> bool {
        !self.voices.is_empty()
    }

    pub(crate) fn pressable(&self) -> bool {
        !self.busy && self.motions.ready().is_some()
    }

    pub(crate) fn voters(&self, motion: &Motion) -> &[Vec<u8>] {
        self.motions
            .ready()
            .and_then(|motions| {
                let rows = &motions.waiting;
                rows.iter().find(|row| row.motion.as_ref() == Some(motion))
            })
            .map_or(&[], |pending| pending.voters.as_slice())
    }

    pub(crate) fn enacts(&self, motion: &Motion) -> bool {
        let Some(motions) = self.motions.ready() else {
            return true;
        };
        let voters = self.voters(motion);
        let uncast = self.voices.iter().filter(|v| !voters.contains(v)).count();
        (voters.len() + uncast) as u64 >= motions.needed
    }

    pub(crate) fn uncast(&self, motion: &Motion) -> usize {
        let voters = self.voters(motion);
        self.voices.iter().filter(|v| !voters.contains(v)).count()
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        self.roster.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn words(&self, motion: &Motion) -> String {
        words(motion, self.entries())
    }
}

impl Nodes {
    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.read_reader(session.account, cx);
        let chain = Some(session.chain_id).filter(|chain| !chain.is_empty());
        if self.chain != chain {
            self.chain = chain;
            self.network_changed(cx);
        }
        let signer = design::unhex(&session.signer).filter(|key| !key.is_empty());
        if signer != self.voting.signer {
            self.voting.voices.clear();
            self.voting.confirming.clear();
            self.voting.signer = signer;
            self.read_voices(cx);
        }
    }

    fn read_reader(&mut self, account: Option<u64>, cx: &mut Context<Self>) {
        if account == self.reader_account {
            return;
        }
        self.reader_account = account;
        self.reader.clear();
        self.reading_reader = account.map(|number| {
            let ask = queries::name(cx.host(), number);
            cx.land(ask, |view, answer, cx| {
                match answer {
                    Ok(name) => view.reader = name.unwrap_or_default(),
                    Err(refusal) => cx.log_refused("the reader's name", &refusal),
                }
                cx.notify();
            })
        });
    }

    pub(crate) fn read_voices(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.voting.signer.clone() else {
            self.voting.hearing = None;
            return;
        };
        let voices =
            move |_: &mut Nodes, reading: &Reading| queries::voices(reading.host(), key.clone());
        let hearing = cx.keep(voices, |view, answer, cx| {
            match answer {
                Ok(voices) => {
                    view.voting.voices = voices;
                    if view.voting.votes() {
                        view.read_motions(cx);
                        view.read_programs(cx);
                    }
                }
                Err(refusal) => cx.log_refused("whom this key votes for", &refusal),
            }
            cx.notify();
        });
        self.voting.hearing = Some(hearing);
    }

    pub(crate) fn read_motions(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.voting.motions,
            |_, reading| queries::motions(reading.host()),
            Self::read_motions,
        );
    }

    pub(crate) fn read_programs(&mut self, cx: &mut Context<Self>) {
        if !self.voting.votes() {
            return;
        }
        self.read_roster(cx);
        self.read_scheduled(cx);
    }

    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.voting.roster,
            |_, reading| queries::roster(reading.host()),
            Self::read_roster,
            Self::read_web,
        );
    }

    pub(crate) fn read_web(&mut self, cx: &mut Context<Self>) {
        let Some(live) = web::runs(self.voting.entries()).cloned() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.voting.web,
            move |_, reading| web::read(reading.host(), live),
            Self::read_web,
        );
    }

    fn read_scheduled(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.voting.scheduled,
            |_, reading| queries::scheduled(reading.host()),
            Self::read_scheduled,
        );
    }

    pub(crate) fn press(&mut self, motions: Vec<Motion>, cx: &mut Context<Self>) {
        if !self.voting.pressable() {
            return;
        }
        match motions.iter().any(|motion| self.voting.enacts(motion)) {
            true => self.voting.confirming = motions,
            false => self.vote(motions, cx),
        }
        cx.notify();
    }

    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        let motions = std::mem::take(&mut self.voting.confirming);
        self.vote(motions, cx);
        cx.notify();
    }

    pub(crate) fn hold(&mut self, cx: &mut Context<Self>) {
        self.voting.confirming.clear();
        cx.notify();
    }

    fn vote(&mut self, motions: Vec<Motion>, cx: &mut Context<Self>) {
        self.voting.busy = true;
        self.voting.outcome = None;
        self.voting.pressed_on = self.open();
        let host = cx.host();
        let outcome = async move {
            let mut last = Ok(String::new());
            for motion in motions {
                last = cast(&host, motion).await;
                if last.is_err() {
                    break;
                }
            }
            Ok(last)
        };
        cx.land(outcome, |view, answer, cx| {
            view.voting.busy = false;
            let said = answer.unwrap_or_else(|error| Err(design::sentence(&error)));
            let closed = view.voting.pressed_on.is_some() && view.voting.pressed_on != view.open();
            view.voting.outcome = (said.is_err() || !closed).then_some(said);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn dismiss_outcome(&mut self, cx: &mut Context<Self>) {
        self.voting.outcome = None;
        cx.notify();
    }
}

async fn cast(host: &Host, motion: Motion) -> Result<String, String> {
    let answer = host.ask::<Submit<Valset>>(Op::Vote(motion.clone())).await;
    match motion {
        Motion::Role { .. } => {
            let vote = vote_view::submitted(host, motion, answer).await?;
            Ok(vote.message())
        }
        _ => said(answer),
    }
}

pub(crate) fn said(answer: Result<Submitted, Error>) -> Result<String, String> {
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(match abi::decode::<Voted>(&output) {
            Ok(Voted::Enacted) => "Enacted".to_owned(),
            Ok(Voted::Counted { votes, needed }) => format!("Vote counted: {votes} of {needed}"),
            Err(_) => "Voted".to_owned(),
        }),
        answer => Err(design::failure(&answer).expect("only a landed write has no failure")),
    }
}

pub(crate) fn motions_on(node: &Node) -> Vec<(&'static str, &'static str, Motion)> {
    let key = node.key.clone();
    match node.validator {
        true => vec![
            ("demote", "Demote", Motion::Demote { key: key.clone() }),
            ("remove", "Remove", Motion::Remove { key }),
        ],
        false => vec![("promote", "Promote", Motion::Promote { key })],
    }
}

pub(crate) fn cancel(pending: &Pending) -> Motion {
    let op = programs_contract::Op::Cancel {
        height: pending.height,
        program: pending.change.program().to_owned(),
    };
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&op),
    }
}

pub(crate) fn code_words(code: &abi::BlobId) -> String {
    let kind = match code.kind() {
        abi::HashKind::Sha256 => "sha256",
        abi::HashKind::Sha1 => "sha1",
    };
    format!("{kind}:{}", design::short_hex(&hex(code.digest())))
}

fn key_words(key: &[u8]) -> String {
    design::short_hex(&hex(key))
}

pub(crate) fn named(names: &Names, account: u64) -> String {
    names
        .get(&account)
        .cloned()
        .unwrap_or_else(|| format!("account {account}"))
}

fn asks_to(grants: &[halo::Capability]) -> String {
    let each = grants.iter().map(|grant| hosting_view::asks_to(*grant));
    let each: Vec<String> = each.map(str::to_lowercase).collect();
    each.join(", ")
}

fn holder_words(holder: &programs_contract::Holder) -> String {
    match holder {
        programs_contract::Holder::Vote => "the validators' vote".to_owned(),
        programs_contract::Holder::Account(account) => format!("account {account}"),
        programs_contract::Holder::Accounts(accounts) => {
            let listed: Vec<String> = accounts.iter().map(u64::to_string).collect();
            format!("accounts {}", listed.join(", "))
        }
        programs_contract::Holder::Group(group) => format!("group #{group}"),
        programs_contract::Holder::Key(key) => {
            let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("the account of key {hex}")
        }
    }
}

pub(crate) fn words(motion: &Motion, roster: &[Entry]) -> String {
    match motion {
        Motion::Promote { key } => format!("Promote {} to validator", key_words(key)),
        Motion::Demote { key } => format!("Demote {} to resident", key_words(key)),
        Motion::Remove { key } => format!("Remove {} from the network", key_words(key)),
        Motion::Door { open } => {
            let door = crate::words::door(*open);
            format!("{}: {}", door.label, door.meaning)
        }
        Motion::Role { role, op } if role == abi::role::PROGRAMS => match abi::decode(op) {
            Ok(programs_contract::Op::ScheduleOver { scheduled, .. }) => {
                scheduled_words(scheduled.height, &scheduled.change, roster)
            }
            Ok(programs_contract::Op::ScheduleOverIn { blocks, change, .. }) => {
                let when = format!("{} blocks after the vote passes", design::grouped(blocks));
                change_words(&when, &change, roster)
            }
            Ok(programs_contract::Op::Cancel { height, program }) => format!(
                "Cancel {program}'s change at block {}",
                design::grouped(height)
            ),
            Ok(programs_contract::Op::Own { program, holder }) => {
                format!("Hand {program} to {}", holder_words(&holder))
            }
            Ok(programs_contract::Op::OwnNamespace { namespace, holder }) => {
                format!("Hand namespace {namespace}/ to {}", holder_words(&holder))
            }
            Ok(programs_contract::Op::Fold) => {
                "Take in the program changes that have landed".into()
            }
            Err(_) if op.first() == Some(&0) => {
                "A plain Schedule the programs role no longer takes".into()
            }
            Err(_) => "A program change this screen can't read".into(),
        },
        Motion::Role { role, op } if role == abi::role::HALO => match abi::decode(op) {
            Ok(halo::Op::Open { name, cap }) => format!("Open lane {name} at class {cap:?}"),
            Ok(halo::Op::Set {
                name,
                cap,
                enabled: true,
            }) => format!("Serve lane {name} at class {cap:?}"),
            Ok(halo::Op::Set {
                name,
                enabled: false,
                ..
            }) => format!("Pause lane {name}"),
            Ok(halo::Op::Close { name }) => format!("Close lane {name}"),
            Ok(halo::Op::PlaceOn { program, .. }) => format!("Place {program} on a node"),
            Ok(halo::Op::Unplace { id }) => format!("Take placement {id} away"),
            Ok(halo::Op::Register { .. } | halo::Op::Leave | halo::Op::Lacks { .. }) => {
                "A node op only the node's own key makes".into()
            }
            Ok(halo::Op::Claim { .. }) => "A claim only the account a node asks makes".into(),
            Ok(halo::Op::Placers { .. }) => {
                "Name one placement ACL for every halo program, which halo no longer takes".into()
            }
            Ok(halo::Op::PlacersOf {
                program,
                policy: Some(policy),
            }) => format!("Let ownership policy {policy} place {program} on attached nodes"),
            Ok(halo::Op::PlacersOf {
                program,
                policy: None,
            }) => format!("Leave placing {program} on attached nodes to the vote alone"),
            Ok(halo::Op::Allow { .. } | halo::Op::Attach { .. }) => {
                "A node op only the node's owner makes".into()
            }
            Ok(halo::Op::Hears { .. }) => "An op only a program makes, for itself".into(),
            Ok(halo::Op::Unlist { node }) => {
                format!("Take node {} off the list with its slots", key_words(&node))
            }
            Ok(halo::Op::Terms { id, terms: Some(_) }) => {
                format!("Set the terms of placement {id}")
            }
            Ok(halo::Op::Terms { id, terms: None }) => format!("Clear the terms of placement {id}"),
            Ok(halo::Op::Migrate { limit }) => format!("Move up to {limit} placements to slots"),
            Ok(halo::Op::Optional { program, grants }) if grants.is_empty() => {
                format!("Take away {program}'s optional halo grants")
            }
            Ok(halo::Op::Optional { program, grants }) => {
                let more = asks_to(&grants);
                format!("Let {program}, on a node whose owner also allows it, {more}")
            }
            Ok(halo::Op::Grants {
                program,
                grants: Some(row),
            }) => {
                let does = asks_to(&row.grants);
                let targets = match row.targets.is_empty() {
                    true => String::new(),
                    false => format!("; it writes to {} beside itself", row.targets.join(", ")),
                };
                format!("Let {program} run on nodes and there {does}{targets}")
            }
            Ok(halo::Op::Grants {
                program,
                grants: None,
            }) => format!("Take away {program}'s halo grants"),
            Ok(halo::Op::Coordinators { list }) if list.is_empty() => {
                "Name no coordinators for the network's nodes to meet at".into()
            }
            Ok(halo::Op::Coordinators { list }) => {
                let named: Vec<String> = list
                    .iter()
                    .map(|coordinator| {
                        format!("{} at {}", key_words(&coordinator.key), coordinator.at)
                    })
                    .collect();
                format!("Have the network's nodes meet at {}", named.join(", "))
            }
            Err(_) => "A lane change this screen can't read".into(),
        },
        Motion::Role { role, op } if role == abi::role::EGRESS => web::motion_words(op),
        Motion::Role { role, .. } => format!("An op for the {role} role"),
        Motion::Queries { policy } => queries_words(*policy).into(),
        Motion::ImportProtocol(proposal) => format!(
            "Record past execution and start protocol {} no earlier than block {}\n{}",
            proposal.founding.version,
            design::grouped(proposal.requested),
            proposal.terms()
        ),
        Motion::Upgrade(change) => format!(
            "Upgrade protocol {} (from block {}) to {} at block {}",
            change.previous.version,
            design::grouped(change.previous.from),
            change.next.version,
            design::grouped(change.next.from)
        ),
        Motion::Web { archive } => format!(
            "Serve web app {} to everyone who opens the network in a browser",
            code_words(archive)
        ),
        Motion::Core(core) => {
            let platforms: Vec<&str> = core.platforms.iter().map(|it| it.name.as_str()).collect();
            format!(
                "Adopt the node and halo binaries of protocol {} for {}",
                core.version,
                platforms.join(", ")
            )
        }
    }
}

fn queries_words(policy: valset_contract::QueryPolicy) -> &'static str {
    match policy {
        valset_contract::QueryPolicy::Signed => "Answer signed queries only",
        valset_contract::QueryPolicy::Open => "Answer unsigned queries too",
    }
}

fn params_words(entry: &Entry, roster: &[Entry]) -> &'static str {
    match roster.iter().find(|now| now.program == entry.program) {
        Some(now) if now.params == entry.params => "params unchanged",
        Some(_) => "params changed",
        None => "a new program",
    }
}

pub(crate) fn scheduled_words(height: u64, change: &Change, roster: &[Entry]) -> String {
    let at = format!("at block {}", design::grouped(height));
    change_words(&at, change, roster)
}

fn change_words(when: &str, change: &Change, roster: &[Entry]) -> String {
    match change {
        Change::Set(entry) => format!(
            "Set {} to code {} {when} · {}",
            entry.program,
            code_words(&entry.code),
            params_words(entry, roster)
        ),
        Change::Publish { entry, roles } if roles.is_empty() => format!(
            "Publish {} at code {} {when} · {} · no role",
            entry.program,
            code_words(&entry.code),
            params_words(entry, roster)
        ),
        Change::Publish { entry, roles } => format!(
            "Publish {} at code {} {when} · {} · fills {}",
            entry.program,
            code_words(&entry.code),
            params_words(entry, roster),
            roles.join(", ")
        ),
        change => format!("{} {} {when}", change.verb(), change.program()),
    }
}
