//! A placement's runs over a network and a place the tests script: what it takes, gives and deletes
//! as a node asks, how one body's trouble and a place's each end, and what the network hears of it.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use abi::stowed::{HeldAs, Stowed};
use abi::{BLOCK_BYTES, Blob, BlobId, HashKind};
use blob::contract::storage::{Answer, Ask, Kept, Label, Standing};
use program::{Error, code};
use storage_words::{Op, State};

use crate::chain;
use crate::placed::{
    Bodies, LABEL, Seat, Trouble, answered, batches, framed, name_of, says, tried,
};

const MINE: Label = [7; 32];
const SEEN: u64 = 12;
const MEMBER: &[u8] = b"member";
const STRANGER: &[u8] = b"stranger";

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => unreachable!("a scripted network answers at once"),
    }
}

#[derive(Default)]
pub(crate) struct Room {
    objects: RefCell<BTreeMap<String, Vec<u8>>>,
    /// Why it takes no body, or not this one.
    full: RefCell<Option<String>>,
    refuses: Cell<Option<BlobId>>,
    /// The disk under it goes away as the next body comes, and its folder stays.
    unmounts: Cell<bool>,
}

impl Bodies for &Room {
    async fn put(&self, name: &str, bytes: Vec<u8>) -> Result<(), Trouble> {
        let refused = |id: BlobId| name.contains(&abi::hex(id.digest()));
        if self.refuses.get().is_some_and(refused) {
            return Err(Trouble::Object("too large".into()));
        }
        let full = self.full.borrow().clone();
        if let Some(why) = full.filter(|_| name.contains("bodies")) {
            return Err(Trouble::Place(why));
        }
        if self.unmounts.take() {
            self.objects.borrow_mut().clear();
        }
        self.objects.borrow_mut().insert(name.to_owned(), bytes);
        Ok(())
    }

    async fn get(&self, name: &str) -> Result<Option<Vec<u8>>, Trouble> {
        Ok(self.objects.borrow().get(name).cloned())
    }

    async fn has(&self, name: &str) -> Result<bool, Trouble> {
        Ok(self.objects.borrow().contains_key(name))
    }

    async fn delete(&self, name: &str) -> Result<(), Trouble> {
        self.objects.borrow_mut().remove(name);
        Ok(())
    }
}

/// A network that keeps the blobs a test stows, and lists the storage on this node or does not.
struct Net {
    room: Room,
    place: RefCell<Option<chain::Kept>>,
    standing: RefCell<Option<Option<Standing>>>,
    stowed: RefCell<BTreeMap<BlobId, Stowed>>,
    /// Whether its halo was built before a program could ask what the network keeps of a blob.
    old: Cell<bool>,
    members: RefCell<BTreeMap<BlobId, Blob>>,
    asked: RefCell<Vec<BlobId>>,
    landed: RefCell<Vec<Op>>,
    answers_its_own_alone: Cell<bool>,
}

impl Net {
    fn listed() -> Net {
        let place = chain::Kept {
            by: 5,
            set_at: 1,
            settings: Vec::new(),
            label: Some(MINE),
            state: State::Works,
        };
        let net = Net {
            room: Room::default(),
            place: RefCell::new(Some(place)),
            standing: RefCell::new(Some(Some(Standing::default()))),
            stowed: RefCell::default(),
            old: Cell::default(),
            members: RefCell::default(),
            asked: RefCell::default(),
            landed: RefCell::default(),
            answers_its_own_alone: Cell::default(),
        };
        let label = format!("duckpond-1/{LABEL}");
        net.room.objects.borrow_mut().insert(label, MINE.to_vec());
        net
    }

    fn stow(&self, body: &[u8]) -> Kept {
        let blob = Blob {
            kind: "chunk".into(),
            body: body.to_vec(),
        };
        let id = blob::id_of(HashKind::Sha256, &framed(blob.clone())).unwrap();
        self.members.borrow_mut().insert(id, blob);
        let stowed = Stowed {
            kind: "chunk".into(),
            len: body.len() as u64,
            since: 9,
            holding: HeldAs::Unread,
        };
        self.stowed.borrow_mut().insert(id, stowed);
        Kept { id, since: 9 }
    }

    fn body(&self, blob: &Kept) -> Option<Vec<u8>> {
        let name = name_of(&self.network(), blob);
        self.room.objects.borrow().get(&name).cloned()
    }

    fn ask(&self, ask: Ask) -> Answer {
        now(answered(&self, MEMBER, ask)).unwrap()
    }

