//! What a person has begun to write on one device is there on the other, over one chain that runs
//! conversations and files as they ship. Words written on both are both still there, and none stands
//! twice, whichever panes and devices hold the composer.
use super::kept_drafts::{record, said, sent, typed};
use super::*;
use crate::account_reads::tests::{ADA, LAPTOP, PHONE, World, signed};
use conversations::{Op, Query};
use files_sealed::settings::Shared;
use std::cell::Cell;
use view::methods::{ChainHeads, Head, HostRandom, StoreChanges, StoreSet, Submitted};

const SAID: &str = "a question";

const LIST: [&str; 4] = [
    "1. call the shop - before noon?\n2. book a table\n3. \n\n",
    "1. call the shop - before noon?\n2. book a table\n3. \n",
    "1. call the shop - at nine\n2. book a table\n3. ",
    "1. call the shop - at nine\n2. book a table\n3. buy bread",
];

#[derive(Clone, Copy)]
enum Link {
    Up,
    Unanswered,
    BehindOnRows,
    Down,
}

struct Device {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    link: Rc<Cell<Link>>,
    height: u64,
    kept: usize,
}

struct Opening<'a> {
    store: Option<&'a TestAppContext>,
    keeps_drafts: bool,
    knows_no_seal: bool,
}

impl Device {
    fn opens(world: &World, key: &'static [u8]) -> Self {
        let first = Opening {
            store: None,
            keeps_drafts: true,
            knows_no_seal: false,
        };
        Self::opens_as(world, key, first)
    }

    fn opens_over(world: &World, key: &'static [u8], store: &TestAppContext) -> Self {
        let next = Opening {
            store: Some(store),
            keeps_drafts: true,
            knows_no_seal: false,
        };
        Self::opens_as(world, key, next)
    }

    fn opens_as(world: &World, key: &'static [u8], opening: Opening<'_>) -> Self {
        let Opening {
            store,
            keeps_drafts,
            knows_no_seal,
        } = opening;
        let talk = Talk::new();
        talk.seal_unread.set(knows_no_seal);
        let link = Rc::new(Cell::new(Link::Up));
        let mut cx = TestAppContext::new();
        configure(&mut cx, &talk);
        stands_in_a_pane(&cx);
        let host = cx.host();
        let mut run = 0;
        if let Some(store) = store {
            host.share_store(&store.host());
            run = 1;
        }
        world.node(&host, key);
        host.handle::<Ask<Identity>>(|query| match query {
            identity::Query::Generation { .. } => Ok(identity::Reply::Generation(1)),
            query => in_the_roster(&[person(ADA, "ada")], query),
        });
        host.mints(run);
        let (answering, chain, rows) = (talk.clone(), world.chain.clone(), link.clone());
        host.handle_or_hold::<Ask<conversations::Conversations>>(move |query| match query {
            Query::KeptDrafts { .. } if !keeps_drafts => Some(Err(view::host::Error::new(
                program::code::INVALID_INPUT,
                "no such query",
            ))),
            Query::KeptDrafts { .. } => match rows.get() {
                Link::BehindOnRows | Link::Down => None,
                Link::Up | Link::Unanswered => {
                    Some(chain.query_as(signed(key), conversations::PROGRAM, &query))
                }
            },
            Query::Sealing { .. } if answering.seal_unread.get() => Some(Err(
                view::host::Error::new("unavailable", "no node answered"),
            )),
            query => Some(Ok(answering.answer(query))),
        });
        let (posting, chain, answers) = (talk.clone(), world.chain.clone(), link.clone());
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
            match answers.get() {
                Link::Up | Link::BehindOnRows => Some(Ok(told)),
                Link::Unanswered => None,
                Link::Down => Some(Ok(Submitted::InDoubt {
                    frame: [0; 32],
                    until: 0,
                })),
            }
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
            link,
            height: 0,
            kept: 0,
        }
    }

    fn beside(world: &World, key: &'static [u8], pane: &mut Device) -> Self {
        let mut other = Self::opens_over(world, key, &pane.cx);
        for _ in 0..3 {
            other.hears();
        }
        assert!(other.holds_the_accounts_key());
        other.kept = other.cx.host().requests::<StoreSet>().len();
        pane.kept = pane.cx.host().requests::<StoreSet>().len();
        other
    }

    fn is_heard_by(&mut self, other: &mut Device) -> bool {
        let sets = self.cx.host().requests::<StoreSet>();
        let labels: Vec<String> = sets.into_iter().skip(self.kept).map(|(at, _)| at).collect();
        self.kept += labels.len();
        for label in &labels {
            other.cx.host().stream::<StoreChanges>().send(label.clone());
        }
        other.cx.run_until_parked();
        !labels.is_empty()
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

    fn is_in_view_again(&mut self) {
        self.cx.host().stream::<HostVisible>().send(true);
        self.cx.run_until_parked();
    }

    fn told(&self) -> Vec<Op> {
        let ops = (self.cx.host()).requests::<Submit<conversations::Conversations>>();
        let is_a_draft = |op: &Op| matches!(op, Op::KeepDrafts { .. });
        ops.into_iter().filter(is_a_draft).collect()
    }
}

