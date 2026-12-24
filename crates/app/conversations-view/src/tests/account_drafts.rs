//! What a person has begun to write on one device is there on the other, over one chain that runs
//! conversations and files as they ship; and words written on both are both still there.
use super::kept_drafts::{said, sent, typed};
use super::*;
use crate::account_reads::tests::{ADA, LAPTOP, PHONE, World, signed};
use conversations::{Op, Query};
use files_sealed::settings::Shared;
use std::cell::Cell;
use view::methods::{ChainHeads, Head, HostId, HostRandom, Submitted};

const SAID: &str = "a question";

struct Device {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    is_answered: Rc<Cell<bool>>,
    height: u64,
}

struct Opening<'a> {
    store: Option<&'a TestAppContext>,
    keeps_drafts: bool,
}

impl Device {
    fn opens(world: &World, key: &'static [u8]) -> Self {
        let first = Opening {
            store: None,
            keeps_drafts: true,
        };
        Self::opens_as(world, key, first)
    }

    fn opens_over(world: &World, key: &'static [u8], store: &TestAppContext) -> Self {
        let next = Opening {
            store: Some(store),
            keeps_drafts: true,
        };
        Self::opens_as(world, key, next)
    }

    fn opens_as(world: &World, key: &'static [u8], opening: Opening<'_>) -> Self {
        let Opening {
            store,
            keeps_drafts,
        } = opening;
        let talk = Talk::new();
        let is_answered = Rc::new(Cell::new(true));
        let mut cx = TestAppContext::new();
        configure(&mut cx, &talk);
        let host = cx.host();
        let mut run = "first";
        if let Some(store) = store {
            host.share_store(&store.host());
            run = "next";
        }
        world.node(&host, key);
        host.handle::<Ask<Identity>>(|query| match query {
            identity::Query::Generation { .. } => Ok(identity::Reply::Generation(1)),
            query => in_the_roster(&[person(ADA, "ada")], query),
        });
        let ids = Cell::new(0);
        host.handle::<HostId>(move |kind| {
            ids.set(ids.get() + 1);
            Ok(format!("{kind}-{run}-{}", ids.get()))
        });
        let (answering, chain) = (talk.clone(), world.chain.clone());
        host.handle::<Ask<conversations::Conversations>>(move |query| match query {
            Query::KeptDrafts { .. } if !keeps_drafts => Err(view::host::Error::new(
                program::code::INVALID_INPUT,
                "no such query",
            )),
            Query::KeptDrafts { .. } => chain.query_as(signed(key), conversations::PROGRAM, &query),
            query => Ok(answering.answer(query)),
        });
        let (posting, chain, answers) = (talk.clone(), world.chain.clone(), is_answered.clone());
        host.handle_or_hold::<Submit<conversations::Conversations>>(move |op| {
            if !matches!(op, Op::KeepDrafts { .. }) {
                posting.posted.borrow_mut().push(op);
                return Some(Ok(view::testing::applied(Vec::new())));
            }
            let told = chain.submit(signed(key), conversations::PROGRAM, &op);
            let told = match told {
                Ok(output) => view::testing::applied(output),
                Err(refusal) => Submitted::Refused {
                    frame: [0; 32],
                    until: 0,
                    refusal,
                },
            };
            answers.get().then_some(Ok(told))
        });
        let view = cx.open::<Conversation>();
        cx.run_until_parked();
        cx.host().stream::<HostSession>().send(Session {
            signer: abi::hex(key),
            account: Some(ADA),
            ..session()
        });
        cx.host().stream::<HostVisible>().send(true);
        cx.host().stream::<HostRoute>().send(route());
        cx.run_until_parked();
        Self {
            cx,
            view,
            talk,
            is_answered,
            height: 0,
        }
    }

    fn hears(&mut self) {
        self.cx.host().landed();
        self.cx.run_until_parked();
    }

    fn sees_a_block(&mut self) {
        self.height += 1;
        self.cx.host().stream::<ChainHeads>().send(Head {
            height: self.height,
            ..Head::default()
        });
        self.cx.run_until_parked();
        self.hears();
    }

    fn holds_the_accounts_key(&self) -> bool {
        self.view.read(|chat| chat.shared.row_keys().is_some())
    }

