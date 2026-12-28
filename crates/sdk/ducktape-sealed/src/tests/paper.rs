//! An account's recovery words, made and typed at computers with no app.
use std::io::{self, ErrorKind};

use identity::{Admission, CONSENT_NAMESPACE, Consent, PageRequest, ask};
use mls_view::recovery::LABEL_ON_THE_ACCOUNT;
use sha2::{Digest as _, Sha256};

use super::rooms::{talking, talking_on, words};
use super::*;
use crate::hand::asked;
use crate::paper::{Paper, joins_by_words, puts_on_account};

const NOBODYS: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                       abandon abandon about";

pub(super) fn makes_words(computer: &Computer) -> Result<(String, bool), Stop> {
    let mut shown = None;
    let shows = |words: &str, opens: bool| {
        shown = Some((words.to_owned(), opens));
        Ok(())
    };
    block_on(computer.person()?.makes_words(shows))?;
    Ok(shown.expect("words made are shown"))
}

pub(super) fn recovers(computer: &Computer, words: &str) -> Result<(), Stop> {
    let papers = Paper::by_each_key_of(words)?;
    let speaks_by = |paper: &Paper| computer.near(paper.signer.clone());
    let key = wallet(computer.key);
    let paper = block_on(joins_by_words(
        papers,
        speaks_by,
        &*key,
        "Phone".into(),
        NETWORK,
    ))?;
    block_on(computer.person()?.recovers(&paper))
}

fn labelled_and_published(ada: &Computer) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let near = ada.near(wallet(ada.key));
    let account = block_on(asked(&near, ask::Get { number: ADA })).unwrap();
    let mut keys = account.unwrap().keys().to_vec();
    keys.retain(|key| key.label.as_deref() == Some(LABEL_ON_THE_ACCOUNT));
    let published = ask::RecoveryKeys {
        account: ADA,
        page: PageRequest::first(10),
    };
    let published = block_on(asked(&near, published)).unwrap().items;
    (
        keys.into_iter().map(|key| key.key).collect(),
        published.into_iter().map(|key| key.key).collect(),
    )
}

#[test]
fn the_words_of_identitys_guide_make_its_key_and_its_consent() {
    let key = Paper::of(NOBODYS).unwrap().signer.public_key();
    let hash = |bytes: &[u8]| abi::hex(&Sha256::digest(bytes));
    let guides = "1da8d777ffe44510867978a880932188d56b3ed55fee1c386535780a6214e915";
    assert_eq!(hash(&key), guides);
    let admission = Admission {
        network: b"pond".to_vec(),
        scheme: Scheme::MlDsa65,
        key,
        generation: 0,
        account: 1,
        expires_at: u64::MAX,
    };
    let guides = "34f07202ec5e287e2d23c17eb716da1fc1430a31bce6383099fbd52375c0734e";
    assert_eq!(hash(&admission.preimage()), guides);
}

#[test]
fn words_open_everything_where_no_device_is_left_to_let_a_new_one_in() {
    comes_back_on(network());
}

#[test]
fn words_open_everything_where_chat_ran_under_another_name_before() {
    comes_back_on(network_founded(Founded::WithChatRenamedSince));
}

#[test]
fn words_open_everything_on_a_network_that_runs_no_email() {
    comes_back_on(network_founded(Founded::WithoutEmail));
}

fn comes_back_on(chain: Rc<MockChain>) {
    let (chain, ada, bo) = talking_on(chain);
    let (paper, opens) = makes_words(&ada).unwrap();
    assert!(
        opens,
        "a computer in the rooms leaves them open to the words at once"
    );
    drop(ada);

    let phone = Computer::new(&chain, PHONE);
    assert!(matches!(phone.read("2"), Err(Stop::OnNoAccount)));
    recovers(&phone, &paper).unwrap();
    let said = words(["See you at 9", "On my way"]);
    assert_eq!(phone.read("2").unwrap(), said);
    phone.post("2", "Back again").unwrap();
    let last = bo.read("1").unwrap().pop().unwrap();
    assert_eq!(last, Said::Words("Back again".into()));
}

#[test]
fn a_run_cut_off_on_the_way_is_gone_on_with_and_leaves_no_words_nobody_saw() {
    for lost in [Sends::AddKey, Sends::PublishRecoveryKey] {
        let (_chain, mut ada, _bo) = talking();
        ada.loses = Loses::TheOp(lost);
        let made = makes_words(&ada);
        assert!(matches!(made, Err(Stop::WordsUnshown(_))));

        ada.loses = Loses::Nothing;
        let (paper, _) = makes_words(&ada).unwrap();
        let its_key = vec![Paper::of(&paper).unwrap().signer.public_key()];
        assert_eq!(labelled_and_published(&ada), (its_key.clone(), its_key));
    }
}

