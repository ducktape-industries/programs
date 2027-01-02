//! Two people's apps in one room at the same moment, each doing what chat's view does: it keeps its
//! account, follows the room, commits what the room owes and sends what its person wrote. A seed picks
//! which of them goes on next at each question and each op, so each seed is another order of the same acts.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::task::Context;

use futures::future::{Either, LocalBoxFuture, select};
use futures::task::noop_waker_ref;

use super::*;

/// More steps than any order takes: an order that goes past it goes round for good.
const STEPS: usize = 100_000;

const ORDERS: u64 = 8;

/// Tries every order, so that a failure says how many of them fail and by which seeds.
fn in_every_order(act: impl Fn(u64)) {
    let fails = |seed: &u64| {
        eprintln!("order {seed}");
        catch_unwind(AssertUnwindSafe(|| act(*seed))).is_err()
    };
    let failed: Vec<u64> = (1..=ORDERS).filter(fails).collect();
    assert!(failed.is_empty(), "of {ORDERS} orders: {failed:?}");
}

struct Order(u64);

impl Order {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }

    fn run(&mut self, mut acts: Vec<LocalBoxFuture<'_, ()>>) {
        let mut cx = Context::from_waker(noop_waker_ref());
        for _ in 0..STEPS {
            if acts.is_empty() {
                return;
            }
            let next = self.below(acts.len());
            if acts[next].as_mut().poll(&mut cx).is_ready() {
                drop(acts.swap_remove(next));
            }
        }
        panic!("the apps go round for good");
    }
}

/// What the apps in one room do together: the lines written there, whoever writes them, and how many
/// ops each app had seen when it last found nothing to do (`usize::MAX` where it never did).
#[derive(Default)]
struct Room {
    lines: RefCell<Vec<&'static str>>,
    at_rest: RefCell<BTreeMap<&'static [u8], usize>>,
}

/// An app with chat open: one window follows the room while the other writes in it.
struct App {
    person: Hand,
    peer: u64,
    /// What its person writes there, each line before the one before it is sent.
    says: &'static [&'static str],
    room: Rc<Room>,
}

impl App {
    fn alone(chain: &Rc<MockChain>, says: &'static [&'static str]) -> App {
        App::of(Hand::new(chain, ADA, LAPTOP), BO, says, Rc::default())
    }

    fn of(person: Hand, peer: u64, says: &'static [&'static str], room: Rc<Room>) -> App {
        room.lines.borrow_mut().extend(says);
        room.at_rest
            .borrow_mut()
            .insert(person.machine.key, usize::MAX);
        App {
            person,
            peer,
            says,
            room,
        }
    }

    /// Another app in the same room, counting the ops of both.
    fn beside(
        &self,
        (account, peer): (u64, u64),
        key: &'static [u8],
        says: &'static [&'static str],
    ) -> App {
        let mut person = Hand::new(&self.person.machine.chain, account, key);
        person.machine.sent = self.person.machine.sent.clone();
        App::of(person, peer, says, self.room.clone())
    }

    /// Runs from the app's start until every line is in the room and no app there has anything to do.
    async fn runs(&self) {
        let windows = self.person.in_windows(2);
        let held: Vec<_> = windows.iter().map(Hand::held).collect();
        let writes = self
            .says
            .iter()
            .map(|line| self.writes(&windows[0], &held[0], line));
        let writes = Box::pin(join_all(writes));
        let follows = Box::pin(self.follows(&windows[1], &held[1]));
        match select(writes, follows).await {
            Either::Left((_, follows)) => follows.await,
            Either::Right((_, writes)) => drop(writes.await),
        }
    }

    async fn are_said(&self, window: &Hand, lines: &[&str]) -> bool {
        let asked = conversations::ask::MlsSealed {
            resource: chat::room(DM),
            after: 0,
            limit: PAGE,
        };
        let rows = window.machine.query(asked).await.unwrap();
        let is_said = |line: &&str| rows.iter().any(|row| row.message_id == *line);
        lines.iter().all(is_said)
    }

    async fn writes(&self, window: &Hand, held: &Held<Rooms>, line: &str) {
        if self.are_said(window, &[line]).await {
            return;
        }
        let sent = self.sends(window, held, line).await;
        sent.unwrap_or_else(|refusal| panic!("{line:?} was not sent: {refusal:?}"));
    }

    async fn sends(&self, window: &Hand, held: &Held<Rooms>, line: &str) -> Result<(), Error> {
        let host = &window.machine;
        keep_account::<Rooms>(host, held, host.key, true).await?;
        loop {
            let seen = host.sent.borrow().len();
            let (group, dues) = window.standing(held).await?;
            let people = [identity::DeviceKind::Person];
            let peers = mls_view::targets_of::<Sealed<Rooms>>(host, &[self.peer], &people).await?;
            let is_sealed = group.is_some();
            let is_sealable = peers.values().any(|devices| !devices.is_empty());
            if !is_sealed && is_sealable {
                seal_room::<Rooms>(host, held, DM).await?;
            }
            if is_sealed || is_sealable {
                let words = window.words(line, Vec::new());
                match post::<Rooms>(host, held, DM, dues.owed, words).await? {
                    Posted::Sent(sent) => return sent.taken(),
                    Posted::Unseated => {}
                }
            }
            while host.sent.borrow().len() == seen {
                the_other_windows_run().await;
            }
        }
    }

    async fn follows(&self, window: &Hand, held: &Held<Rooms>) {
        let (sent, at_rest) = (&window.machine.sent, &self.room.at_rest);
        let key = window.machine.key;
        at_rest.borrow_mut().insert(key, usize::MAX);
        let lines = self.room.lines.borrow().clone();
        let all_rest = |seen: usize| at_rest.borrow().values().all(|at| *at == seen);
        loop {
            let seen = sent.borrow().len();
            if let Err(refusal) = self.follows_once(window, held).await {
                window.machine.log(&format!("followed: {refusal:?}"));
            }
            let all_said = self.are_said(window, &lines).await;
            if all_said && sent.borrow().len() == seen {
                at_rest.borrow_mut().insert(key, seen);
            }
            while sent.borrow().len() == seen {
                if all_rest(seen) {
                    at_rest.borrow_mut().remove(key);
                    return;
                }
                the_other_windows_run().await;
            }
        }
    }

    async fn follows_once(&self, window: &Hand, held: &Held<Rooms>) -> Result<(), Error> {
        let host = &window.machine;
        keep_account::<Rooms>(host, held, host.key, false).await?;
        let read = read::<Rooms>(host, held, DM).await?;
        let (group, joined) = (read.group, read.standing.joined);
        let Some(group) = group else {
            return Ok(());
        };
        let dues = dues::<Rooms>(host, held, DM, &group, joined).await?;
        if !dues.may_commit {
            return Ok(());
        }
        if joined && dues.owed {
            commit::<Rooms>(host, held, DM).await?;
        } else if dues.lost == Some(Lost::NoSeat) {
            restart::<Rooms>(host, held, DM, &group).await?;
        }
        send_archives::<Rooms>(host, held).await;
        Ok(())
    }

    fn opens(&self) -> Vec<String> {
        let window = self.person.in_windows(1).remove(0);
        assert!(window.open_chat());
        window.reads()
    }
}