    fn reads_its_settings_again(&mut self) {
        self.cx
            .update(&self.view, |chat, _, cx| Shared::try_again(chat, cx));
        self.cx.run_until_parked();
    }

    fn is_put_away(&mut self) {
        self.cx.host().stream::<HostVisible>().send(false);
        self.cx.run_until_parked();
    }

    fn told(&self) -> Vec<Op> {
        let ops = (self.cx.host()).requests::<Submit<conversations::Conversations>>();
        let is_a_draft = |op: &Op| matches!(op, Op::KeepDrafts { .. });
        ops.into_iter().filter(is_a_draft).collect()
    }
}

fn blocks(count: usize, devices: &mut [&mut Device]) {
    for _ in 0..count {
        for device in devices.iter_mut() {
            device.sees_a_block();
        }
    }
}

fn two_devices(world: &World) -> [Device; 2] {
    let mut both = [LAPTOP, PHONE].map(|key| Device::opens(world, key));
    for _ in 0..3 {
        both.iter_mut().for_each(Device::hears);
    }
    for device in &both {
        let holds = device.holds_the_accounts_key();
        assert!(holds, "each device holds the account's key");
    }
    both
}

#[test]
fn words_left_on_one_device_are_there_on_the_other_and_no_letter_was_told_alone() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    for words in ["a", "a que", SAID] {
        typed(&mut laptop.cx, words);
        blocks(1, &mut [&mut laptop]);
    }
    assert!(laptop.told().is_empty(), "words that moved this block wait");
    blocks(1, &mut [&mut laptop, &mut phone]);
    assert_eq!(laptop.told().len(), 1);
    assert_eq!(said(&phone.cx), SAID);
    blocks(3, &mut [&mut laptop, &mut phone]);
    assert_eq!(laptop.told().len(), 1, "words that rest are told once");
    assert!(phone.told().is_empty(), "words taken in are not told back");
}

#[test]
fn words_on_a_device_put_away_at_once_are_there_on_the_other() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut phone.cx, SAID);
    phone.is_put_away();
    laptop.hears();
    assert_eq!(said(&laptop.cx), SAID);
}

#[test]
fn a_draft_that_arrives_while_the_settings_are_read_again_is_there_once_they_are() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let answers = Rc::new(Cell::new(0));
    let (left, drawn) = (answers.clone(), Cell::new(u8::MAX / 2));
    let host = laptop.cx.host();
    host.handle_or_hold::<HostRandom>(move |length| {
        left.set(u8::checked_sub(left.get(), 1)?);
        drawn.set(drawn.get().wrapping_add(1));
        Some(Ok(vec![drawn.get(); length as usize]))
    });
    laptop.reads_its_settings_again();
    laptop.reads_its_settings_again();
    while laptop.holds_the_accounts_key() {
        answers.set(1);
        host.answer_held::<HostRandom>();
        laptop.cx.run_until_parked();
        assert_eq!(answers.get(), 0, "the settings are still being read");
    }
    typed(&mut phone.cx, SAID);
    phone.is_put_away();
    laptop.hears();
    assert!(!laptop.holds_the_accounts_key());
    assert_eq!(said(&laptop.cx), "");
    answers.set(u8::MAX);
    host.answer_held::<HostRandom>();
    laptop.cx.run_until_parked();
    assert!(laptop.holds_the_accounts_key());
    assert_eq!(said(&laptop.cx), SAID);
}

#[test]
fn what_is_told_says_its_words_to_nobody_else() {
    let world = World::new();
    let [mut laptop, _phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    laptop.is_put_away();
    let told = laptop.told();
    let Some(Op::KeepDrafts { drafts }) = told.first() else {
        panic!("a draft: {told:?}");
    };
    let sealed = drafts[0].sealed.as_ref().expect("its words");
    let mut parts = sealed.windows(SAID.len());
    assert!(!parts.any(|part| part == SAID.as_bytes()));
}

#[test]
fn a_draft_sent_from_one_device_is_offered_by_neither() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    blocks(2, &mut [&mut laptop, &mut phone]);
    assert_eq!(said(&phone.cx), SAID);
    sent(&mut phone.cx);
    let is_a_post = |op: &Op| matches!(op, Op::Post { .. });
    assert!(phone.talk.posted.borrow().iter().any(is_a_post));
    blocks(2, &mut [&mut phone, &mut laptop]);
    assert_eq!(said(&laptop.cx), "");
    assert_eq!(said(&phone.cx), "");
}

