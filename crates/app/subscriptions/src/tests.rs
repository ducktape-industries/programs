//! subscriptions on a `MockChain`: what a stand-in forge announces handed, one frame each in the
//! same block, to every stand-in subscribed to its address, above it or to a related address.
use ::program::{
    Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Reply as Wanted, Work,
};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item;

use crate::*;

const KEY: &[u8] = b"ada-key";
const FORGE: &str = "forge";
const FORGE_ONCE: &str = "forge-once";
const TASK: &str = "task";
const WAKE: &str = "wake";
const GONE: &str = "gone";
const CHANGE: &str = "forge/programs/change/7";
const CHECK: &str = "forge/programs/commit/abc/check/lint";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Stand {
    Send(Op),
    Heard(Announcement),
    Refuse,
}

const HEARD: Item<Vec<Announcement>> = Item::new("heard");
const REFUSING: Item<bool> = Item::new("refusing");

struct Standin;

impl Program for Standin {
    const NAME: &'static str = "standin";
    type Op = Stand;
    type Query = ();
    type Reply = Vec<Announcement>;

    fn execute(ctx: &ExecCtx, op: Stand) -> Result<(), Error> {
        match op {
            Stand::Send(op) => {
                ctx.emit(PROGRAM, &op, Wanted::None);
                Ok(())
            }
            Stand::Heard(activity) => {
                ctx.sent_by(PROGRAM)?;
                if REFUSING.get(ctx)?.unwrap_or(false) {
                    return Err(::program::invalid("not now"));
                }
                let mut heard = HEARD.get(ctx)?.unwrap_or_default();
                heard.push(activity);
                HEARD.put(ctx, &heard);
                Ok(())
            }
            Stand::Refuse => {
                REFUSING.put(ctx, &true);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announcement>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = ::program::roster::Read;
    type Reply = ::program::roster::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Err(::program::invalid("the programs stand-in takes no op"))
    }

    fn query(
        ctx: &QueryCtx,
        query: ::program::roster::Read,
    ) -> Result<::program::roster::Reply, Error> {
        let ::program::roster::Read::Program(asked) = query;
        let program = match asked.as_str() {
            GONE => None,
            FORGE_ONCE => Some(FORGE.to_owned()),
            _ => Some(asked),
        };
        Ok(::program::roster::Reply::Program {
            height: ctx.env().height,
            entry: program.map(|program| abi::kernel::programs::Entry {
                program,
                code: abi::BlobId::Sha256([0; 32]),
                params: Vec::new(),
            }),
        })
    }
}

struct World {
    chain: MockChain,
}

fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<Programs>("programs");
    chain.seat::<Subscriptions>(PROGRAM);
    chain.register(PROGRAM, 40);
    for (program, number) in [(FORGE, 41), (TASK, 42), (WAKE, 43), (GONE, 44)] {
        chain.seat::<Standin>(program);
        chain.register(program, number);
    }
    chain.hold(KEY, 1);
    chain.at(2, 2_000);
    World { chain }
}

fn announced(address: &str, related: &[&str]) -> Announced {
    Announced {
        addresses: vec![address.into()],
        kind: "merged".into(),
        by: Some(1),
        text: "change 7 merged into main".into(),
        settles: true,
        asks: true,
        closed: true,
        related: related.iter().map(|named| (*named).to_owned()).collect(),
        event: vec![7],
    }
}

impl World {
    fn send(&self, from: &str, op: Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(KEY.to_vec()), from, &Stand::Send(op))
    }

    fn subscribe(&self, from: &str, address: &str) {
        let subscribe = Op::Subscribe {
            address: address.into(),
            deliver: vec![1],
        };
        self.send(from, subscribe).unwrap();
    }

    fn announce(&self, address: &str, related: &[&str]) -> Result<Vec<u8>, Error> {
        self.send(FORGE, Op::Announce(announced(address, related)))
    }

    fn heard(&self, program: &str) -> Vec<Announcement> {
        self.chain.query(program, &()).unwrap()
    }

    fn refuses(&self, program: &str) {
        self.chain
            .submit(Origin::Signed(KEY.to_vec()), program, &Stand::Refuse)
            .unwrap();
    }

    fn subscribers(&self, address: &str) -> Vec<String> {
        let asked = Query::Subscribers {
            address: address.into(),
            page: PageRequest::default(),
        };
        let Reply::Subscribers(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Subscribers answers Subscribers");
        };
        page.items
    }