    fn have(&self, blobs: &[Kept]) -> Answer {
        let blobs = blobs.to_vec();
        self.ask(Ask::Have { seen: SEEN, blobs })
    }

    fn drop(&self, blobs: &[Kept]) -> Answer {
        let blobs = blobs.to_vec();
        self.ask(Ask::Drop { seen: SEEN, blobs })
    }

    fn set(&self, label: Option<Label>, state: State) {
        let mut place = self.place.borrow_mut();
        let kept = place.as_mut().unwrap();
        (kept.label, kept.state) = (label, state);
    }

    fn tries(&self, loaded: bool) -> Vec<Op> {
        now(tried(&self, loaded)).unwrap();
        self.landed.take()
    }

    fn says(&self, stopped: Option<&str>) -> Vec<Op> {
        now(says(&self, stopped.map(str::to_owned))).unwrap();
        self.landed.take()
    }
}

impl<'a> Seat for &'a Net {
    type Bodies = &'a Room;

    fn network(&self) -> String {
        "duckpond-1".into()
    }

    fn node(&self) -> &[u8] {
        b"node"
    }

    fn digest(&self, _: Vec<u8>) -> [u8; 32] {
        [1; 32]
    }

    async fn random(&self) -> Result<Label, Error> {
        Ok(MINE)
    }

    async fn reach(&self, _: &chain::Kept) -> Result<&'a Room, String> {
        Ok(&self.room)
    }

    async fn place(&self) -> Result<Option<chain::Kept>, Error> {
        Ok(self.place.borrow().clone())
    }

    async fn network_answers(&self, computer: &[u8]) -> Result<bool, Error> {
        Ok(computer == MEMBER || !self.answers_its_own_alone.get())
    }

    async fn heard_of(&self, _: &Label) -> Result<Option<Option<Standing>>, Error> {
        Ok(self.standing.borrow().clone())
    }

    async fn stowed(&self, seen: u64, blobs: &[Kept]) -> Result<Vec<Option<Stowed>>, Error> {
        let by_a_trial = seen == 0;
        assert!(
            by_a_trial || seen == SEEN,
            "a node's ask is answered at what the node saw"
        );
        if self.old.get() {
            let why = "program trapped: HostOp has no tag 31";
            return Err(Error::new(code::WRONG_STATE, why));
        }
        let stowed = self.stowed.borrow();
        Ok(blobs
            .iter()
            .map(|blob| stowed.get(&blob.id).cloned())
            .collect())
    }

    async fn alone(&self) -> Result<(), Error> {
        Ok(())
    }

    async fn speaks(&self) -> Result<bool, Error> {
        Ok(true)
    }

    async fn bodies(&self, ids: Vec<BlobId>) -> Result<Vec<Option<Blob>>, Error> {
        self.asked.borrow_mut().extend(&ids);
        let members = self.members.borrow();
        Ok(ids.iter().map(|id| members.get(id).cloned()).collect())
    }

    async fn land(&self, op: &Op) -> Result<(), Error> {
        self.landed.borrow_mut().push(op.clone());
        match op {
            Op::Tried { label, why, .. } => {
                let known = self.place.borrow().as_ref().unwrap().label;
                let state = why.clone().map_or(State::Works, State::Fails);
                self.set(known.or(*label), state);
            }
            Op::Stand { stopped, .. } => {
                let stopped = stopped.clone();
                *self.standing.borrow_mut() = Some(Some(Standing { said: 4, stopped }));
            }
            other => unreachable!("a placement never says {other:?}"),
        }
        Ok(())
    }
}

fn stand(stopped: Option<&str>) -> Op {
    Op::Stand {
        label: MINE,
        stopped: stopped.map(str::to_owned),
    }
}

fn found(label: Option<Label>, why: Option<&str>) -> Op {
    Op::Tried {
        settings: [1; 32],
        label,
        why: why.map(str::to_owned),
    }
}

fn each(whys: &[Option<&str>]) -> Answer {
    let whys = whys.iter().map(|why| why.map(str::to_owned));
    Answer::Each(whys.collect())
}

#[test]
fn a_body_asked_for_is_taken_once_and_given_whole() {
    let net = Net::listed();
    let (duck, pond) = (net.stow(b"duck"), net.stow(b"pond"));
    assert_eq!(net.ask(Ask::Get(duck)), Answer::Lacks);
    assert_eq!(net.have(&[duck]), each(&[None]));
    assert_eq!(net.body(&duck).unwrap(), b"chunk 4\0duck");
    assert_eq!(net.have(&[pond, duck]), each(&[None, None]));
    let asked: BTreeSet<BlobId> = [duck.id, pond.id].into();
    assert_eq!(net.asked.borrow().len(), asked.len(), "each one once");
    let given = Answer::Body(b"chunk 4\0duck".to_vec());
    assert_eq!(net.ask(Ask::Get(duck)), given);
}