fn each_reads_every_line(apps: &[&App]) {
    let mut lines = apps[0].room.lines.borrow().clone();
    lines.sort_unstable();
    let first = apps[0].opens();
    for app in apps {
        let read = app.opens();
        assert_eq!(read, first, "{:02x}'s app", app.person.machine.key[0]);
    }
    let mut read = first;
    read.sort_unstable();
    assert_eq!(read, lines);
}

async fn waits(steps: usize) {
    for _ in 0..steps {
        the_other_windows_run().await;
    }
}

#[test]
fn two_people_who_write_first_at_once_are_both_read_in_whatever_order_their_apps_go() {
    in_every_order(|seed| {
        let ada = App::alone(&network(), &["from Ada", "and again"]);
        let bo = ada.beside((BO, ADA), DESK, &["from Bo"]);
        let mut order = Order(seed);
        let late = order.below(400);
        let bo_opens_late = async {
            waits(late).await;
            bo.runs().await;
        };
        order.run(vec![Box::pin(ada.runs()), Box::pin(bo_opens_late)]);
        each_reads_every_line(&[&ada, &bo]);
    });
}

#[test]
fn a_line_written_as_the_app_is_ended_is_there_once_it_is_opened_again() {
    in_every_order(|seed| {
        let ada = App::alone(&network(), &["from Ada", "and again"]);
        let bo = ada.beside((BO, ADA), DESK, &["from Bo"]);
        let mut order = Order(seed);
        let ends_after = order.below(600);
        let bo_opens_again = async {
            select(Box::pin(bo.runs()), Box::pin(waits(ends_after))).await;
            waits(100).await;
            bo.runs().await;
        };
        order.run(vec![Box::pin(ada.runs()), Box::pin(bo_opens_again)]);
        each_reads_every_line(&[&ada, &bo]);
    });
}

#[test]
fn a_line_written_while_another_device_of_its_writer_comes_in_is_read_on_every_device() {
    in_every_order(|seed| {
        let chain = network();
        approve(&chain, LAPTOP, PHONE);
        let ada = App::alone(&chain, &["from Ada", "and again"]);
        let phone = ada.beside((ADA, BO), PHONE, &[]);
        let bo = ada.beside((BO, ADA), DESK, &["from Bo"]);
        let apps = [&ada, &phone, &bo];
        Order(seed).run(apps.map(|app| Box::pin(app.runs()) as _).into());
        each_reads_every_line(&apps);
    });
}
