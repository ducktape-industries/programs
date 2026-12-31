//! What a device makes of a room's group reaches the network after another's op moved it: a post, a
//! commit and a start are each stopped on their way, the other acts, and they go on.
use std::task::{Context, Poll};

use futures::future::LocalBoxFuture;
use futures::task::noop_waker_ref;

use super::*;

const TEAM: &str = "team";

type Moves = fn(&MockChain, &Hand);

impl Hand {
    /// This device's app with one window, whose acts can be stopped on their way.
    fn stops(&self) -> Hand {
        let window = self.in_windows(1).remove(0);
        Hand {
            room: self.room.clone(),
            ..window
        }
    }

    /// Runs `act` until the question or op it is stopped at is made and not yet on the network, lets
    /// `meanwhile` happen, and runs it to its end.
    fn overtaken<T>(
        &self,
        at: &str,
        mut act: LocalBoxFuture<'_, Result<T, Error>>,
        meanwhile: impl FnOnce(),
    ) -> Result<T, Error> {
        let mut cx = Context::from_waker(noop_waker_ref());
        self.machine.on_its_way.take();
        while self.machine.on_its_way.borrow().first().map(String::as_str) != Some(at) {
            let went = act.as_mut().poll(&mut cx);
            assert!(went.is_pending(), "it ended before it sent {at}");
        }
        meanwhile();
        loop {
            if let Poll::Ready(ended) = act.as_mut().poll(&mut cx) {
                return ended;
            }
        }
    }

    /// Says `id`, and `meanwhile` happens between the sealing and the post.
    fn says_as(&self, id: &str, meanwhile: impl FnOnce()) -> Result<(), Error> {
        let held = self.held();
        let act = async {
            let (_, dues) = self.standing(&held).await?;
            let (host, words) = (&self.machine, self.words(id, Vec::new()));
            match post::<Rooms>(host, &held, &self.room, dues.owed, words).await? {
                Posted::Sent(sent) => sent.taken(),
                Posted::Unseated => Err(unseated()),
            }
        };
        self.overtaken("PostAccountMls", Box::pin(act), meanwhile)?;
        self.archive();
        Ok(())
    }

    fn room_generation(&self) -> u64 {
        let group = block_on(group::<Rooms>(&self.machine, &self.room)).unwrap();
        generation_of(&group.unwrap().group_id)
    }
}

/// Both talk, and Ada has a phone in her account that reads along.
fn talking_with_a_phone() -> (Rc<MockChain>, Hand, Hand, Hand) {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    assert!(laptop.open_chat() && phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);
    (chain, laptop, desk, phone)
}

#[test]
fn a_post_the_group_moved_past_is_sealed_to_who_is_in_it_now_and_said_once() {
    let moves: [(&str, Moves); 3] = [
        ("a device of the other left", |chain, _| {
            remove(chain, LAPTOP, PHONE)
        }),
        (
            "a device of the other left and it moved its seat",
            |chain, laptop| {
                remove(chain, LAPTOP, PHONE);
                let before = laptop.epoch();
                assert!(laptop.open_chat());
                assert!(laptop.epoch() > before);
            },
        ),
        ("the other started the group again", |_, laptop| {
            laptop.restart()
        }),
    ];
    for (what, moves) in moves {
        let (chain, laptop, desk, phone) = talking_with_a_phone();
        let desk = desk.stops();
        assert!(desk.open_chat());
        desk.machine.sent.take();
        let said = desk.says_as("on its way", || moves(&chain, &laptop));
        said.unwrap_or_else(|refusal| panic!("{what}: {refusal:?}"));
        let sent = desk.machine.sent.take();
        let posts = sent.iter().filter(|sent| *sent == "PostAccountMls");
        assert_eq!(posts.count(), 2, "{what}: the first was refused: {sent:?}");
        assert!(laptop.open_chat());
        let all = ["hello", "hi", "on its way"];
        assert_eq!(desk.reads(), all, "{what}");
        assert_eq!(laptop.reads(), all, "{what}");
        laptop.say("got it").unwrap();
        assert_eq!(desk.reads()[2..], ["on its way", "got it"], "{what}");
        drop(phone);
    }
}

#[test]
fn what_is_posted_to_a_device_before_its_account_has_a_leaf_opens_where_it_comes_after() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    assert!(laptop.open_chat());
    let desk = Hand::new(&chain, BO, DESK).stops();
    let held = desk.held();
    let enters = keep_account::<Rooms>(&desk.machine, &held, DESK, false);
    let entered = desk.overtaken("PublishAccountKeyPackages", Box::pin(enters), || {
        laptop.say("early").unwrap()
    });
    assert_eq!(entered, Ok(Ended::Within));
    assert!(
        laptop.commit().unwrap(),
        "Bo's account comes in beside his desk"
    );
    laptop.say("later").unwrap();
    assert_eq!(desk.reads(), ["early", "later"]);
}