#[test]
fn a_draft_sent_before_its_row_was_seen_does_not_come_back() {
    let world = World::new();
    let [mut laptop, _phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    laptop.sees_a_block();
    let heads = laptop.cx.host().stream::<ChainHeads>();
    heads.send(Head {
        height: 2,
        ..Head::default()
    });
    laptop.cx.run_until_parked();
    assert_eq!(laptop.told().len(), 1);
    sent(&mut laptop.cx);
    laptop.height = 2;
    blocks(3, &mut [&mut laptop]);
    assert_eq!(said(&laptop.cx), "");
    assert_eq!(laptop.told().len(), 2, "the words, then that none are left");
}

#[test]
fn words_written_on_both_devices_are_both_there() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, "from the laptop");
    typed(&mut phone.cx, "from the phone");
    blocks(5, &mut [&mut laptop, &mut phone]);
    let both = "from the laptop\n\nfrom the phone";
    assert_eq!([said(&laptop.cx), said(&phone.cx)], [both, both]);
}

#[test]
fn words_gone_on_with_elsewhere_stand_over_the_ones_left_here() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, "a short question");
    blocks(2, &mut [&mut laptop, &mut phone]);
    typed(&mut phone.cx, "a longer one");
    blocks(2, &mut [&mut phone, &mut laptop]);
    assert_eq!(said(&laptop.cx), "a longer one");
}

#[test]
fn words_refused_over_a_row_that_moved_go_up_over_the_one_that_stands() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    blocks(2, &mut [&mut laptop, &mut phone]);
    phone.is_put_away();
    for words in ["another", SAID] {
        typed(&mut phone.cx, words);
        phone.hears();
    }
    typed(&mut laptop.cx, "gone on with");
    laptop.is_answered.set(false);
    laptop.is_put_away();
    assert_eq!(laptop.told().len(), 2, "over a row that no longer stands");
    laptop.hears();
    laptop.is_answered.set(true);
    let host = laptop.cx.host();
    host.answer_held::<Submit<conversations::Conversations>>();
    laptop.hears();
    phone.hears();
    assert_eq!(said(&phone.cx), "gone on with");
}

#[test]
fn a_draft_kept_before_devices_shared_them_loses_nothing_to_the_accounts() {
    let world = World::new();
    let [laptop, mut phone] = two_devices(&world);
    typed(&mut phone.cx, "from the phone");
    phone.is_put_away();
    let (mut before, _view, _talk) = opened();
    before.host().share_store(&laptop.cx.host());
    typed(&mut before, "written before");
    let mut next = Device::opens_over(&world, LAPTOP, &before);
    blocks(3, &mut [&mut next, &mut phone]);
    assert_eq!(said(&next.cx), "from the phone\n\nwritten before");
    assert_eq!(said(&phone.cx), "from the phone\n\nwritten before");
}

#[test]
fn a_device_stopped_before_it_heard_its_words_landed_knows_the_others_grew_from_them() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut phone.cx, "abc");
    phone.is_answered.set(false);
    phone.is_put_away();
    laptop.hears();
    typed(&mut laptop.cx, "a longer c");
    laptop.is_put_away();
    let next = Device::opens_over(&world, PHONE, &phone.cx);
    assert_eq!(said(&next.cx), "a longer c");
}

#[test]
fn a_draft_left_in_a_place_goes_up_as_another_opens() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let another = Address::of_root_key("ducktape-industries/pages page 8\0block:5").unwrap();
    typed(&mut laptop.cx, SAID);
    super::seals::lands(&mut laptop.cx, &another);
    assert_eq!(laptop.told().len(), 1);
    phone.hears();
    assert_eq!(said(&phone.cx), SAID);
}

#[test]
fn beside_a_conversations_that_keeps_no_drafts_words_stay_on_their_device() {
    let world = World::new();
    let [laptop, _phone] = two_devices(&world);
    let before = Opening {
        store: Some(&laptop.cx),
        keeps_drafts: false,
    };
    let mut next = Device::opens_as(&world, LAPTOP, before);
    typed(&mut next.cx, SAID);
    blocks(3, &mut [&mut next]);
    assert!(next.told().is_empty());
    assert_eq!(said(&next.cx), SAID);
}