    fn undelivered(&self, subscriber: &str) -> Vec<Undelivered> {
        let asked = Query::Undelivered {
            subscriber: subscriber.into(),
            page: PageRequest {
                after: None,
                limit: Some(20),
            },
        };
        let Reply::Undelivered(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Undelivered answers Undelivered");
        };
        page.items
    }
}

#[test]
fn an_activity_reaches_each_program_subscribed_at_or_above_its_address_once_in_its_own_block() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(TASK, "forge/programs");
    world.subscribe(WAKE, FORGE);
    world.announce(CHANGE, &[]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHANGE]);
    assert_eq!(heard[0].kind, "merged");
    assert_eq!(heard[0].height, 2);
    assert_eq!(heard[0].event, vec![7]);
    assert_eq!(world.heard(WAKE).len(), 1);
}

#[test]
fn an_activity_reaches_the_subscribers_of_each_address_it_names_as_related() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(WAKE, "forge/programs/change/8");
    world.announce(CHECK, &[CHANGE]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHECK]);
    assert_eq!(heard[0].related, vec![CHANGE.to_owned()]);
    assert!(world.heard(WAKE).is_empty());
}

#[test]
fn a_subscription_written_under_a_programs_former_name_hears_it_under_its_current_one() {
    let world = world();
    world.subscribe(TASK, "forge-once/programs/change/7");
    world.announce(CHANGE, &[]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHANGE]);
}

#[test]
fn a_subscription_goes_on_when_its_subscriber_or_its_addresss_program_is_renamed() {
    let mut world = world();
    world.subscribe(TASK, "forge/programs");
    world.announce(CHANGE, &[]).unwrap();
    for (from, to, account) in [(FORGE, "o/forge", 51), (TASK, "o/task", 52)] {
        world.chain.seat::<Standin>(to);
        world.chain.register(to, account);
        world.chain.host(PROGRAM).borrow_mut().work = Work::default();
        world.chain.rename(from, to).unwrap();
        assert_eq!(world.chain.host(PROGRAM).borrow().work.scanned, 0);
    }
    let now = "@o/forge/programs/change/7";
    let again = Op::Announce(announced(now, &[]));
    world.send("o/forge", again).unwrap();
    let heard = world.heard("o/task");
    assert_eq!(heard.last().unwrap().addresses, [now]);
    assert_eq!(world.subscribers("@o/forge/programs"), ["o/task"]);
}

#[test]
fn a_program_announces_only_at_its_own_addresses() {
    let world = world();
    let foreign = world.send(TASK, Op::Announce(announced(CHANGE, &[])));
    assert!(foreign.is_err());
    let foreign_related = world.announce(CHECK, &["task/1700"]);
    assert!(foreign_related.is_err());
    assert!(world.announce("forge programs", &[]).is_err());
}

#[test]
fn a_subscribers_refusal_is_kept_undelivered_and_fails_neither_the_announcer_nor_the_others() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(WAKE, CHANGE);
    world.refuses(TASK);
    world.announce(CHANGE, &[]).unwrap();
    assert!(world.heard(TASK).is_empty());
    assert_eq!(world.heard(WAKE).len(), 1);
    let undelivered = world.undelivered(TASK);
    assert_eq!(undelivered.len(), 1);
    assert_eq!(undelivered[0].activity.addresses, [CHANGE]);
    assert!(undelivered[0].refusal.contains("not now"));
    assert!(world.undelivered(WAKE).is_empty());
}

#[test]
fn a_program_that_no_longer_runs_loses_its_subscriptions_at_the_first_activity_it_would_hear() {
    let world = world();
    let elsewhere = "forge/core";
    for address in [CHANGE, "forge/programs", elsewhere] {
        world.subscribe(GONE, address);
    }
    world.subscribe(TASK, CHANGE);
    world.refuses(GONE);
    world.announce(CHANGE, &[]).unwrap();
    assert_eq!(world.heard(TASK).len(), 1);
    assert_eq!(world.subscribers(CHANGE), [TASK]);
    assert!(world.subscribers("forge/programs").is_empty());
    assert_eq!(world.subscribers(elsewhere), [GONE], "nothing came there");
    assert!(world.undelivered(GONE).is_empty(), "nobody will read them");
}

#[test]
fn an_unsubscribed_program_is_handed_nothing_more() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world
        .send(
            TASK,
            Op::Unsubscribe {
                address: CHANGE.into(),
            },
        )
        .unwrap();
    world.announce(CHANGE, &[]).unwrap();
    assert!(world.heard(TASK).is_empty());
}