fn hear_each_other(one: &mut Device, other: &mut Device) {
    while one.is_heard_by(other) | other.is_heard_by(one) {}
}

fn blocks_beside(count: usize, one: &mut Device, other: &mut Device) {
    for _ in 0..count {
        for is_the_one in [true, false] {
            let pane = match is_the_one {
                true => &mut *one,
                false => &mut *other,
            };
            pane.sees_a_block();
            hear_each_other(one, other);
        }
    }
}

fn typed_beside(one: &mut Device, other: &mut Device, words: &str) {
    typed(&mut one.cx, words);
    hear_each_other(one, other);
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
    laptop.link.set(Link::Unanswered);
    laptop.is_put_away();
    assert_eq!(laptop.told().len(), 2, "over a row that no longer stands");
    laptop.hears();
    laptop.link.set(Link::Up);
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
    phone.link.set(Link::Unanswered);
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
        knows_no_seal: false,
    };
    let mut next = Device::opens_as(&world, LAPTOP, before);
    typed(&mut next.cx, SAID);
    blocks(3, &mut [&mut next]);
    assert!(next.told().is_empty());
    assert_eq!(said(&next.cx), SAID);
}

#[test]
fn a_list_typed_beside_a_hidden_pane_of_its_place_stands_once() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut hidden = Device::beside(&world, LAPTOP, &mut laptop);
    hidden.is_put_away();
    hidden.link.set(Link::Unanswered);
    for words in LIST {
        typed_beside(&mut laptop, &mut hidden, words);
        assert_eq!(said(&hidden.cx), words);
    }
    blocks(3, &mut [&mut laptop]);
    assert_eq!(said(&laptop.cx), LIST[3], "beside what a hidden pane told");
    hidden.link.set(Link::Up);
    let host = hidden.cx.host();
    host.answer_held::<Submit<conversations::Conversations>>();
    blocks_beside(3, &mut laptop, &mut hidden);
    let told = hidden.told();
    assert!(told.is_empty(), "the pane typed in tells its words");
    phone.hears();
    for device in [&laptop, &hidden, &phone] {
        assert_eq!(said(&device.cx), LIST[3]);
    }
}

