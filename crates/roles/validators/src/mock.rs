//! The validators role as native tests read it: a network of the computers, voters and settings given it.
use ::program::{Error, MockHost, code};
use abi::kernel::validators::QueryPolicy;
use abi::open::{Later, Open};
use abi::version::Version;

use crate::protocol::Activation;
use crate::{
    Computer, PageResponse, PageRows, Query, Reply, Role, Settings, Voter, WhichComputers,
};

/// Its newest rules hold, and nobody asked for a vote.
#[derive(Clone, Debug)]
pub struct Network {
    pub computers: Vec<Computer>,
    pub voters: Vec<Voter>,
    pub settings: Settings,
}

/// A computer that validates and signs, and whose node said nothing.
pub fn validator(key: Vec<u8>) -> Computer {
    Computer {
        key,
        role: Some(Role::Validator),
        address: None,
        halo: String::new(),
        signs: true,
        speaks: Vec::new(),
        runs: None,
        seating: None,
    }
}

impl Network {
    pub fn of(validators: impl IntoIterator<Item = Vec<u8>>) -> Network {
        Network {
            computers: validators.into_iter().map(validator).collect(),
            voters: Vec::new(),
            settings: Settings {
                queries: QueryPolicy::Signed,
                limits: None,
                next_limits: None,
                block_time: None,
                next_block_time: None,
                start: None,
                web: None,
                protocol: Some(Activation {
                    version: Version::NEWEST as u64,
                    from: 0,
                }),
                core: None,
                turns: None,
                decisions: Some(0),
                ended: Later(None),
            },
        }
    }

    pub fn answer(&self, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Computers { of, .. } => {
                let asked = |computer: &&Computer| match &of {
                    WhichComputers::All => true,
                    WhichComputers::Validators => computer.validates(),
                    WhichComputers::Epoch => computer.signs,
                    WhichComputers::These(keys) => keys.contains(&computer.key),
                };
                Reply::Computers(PageRows {
                    items: self.computers.iter().filter(asked).map(Open::of).collect(),
                    next: None,
                })
            }
            Query::Voters => Reply::Voters(self.voters.iter().map(Open::of).collect()),
            Query::Votes { .. } => Reply::Votes {
                needed: 1,
                page: PageResponse {
                    height: 0,
                    items: Vec::new(),
                    next: None,
                },
            },
            Query::Settings { .. } => Reply::Settings(Open::of(&self.settings)),
            Query::Decisions => Reply::Decisions(self.settings.decisions.unwrap_or_default()),
            other => {
                return Err(Error::new(
                    code::UNSUPPORTED,
                    format!("a program may leave {other:?} out, and this one does"),
                ));
            }
        })
    }

    /// Seats it at the validators role of `host`.
    pub fn sits_in(self, host: &MockHost) {
        host.borrow_mut().siblings.insert(
            MockHost::role(abi::role::VALIDATORS),
            Box::new(move |_, asked| {
                let query = abi::decode(asked);
                let query =
                    query.unwrap_or_else(|e| panic!("validators is asked by its role: {e}"));
                Ok(abi::encode(&self.answer(query)?))
            }),
        );
    }
}