#[test]
fn an_activity_at_several_addresses_is_handed_once_to_a_program_subscribed_to_more_than_one() {
    let world = world();
    let other = "forge/programs/change/8";
    world.subscribe(TASK, CHANGE);
    world.subscribe(TASK, other);
    world.subscribe(WAKE, other);
    let both = Announced {
        addresses: vec![CHANGE.into(), other.into()],
        ..announced(CHANGE, &[])
    };
    world.send(FORGE, Op::Announce(both)).unwrap();
    assert_eq!(world.heard(TASK).len(), 1);
    assert_eq!(world.heard(WAKE)[0].addresses, [CHANGE, other]);
    let foreign = Announced {
        addresses: vec![CHANGE.into(), "task/1700".into()],
        ..announced(CHANGE, &[])
    };
    assert!(world.send(FORGE, Op::Announce(foreign)).is_err());
    let nowhere = Announced {
        addresses: Vec::new(),
        ..announced(CHANGE, &[])
    };
    assert!(world.send(FORGE, Op::Announce(nowhere)).is_err());
}

#[test]
fn the_newest_activity_of_each_account_stands_in_place_of_its_last_heard_or_not() {
    let world = world();
    let caused = |by: Option<u64>, text: &str| {
        let announced = Announced {
            by,
            text: text.into(),
            ..announced(CHANGE, &[])
        };
        world.send(FORGE, Op::Announce(announced)).unwrap();
    };
    let newest = |limit: u64| {
        let asked = Query::Newest {
            page: PageRequest::first(limit),
        };
        let Reply::Newest(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Newest answers Newest");
        };
        let said: Vec<(u64, String)> = page
            .items
            .into_iter()
            .map(|row| {
                let row = row.read().unwrap();
                (row.by, row.text)
            })
            .collect();
        (said, page.next.is_some())
    };
    caused(Some(1), "opened");
    caused(Some(2), "reviewed");
    caused(None, "checked");
    world.subscribe(TASK, CHANGE);
    caused(Some(1), "merged");
    let said = |by: u64, text: &str| (by, text.to_owned());
    assert_eq!(
        newest(9),
        (vec![said(1, "merged"), said(2, "reviewed")], false)
    );
    assert_eq!(newest(1), (vec![said(1, "merged")], true));
    assert_eq!(world.heard(TASK).len(), 1);
}

#[test]
fn the_newest_activity_carries_its_blocks_time_and_one_kept_before_that_reads_without() {
    #[derive(BorshSerialize)]
    struct KeptBefore {
        by: AccountNumber,
        n: u64,
        height: u64,
        address: String,
        kind: String,
        text: String,
        event: Vec<u8>,
    }
    let world = world();
    world.announce(CHANGE, &[]).unwrap();
    world.chain.at(3, 3_500);
    world.announce(CHANGE, &[]).unwrap();
    let page = PageRequest::default();
    let asked = world.chain.query(PROGRAM, &Query::Newest { page });
    let Reply::Newest(page) = asked.unwrap() else {
        panic!("Newest answers Newest");
    };
    let newest = page.items[0].read().unwrap();
    assert_eq!((newest.height, newest.time.0), (3, Some(3_500)));

    let before = KeptBefore {
        by: newest.by,
        n: newest.n,
        height: newest.height,
        address: newest.address.clone(),
        kind: newest.kind.clone(),
        text: newest.text.clone(),
        event: newest.event.clone(),
    };
    let read: Newest = abi::decode(&abi::encode(&before)).unwrap();
    assert_eq!(read.time.0, None);
    assert_eq!((read.n, read.event), (newest.n, newest.event));
}

#[test]
fn the_ops_and_queries_are_the_roles_own() {
    let announce = announced(CHANGE, &[]);
    let pairs = [
        (
            abi::encode(&Op::Subscribe {
                address: CHANGE.into(),
                deliver: vec![1],
            }),
            abi::encode(&subscriptions_contract::Op::Subscribe {
                address: CHANGE.into(),
                deliver: vec![1],
            }),
        ),
        (
            abi::encode(&Op::Unsubscribe {
                address: CHANGE.into(),
            }),
            abi::encode(&subscriptions_contract::Op::Unsubscribe {
                address: CHANGE.into(),
            }),
        ),
        (
            abi::encode(&Op::Announce(announce.clone())),
            abi::encode(&subscriptions_contract::Op::Announce(announce)),
        ),
        (
            abi::encode(&Query::Undelivered {
                subscriber: TASK.into(),
                page: PageRequest::default(),
            }),
            abi::encode(&subscriptions_contract::Query::Undelivered {
                subscriber: TASK.into(),
                page: PageRequest::default(),
            }),
        ),
    ];
    for (ours, the_roles) in pairs {
        assert_eq!(ours, the_roles);
    }
}
