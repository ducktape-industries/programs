//! A person's encrypted conversation with an agent, by commands alone. What runs the agent stands in here
//! by the trait it answers, and an app of the person's is this same computer: it opens and encrypts what
//! the agent answers, by the keys the commands use.
use std::cell::RefCell;

use chat_sealed::Unsent;
use encryption_role::in_thing;
use program::implements::Called;
use sealed_answers_trait::{AnswerSealed, Kept, answering};
use sealed_talk_trait::{NotAnswered, Op, Query, Reply, SealedTalk};
use sealed_words::{Holds, Part, Text};

use super::message_files::{chunks, shows};
use super::rooms::words;
use super::*;
use crate::rooms::Listed;

pub(super) const RUNS_AGENTS: &str = "acme/agents";
const AGENT_KEY: &[u8] = &[0xc1; 32];
const DOCTOR: &str = "The doctor is on Friday at 3";
const NOTED: &str = "Noted.";
const REFERRAL: &[u8] = b"Referred to Dr. Kim for a knee";
const STOPPED: &str = "the plan of the account that answers is used up";
const CONVERSATION: u64 = 7;

/// What the stand-in says of the one agent there is, and which conversations it was told to retry.
#[derive(Default)]
struct Runs {
    agent: Option<u64>,
    from_before: bool,
    notes: Option<String>,
    stopped: Option<NotAnswered>,
    asked_again: Vec<String>,
}

thread_local! {
    static RUNS: RefCell<Runs> = RefCell::default();
}

fn runs<T>(read: impl FnOnce(&mut Runs) -> T) -> T {
    RUNS.with(|runs| read(&mut runs.borrow_mut()))
}

pub(super) fn asked(query: &[u8]) -> Result<Vec<u8>, Error> {
    let asked = Called::opened::<Op, Query>(query);
    let Some(Query::SealedTalk { agent, .. }) = asked else {
        return Err(program::invalid("the stand-in answers SealedTalk"));
    };
    if runs(|runs| runs.from_before) {
        return Err(program::invalid("no question that this version knows"));
    }
    if runs(|runs| runs.agent) != Some(agent) {
        return Ok(abi::encode(&Reply::SealedTalk(None)));
    }
    let talk = runs(|runs| SealedTalk {
        agent,
        provider: "Claude".into(),
        computers: vec![vec![1; 32]],
        notes: runs.notes.clone(),
        stopped: runs.stopped.clone(),
        feed: None,
    });
    let talk = abi::open::Open::of(&talk);
    Ok(abi::encode(&Reply::SealedTalk(Some(talk))))
}

pub(super) fn sent(op: &[u8]) -> Landed {
    match Called::opened::<Op, Op>(op) {
        Some(Op::AskAgain { resource }) => runs(|runs| {
            runs.stopped = None;
            runs.asked_again.push(resource.id);
        }),
        Some(Op::ClearNotes { .. }) => runs(|runs| runs.notes = None),
        None => {
            return Landed::Refused(program::invalid("the stand-in takes the ops of its trait"));
        }
    }
    Landed::Applied(Vec::new())
}

/// Ada and the agent she made, whom she names by its account.
struct Talk {
    chain: Rc<MockChain>,
    ada: Computer,
    helper: String,
}

fn with_helper() -> Talk {
    let chain = network();
    let helper = agent(&chain, Some(AGENT_KEY));
    runs(|runs| {
        *runs = Runs {
            agent: Some(helper),
            ..Runs::default()
        };
    });
    Talk {
        ada: Computer::new(&chain, LAPTOP),
        chain,
        helper: helper.to_string(),
    }
}

impl Talk {
    fn says(&self, words: &str) {
        self.ada.post(&self.helper, words).unwrap();
    }

    fn reads(&self) -> Vec<Said> {
        self.ada.read(&self.helper).unwrap()
    }

    fn why_it_stopped(&self) -> Option<NotAnswered> {
        let person = self.ada.person().unwrap();
        block_on(person.read(&self.helper, &NEWEST))
            .unwrap()
            .stopped
    }

