//! Every op, once as meant and once as an attack: each refusal leaves the store as it was. The
//! harness is the Conversations program over a MockHost, beside the rooms program of
//! `rooms.rs` as the resource program it asks.
use ::program::implements::Called;
use ::program::{Env, Origin, code};
use ::program::{ExecCtx, MockChain, MockHost, Program, QueryCtx};
use identity_role::mock::HostIdentity as _;

use crate::address::MESSAGE;
use crate::{
    Access, Address, Op, PageRequest, Part, Posting, Principal, Query, ReactedBy, Readers, Reply,
    Resource, parse_message,
};
use rooms::{KIND, ROOMS, Rooms, RoomsOp, Row};

mod access_watched;
mod attached_in;
mod attachments;
mod attributed;
mod blocked;
mod by_trait;
mod confined;
mod deeds;
mod details;
mod drafts;
mod emoji_pictures;
mod emojis;
mod finding;
mod following;
mod gate;
mod heads;
mod hearing;
mod in_person;
mod in_timeline;
mod label;
mod leases;
mod linking;
mod links;
mod live;
mod mentions;
mod messages;
mod order;
mod origin;
mod outside;
mod parts;
mod posts_watched;
mod previews;
mod properties;
mod quotes;
mod reactions;
mod readers;
mod renames;
mod repliers;
mod reports;
mod reread;
mod retired;
mod rooms;
mod saved;
mod sealed;
mod search;
mod started;
mod switches;
mod tags;
mod thread_links;
mod tools;
mod two_writers;
mod unread;
mod voices;
mod waiting;
mod web_pages;
mod worded;
mod writers;

const ADA: Principal = Principal::Account(1);
const BO: Principal = Principal::Account(2);
const CY: Principal = Principal::Account(3);
const FORGE: Principal = Principal::Account(900);
const ROOM_PROGRAM: Principal = Principal::Account(904);
const TRANSCRIPTS: Principal = Principal::Account(905);
const GENERAL: &str = "general";

fn program_of(who: &Principal) -> Option<&'static str> {
    match who {
        Principal::Account(900) => Some("forge"),
        Principal::Account(901) => Some("for"),
        Principal::Account(902) => Some("bot"),
        Principal::Account(903) => Some("ducktape-industries/voice"),
        Principal::Account(904) => Some(ROOMS),
        Principal::Account(905) => Some(voices::SCRIBE),
        Principal::Account(906) => Some("garden"),
        _ => None,
    }
}

fn room(id: &str) -> Resource {
    Resource::new(ROOMS, KIND, id)
}

fn key(id: &str) -> String {
    room(id).key()
}

fn at(id: &str, thread: Option<u64>) -> Address {
    let anchor = thread
        .map(|seq| vec![Part::new(MESSAGE, &seq.to_string())])
        .unwrap_or_default();
    Address::at(room(id), anchor)
}

fn open(posting: Posting) -> Access {
    Access {
        posting,
        ..Access::OPEN
    }
}

fn peers(accounts: &[u64]) -> Access {
    Access {
        readers: Readers::Peers(accounts.to_vec()),
        posting: Posting::Asked,
        ..Access::OPEN
    }
}

struct Talk {
    store: MockHost,
    rooms: MockHost,
    height: u64,
    openers: std::collections::BTreeMap<String, Principal>,
    announcing: bool,
    transcribing: bool,
    has_a_keeper: bool,
}

const SUBSCRIPTIONS: &str = "subscriptions";

fn told_program(store: &MockHost, program: &str) -> Vec<Vec<u8>> {
    let sent = store.take_emissions().into_iter();
    let to_it = sent.filter(|told| told.target == program);
    to_it.map(|told| told.payload).collect()
}

fn announced(store: &MockHost, kind: &str) -> Vec<subscriptions_trait::Announced> {
    let said = announced_to(store, kind).into_iter();
    said.map(|(announced, _)| announced).collect()
}

