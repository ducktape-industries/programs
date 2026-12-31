//! What a program's code states of its place on a network: the id its screen and its callers ask for,
//! what it cannot run without, what its node code is granted, the roles it fills (a protocol's by
//! `Program::CROSSPOND`, a trait's by `Program::IMPLEMENTS`, any other by `Program::FILLS`), those it
//! takes from every linked network, the traits it asks other programs by, and which programs an update
//! to it lands after.
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::implements::Asks;
use crate::{Error, Program, crosspond, invalid};

pub const SECTION: &str = "ducktape.requires";

const ID: &str = "id";
const PROGRAM: &str = "program";
const ROLE: &str = "role";
const HALO: &str = "halo";
const FILLS: &str = "fills";
const EVERY_LINK: &str = "every link";
const ASKS: &str = "asks";
const ON_A_COMPUTER: &str = "on a computer";
const AT_WORK_ON_A_COMPUTER: &str = "at work on a computer";
/// Beside [`AT_WORK_ON_A_COMPUTER`], for [`WorksFor::Network`].
const SENT_ITS_WORK: &str = "sent its work by the network";
const SPLIT_OFF: &str = "split off";
const LANDS_AFTER: &str = "lands after";
/// [`WorksFor::Named`], as [`ON_A_COMPUTER`] ends. Compute's code said 0 there, for
/// everyone, until December 2026, and still does on a network that has not taken a newer one.
const FOR_THE_CHOSEN: u8 = 1;

#[derive(Clone, Copy, Debug)]
pub struct Requires {
    pub programs: &'static [&'static str],
    pub roles: &'static [&'static str],
    pub halo: Option<Halo>,
}

impl Requires {
    pub const NONE: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: None,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct Halo {
    pub grants: &'static [Capability],
    pub targets: &'static [&'static str],
    pub optional: &'static [Capability],
}

/// What the program's node code does on a computer, in words for whoever reads them: its owner, who may
/// switch it on, and anybody of the network, who may see what each computer runs. So they never say
/// `your`, nor what a network calls itself: they are the same for every reader on each one.
#[derive(Clone, Copy, Debug)]
pub struct OnAComputer {
    /// What its owner switches on, or the app's own name where there is no switch.
    pub title: &'static str,
    pub says: &'static str,
    pub works_for: WorksFor,
}

/// Who has a program work on a computer once its owner put it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorksFor {
    /// The accounts the owner lets in, each by a call of its own, as its slot's terms say. The computer's page
    /// has a switch for it, with those accounts beside it.
    Named,
    /// The network alone, whose work names no account: the slot is open to everyone and the network sends it
    /// that work (halo's `SendWork`).
    Network,
    /// Nobody by a call: it does its part wherever it stands and reads no terms.
    Unasked,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stated {
    pub id: Option<String>,
    pub programs: Vec<String>,
    pub roles: Vec<String>,
    pub halo: Option<StatedHalo>,
    pub fills: Vec<String>,
    pub every_link: Vec<StatedEveryLink>,
    pub asks: Vec<Asks>,
    pub on_a_computer: Option<StatedOnAComputer>,
    pub split_off: Vec<String>,
    pub lands_after: Vec<String>,
}

impl Stated {
    /// Which programs an update from code that stated `before` lands after: that code did itself what
    /// those `split_off` since then do, or stood beside older code of those in `lands_after`.
    pub fn new_since(&self, before: &Stated) -> Before {
        let new = |now: &[String], then: &[String]| {
            let new = now.iter().filter(|program| !then.contains(program));
            new.cloned().collect()
        };
        Before {
            split_off: new(&self.split_off, &before.split_off),
            newer_code_of: new(&self.lands_after, &before.lands_after),
        }
    }
}

/// What an update brings in before the code that needs it, which neither code's calls show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Before {
    /// Programs that do now what the older code did itself: each comes along where it does not run.
    pub split_off: Vec<String>,
    /// Programs whose newer code goes first where some is new too.
    pub newer_code_of: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatedOnAComputer {
    pub title: String,
    pub says: String,
    pub works_for: WorksFor,
}