#[test]
fn a_line_typed_as_the_phones_row_lands_beside_a_hidden_pane_is_there() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut hidden = Device::beside(&world, LAPTOP, &mut laptop);
    hidden.is_put_away();
    let begun = "1. call the shop\n2. book a table";
    typed_beside(&mut laptop, &mut hidden, begun);
    blocks_beside(3, &mut laptop, &mut hidden);
    phone.hears();
    typed(&mut phone.cx, "1. call the shop at nine\n2. book a table");
    phone.is_put_away();
    let typed_on = "1. call the shop\n2. book a table\n3. buy bread";
    typed(&mut laptop.cx, typed_on);
    hidden.hears();
    assert_eq!(said(&hidden.cx), begun, "the pane typed in takes it in");
    hear_each_other(&mut laptop, &mut hidden);
    blocks_beside(4, &mut laptop, &mut hidden);
    phone.hears();
    let both = "1. call the shop at nine\n2. book a table\n3. buy bread";
    for device in [&laptop, &hidden, &phone] {
        assert_eq!(said(&device.cx), both);
    }
}

#[test]
fn a_list_typed_beside_a_pane_in_view_stands_once() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut other = Device::beside(&world, LAPTOP, &mut laptop);
    for words in LIST {
        typed_beside(&mut laptop, &mut other, words);
        blocks_beside(3, &mut other, &mut laptop);
    }
    phone.hears();
    for device in [&laptop, &other, &phone] {
        assert_eq!(said(&device.cx), LIST[3]);
    }
}

#[test]
fn a_list_typed_beside_a_pane_that_tells_an_older_one_stands_once() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut other = Device::beside(&world, LAPTOP, &mut laptop);
    typed_beside(&mut laptop, &mut other, LIST[0]);
    other.sees_a_block();
    typed(&mut laptop.cx, LIST[2]);
    other.sees_a_block();
    assert_eq!(other.told().len(), 1, "words it heard, older by then");
    laptop.hears();
    blocks_beside(5, &mut laptop, &mut other);
    phone.hears();
    for device in [&laptop, &other, &phone] {
        assert_eq!(said(&device.cx), LIST[2]);
    }
}

#[test]
fn a_list_typed_where_the_seal_is_not_known_stands_once_in_each_pane() {
    let world = World::new();
    let [laptop, _phone] = two_devices(&world);
    let opens = |store: &TestAppContext| {
        let unknown = Opening {
            store: Some(store),
            keeps_drafts: true,
            knows_no_seal: true,
        };
        let mut pane = Device::opens_as(&world, LAPTOP, unknown);
        (0..3).for_each(|_| pane.hears());
        pane.kept = pane.cx.host().requests::<StoreSet>().len();
        pane
    };
    let mut one = opens(&laptop.cx);
    let mut hidden = opens(&laptop.cx);
    hidden.is_put_away();
    for words in LIST {
        typed_beside(&mut one, &mut hidden, words);
        assert_eq!(said(&hidden.cx), words);
        blocks_beside(1, &mut one, &mut hidden);
    }
    let told = hidden.told();
    assert!(told.is_empty(), "the pane typed in tells its words");
    assert!(record(&one.view).starts_with("sealed-drafts/"));
    blocks_beside(3, &mut one, &mut hidden);
    assert_eq!([said(&one.cx), said(&hidden.cx)], [LIST[3], LIST[3]]);
}

#[test]
fn a_line_changed_on_the_phone_and_one_typed_on_the_laptop_are_one_list() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, "1. call the shop\n2. book a table\n3. ");
    blocks(2, &mut [&mut laptop, &mut phone]);
    let changed = "1. call the shop at nine\n2. book a table\n3. ";
    let typed_on = "1. call the shop\n2. book a table\n3. buy bread";
    typed(&mut phone.cx, changed);
    typed(&mut laptop.cx, typed_on);
    blocks(6, &mut [&mut laptop, &mut phone]);
    let both = "1. call the shop at nine\n2. book a table\n3. buy bread";
    assert_eq!([said(&laptop.cx), said(&phone.cx)], [both, both]);
}

