//! Every op, once as meant and once as an attack: each refusal leaves the store exactly as it was.
//! The harness is the [`crate::Chat`] program over a [`MockHost`] and what it sends conversations;
//! `wired.rs`, `gate.rs`, `linked.rs` and `foreign.rs` run it beside conversations on a MockChain.
use ::program::{Env, Origin, code};
use ::program::{ExecCtx, MockHost, Program, QueryCtx};
use identity_contract::mock::HostIdentity as _;

use crate::{Op, PageRequest, PostPolicy, Principal, Query, Reply};

mod channels;
mod discussed;
mod finding;
mod foreign;
mod gate;
mod hearing;
mod held;
mod joined;
mod labels;
mod linked;
mod message_labels;
mod newcomers;
mod opened;
mod origin;
mod readers;
mod room_names;
mod rooms;
mod things;
mod tools;
mod two_writers;
mod wired;
mod workspace;

const ADA: Principal = Principal::Account(1);
const BO: Principal = Principal::Account(2);
const CY: Principal = Principal::Account(3);
const FORGE: Principal = Principal::Account(900);
const VOICE: Principal = Principal::Account(903);
const CONVERSATIONS: Principal = Principal::Account(905);

fn program_of(who: &Principal) -> Option<&'static str> {
    match who {
        Principal::Account(900) => Some("forge"),
        Principal::Account(901) => Some("for"),
        Principal::Account(902) => Some("bot"),
        Principal::Account(903) => Some("ducktape-industries/voice"),
        Principal::Account(905) => Some(conversations::PROGRAM),
        _ => None,
    }
}

struct Chat {
    store: MockHost,
    height: u64,
}

const AGENT: u64 = 10;
const SUSPENDED: u64 = 11;
const REVOKED: u64 = 12;

fn roster() -> Vec<crate::Profile> {
    use crate::{Category, Kind, Profile, Standing};
    let profile = |number: u64, kind| Profile {
        number,
        name: format!("user{number}"),
        kind,
    };
    let agent = |number, standing| {
        let kind = Kind::Program {
            script: None,
            manager: 1,
            category: Category::Agent,
            standing,
        };
        profile(number, kind)
    };
    let people = (1..=7).map(|number| profile(number, Kind::User));
    let programs = [900, 901, 902, 903, 905].map(|number| {
        let program = program_of(&Principal::Account(number)).unwrap();
        profile(number, Kind::System(program.into()))
    });
    people
        .chain(programs)
        .chain([
            agent(AGENT, Standing::Active),
            agent(SUSPENDED, Standing::Suspended),
            agent(REVOKED, Standing::Revoked),
        ])
        .collect()
}

impl Default for Chat {
    fn default() -> Chat {
        let store = MockHost::default();
        store.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        store.identity(roster());
        store.sibling::<conversations::Conversations>(conversations::PROGRAM, &MockHost::default());
        Chat { store, height: 0 }
    }
}

fn signer(who: &Principal) -> Origin {
    if let Some(program) = program_of(who) {
        return Origin::Program(program.into());
    }
    match who {
        Principal::Account(number) => Origin::Signed(number.to_be_bytes().to_vec()),
        Principal::Root => Origin::Root,
    }
}

impl Chat {
    fn with_channel(post_policy: PostPolicy) -> Chat {
        let mut chat = Chat::default();
        chat.ok(&ADA, create("general", post_policy));
        chat.sent();
        chat
    }

    fn env(&self, origin: Origin, sender: Option<Principal>) -> Env {
        Env {
            height: self.height,
            time: self.height * 1000,
            origin,
            sender,
            ..MockHost::env(crate::PROGRAM)
        }
    }

    fn next(&mut self, who: &Principal) -> ExecCtx {
        self.height += 1;
        self.store.exec(self.env(signer(who), Some(who.clone())))
    }

    fn reads(&self) -> QueryCtx {
        self.store.query(self.env(Origin::Root, None))
    }

    fn run(&mut self, who: &Principal, op: Op) -> Result<(), ::program::Error> {
        let ctx = self.next(who);
        crate::Chat::execute(&ctx, op)
    }

    #[track_caller]
    fn ok(&mut self, who: &Principal, op: Op) {
        if let Err(refusal) = self.run(who, op) {
            panic!("refused: {refusal}");
        }
    }

    #[track_caller]
    fn refused(&mut self, who: &Principal, op: Op) -> String {
        let ctx = self.next(who);
        self.store.refused(|| crate::Chat::execute(&ctx, op)).code
    }

    fn ask(&self, question: Query) -> Reply {
        crate::Chat::query(&self.reads(), question).unwrap()
    }

    fn channel(&self) -> crate::ChannelRow {
        crate::state::channel(&self.reads(), "general").unwrap()
    }

    fn access(&self, room: &str) -> conversations::Access {
        let asked = Query::Discussable {
            kind: crate::discussed::ROOM.into(),
            id: room.into(),
        };
        match self.ask(asked) {
            Reply::Discussable(Some(access)) => access,
            other => panic!("{room} is no room: {other:?}"),
        }
    }

    fn may_post(&self, room: &str, sender: &Principal) -> bool {
        let asked = Query::MayPost {
            kind: crate::discussed::ROOM.into(),
            id: room.into(),
            sender: sender.clone(),
        };
        match self.ask(asked) {
            Reply::MayPost(admitted) => admitted,
            other => panic!("MayPost answered {other:?}"),
        }
    }

    fn sent(&self) -> Vec<conversations::Op> {
        let to = ::program::ProgramId::from(conversations::PROGRAM);
        self.store
            .take_emitted()
            .into_iter()
            .filter(|emitted| emitted.message.target == to)
            .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
            .collect()
    }

    fn follows(&self) -> Vec<(String, u64, bool)> {
        self.sent()
            .into_iter()
            .filter_map(|op| match op {
                conversations::Op::Follow {
                    resource,
                    account,
                    following,
                } => Some((resource.id, account, following)),
                _ => None,
            })
            .collect()
    }

    fn retold(&self) -> Vec<String> {
        self.sent()
            .into_iter()
            .filter_map(|op| match op {
                conversations::Op::Retell { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    }
}

fn create(id: &str, post_policy: PostPolicy) -> Op {
    Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy,
    }
}
