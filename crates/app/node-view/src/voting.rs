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
use programs_contract::{Change, Entry, Pending};
use valset_contract::{Contract as Valset, Motion, Op, Setting, Voted};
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
    pub(crate) confirming: Vec<Asked>,
    pub(crate) busy: bool,
    pub(crate) outcome: Option<Result<String, String>>,
    pub(crate) pressed_on: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) motion: Motion,
    pub(crate) words: String,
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
        let said = match motion {
            Motion::Role { role, op } => self
                .motions
                .ready()
                .and_then(|motions| motions.said.get(&(role.clone(), op.clone()))),
            _ => None,
        };
        said.cloned().unwrap_or_else(|| words(motion))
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
                        view.read_programs(cx);
                    }
                }
                Err(refusal) => cx.log_refused("whom this key votes for", &refusal),
            }
            cx.notify();
        });
        self.voting.hearing = Some(hearing);
    }

    fn read_motions(&mut self, cx: &mut Context<Self>) {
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
        self.read_motions(cx);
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

    pub(crate) fn press(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let words = self.voting.words(&motion);
        self.press_asked(vec![Asked { motion, words }], cx);
    }

    pub(crate) fn press_cancel(&mut self, change: &Pending, cx: &mut Context<Self>) {
        let words = format!(
            "Cancel {}'s change at block {}",
            change.change.program(),
            design::grouped(change.height)
        );
        let motion = cancel(change);
        self.press_asked(vec![Asked { motion, words }], cx);
    }

    pub(crate) fn press_asked(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        if !self.voting.pressable() {
            return;
        }
        let enacts = |asked: &Asked| self.voting.enacts(&asked.motion);
        match asked.iter().any(enacts) {
            true => self.voting.confirming = asked,
            false => self.vote(asked, cx),
        }
        cx.notify();
    }

    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        let asked = std::mem::take(&mut self.voting.confirming);
        self.vote(asked, cx);
        cx.notify();
    }

    pub(crate) fn hold(&mut self, cx: &mut Context<Self>) {
        self.voting.confirming.clear();
        cx.notify();
    }

    fn vote(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        self.voting.busy = true;
        self.voting.outcome = None;
        self.voting.pressed_on = self.open();
        let host = cx.host();
        let outcome = async move {
            let mut last = Ok(String::new());
            for Asked { motion, .. } in asked {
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

fn cancel(pending: &Pending) -> Motion {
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

pub(crate) fn words(motion: &Motion) -> String {
    match motion {
        Motion::Promote { key } => format!("Promote {} to validator", key_words(key)),
        Motion::Demote { key } => format!("Demote {} to resident", key_words(key)),
        Motion::Remove { key } => format!("Remove {} from the network", key_words(key)),
        Motion::Door { open } => {
            let door = crate::words::door(*open);
            format!("{}: {}", door.label, door.meaning)
        }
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
        Motion::Setting(Setting::Limits(Some(limits))) => format!(
            "From the next epoch on, let one frame spend {} fuel and hold {} bytes of memory, \
             and one block spend {} fuel",
            design::grouped(limits.fuel),
            design::grouped(limits.memory_bytes),
            design::grouped(limits.block_fuel)
        ),
        Motion::Setting(Setting::Limits(None)) => {
            "From the next epoch on, let runs and blocks spend without a limit".to_owned()
        }
        Motion::Setting(Setting::MemberCap { members }) => format!(
            "Admit at most {} members",
            design::grouped(u64::from(*members))
        ),
        Motion::Setting(Setting::BlockTime { millis }) => format!(
            "Make a block every {} ms from the next epoch on",
            design::grouped(*millis)
        ),
        Motion::Setting(Setting::PreparationMemory { bytes }) => format!(
            "From the next epoch on, let preparing one new program code hold {} bytes of memory",
            design::grouped(*bytes)
        ),
        Motion::CoreUpdate(update) => format!(
            "Update the network's own software on every computer that runs it\n{}",
            match update.read() {
                Some(update) => binaries_words(&update.platforms),
                None => "This page is too old to read which one".into(),
            }
        ),
        Motion::Core(core) => format!(
            "Adopt the node and halo binaries of protocol {}\n{}",
            core.version,
            binaries_words(&core.platforms)
        ),
    }
}

fn binaries_words(platforms: &[valset_contract::protocol::Platform]) -> String {
    let lines: Vec<String> = platforms
        .iter()
        .map(|platform| {
            let (node, halo) = (&platform.node.blob, &platform.halo.blob);
            let name = &platform.name;
            format!(
                "{name}: node {}, halo {}",
                code_words(node),
                code_words(halo)
            )
        })
        .collect();
    lines.join("\n")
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