#[test]
fn a_list_changed_on_the_phone_while_the_laptop_was_cut_off_is_one_list() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, "1. call the shop\n2. book a table");
    laptop.link.set(Link::Down);
    laptop.is_put_away();
    assert_eq!(
        laptop.told().len(),
        1,
        "landed, and the laptop did not hear so"
    );
    phone.hears();
    typed(&mut phone.cx, "1. call the shop at nine\n2. book a table");
    phone.is_put_away();
    typed(
        &mut laptop.cx,
        "1. call the shop\n2. book a table\n3. buy bread",
    );
    blocks(3, &mut [&mut laptop]);
    laptop.link.set(Link::Up);
    laptop.hears();
    let both = "1. call the shop at nine\n2. book a table\n3. buy bread";
    assert_eq!(said(&laptop.cx), both);
    phone.hears();
    assert_eq!(said(&phone.cx), both);
}

#[test]
fn a_list_changed_on_the_phone_while_the_laptop_was_stopped_is_one_list() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    typed(&mut laptop.cx, "1. call the shop\n2. book a table");
    laptop.link.set(Link::Unanswered);
    laptop.is_put_away();
    typed(
        &mut laptop.cx,
        "1. call the shop\n2. book a table\n3. buy bread",
    );
    phone.hears();
    typed(&mut phone.cx, "1. call the shop at nine\n2. book a table");
    phone.is_put_away();
    let mut next = Device::opens_over(&world, LAPTOP, &laptop.cx);
    blocks(6, &mut [&mut next, &mut phone]);
    let both = "1. call the shop at nine\n2. book a table\n3. buy bread";
    assert_eq!([said(&next.cx), said(&phone.cx)], [both, both]);
}

fn sealed_in(op: &Op) -> Option<Vec<u8>> {
    match op {
        Op::KeepDrafts { drafts } => drafts[0].sealed.clone(),
        op => panic!("a draft: {op:?}"),
    }
}

#[test]
fn words_told_before_a_restart_are_told_again_before_those_typed_since() {
    let world = World::new();
    let [mut laptop, _phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    let host = laptop.cx.host();
    host.never::<Submit<conversations::Conversations>>();
    laptop.is_put_away();
    typed(&mut laptop.cx, "a longer question");
    let mut next = Device::opens_over(&world, LAPTOP, &laptop.cx);
    next.link.set(Link::Unanswered);
    blocks(3, &mut [&mut next]);
    let told = next.told();
    assert_eq!(told.len(), 1);
    assert_eq!(sealed_in(&told[0]), sealed_in(&laptop.told()[0]));
    next.link.set(Link::Up);
    let host = next.cx.host();
    host.answer_held::<Submit<conversations::Conversations>>();
    blocks(3, &mut [&mut next]);
    assert_eq!(next.told().len(), 2, "the words told, then those since");
    assert_eq!(said(&next.cx), "a longer question");
}

#[test]
fn a_write_another_overtook_waits_for_the_row_that_stands() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    laptop.link.set(Link::BehindOnRows);
    typed(&mut phone.cx, "from the phone");
    phone.is_put_away();
    for words in ["from the laptop", "from the laptop, longer"] {
        typed(&mut laptop.cx, words);
        blocks(3, &mut [&mut laptop]);
        assert_eq!(laptop.told().len(), 1, "over a row it has not seen");
    }
    laptop.link.set(Link::Up);
    blocks(5, &mut [&mut laptop, &mut phone]);
    let both = "from the phone\n\nfrom the laptop, longer";
    assert_eq!([said(&laptop.cx), said(&phone.cx)], [both, both]);
}

#[test]
fn a_draft_taken_in_by_two_panes_and_sent_from_one_comes_back_in_none() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut other = Device::beside(&world, LAPTOP, &mut laptop);
    typed(&mut phone.cx, SAID);
    phone.is_put_away();
    laptop.hears();
    other.hears();
    assert_eq!([said(&laptop.cx), said(&other.cx)], [SAID, SAID]);
    assert_eq!(record(&laptop.view), record(&other.view));
    hear_each_other(&mut laptop, &mut other);
    sent(&mut laptop.cx);
    hear_each_other(&mut laptop, &mut other);
    blocks_beside(3, &mut laptop, &mut other);
    phone.hears();
    let next = Device::opens_over(&world, LAPTOP, &laptop.cx);
    for device in [&laptop, &other, &phone, &next] {
        assert_eq!(said(&device.cx), "");
    }
}

