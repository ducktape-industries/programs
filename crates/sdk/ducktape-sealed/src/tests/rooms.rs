//! What two people say to each other by commands alone.
use chat_sealed::Awaits;

use super::*;
use crate::rooms::Listed;

const WORDS: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                     abandon abandon about";

fn words<const N: usize>(said: [&str; N]) -> Vec<Said> {
    said.map(|said| Said::Words(said.to_owned())).to_vec()
}

fn talking() -> (Rc<MockChain>, Computer, Computer) {
    talking_on(network())
}

fn talking_on(chain: Rc<MockChain>) -> (Rc<MockChain>, Computer, Computer) {
    let ada = Computer::new(&chain, LAPTOP);
    let bo = Computer::new(&chain, DESK);
    let early = ada.post("2", "Are you there?");
    assert!(matches!(early, Err(Stop::Waits(Awaits::TheirDevice))));
    assert_eq!(bo.read("1").unwrap(), [], "nothing went in the clear");
    ada.post("2", "See you at 9").unwrap();
    bo.post("1", "On my way").unwrap();
    (chain, ada, bo)
}

fn opens_a_room(chain: &MockChain, id: &str, post_policy: chat::PostPolicy) {
    let open = chat::Op::CreateChannelInviting {
        channel_id: id.into(),
        name: "Garden".into(),
        post_policy,
        meta: Default::default(),
        invited: vec![chat::Principal::Account(BO)],
    };
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
}

#[test]
fn two_people_talk_by_commands_alone() {
    let (_chain, ada, bo) = talking();
    let said = words(["See you at 9", "On my way"]);
    assert_eq!(ada.read("2").unwrap(), said);
    assert_eq!(bo.read("1").unwrap(), said);
    assert_eq!(bo.read("dm-1-2").unwrap(), said, "by its id too");
}

#[test]
fn a_person_lists_their_encrypted_conversations_and_not_the_open_ones() {
    let (chain, ada, bo) = talking();
    opens_a_room(&chain, "garden", chat::PostPolicy::Open);
    opens_a_room(&chain, "plans", chat::PostPolicy::MembersOnly);
    let of = |computer: &Computer| {
        let mut listed = block_on(computer.person().unwrap().conversations()).unwrap();
        listed.sort_by(|one, other| one.id.cmp(&other.id));
        listed
    };
    let encrypted = |id: &str, name: &str| Listed {
        id: id.into(),
        name: name.into(),
        is_sealed: true,
    };
    assert_eq!(of(&ada), [encrypted("dm-1-2", "Bo")]);
    assert_eq!(of(&bo), [encrypted("dm-1-2", "Ada")]);

    block_on(ada.person().unwrap().encrypt("plans")).unwrap();
    let plans = encrypted("plans", "Garden");
    assert_eq!(of(&bo), [encrypted("dm-1-2", "Ada"), plans]);
}

#[test]
fn a_conversation_nobody_spoke_in_yet_is_listed_as_encrypted_from_its_first_message_on() {
    let chain = network();
    let open = chat::Op::CreateDmChannel {
        counterpart: BO,
        name: "Bo".into(),
    };
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    let ada = Computer::new(&chain, LAPTOP);
    let listed = block_on(ada.person().unwrap().conversations()).unwrap();
    let with_bo = Listed {
        id: "dm-1-2".into(),
        name: "Bo".into(),
        is_sealed: false,
    };
    assert_eq!(listed, [with_bo]);
}

#[test]
fn a_computer_added_later_reads_what_was_said_before_once_another_lets_it_in() {
    let (chain, ada, bo) = talking();
    joins(&chain, (ADA, LAPTOP), PHONE, Scheme::Ed25519);
    let phone = Computer::new(&chain, PHONE);
    assert_eq!(phone.read("2").unwrap(), [Said::Unopened, Said::Unopened]);
    ada.read("2").unwrap();
    assert_eq!(
        phone.read("2").unwrap(),
        words(["See you at 9", "On my way"])
    );
    phone.post("2", "From my phone").unwrap();
    let said = words(["See you at 9", "On my way", "From my phone"]);
    assert_eq!(bo.read("1").unwrap(), said);
    assert_eq!(ada.read("2").unwrap(), said);
}

#[test]
fn a_computer_taken_off_the_account_reads_and_sends_nothing() {
    let (chain, ada, bo) = talking();
    joins(&chain, (ADA, LAPTOP), PHONE, Scheme::Ed25519);
    let phone = Computer::new(&chain, PHONE);
    phone.read("2").unwrap();
    ada.read("2").unwrap();
    phone.read("2").unwrap();
    leaves(&chain, PHONE);
    assert!(matches!(phone.read("2"), Err(Stop::OnNoAccount)));
    assert!(matches!(phone.post("2", "Hello?"), Err(Stop::OnNoAccount)));
    bo.post("1", "Only you now").unwrap();
    let said = words(["See you at 9", "On my way", "Only you now"]);
    assert_eq!(ada.read("2").unwrap(), said);
}

#[test]
fn a_key_that_moved_to_another_account_reads_what_that_one_was_let_into() {
    let (chain, ada, bo) = talking();
    joins(&chain, (ADA, LAPTOP), PHONE, Scheme::Ed25519);
    let phone = Computer::new(&chain, PHONE);
    phone.read("2").unwrap();
    ada.read("2").unwrap();
    phone.read("2").unwrap();
    leaves(&chain, PHONE);
    joins(&chain, (BO, DESK), PHONE, Scheme::Ed25519);
    phone.read("1").unwrap();
    bo.read("1").unwrap();

    opens_a_room(&chain, "garden", chat::PostPolicy::MembersOnly);
    block_on(ada.person().unwrap().encrypt("garden")).unwrap();
    ada.post("garden", "Who waters it on Sunday?").unwrap();
    let last = phone.read("garden").unwrap().pop().unwrap();
    assert_eq!(last, Said::Words("Who waters it on Sunday?".into()));
}