#[test]
fn a_closed_network_has_a_body_given_to_its_computers_alone_and_kept_for_whoever_asks() {
    let net = Net::listed();
    let duck = net.stow(b"duck");
    net.have(&[duck]);
    let given = Answer::Body(b"chunk 4\0duck".to_vec());
    let asks = |ask| now(answered(&&net, STRANGER, ask));
    assert_eq!(asks(Ask::Get(duck)), Ok(given.clone()), "it answers anyone");
    net.answers_its_own_alone.set(true);
    assert_eq!(asks(Ask::Get(duck)).unwrap_err().code, code::UNAUTHORIZED);
    assert_eq!(net.ask(Ask::Get(duck)), given);
    let (seen, blobs) = (SEEN, vec![duck]);
    assert_eq!(asks(Ask::Have { seen, blobs }), Ok(each(&[None])));
}

#[test]
fn a_custody_that_is_over_is_not_taken_and_one_that_stands_is_not_deleted() {
    let net = Net::listed();
    let blob = net.stow(b"duck");
    let before = Kept { since: 3, ..blob };
    let Answer::Each(whys) = net.have(&[before]) else {
        panic!("the place works");
    };
    assert!(whys[0].is_some());
    assert_eq!(net.body(&before), None);
    net.have(&[blob]);
    let Answer::Each(whys) = net.drop(&[blob]) else {
        panic!("the place works");
    };
    assert!(whys[0].is_some());
    assert!(net.body(&blob).is_some());

    net.stowed.borrow_mut().clear();
    assert_eq!(net.drop(&[blob, before]), each(&[None, None]));
    assert_eq!(net.body(&blob), None);
}

#[test]
fn a_body_the_place_refuses_or_no_member_has_is_that_bodys_alone() {
    let net = Net::listed();
    let (large, small, lost) = (net.stow(b"duck"), net.stow(b"pond"), net.stow(b"reed"));
    net.room.refuses.set(Some(large.id));
    net.members.borrow_mut().remove(&lost.id);
    let Answer::Each(whys) = net.have(&[large, small, lost]) else {
        panic!("the place works");
    };
    let told: Vec<bool> = whys.iter().map(Option::is_some).collect();
    assert_eq!(told, [true, false, true]);
    assert!(net.body(&small).is_some());
}

#[test]
fn a_body_that_comes_with_other_bytes_is_not_kept_nor_said_to_be() {
    let net = Net::listed();
    let (duck, pond) = (net.stow(b"duck"), net.stow(b"pond"));
    let garbled = Blob {
        kind: "chunk".into(),
        body: b"dusk".to_vec(),
    };
    let own = net.members.borrow_mut().insert(duck.id, garbled).unwrap();
    let Answer::Each(whys) = net.have(&[duck, pond]) else {
        panic!("the place works");
    };
    assert!(whys[0].is_some() && whys[1].is_none(), "{whys:?}");
    assert_eq!(net.body(&duck), None);
    net.members.borrow_mut().insert(duck.id, own);
    assert_eq!(net.have(&[duck]), each(&[None]), "asked again, it is whole");
    assert_eq!(net.body(&duck).unwrap(), b"chunk 4\0duck");
}

#[test]
fn a_full_place_stops_and_one_without_its_label_takes_gives_and_deletes_nothing() {
    let net = Net::listed();
    let blob = net.stow(b"duck");
    *net.room.full.borrow_mut() = Some("no space left".into());
    assert_eq!(net.have(&[blob]), Answer::Stopped("no space left".into()));
    net.room.full.take();
    net.have(&[blob]);
    let unplugged = net.room.objects.take();
    let stopped = |answer| matches!(answer, Answer::Stopped(_));
    assert!(stopped(net.have(&[blob])));
    assert!(stopped(net.ask(Ask::Get(blob))));
    net.stowed.borrow_mut().clear();
    assert!(stopped(net.drop(&[blob])));
    assert!(net.room.objects.borrow().is_empty());
    *net.room.objects.borrow_mut() = unplugged;
    assert!(net.body(&blob).is_some());
}