    fn notes(&self) -> Option<String> {
        block_on(self.ada.person().unwrap().notes(&self.helper)).unwrap()
    }

    fn channel(&self) -> String {
        format!("dm-{ADA}-{}", self.helper)
    }

    fn room(&self) -> conversations_contract::Resource {
        chat_contract::address_of_place(&self.channel()).resource
    }

    /// The words of the agent under `item`, encrypted as an app of Ada's does it.
    fn encrypted(&self, item: &str, text: &str) -> String {
        let text = Text::new(&format!("{}/{item}", self.helper), [3; 32], text.as_bytes());
        let blank = Part::blank(Holds::Words, &text, false).unwrap();
        let person = self.ada.person().unwrap();
        let keys = person.keys_of(chat_contract::PROGRAM);
        let sealed = block_on(keys.encrypt(&in_thing(&self.room(), &text.item), text.bytes));
        let sealed = Some(sealed.unwrap());
        Part { sealed, ..blank }.token()
    }

    fn answers(&self, message_id: &str, text: &str) {
        let answer = answering(AnswerSealed {
            resource: self.room(),
            message_id: message_id.into(),
            words: self.encrypted(&format!("{CONVERSATION}/{message_id}"), text),
        });
        let answered = (self.chain).submit(signed(AGENT_KEY), conversations::PROGRAM, &answer);
        answered.unwrap();
    }

    /// What everybody on the network reads of the talk; None while nothing in it is encrypted.
    fn kept(&self) -> Option<Vec<Kept>> {
        let asked = conversations::Query::EncryptedWords {
            resource: self.room(),
            after: 0,
            limit: 100,
        };
        let answered = (self.chain).query_as(signed(LAPTOP), conversations::PROGRAM, &asked);
        let conversations::Reply::EncryptedWords(words) = answered.unwrap() else {
            panic!("conversations answers the words of a talk");
        };
        let said = words?.read().unwrap().said.into_iter();
        Some(said.map(|word| word.words).collect())
    }

    fn listed(&self) -> Vec<Listed> {
        block_on(self.ada.person().unwrap().conversations()).unwrap()
    }
}

/// The two write the same name each in its own words, since what says an agent's words links no key code.
#[test]
fn an_agents_words_are_bound_to_the_name_the_keys_of_its_network_are() {
    for chain in [
        "duckpond-725bcad1",
        "harborlight-fafd4f3a#0a1b2c3d",
        "testnet",
    ] {
        assert_eq!(sealed_words::network(chain), mls_keys::network(chain));
    }
}

#[test]
fn a_person_and_an_agent_talk_and_the_network_reads_nothing_of_it() {
    let talk = with_helper();
    talk.says(DOCTOR);
    talk.answers("answer-1", NOTED);
    talk.says("Make it 4");
    assert_eq!(talk.reads(), words([DOCTOR, NOTED, "Make it 4"]));
    let kept = talk.kept().unwrap();
    assert_eq!(kept.len(), 3);
    for words in kept {
        let Kept::Sealed(words) = words else {
            panic!("{words:?}");
        };
        assert!(sealed_words::is_sealed(&words), "{words}");
    }
    for secret in [DOCTOR, NOTED] {
        assert!(!shows(&talk.chain, secret.as_bytes()), "{secret}");
    }
    let person = talk.ada.person().unwrap();
    let in_a_thread = block_on(person.post(&talk.helper, "And bring the map", &[], Some(1)));
    assert!(matches!(
        in_a_thread,
        Err(Stop::Unsent(Unsent::TakesNoThreads))
    ));
}