/// A protocol role the program takes from every linked network, and the op prefix it is told a link by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct StatedEveryLink {
    pub role: String,
    pub told: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct StatedHalo {
    pub grants: Vec<Capability>,
    pub targets: Vec<String>,
    pub optional: Vec<Capability>,
}

pub fn of<P: Program>() -> Stated {
    const {
        assert!(
            names_no_protocol(P::FILLS),
            "Program::FILLS names a protocol role, which Program::CROSSPOND alone states"
        );
    }
    Stated {
        id: P::RUNS_AS.map(str::to_owned),
        programs: owned(P::REQUIRES.programs),
        roles: owned(P::REQUIRES.roles),
        halo: P::REQUIRES.halo.map(|halo| StatedHalo {
            grants: halo.grants.to_vec(),
            targets: owned(halo.targets),
            optional: halo.optional.to_vec(),
        }),
        fills: owned(&fills::<P>()),
        every_link: (P::CROSSPOND
            .map_or(&[][..], |entry| entry.every_link)
            .iter())
        .map(|open| StatedEveryLink {
            role: open.role.to_owned(),
            told: (open.told)(),
        })
        .collect(),
        asks: (P::ASKS.iter())
            .filter(|(of, _)| !P::ASKS_WHERE_KNOWN.contains(of))
            .map(|(of, versions)| Asks {
                of: (*of).to_owned(),
                versions: versions.to_vec(),
            })
            .collect(),
        on_a_computer: P::ON_A_COMPUTER.map(|does| StatedOnAComputer {
            title: does.title.to_owned(),
            says: does.says.to_owned(),
            works_for: does.works_for,
        }),
        split_off: owned(P::SPLIT_OFF),
        lands_after: owned(P::LANDS_AFTER),
    }
}

/// Each role the program fills, once.
pub(crate) fn fills<P: Program>() -> Vec<&'static str> {
    let protocols = P::CROSSPOND.map_or(&[][..], |entry| entry.speaks);
    let traits = P::IMPLEMENTS.map_or_else(Vec::new, |implements| (implements.roles)());
    let mut fills: Vec<&str> = P::FILLS.to_vec();
    fills.extend(protocols.iter().map(|(role, _)| *role).chain(traits));
    let mut named = std::collections::BTreeSet::new();
    fills.retain(|role| named.insert(*role));
    fills
}

const fn names_no_protocol(roles: &[&str]) -> bool {
    let mut at = 0;
    while at < roles.len() {
        if begins(roles[at].as_bytes(), crosspond::PROTOCOL_ROLES.as_bytes()) {
            return false;
        }
        at += 1;
    }
    true
}

pub(crate) const fn begins(name: &[u8], with: &[u8]) -> bool {
    if name.len() < with.len() {
        return false;
    }
    let mut at = 0;
    while at < with.len() {
        if name[at] != with[at] {
            return false;
        }
        at += 1;
    }
    true
}