#[test]
fn a_disk_that_goes_away_while_bodies_come_is_answered_for_none_of_them() {
    let net = Net::listed();
    let (duck, pond) = (net.stow(b"duck"), net.stow(b"pond"));
    net.room.unmounts.set(true);
    let answer = net.have(&[duck, pond]);
    assert!(net.body(&duck).is_some(), "the folder left behind takes it");
    assert!(matches!(answer, Answer::Stopped(_)), "{answer:?}");
}

#[test]
fn a_body_its_place_changed_is_lacked() {
    let net = Net::listed();
    let blob = net.stow(b"duck");
    let name = name_of("duckpond-1", &blob);
    let changed = b"chunk 4\0dock".to_vec();
    net.room.objects.borrow_mut().insert(name, changed);
    assert_eq!(net.ask(Ask::Get(blob)), Answer::Lacks);
}

#[test]
fn a_new_place_is_tried_and_labelled_and_the_network_hears_of_it_once_it_lists_it() {
    let net = Net::listed();
    net.room.objects.borrow_mut().clear();
    net.set(None, State::Untried);
    let listed = net.standing.take();
    assert_eq!(net.tries(false), [found(Some(MINE), None)]);
    let objects = net.room.objects.borrow().clone();
    let label = ("duckpond-1/label".to_owned(), MINE.to_vec());
    assert_eq!(objects.into_iter().collect::<Vec<_>>(), [label]);
    assert_eq!(net.tries(false), [], "tried already");

    *net.standing.borrow_mut() = listed;
    let loads = [found(Some(MINE), None), stand(None)];
    assert_eq!(net.tries(true), loads);
}

#[test]
fn a_place_that_has_another_label_or_lost_its_own_fails_its_trial() {
    let net = Net::listed();
    net.set(Some([8; 32]), State::Untried);
    let said = net.tries(false);
    assert!(matches!(
        &said[0],
        Op::Tried {
            label: None,
            why: Some(_),
            ..
        }
    ));
    assert!(matches!(
        &said[1],
        Op::Stand {
            stopped: Some(_),
            ..
        }
    ));
    net.room.objects.borrow_mut().clear();
    net.set(Some(MINE), State::Untried);
    let said = net.tries(false);
    assert!(matches!(
        &said[0],
        Op::Tried {
            label: None,
            why: Some(_),
            ..
        }
    ));
    assert!(
        net.room.objects.borrow().is_empty(),
        "it is not labelled anew"
    );
}

#[test]
fn a_place_on_a_halo_too_old_to_take_a_body_fails_its_trial_until_it_is_updated() {
    let net = Net::listed();
    net.room.objects.borrow_mut().clear();
    net.set(None, State::Untried);
    net.standing.take();
    net.old.set(true);
    let said = net.tries(false);
    let [
        Op::Tried {
            label: None,
            why: Some(why),
            ..
        },
    ] = &said[..]
    else {
        panic!("{said:?}");
    };
    assert!(why.contains("update ducktape on it"), "{why}");
    assert!(net.room.objects.borrow().is_empty(), "nothing is written");

    net.old.set(false);
    assert_eq!(net.tries(true), [found(Some(MINE), None)]);
}

#[test]
fn the_network_hears_that_a_storage_stopped_and_that_it_works_once_each() {
    let net = Net::listed();
    assert_eq!(net.says(None), []);
    assert_eq!(
        net.says(Some("no space left")),
        [stand(Some("no space left"))]
    );
    assert_eq!(net.says(Some("no room")), []);
    assert_eq!(net.says(None), [stand(None)]);
    net.standing.take();
    assert_eq!(
        net.says(Some("no space left")),
        [],
        "the network lists it no more"
    );
}

#[test]
fn a_place_that_failed_its_trial_and_answers_again_is_tried_whole_again() {
    let net = Net::listed();
    net.set(Some(MINE), State::Fails("not mounted".into()));
    let blob = net.stow(b"duck");
    assert_eq!(net.have(&[blob]), each(&[None]));
    let recovered = [found(Some(MINE), None), stand(None)];
    assert_eq!(net.says(None), recovered);
    assert_eq!(net.says(None), []);
}

#[test]
fn a_batch_holds_a_blocks_bytes_and_a_larger_body_goes_alone() {
    let id = BlobId::Sha256([1; 32]);
    let blob = |since| Kept { id, since };
    let half = BLOCK_BYTES as u64 / 2;
    let lens = [half, half, 1, 4 * half, 1];
    let wanted = lens.iter().enumerate();
    let wanted = wanted.map(|(since, len)| (blob(since as u64), *len));
    let of = batches(wanted.collect());
    let sizes: Vec<usize> = of.iter().map(Vec::len).collect();
    assert_eq!(sizes, [2, 1, 1, 1]);
}