#[test]
fn a_conversation_with_an_agent_is_listed_as_what_it_is() {
    let talk = with_helper();
    let open = chat::Op::CreateDmChannel {
        counterpart: talk.helper.parse().unwrap(),
        name: "Helper".into(),
    };
    (talk.chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    let helper = |is_sealed| Listed {
        id: talk.channel(),
        name: "Helper".into(),
        is_sealed,
    };
    assert_eq!(talk.listed(), [helper(false)]);
    talk.says(DOCTOR);
    assert_eq!(talk.listed(), [helper(true)]);

    let talk = with_helper();
    runs(|runs| runs.from_before = true);
    (talk.chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    assert_eq!(talk.listed(), []);
}

#[test]
fn nothing_is_said_or_opened_in_the_clear_where_the_agent_answers_nothing_encrypted() {
    let talk = with_helper();
    runs(|runs| runs.from_before = true);
    let told = talk.ada.post(&talk.helper, DOCTOR);
    assert!(matches!(told, Err(Stop::NotEncrypted(_))));
    let looked = talk.ada.read(&talk.helper);
    assert!(matches!(looked, Err(Stop::NoSuchConversation(_))));
}

#[test]
fn a_room_from_before_it_could_be_encrypted_is_from_its_next_message_on() {
    let talk = with_helper();
    runs(|runs| runs.from_before = true);
    let open = chat::Op::CreateDmChannel {
        counterpart: talk.helper.parse().unwrap(),
        name: "Helper".into(),
    };
    (talk.chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    let post = conversations::Op::PostText {
        at: conversations_contract::Address::of(talk.room()),
        message_id: "open-1".into(),
        text: "Hello".into(),
    };
    (talk
        .chain
        .submit(signed(LAPTOP), conversations::PROGRAM, &post))
    .unwrap();
    runs(|runs| runs.from_before = false);
    talk.says(DOCTOR);
    assert_eq!(talk.reads(), words(["Hello", DOCTOR]));
    let kept = talk.kept().unwrap();
    assert!(matches!(&kept[..], [Kept::Clear(open), Kept::Sealed(_)] if open == "Hello"));
}

#[test]
fn another_computer_of_the_persons_reads_the_talk_and_goes_on_with_it() {
    let talk = with_helper();
    talk.says(DOCTOR);
    talk.answers("answer-1", NOTED);
    joins(&talk.chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&talk.chain, PHONE);
    assert_eq!(
        phone.read(&talk.helper).unwrap(),
        [Said::Unopened, Said::Unopened]
    );
    talk.reads();
    assert_eq!(phone.read(&talk.helper).unwrap(), words([DOCTOR, NOTED]));
    phone.post(&talk.helper, "Make it 4").unwrap();
    assert_eq!(talk.reads(), words([DOCTOR, NOTED, "Make it 4"]));
}

#[test]
fn a_computer_without_the_key_says_so_of_the_notes_and_gives_no_reason_it_cannot_read() {
    let talk = with_helper();
    talk.says(DOCTOR);
    let noted = talk.encrypted("7/notes", r#"{"text":"Doctor, Friday at 3"}"#);
    let why = talk.encrypted("7/answer-1", STOPPED);
    runs(|runs| {
        runs.notes = Some(noted);
        runs.stopped = Some(NotAnswered::Failed(why));
    });
    joins(&talk.chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&talk.chain, PHONE);
    let notes = || block_on(phone.person().unwrap().notes(&talk.helper));
    let stopped = || {
        let read = block_on(phone.person().unwrap().read(&talk.helper, &NEWEST));
        read.unwrap().stopped
    };
    assert!(matches!(notes(), Err(Stop::LacksAKey(_))));
    assert_eq!(stopped(), Some(NotAnswered::Failed(String::new())));
    talk.reads();
    assert_eq!(notes().unwrap().as_deref(), Some("Doctor, Friday at 3"));
    assert_eq!(stopped(), Some(NotAnswered::Failed(STOPPED.into())));
}

#[test]
fn a_file_to_an_agent_is_fetched_by_the_persons_own_computers_and_named_to_nobody() {
    let talk = with_helper();
    let files: [(&str, &[u8]); 1] = [("the referral.txt", REFERRAL)];
    talk.ada.sends(&talk.helper, "", &files).unwrap();
    joins(&talk.chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&talk.chain, PHONE);
    phone.read(&talk.helper).unwrap();
    talk.reads();
    for computer in [&talk.ada, &phone] {
        let line = computer.lines(&talk.helper).unwrap().remove(0);
        assert_eq!(line.said, Said::Words(String::new()));
        assert_eq!(line.files[0].name, "the referral.txt");
        let fetched = computer.fetch(&talk.helper, line.seq, 1).unwrap();
        assert_eq!(fetched, REFERRAL);
    }
    assert_eq!(chunks(&talk.chain).len(), 1);
    let secrets: [&[u8]; 2] = [REFERRAL, b"the referral"];
    for secret in secrets {
        assert!(!shows(&talk.chain, secret), "{}", secret.escape_ascii());
    }
}

#[test]
fn a_post_to_an_agent_whose_answer_was_lost_is_looked_for() {
    let mut talk = with_helper();
    talk.ada.loses = Loses::TheAnswerTo(Sends::Words);
    talk.says(DOCTOR);
    talk.ada.loses = Loses::TheOp(Sends::Words);
    let lost = talk.ada.post(&talk.helper, "Make it 4");
    assert!(matches!(lost, Err(Stop::MayHaveGone(_))));
    talk.ada.loses = Loses::Nothing;
    talk.says("Make it 4");
    assert_eq!(talk.reads(), words([DOCTOR, "Make it 4"]));
}

#[test]
fn an_agent_goes_on_under_the_key_that_the_persons_devices_have_now() {
    let talk = with_helper();
    joins(&talk.chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&talk.chain, PHONE);
    talk.says(DOCTOR);
    phone.read(&talk.helper).unwrap();
    talk.reads();
    phone.read(&talk.helper).unwrap();
    leaves(&talk.chain, PHONE);
    talk.reads();
    a_moved_key_is_heard_of(&talk.chain);
    talk.says("Make it 4");
    talk.answers("answer-1", NOTED);
    assert_eq!(talk.reads(), words([DOCTOR, "Make it 4", NOTED]));
    let version = |words: &Kept| match words {
        Kept::Sealed(words) => {
            sealed_words::parts(words)[0]
                .sealed
                .clone()
                .unwrap()
                .version
        }
        words => panic!("{words:?}"),
    };
    let versions: Vec<u32> = talk.kept().unwrap().iter().map(version).collect();
    assert_eq!(versions, [1, 2, 2], "a phone taken off reads no further");
}

#[test]
fn an_agent_that_failed_to_answer_is_asked_again_and_says_why_it_failed() {
    let talk = with_helper();
    talk.says(DOCTOR);
    assert_eq!(talk.why_it_stopped(), None, "it is at work");
    runs(|runs| runs.stopped = Some(NotAnswered::Failed(STOPPED.into())));
    let failed = NotAnswered::Failed(STOPPED.into());
    assert_eq!(talk.why_it_stopped(), Some(failed));
    block_on(talk.ada.person().unwrap().asks_again(&talk.helper)).unwrap();
    assert_eq!(talk.why_it_stopped(), None);
    assert_eq!(runs(|runs| runs.asked_again.clone()), [talk.channel()]);
}

#[test]
fn what_an_agent_noted_is_read_and_cleared_by_its_person() {
    let talk = with_helper();
    talk.says(DOCTOR);
    assert_eq!(talk.notes(), None);
    let noted = talk.encrypted("7/notes", r#"{"text":"Doctor, Friday at 3"}"#);
    runs(|runs| runs.notes = Some(noted));
    assert_eq!(talk.notes().as_deref(), Some("Doctor, Friday at 3"));
    block_on(talk.ada.person().unwrap().clears_notes(&talk.helper)).unwrap();
    assert_eq!(talk.notes(), None);
    let with_bo = block_on(talk.ada.person().unwrap().notes("2"));
    assert!(matches!(with_bo, Err(Stop::NoAgentIn(_))));
}