#[test]
fn an_op_whose_answer_was_lost_is_looked_for() {
    for lost in [Sends::AddKey, Sends::PublishRecoveryKey] {
        let (_chain, mut ada, _bo) = talking();
        ada.loses = Loses::TheAnswerTo(lost);
        let (paper, opens) = makes_words(&ada).unwrap();
        assert!(opens);
        let its_key = vec![Paper::of(&paper).unwrap().signer.public_key()];
        assert_eq!(labelled_and_published(&ada), (its_key.clone(), its_key));
    }
}

#[test]
fn words_that_were_not_printed_are_kept_until_they_are() {
    let (_chain, ada, _bo) = talking();
    let mut unprinted = String::new();
    let shows = |words: &str, _: bool| {
        unprinted = words.to_owned();
        Err(io::Error::from(ErrorKind::StorageFull))
    };
    let made = block_on(ada.person().unwrap().makes_words(shows));
    assert!(matches!(made, Err(Stop::WordsUnshown(_))));
    assert_eq!(makes_words(&ada).unwrap().0, unprinted);

    let (more, _) = makes_words(&ada).unwrap();
    assert_ne!(more, unprinted, "words are shown once");
    assert_eq!(labelled_and_published(&ada).1.len(), 2, "both sets work");
}

#[test]
fn words_made_outside_the_rooms_open_them_once_a_device_within_came_by() {
    let (chain, ada, _bo) = talking();
    joins(&chain, (ADA, LAPTOP), TABLET);
    let tablet = Computer::new(&chain, TABLET);
    let (paper, opens) = makes_words(&tablet).unwrap();
    assert!(!opens);
    ada.read("2").unwrap();

    let phone = Computer::new(&chain, PHONE);
    recovers(&phone, &paper).unwrap();
    let said = words(["See you at 9", "On my way"]);
    assert_eq!(phone.read("2").unwrap(), said);
}

#[test]
fn words_nothing_was_sealed_to_still_bring_their_person_back() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let (paper, opens) = makes_words(&ada).unwrap();
    assert!(!opens);
    let phone = Computer::new(&chain, PHONE);
    let opened = recovers(&phone, &paper);
    assert!(matches!(opened, Err(Stop::WordsOpenNothing)));
    assert_eq!(phone.person().unwrap().account, ADA);
}

#[test]
fn words_of_another_account_or_of_none_let_nobody_in() {
    let (chain, ada, bo) = talking();
    let phone = Computer::new(&chain, PHONE);
    let nobodys = recovers(&phone, NOBODYS);
    assert!(matches!(nobodys, Err(Stop::WordsOfNoAccount)));
    assert!(matches!(phone.person(), Err(Stop::OnNoAccount)));

    let (paper, _) = makes_words(&ada).unwrap();
    assert!(matches!(recovers(&bo, &paper), Err(Stop::NotItsWords(BO))));
    let nobodys = recovers(&bo, NOBODYS);
    assert!(matches!(nobodys, Err(Stop::WordsOfNoAccount)));
}

#[test]
fn words_an_older_app_made_bring_their_person_back_by_their_ed25519_key() {
    let (chain, ada, _bo) = talking();
    let [_, older] = Paper::by_each_key_of(NOBODYS).unwrap();
    let (near, place) = (ada.near(wallet(LAPTOP)), (NETWORK, ADA));
    let label = LABEL_ON_THE_ACCOUNT.to_owned();
    block_on(puts_on_account(&near, &*older.signer, place, label)).unwrap();

    let phone = Computer::new(&chain, PHONE);
    let opened = recovers(&phone, NOBODYS);
    assert!(matches!(opened, Err(Stop::WordsOpenNothing)));
    assert_eq!(phone.person().unwrap().account, ADA);
}

#[test]
fn an_agent_makes_no_words() {
    let chain = network();
    let create = identity::Op::CreateAgent {
        name: "Helper".into(),
    };
    let created = chain.submit(signed(LAPTOP), identity::PROGRAM, &create);
    let helper: u64 = abi::decode(&created.unwrap()).unwrap();
    let its_key = wallet(TABLET);
    let admission = Admission {
        network: NETWORK.into(),
        scheme: Scheme::Ed25519,
        key: its_key.public_key(),
        generation: 0,
        account: helper,
        expires_at: u64::MAX,
    };
    let consent = Consent {
        key: its_key.public_key(),
        account: helper,
        expires_at: u64::MAX,
        proof: its_key.sign(CONSENT_NAMESPACE, &admission.preimage()),
    };
    let add = identity::Op::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent,
    };
    (chain.submit(signed(LAPTOP), identity::PROGRAM, &add)).unwrap();

    let made = makes_words(&Computer::new(&chain, TABLET));
    assert!(matches!(made, Err(Stop::NotAPerson(account)) if account == helper));
}