#[test]
fn a_draft_another_pane_still_sends_is_told_by_that_one() {
    let world = World::new();
    let [mut laptop, _phone] = two_devices(&world);
    typed(&mut laptop.cx, SAID);
    laptop.is_put_away();
    laptop.hears();
    assert!(!laptop.told().is_empty());
    laptop.is_in_view_again();
    (laptop.cx.host()).never::<Submit<conversations::Conversations>>();
    sent(&mut laptop.cx);
    let mut other = Device::beside(&world, LAPTOP, &mut laptop);
    for _ in 0..3 {
        other.sees_a_block();
    }
    assert_eq!(said(&other.cx), "");
    assert!(other.told().is_empty(), "it told what it does not hold");
}

#[test]
fn a_draft_sent_on_the_phone_goes_from_a_pane_that_only_heard_it() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut hidden = Device::beside(&world, LAPTOP, &mut laptop);
    hidden.is_put_away();
    typed_beside(&mut laptop, &mut hidden, SAID);
    blocks_beside(3, &mut laptop, &mut hidden);
    drop(laptop);
    phone.hears();
    assert_eq!([said(&hidden.cx), said(&phone.cx)], [SAID, SAID]);
    sent(&mut phone.cx);
    hidden.hears();
    hidden.is_in_view_again();
    blocks(3, &mut [&mut hidden, &mut phone]);
    assert_eq!([said(&hidden.cx), said(&phone.cx)], ["", ""]);
    assert!(hidden.told().is_empty(), "what was sent is not told again");
}

#[test]
fn a_draft_sent_after_another_pane_sent_its_own_is_offered_by_neither_device() {
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    let mut other = Device::beside(&world, LAPTOP, &mut laptop);
    typed_beside(&mut other, &mut laptop, LIST[3]);
    assert_eq!(said(&laptop.cx), LIST[3]);
    sent(&mut other.cx);
    hear_each_other(&mut laptop, &mut other);
    assert_eq!(said(&laptop.cx), "");
    other.cx.close();
    typed(&mut laptop.cx, SAID);
    blocks(3, &mut [&mut laptop, &mut phone]);
    assert_eq!(said(&phone.cx), SAID);
    sent(&mut laptop.cx);
    laptop.is_put_away();
    blocks(3, &mut [&mut laptop, &mut phone]);
    assert_eq!([said(&laptop.cx), said(&phone.cx)], ["", ""]);
}

#[test]
fn a_question_started_under_the_lock_on_one_device_is_not_sent_open_on_another() {
    use super::seals::{Embedder, TO_ADA, ada_answers_sealed, takes_posts};
    let world = World::new();
    let [mut laptop, mut phone] = two_devices(&world);
    Embedder::says(TO_ADA).answers(&laptop.cx);
    ada_answers_sealed(&laptop.cx, None);
    laptop
        .cx
        .host()
        .stream::<view::methods::FramingGiven>()
        .send(takes_posts(1, 0));
    laptop.cx.run_until_parked();
    typed(&mut laptop.cx, SAID);
    blocks(2, &mut [&mut laptop, &mut phone]);
    assert_eq!(said(&phone.cx), SAID);
    assert!(record(&phone.view).starts_with("sealed-drafts/"));
    sent(&mut phone.cx);
    assert!(
        phone.cx.has_text(&crate::words::NOT_SEALED_NOW),
        "{:?}",
        phone.cx.texts()
    );
    assert!(
        !phone
            .talk
            .posted
            .borrow()
            .iter()
            .any(|op| matches!(op, Op::Post { .. }))
    );
}