fn announced_to(
    store: &MockHost,
    kind: &str,
) -> Vec<(subscriptions_trait::Announced, Option<Vec<u64>>)> {
    use subscriptions_trait::Op as Subscribing;
    let mut said = Vec::new();
    for emitted in store.take_emissions() {
        if emitted.target != SUBSCRIPTIONS {
            continue;
        }
        assert!(
            emitted.reply,
            "the role's answer comes back to conversations"
        );
        let (announced, readers) = match Called::opened::<Subscribing, _>(&emitted.payload) {
            Some(Subscribing::Announce { announced, readers }) => (announced, readers),
            other => panic!("conversations only announces: {other:?}"),
        };
        said.extend((announced.kind == kind).then_some((announced, readers)));
    }
    said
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
    let programs = [900, 901, 902, 903, 904, 905, 906].map(|number| {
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

impl Default for Talk {
    fn default() -> Talk {
        let store = MockHost::default();
        store.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        store.identity(roster());
        let rooms = MockHost::default();
        store.sibling::<Rooms>(ROOMS, &rooms);
        let mut talk = Talk {
            store,
            rooms,
            height: 0,
            openers: Default::default(),
            announcing: false,
            transcribing: false,
            has_a_keeper: false,
        };
        talk.ok(
            &ROOM_PROGRAM,
            Op::Register {
                hooks: rooms::hooks(),
            },
        );
        talk.ok(
            &ROOM_PROGRAM,
            Op::RegisterPartLabel {
                part_label: rooms::part_label_tags(),
            },
        );
        talk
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

impl Talk {
    fn with_room(posting: Posting) -> Talk {
        let mut talk = Talk::default();
        talk.open_room(GENERAL, posting);
        talk
    }

    fn open_room(&mut self, id: &str, posting: Posting) {
        self.set_room(id, open(posting), ADA);
    }

    fn open_dm(&mut self, one: u64, other: u64) -> String {
        let id = format!("dm-{one}-{other}");
        self.set_room(&id, peers(&[one, other]), Principal::Account(one));
        self.seat(&id, &Principal::Account(other), true);
        id
    }

    fn set_room(&mut self, id: &str, access: Access, opener: Principal) {
        self.height += 1;
        self.openers.insert(id.into(), opener.clone());
        let row = Row {
            access,
            opener: opener.clone(),
            posters: Vec::new(),
            archived: false,
        };
        self.rooms_do(RoomsOp::Open { id: id.into(), row });
        self.retell(id);
        if let Some(account) = opener.account() {
            let follow = Op::Follow {
                resource: room(id),
                account,
                following: true,
            };
            self.ok(&ROOM_PROGRAM, follow);
        }
    }

    fn seat(&mut self, id: &str, who: &Principal, member: bool) {
        if self.openers.get(id) == Some(who) {
            return;
        }
        self.rooms_do(RoomsOp::Seat {
            id: id.into(),
            who: who.clone(),
            member,
        });
        let Some(account) = who.account() else {
            return;
        };
        let follow = Op::Follow {
            resource: room(id),
            account,
            following: member,
        };
        self.ok(&ROOM_PROGRAM, follow);
    }

    fn archive(&mut self, id: &str, archived: bool) {
        self.rooms_do(RoomsOp::Archive {
            id: id.into(),
            archived,
        });
        self.retell(id);
    }

    fn set_posting(&mut self, id: &str, posting: Posting) {
        self.rooms_do(RoomsOp::Posting {
            id: id.into(),
            posting,
        });
        self.retell(id);
    }

    fn rooms_do(&mut self, op: RoomsOp) {
        Rooms::execute(&self.rooms.exec(MockHost::env(ROOMS)), op).unwrap();
    }

    fn retell(&mut self, id: &str) {
        self.ok(
            &ROOM_PROGRAM,
            Op::Retell {
                kind: KIND.into(),
                id: id.into(),
            },
        );
    }

    fn env(&self, origin: Origin, sender: Option<Principal>) -> Env {
        let notified = MockHost::roles_with(notifications_trait::NAME, attribution::PROGRAM);
        let announced = match self.announcing {
            true => MockHost::roles_and(notified, subscriptions_trait::NAME, SUBSCRIPTIONS),
            false => notified,
        };
        let roles = match self.transcribing {
            true => MockHost::roles_and(announced, transcripts_trait::NAME, voices::SCRIBE),
            false => announced,
        };
        let roles = match self.has_a_keeper {
            true => MockHost::roles_and(roles, outside_trait::NAME, outside::KEEPS_OUTSIDE),
            false => roles,
        };
        Env {
            height: self.height,
            time: self.height * 1000,
            origin,
            sender,
            roles,
            ..MockHost::env(crate::PROGRAM)
        }
    }

    fn next(&mut self, who: &Principal) -> ExecCtx {
        if *who != ROOM_PROGRAM {
            self.height += 1;
        }
        self.store.exec(self.env(signer(who), Some(who.clone())))
    }

    fn reads(&self) -> QueryCtx {
        self.store.query(self.env(Origin::Root, None))
    }

    fn run(&mut self, who: &Principal, op: Op) -> Result<(), ::program::Error> {
        let ctx = self.next(who);
        crate::Conversations::execute(&ctx, op)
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
        self.store
            .refused(|| crate::Conversations::execute(&ctx, op))
            .code
    }

    fn post(&mut self, who: &Principal, id: &str, text: &str, thread: Option<u64>) {
        self.ok(who, post(GENERAL, id, text, thread));
    }

    fn ask(&self, question: Query) -> Reply {
        crate::Conversations::query(&self.reads(), question).unwrap()
    }

    fn message(&self, seq: u64) -> crate::MsgRow {
        crate::state::message(&self.reads(), &key(GENERAL), seq).unwrap()
    }

    fn search(&self, text: &str) -> Vec<u64> {
        let Reply::TextHits(page) = self.ask(Query::TextSearch {
            text: text.into(),
            viewer: vec![],
            resource: None,
            page: PageRequest::every(),
        }) else {
            panic!("a text search answers a page of hits");
        };
        page.items.iter().map(|row| row.seq).collect()
    }
}

fn post(room_id: &str, id: &str, text: &str, thread: Option<u64>) -> Op {
    Op::Post {
        at: at(room_id, thread),
        message_id: id.into(),
        blocks: parse_message(text),
        in_timeline: false,
    }
}

fn edit(seq: u64, text: &str) -> Op {
    Op::Edit {
        resource: room(GENERAL),
        seq,
        blocks: parse_message(text),
        base_rev: None,
    }
}

fn react(seq: u64, emoji: &str, on: bool) -> Op {
    Op::React {
        resource: room(GENERAL),
        seq,
        emoji: emoji.into(),
        on,
    }
}

fn delete(seq: u64) -> Op {
    Op::Delete {
        resource: room(GENERAL),
        seq,
    }
}

/// Seats ownership and has the group of one who signs with `key` own the network.
fn owned_by(chain: &mut MockChain, key: &[u8]) {
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let number = chain.book().keys[key];
    let owners = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership::Party::Account(number),
        members: vec![number],
    };
    let signed = Origin::Signed(key.to_vec());
    let made = chain.submit(signed, ownership::PROGRAM, &owners).unwrap();
    let group = abi::decode(&made).unwrap();
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let named = ownership::Op::NameOwners { group };
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
}