#[test]
fn a_post_refused_for_what_the_group_has_no_part_in_is_sent_once() {
    let (_, laptop, _desk) = talking();
    let laptop = laptop.stops();
    laptop.machine.sent.take();
    let refuses = || laptop.machine.refuses_the_next.set(true);
    let refusal = laptop.says_as("refused", refuses).unwrap_err();
    assert_eq!(refusal, fault("the program did not take it"));
    assert_eq!(laptop.reads(), ["hello", "hi"]);
}

#[test]
fn a_commit_another_made_first_is_no_refusal_and_is_not_sent_again() {
    let (chain, laptop, desk, _phone) = talking_with_a_phone();
    remove(&chain, LAPTOP, PHONE);
    let desk = desk.stops();
    assert!(desk.open_chat());
    let held = desk.held();
    desk.machine.sent.take();
    let act = commit::<Rooms>(&desk.machine, &held, DM);
    let made = desk.overtaken("Commit", Box::pin(act), || assert!(laptop.open_chat()));
    assert_eq!(made, Ok(false), "the other's commit left nothing owed");
    assert_eq!(desk.machine.sent.take(), ["Commit"]);
    desk.say("after").unwrap();
    assert_eq!(laptop.reads(), ["hello", "hi", "after"]);
}

/// Bo's app plans what his room owes, and before it makes that commit Ada's app has made the same change
/// and a second window of his has read it on.
#[test]
fn a_commit_planned_of_a_group_another_window_read_on_past_is_made_anew() {
    let (chain, laptop, desk, _phone) = talking_with_a_phone();
    remove(&chain, LAPTOP, PHONE);
    let windows = desk.in_windows(2);
    assert!(windows.iter().all(Hand::open_chat));
    let held: Vec<_> = windows.iter().map(Hand::held).collect();
    let act = commit::<Rooms>(&windows[0].machine, &held[0], DM);
    let made = windows[0].overtaken("LeafKeys", Box::pin(act), || {
        assert!(laptop.open_chat());
        let mut cx = Context::from_waker(noop_waker_ref());
        let mut reads = Box::pin(windows[1].standing(&held[1]));
        let has_read = (0..1000).any(|_| reads.as_mut().poll(&mut cx).is_ready());
        assert!(has_read, "a window that only reads waits for no other");
    });
    assert_eq!(made, Ok(false), "the other's commit left nothing owed");
    windows[0].say("after").unwrap();
    assert_eq!(laptop.reads(), ["hello", "hi", "after"]);
}

#[test]
fn a_commit_that_got_no_answer_is_not_made_again_of_what_is_owed_by_then() {
    let (chain, laptop, _desk) = talking_to_new_keys();
    let laptop = laptop.stops();
    laptop.machine.draws.set(50);
    assert!(laptop.open_chat());
    let held = laptop.held();
    laptop.machine.sent.take();
    laptop.machine.hears_no_answer.set(true);
    let act = commit::<Rooms>(&laptop.machine, &held, DM);
    let made = laptop.overtaken("Commit", Box::pin(act), || {
        let desk = new_keys(&chain, BO, DESK);
        desk.machine.draws.set(150);
        assert!(desk.open_chat(), "it lost its keys once more");
    });
    assert_eq!(made, Err(fault("no answer came")));
    assert_eq!(laptop.machine.sent.take(), Vec::<String>::new());
}

/// Ada's and Bo's devices, each in its account, and no group in their room yet. Ada's acts can be
/// stopped on their way.
fn about_to_talk() -> (Rc<MockChain>, Hand, Hand) {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP).stops();
    let desk = Hand::new(&chain, BO, DESK);
    assert!(laptop.open_chat() && desk.open_chat());
    (chain, laptop, desk)
}

#[test]
fn a_start_that_got_no_answer_is_not_made_again_and_is_followed_when_it_lands() {
    let (_chain, laptop, desk) = about_to_talk();
    laptop.machine.sent.take();
    laptop.machine.hears_no_answer.set(true);
    let held = laptop.held();
    let start = seal_room::<Rooms>(&laptop.machine, &held, DM);
    assert_eq!(block_on(start), Err(fault("no answer came")));
    laptop.machine.lands_unheard();
    assert_eq!(laptop.machine.sent.take(), ["SealGroup", "Commit"]);
    laptop.say("here").unwrap();
    desk.say("there").unwrap();
    assert_eq!(laptop.reads(), ["here", "there"]);
    assert_eq!(desk.reads(), ["here", "there"]);
    assert_eq!(laptop.room_generation(), 0, "nobody started it again");
}