fn owned(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

pub fn write(stated: &Stated) -> Vec<u8> {
    let id = (stated.id.iter()).map(|id| (ID, abi::encode(id)));
    let programs = (stated.programs.iter()).map(|id| (PROGRAM, abi::encode(id)));
    let roles = (stated.roles.iter()).map(|role| (ROLE, abi::encode(role)));
    let halo = (stated.halo.iter()).map(|halo| (HALO, abi::encode(halo)));
    let fills = (stated.fills.iter()).map(|role| (FILLS, abi::encode(role)));
    let every_link = (stated.every_link.iter()).map(|open| (EVERY_LINK, abi::encode(open)));
    let place = id.chain(programs).chain(roles).chain(halo);
    let asks = (stated.asks.iter()).map(|asks| (ASKS, abi::encode(asks)));
    let on_a_computer = stated.on_a_computer.iter();
    let on_a_computer = on_a_computer.flat_map(|does| match does.works_for {
        WorksFor::Named => {
            let words = (&does.title, &does.says, FOR_THE_CHOSEN);
            vec![(ON_A_COMPUTER, abi::encode(&words))]
        }
        WorksFor::Unasked => vec![at_work(does)],
        WorksFor::Network => vec![at_work(does), (SENT_ITS_WORK, Vec::new())],
    });
    let statements = place.chain(fills).chain(every_link).chain(asks);
    let split_off = (stated.split_off.iter()).map(|id| (SPLIT_OFF, abi::encode(id)));
    let lands_after = (stated.lands_after.iter()).map(|id| (LANDS_AFTER, abi::encode(id)));
    let statements = statements.chain(on_a_computer);
    let statements = statements.chain(split_off).chain(lands_after);
    abi::encode(&statements.collect::<Vec<(&str, Vec<u8>)>>())
}

fn at_work(does: &StatedOnAComputer) -> (&'static str, Vec<u8>) {
    (
        AT_WORK_ON_A_COMPUTER,
        abi::encode(&(&does.title, &does.says)),
    )
}

pub fn read(section: &[u8]) -> Result<Stated, Error> {
    let unread = |what: &str| invalid(format!("the {SECTION} section's {what} does not read"));
    let statements: Vec<(String, Vec<u8>)> =
        abi::decode(section).map_err(|_| unread("list of statements"))?;
    let mut stated = Stated::default();
    let is_sent_its_work = statements.iter().any(|(kind, _)| kind == SENT_ITS_WORK);
    let unnamed = match is_sent_its_work {
        true => WorksFor::Network,
        false => WorksFor::Unasked,
    };
    for (kind, bytes) in statements {
        match kind.as_str() {
            ID => stated.id = Some(abi::decode(&bytes).map_err(|_| unread("id"))?),
            PROGRAM => (stated.programs).push(abi::decode(&bytes).map_err(|_| unread("program"))?),
            ROLE => (stated.roles).push(abi::decode(&bytes).map_err(|_| unread("role"))?),
            HALO => stated.halo = Some(abi::decode(&bytes).map_err(|_| unread("halo"))?),
            FILLS => (stated.fills).push(abi::decode(&bytes).map_err(|_| unread("role it fills"))?),
            EVERY_LINK => {
                let open = abi::decode(&bytes).map_err(|_| unread("role open to every link"))?;
                stated.every_link.push(open);
            }
            ASKS => (stated.asks).push(abi::decode(&bytes).map_err(|_| unread("trait it asks"))?),
            ON_A_COMPUTER => {
                let does: (String, String, u8) =
                    abi::decode(&bytes).map_err(|_| unread("words on a computer"))?;
                let (title, says, whom) = does;
                stated.on_a_computer = Some(StatedOnAComputer {
                    title,
                    says,
                    works_for: match whom {
                        FOR_THE_CHOSEN => WorksFor::Named,
                        _ => unnamed,
                    },
                });
            }
            AT_WORK_ON_A_COMPUTER => {
                let does: (String, String) =
                    abi::decode(&bytes).map_err(|_| unread("words on a computer"))?;
                let (title, says) = does;
                stated.on_a_computer = Some(StatedOnAComputer {
                    title,
                    says,
                    works_for: unnamed,
                });
            }
            SPLIT_OFF => {
                let program = abi::decode(&bytes).map_err(|_| unread("program split off"))?;
                stated.split_off.push(program);
            }
            LANDS_AFTER => {
                let program = abi::decode(&bytes).map_err(|_| unread("program it lands after"))?;
                stated.lands_after.push(program);
            }
            _ => {}
        }
    }
    Ok(stated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stated() -> Stated {
        Stated {
            id: Some("o/poll".into()),
            programs: vec!["o/files".into()],
            roles: vec!["scheduler".into()],
            halo: Some(StatedHalo {
                grants: vec![Capability::Submit],
                targets: vec!["blobs".into()],
                optional: vec![Capability::Screen],
            }),
            fills: vec!["bells".into()],
            every_link: vec![StatedEveryLink {
                role: "crosspond/bells".into(),
                told: vec![3],
            }],
            asks: vec![Asks {
                of: "messaging".into(),
                versions: vec![[4; 32]],
            }],
            on_a_computer: Some(StatedOnAComputer {
                title: "Bells".into(),
                says: "It rings here.".into(),
                works_for: WorksFor::Named,
            }),
            split_off: vec!["o/poll-by-mail".into()],
            lands_after: vec!["o/files".into()],
        }
    }

    fn that_works_for(works_for: WorksFor) -> Stated {
        let on_a_computer = stated().on_a_computer;
        Stated {
            on_a_computer: on_a_computer.map(|does| StatedOnAComputer { works_for, ..does }),
            ..stated()
        }
    }

    #[test]
    fn a_protocol_role_is_told_from_any_other_by_its_name() {
        assert!(names_no_protocol(&[]));
        assert!(names_no_protocol(&["chat", "crosspond", "cross"]));
        assert!(!names_no_protocol(&["chat", "crosspond/messaging"]));
    }

    #[test]
    fn a_section_reads_back_as_it_was_stated() {
        assert_eq!(read(&write(&stated())).unwrap(), stated());
        assert_eq!(read(&write(&Stated::default())).unwrap(), Stated::default());
        for unnamed in [WorksFor::Network, WorksFor::Unasked] {
            let unnamed = that_works_for(unnamed);
            assert_eq!(read(&write(&unnamed)).unwrap(), unnamed);
        }
    }

    #[test]
    fn an_update_lands_after_what_the_code_before_did_not_name_yet() {
        let new = Before {
            split_off: stated().split_off,
            newer_code_of: stated().lands_after,
        };
        assert_eq!(stated().new_since(&Stated::default()), new);
        assert_eq!(stated().new_since(&stated()), Before::default());
        assert_eq!(Stated::default().new_since(&stated()), Before::default());
    }

    #[test]
    fn a_reader_of_switches_alone_passes_over_a_program_that_has_none() {
        let kinds = |stated: &Stated| -> Vec<String> {
            let statements: Vec<(String, Vec<u8>)> = abi::decode(&write(stated)).unwrap();
            statements.into_iter().map(|(kind, _)| kind).collect()
        };
        assert!(kinds(&stated()).contains(&ON_A_COMPUTER.to_owned()));
        for unnamed in [WorksFor::Network, WorksFor::Unasked] {
            assert!(!kinds(&that_works_for(unnamed)).contains(&ON_A_COMPUTER.to_owned()));
        }
    }

    #[test]
    fn code_that_still_says_it_works_for_everyone_has_no_switch() {
        let words = ("Bells", "It rings here.", 0u8);
        let mut statements: Vec<(String, Vec<u8>)> =
            abi::decode(&write(&that_works_for(WorksFor::Unasked))).unwrap();
        let does = statements
            .iter()
            .position(|(kind, _)| kind == AT_WORK_ON_A_COMPUTER);
        statements[does.unwrap()] = (ON_A_COMPUTER.into(), abi::encode(&words));
        let read = read(&abi::encode(&statements)).unwrap();
        assert_eq!(read, that_works_for(WorksFor::Unasked));
    }

    #[test]
    fn a_kind_written_after_the_reader_is_passed_over() {
        let mut statements: Vec<(String, Vec<u8>)> = abi::decode(&write(&stated())).unwrap();
        statements.insert(1, ("a later kind".into(), vec![9, 9]));
        assert_eq!(read(&abi::encode(&statements)).unwrap(), stated());
    }

    #[test]
    fn a_known_kind_that_does_not_decode_is_refused() {
        let broken = vec![("halo".to_owned(), vec![1u8])];
        assert!(read(&abi::encode(&broken)).is_err());
        assert!(read(&[7]).is_err());
    }
}