#[test]
fn a_message_whose_answer_was_lost_is_looked_for_and_never_said_not_to_have_gone() {
    let (_chain, mut ada, bo) = talking();
    ada.loses = Loses::Answer;
    ada.post("2", "Bring the map").unwrap();
    ada.loses = Loses::Message;
    let lost = ada.post("2", "And the tent");
    assert!(matches!(lost, Err(Stop::MayHaveGone(_))));
    ada.loses = Loses::Nothing;
    ada.post("2", "And the tent").unwrap();
    let said = ["See you at 9", "On my way", "Bring the map", "And the tent"];
    assert_eq!(bo.read("1").unwrap(), words(said));
}

#[test]
fn a_place_another_app_holds_on_the_same_key_is_taken_only_when_the_person_says_so() {
    let (chain, ada, bo) = talking();
    let other = Computer::new(&chain, LAPTOP);
    assert!(matches!(other.read("2"), Err(Stop::PlaceHeld)));
    assert!(matches!(other.post("2", "Hello?"), Err(Stop::PlaceHeld)));
    let said = words(["See you at 9", "On my way"]);
    assert_eq!(ada.read("2").unwrap(), said, "its place is as it was");

    let other = Computer {
        again: true,
        ..other
    };
    other.read("2").unwrap();
    bo.post("1", "Still there?").unwrap();
    let last = other.read("2").unwrap().pop().unwrap();
    assert_eq!(last, Said::Words("Still there?".into()));
    assert!(matches!(ada.read("2"), Err(Stop::PlaceHeld)));
}

#[test]
fn nothing_goes_to_a_conversation_everyone_can_read() {
    let (chain, ada, _bo) = talking();
    opens_a_room(&chain, "garden", chat::PostPolicy::Open);
    let garden = ada.post("garden", "The key is under the pot");
    assert!(matches!(garden, Err(Stop::NotEncrypted(_))));
    assert_eq!(ada.read("garden").unwrap().len(), 0);

    let helper = identity::Op::CreateAgent {
        name: "Helper".into(),
    };
    let helper = chain.submit(signed(LAPTOP), identity::PROGRAM, &helper);
    let helper: u64 = abi::decode(&helper.unwrap()).unwrap();
    let helper = helper.to_string();
    let told = ada.post(&helper, "The key is under the pot");
    assert!(matches!(told, Err(Stop::NotEncrypted(_))));
    let unopened = ada.read("nowhere");
    assert!(matches!(unopened, Err(Stop::NoSuchConversation(_))));
}

#[test]
fn a_members_only_room_is_encrypted_and_its_people_talk_in_it() {
    let (chain, ada, bo) = talking();
    opens_a_room(&chain, "garden", chat::PostPolicy::MembersOnly);
    let encrypt = |computer: &Computer| block_on(computer.person().unwrap().encrypt("garden"));
    encrypt(&ada).unwrap();
    assert!(matches!(encrypt(&bo), Err(Stop::EncryptedAlready(_))));
    ada.post("garden", "Who waters it on Sunday?").unwrap();
    bo.post("garden", "I do").unwrap();
    let said = words(["Who waters it on Sunday?", "I do"]);
    let spoken = |computer: &Computer| {
        let read = computer.read("garden").unwrap();
        read[read.len() - 2..].to_vec()
    };
    assert_eq!(spoken(&ada), said);
    assert_eq!(spoken(&bo), said);
}

#[test]
fn recovery_words_open_everything_where_no_device_is_left_to_let_a_new_one_in() {
    recovers_on(network());
}

#[test]
fn recovery_words_open_everything_where_chat_ran_under_another_name_before() {
    recovers_on(network_where(true));
}

fn recovers_on(chain: Rc<MockChain>) {
    let (chain, ada, bo) = talking_on(chain);
    let seed = keystore::userkey::seed_of_mnemonic(WORDS).unwrap();
    let paper = keystore::kind::Kind::MlDsa65.signer(&seed).public_key();
    joins(&chain, (ADA, LAPTOP), &paper, Scheme::MlDsa65);
    let publish = identity::Op::PublishRecoveryKey {
        scheme: mls_view::recovery::SCHEME.into(),
        sealing_key: mls_view::recovery::Words::of(&seed).sealing_key(),
    };
    (chain.submit(signed(&paper), identity::PROGRAM, &publish)).unwrap();
    ada.read("2").unwrap();
    drop(ada);

    joins(&chain, (ADA, &paper), PHONE, Scheme::Ed25519);
    let phone = Computer::new(&chain, PHONE);
    let recover = |words: &[u8; 32]| block_on(phone.person().unwrap().recovers(words));
    assert!(matches!(recover(&[7; 32]), Err(Stop::WordsOpenNothing)));
    recover(&seed).unwrap();
    assert_eq!(
        phone.read("2").unwrap(),
        words(["See you at 9", "On my way"])
    );
    phone.post("2", "Back again").unwrap();
    let last = bo.read("1").unwrap().pop().unwrap();
    assert_eq!(last, Said::Words("Back again".into()));
}