#[test]
fn a_start_the_app_was_ended_in_before_it_was_sent_takes_its_first_commit_along() {
    let (_chain, laptop, desk) = about_to_talk();
    {
        let held = laptop.held();
        let keys = held.keys(&laptop.machine);
        let has_founded = || block_on(keys.epoch(DM.to_owned())).unwrap().is_some();
        let mut cx = Context::from_waker(noop_waker_ref());
        let mut start = Box::pin(seal_room::<Rooms>(&laptop.machine, &held, DM));
        while !has_founded() {
            assert!(start.as_mut().poll(&mut cx).is_pending());
        }
    }
    let laptop = laptop.closed();
    assert!(laptop.open_chat());
    let held = laptop.held();
    let start = seal_room::<Rooms>(&laptop.machine, &held, DM);
    let sealed = laptop.overtaken("SealGroup", Box::pin(start), || {
        let goes = laptop.machine.on_its_way.borrow();
        assert_eq!(*goes, ["SealGroup", "Commit"]);
    });
    sealed.unwrap();
    laptop.say("here").unwrap();
    assert_eq!(desk.reads(), ["here"]);
}

/// A second room of Ada's and Bo's, whose keys are offered once for both rooms.
fn opens_a_second_room(chain: &MockChain) {
    let open = chat::Op::CreateChannelInviting {
        channel_id: TEAM.into(),
        name: "Team".into(),
        post_policy: chat::PostPolicy::MembersOnly,
        meta: BTreeMap::new(),
        invited: vec![conversations::Principal::Account(BO)],
    };
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
}

#[test]
fn a_start_whose_key_package_another_room_took_goes_with_the_next_one() {
    let (chain, laptop, desk) = about_to_talk();
    opens_a_second_room(&chain);
    let held = laptop.held();
    let act = seal_room::<Rooms>(&laptop.machine, &held, DM);
    let other = Hand {
        room: TEAM.to_owned(),
        ..laptop.stops()
    };
    assert!(other.open_chat());
    let sealed = laptop.overtaken("SealGroup", Box::pin(act), || {
        block_on(seal_room::<Rooms>(&other.machine, &other.held(), TEAM)).unwrap();
    });
    sealed.unwrap();
    laptop.say("here").unwrap();
    other.say("there").unwrap();
    assert_eq!(desk.reads(), ["here"]);
    let desk = Hand {
        room: TEAM.to_owned(),
        ..desk
    };
    assert_eq!(desk.reads(), ["there"]);
}

#[test]
fn of_two_people_who_seal_a_room_at_once_both_are_in_the_group_that_stands() {
    let (_chain, laptop, desk) = about_to_talk();
    let held = laptop.held();
    let act = seal_room::<Rooms>(&laptop.machine, &held, DM);
    let sealed = laptop.overtaken("SealGroup", Box::pin(act), || desk.seal());
    sealed.unwrap();
    laptop.say("from Ada").unwrap();
    desk.say("from Bo").unwrap();
    assert_eq!(laptop.reads(), ["from Ada", "from Bo"]);
    assert_eq!(desk.reads(), ["from Ada", "from Bo"]);
    assert_eq!(laptop.room_generation(), 0, "nobody started it again");
}

#[test]
fn a_room_is_never_seen_with_its_founder_alone_in_it() {
    let (chain, laptop, desk) = talking();
    let seats = |desk: &Hand| {
        let group = block_on(group::<Rooms>(&desk.machine, &desk.room)).unwrap();
        let leaves = group.unwrap().leaves.into_iter().flatten();
        leaves
            .map(|leaf| leaf.account)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let laptop = laptop.stops();
    assert!(laptop.open_chat());
    let held = laptop.held();
    let (ended, _) = block_on(laptop.standing(&held)).unwrap();
    let ended = ended.unwrap();
    let mut act = Box::pin(restart::<Rooms>(&laptop.machine, &held, DM, &ended));
    let mut cx = Context::from_waker(noop_waker_ref());
    let started = loop {
        match act.as_mut().poll(&mut cx) {
            Poll::Ready(started) => break started,
            Poll::Pending => assert_eq!(seats(&desk), [ADA, BO].into()),
        }
    };
    assert_eq!(started, Ok(()));
    drop(chain);
}
