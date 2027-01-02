//! A talk whose words an app of the person's told this computer: kept for the run that answers by them and
//! for nobody else, answered round after round with no app there, each answer encrypted here under the key
//! the talk has now, and let go of once the chain says so or a round holds words it was not told, with every
//! file they came by. What the person says meanwhile is told beside them, for the next round. What an agent
//! looks up in such a talk is asked by this node alone and goes the same way.
use abi::role::halo::http::Response;
use abi::role::halo::{Arrived, QueryAsk, QueryAt, StreamId};
use contract::feed::{self, Hearing};
use contract::talk::{self, Due, Now, Own, OwnAsk, Talk, Telling, Text, Told};
use contract::{Query, Reply};
use encryption_role::{KEY_BEHIND, Key, Public, Resource, Sealed};
use model_wire::{Message, UserBlock};
use program::lane_follow::{self, Followed, LANE_FOLLOW};
use sealed_asks_trait::{LookedUp, Lookup, LookupSaid, LookupStep};
use sealed_words::feed::{self as sealed_feed, Begun, Frames};
use sealed_words::{Holds, Part, held, open, parts};
use thing_keys::ThingKey;

use super::*;
use crate::holding;

const STREAM: StreamId = 9;
const APP: &[u8] = b"an app's key";
const KEEPS_KEYS: &str = "acme/keys";
const SAID: &str = "I see the doctor at 3";
const NUMBER: &str = "Dr. Kim: 02-555-0100";
/// The block that says this computer was told the talk, and the one its runs read at here.
const SINCE: u64 = 5;
const NOW_AT: u64 = 10;
const AT: Hearing = Hearing {
    call: 1,
    turn: 1,
    since: 4,
};

/// What an app, the chain and this computer's own secrets say to the runs of a talk.
pub(super) struct Talks {
    asks: VecDeque<Vec<u8>>,
    is_admitted: bool,
    kept: BTreeMap<String, Vec<u8>>,
    /// What this computer has to answer, each time it asks. After the last it has the words no more.
    due: VecDeque<Vec<Due>>,
    /// The keys of what it was told, which the chain names each time.
    files: Vec<Vec<u8>>,
    /// The key of what it is told just before it says that it has nothing of the talk.
    comes_late: Option<Vec<u8>>,
    /// The byte that all it draws next is made of.
    draws: u8,
    asked_at: Vec<u64>,
    finds: fn(LookupStep) -> Result<LookupSaid, Error>,
    queried: Vec<QueryAsk>,
}

fn nothing_there(_: LookupStep) -> Result<LookupSaid, Error> {
    Err(Error::new(code::NOT_FOUND, SAID))
}

/// A signature in these tests is all that it is made of.
fn signs(key: &[u8], namespace: &[u8], message: &[u8]) -> Vec<u8> {
    [key, namespace, message].concat()
}

pub(super) fn verifies(
    _: Scheme,
    key: &[u8],
    namespace: &[u8],
    message: &[u8],
    signature: &[u8],
) -> bool {
    signature == signs(key, namespace, message)
}

/// What this program sealed to its own computer, which stands open in these tests.
fn unsealed(sealed: &[u8]) -> Result<Vec<u8>, Error> {
    let opened = abi::decode::<(String, Vec<u8>)>(sealed);
    let opened = opened.map_err(|_| Error::new(code::INVALID_INPUT, "it does not open"))?;
    assert_eq!(opened.0, contract::PROGRAM);
    Ok(opened.1)
}

impl Talks {
    fn new() -> Talks {
        Talks {
            asks: VecDeque::new(),
            is_admitted: true,
            kept: BTreeMap::new(),
            due: VecDeque::new(),
            files: Vec::new(),
            comes_late: None,
            draws: 9,
            asked_at: Vec::new(),
            finds: nothing_there,
            queried: Vec::new(),
        }
    }

    fn secret(&mut self, asked: SecretAsk) -> Option<Result<Vec<u8>, Error>> {
        let answer = match asked {
            SecretAsk::Get { name } if name == crate::accounts::ACCOUNTS => return None,
            SecretAsk::Get { name } => abi::encode(&self.kept.get(&name)),
            SecretAsk::Put { name, value } => {
                self.kept.insert(name, value);
                Vec::new()
            }
            SecretAsk::Remove { name } => {
                self.kept.remove(&name);
                Vec::new()
            }
            SecretAsk::Seal { plain, .. } => abi::encode(&plain),
            SecretAsk::Open { sealed } => {
                return Some(unsealed(&sealed).map(|opened| abi::encode(&opened)));
            }
            SecretAsk::Random { len } => {
                self.draws = self.draws.wrapping_add(1);
                abi::encode(&vec![self.draws; usize::from(len)])
            }
            other => panic!("a talk asks no such secret: {other:?}"),
        };
        Some(Ok(answer))
    }

    fn chain_says(&mut self, (call, attempt): (&Call, &Attempt), asked: &QueryAt) -> Reply {
        match abi::decode(&asked.query).unwrap() {
            Query::MayTell {
                call: of,
                turn,
                node,
                key,
            } => {
                let told = (of, turn, node.as_slice(), key.as_slice(), asked.height);
                assert_eq!(told, (AT.call, AT.turn, NODE.as_slice(), APP, AT.since));
                Reply::MayTell(self.is_admitted.then(|| Telling {
                    scheme: Scheme::Ed25519,
                    call: call.clone(),
                    attempt: attempt.clone(),
                }))
            }
            Query::OwnDue {
                node,
                agent,
                talk,
                since,
            } => {
                assert_eq!((node.as_slice(), since), (NODE.as_slice(), SINCE));
                assert_eq!((agent, talk), talk::called(&own()));
                self.asked_at.push(asked.height);
                Reply::OwnDue(Now {
                    due: self.due.pop_front(),
                    files: self.files.clone(),
                })
            }
            other => panic!("{other:?}"),
        }
    }

    /// As the chain does, which names every file until all that it names are removed.
    pub(super) fn hears_that_landed(&mut self, op: &Op) {
        match op {
            Op::OwnTold { key, .. } => self.files.push(key.clone()),
            Op::OwnForgotten { files, .. } => {
                self.files.extend(self.comes_late.take());
                if self.files.len() as u64 == *files {
                    self.files.clear();
                }
            }
            _ => (),
        }
    }

    /// What the node answers a run of a talk. None where it answers as of any other call.
    pub(super) fn answered(
        &mut self,
        on: (&Call, &Attempt),
        asked: &Called,
    ) -> Option<Result<Vec<u8>, Error>> {
        match asked.target.as_str() {
            halo::SECRETS => self.secret(abi::decode(&asked.payload).unwrap()),
            halo::QUERY_AT => {
                let said = self.chain_says(on, &abi::decode(&asked.payload).unwrap());
                Some(Ok(abi::encode(&said)))
            }
            halo::QUERY => {
                let ask: QueryAsk = abi::decode(&asked.payload).unwrap();
                let step = abi::decode::<(String, LookupStep)>(&ask.query[2..]);
                self.queried.push(ask);
                Some((self.finds)(step.unwrap().1).map(|said| abi::encode(&said)))
            }
            halo::LANE => match abi::decode(&asked.payload).unwrap() {
                LaneAsk::Read { stream: STREAM } => {
                    Some(Ok(self.asks.pop_front().unwrap_or_default()))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

fn own() -> Own {
    Own {
        person: 18,
        agent: 21,
        of: Resource {
            program: "ducktape-industries/chat".into(),
            kind: "room".into(),
            id: "dm-18-21".into(),
        },
        item: "21/7/1".into(),
        talk: "7".into(),
        readable: Vec::new(),
    }
}

fn said() -> Text {
    Text::new("18/m-1", [3; 32], SAID.as_bytes())
}

/// `text` as it stands on the network.
fn token(text: &Text) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let sealed = Some(Sealed {
        version: 1,
        bytes: vec![0; 50],
    });
    Part { sealed, ..blank }.token()
}

fn told() -> Told {
    Told {
        texts: vec![said()],
        gone: Vec::new(),
    }
}

fn brings_upto(told: &Told, upto: Option<u64>) -> Talk {
    let told = abi::encode(&(contract::PROGRAM.to_owned(), abi::encode(told)));
    Talk::Brings { at: AT, told, upto }
}

fn brings(told: &Told) -> Talk {
    brings_upto(told, None)
}

fn signed(talk: &Talk) -> Followed {
    let ask = abi::encode(talk);
    let network = MockHost::env(contract::PROGRAM).chain_id;
    let words = lane_follow::statement(&network, &talk::lane(contract::PROGRAM), &NODE, &ask);
    Followed {
        ask,
        key: APP.to_vec(),
        signature: signs(APP, LANE_FOLLOW.as_bytes(), &words),
    }
}

/// The key of one version of the place the talk is in, which the person's devices have and no computer.
fn thing_key(version: u32) -> ThingKey {
    ThingKey::new([u8::try_from(version).unwrap(); 32])
}

fn key(version: u32, is_current: bool) -> Key {
    Key {
        version,
        is_current,
        bound_to: KEEPS_KEYS.into(),
        public: Some(Public {
            scheme: thing_keys::SCHEME.to_owned(),
            key: thing_key(version).public(),
        }),
    }
}

fn decrypted(item: &str, sealed: &Sealed) -> Vec<u8> {
    let chain = MockHost::env(contract::PROGRAM).chain_id;
    let network = sealed_words::network(&String::from_utf8_lossy(&chain));
    let Resource { kind, id, .. } = own().of;
    let at = thing_keys::At {
        network: network.as_bytes(),
        bound_to: KEEPS_KEYS,
        kind: &kind,
        id: &id,
        version: sealed.version,
    };
    let key = thing_key(sealed.version);
    key.decrypt(&at, item, &sealed.bytes).unwrap()
}

/// `text` as a device of the person's reads it.
fn read(text: &str) -> String {
    let read = parts(text).into_iter().map(|part| Text {
        bytes: decrypted(&part.item, part.sealed.as_ref().unwrap()),
        item: part.item,
    });
    open(text, &held(&read.collect::<Vec<_>>()))
}

fn asks(says: String) -> Vec<u8> {
    let blocks = vec![UserBlock::Text { text: says }];
    let request = model_wire::Request {
        model: "gpt-test".into(),
        messages: vec![Message::User { blocks }],
        ..model_wire::Request::default()
    };
    serde_json::to_vec(&request).unwrap()
}

fn owned(node: &mut Node, looks_up: Option<Lookup>) {
    let ask: Ask = abi::decode(&node.call.ask).unwrap();
    let own = Later(Some(OwnAsk {
        own: own(),
        looks_up,
    }));
    node.call.ask = abi::encode(&Ask { own, ..ask });
    node.call.delivery = Delivery::Whole;
}

fn says_hello() -> Vec<Value> {
    let ends = forming::completed(&[forming::message("Hello")]);
    [forming::words(), vec![ends]].concat()
}

/// A turn that asks what the person said, encrypted, and is answered "Hello", as each after it is.
fn a_round() -> Node {
    let mut node = Node::streaming(&[says_hello(), says_hello()].concat(), Vec::new());
    node.blobs.insert(BODY, asks(token(&said())));
    owned(&mut node, None);
    node
}

fn opened() -> Event {
    Event::Lane {
        lane: talk::lane(contract::PROGRAM),
        arrived: Arrived::Opened {
            stream: STREAM,
            from: Vec::new(),
            meta: Vec::new(),
        },
    }
}

/// The row that says this computer has the words of the talk, and the one that names the files they came by.
fn rows() -> [(Vec<u8>, Vec<u8>); 2] {
    let called = talk::called(&own());
    let has_them = model::TOLD_ON.key(&(NODE.to_vec(), called.clone()));
    let files = model::FILES.key(&(NODE.to_vec(), called, SINCE));
    [
        (has_them, abi::encode(&SINCE)),
        (files, abi::encode(&vec![b"a key".to_vec()])),
    ]
}

/// The block that says this computer has the words it was told.
fn begins() -> Event {
    let writes = rows().into_iter();
    Event::Changed {
        id: holding::FOLLOWED,
        since: SINCE - 1,
        height: SINCE,
        writes: writes.map(|(key, row)| (key, Some(row))).collect(),
    }
}

impl Node {
    fn talks(&mut self) -> &mut Talks {
        self.talks.get_or_insert_with(Talks::new)
    }

    /// What lands of `followed`, which an app asks over the lane and is told nothing back.
    fn hears(&mut self, followed: &Followed) -> Vec<Op> {
        self.talks().asks.push_back(abi::encode(followed));
        self.lane.clear();
        self.runs(&opened()).unwrap();
        assert_eq!(self.lane, [LaneAsk::Finish { stream: STREAM }]);
        std::mem::take(&mut self.landed)
    }

    fn told_upto(&mut self, told: &Told, says: Option<u64>) {
        let landed = self.hears(&signed(&brings_upto(told, says)));
        let [Op::OwnTold { attempt, upto, .. }] = landed.as_slice() else {
            panic!("{landed:?}")
        };
        assert_eq!((attempt, *upto), (&self.attempt, says));
    }

    fn told(&mut self, told: &Told) {
        self.told_upto(told, None);
    }

    fn has_nothing_of_it(&mut self) -> bool {
        self.talks().kept.is_empty() & self.talks().files.is_empty()
    }

    fn due(&self) -> Due {
        Due {
            call: self.call.clone(),
            attempt: self.attempt.clone(),
            under: Some(key(1, true)),
        }
    }

    /// The round after the first, which asks what stands in `says`.
    fn due_after(&mut self, says: String) -> Due {
        const NEXT: BlobId = BlobId::Sha256([2; 32]);
        self.blobs.insert(NEXT, asks(says));
        let ask: Ask = abi::decode(&self.call.ask).unwrap();
        let Due {
            mut call,
            mut attempt,
            under,
        } = self.due();
        (call.id, attempt.call) = (2, 2);
        call.ask = abi::encode(&Ask {
            body: vec![NEXT],
            ..ask
        });
        Due {
            call,
            attempt,
            under,
        }
    }

    /// What lands once `event` is here, with `due` to answer.
    fn takes_up(&mut self, event: &Event, due: Vec<Vec<Due>>) -> Vec<Op> {
        let talks = self.talks();
        talks.due = due.into();
        talks.asked_at.clear();
        self.lane.clear();
        self.runs(event).unwrap();
        std::mem::take(&mut self.landed)
    }

    /// What lands once `told` is told, with `due` to answer, before this computer lets go of the talk.
    fn goes_on(&mut self, told: &Told, due: Vec<Vec<Due>>) -> Vec<Op> {
        self.told(told);
        let mut landed = self.takes_up(&begins(), due);
        assert_eq!(landed.pop(), Some(lets_go(1)));
        assert!(self.has_nothing_of_it());
        landed
    }

    fn times(&self, target: &str) -> usize {
        let asked = self.asked.iter();
        asked.filter(|asked| *asked == target).count()
    }

    fn sent(&self) -> String {
        String::from_utf8_lossy(&self.sent).into_owned()
    }

    /// What the feed of the first round says to a device of the person's.
    fn heard(&self) -> String {
        let mut frames = Frames::default();
        let mut whole = Vec::new();
        for say in &self.lane {
            let LaneAsk::Say { feed, bytes } = say else {
                panic!("{say:?}")
            };
            assert_eq!(*feed, feed::named(AT.call, AT.turn));
            whole.extend(frames.read(bytes));
        }
        let Begun { item, key } = Begun::read(&whole.remove(0)).unwrap();
        assert_eq!(item, "21/7/1/heard");
        let key = decrypted(&item, &key).try_into().unwrap();
        let mut hearing = sealed_feed::Hearing::by(key);
        let said = whole.iter().flat_map(|frame| hearing.read(frame).unwrap());
        String::from_utf8(said.collect()).unwrap()
    }
}

/// This computer says that it has the words no more and removed so many files.
fn lets_go(files: u64) -> Op {
    let (agent, talk) = talk::called(&own());
    Op::OwnForgotten {
        agent,
        talk,
        since: SINCE,
        files,
    }
}

fn answer(op: &Op) -> &Answer {
    match op {
        Op::Report {
            report: Report::Answer(answer, _),
            ..
        } => answer,
        other => panic!("{other:?}"),
    }
}

/// The words of an answer as it landed.
fn body(op: &Op) -> String {
    let Answer::Output(output) = answer(op) else {
        panic!("{op:?}")
    };
    let response: Response = abi::decode(output).unwrap();
    assert_eq!(response.status, 200);
    String::from_utf8(response.body).unwrap()
}

/// Why the one round there was failed.
fn failed(landed: &[Op]) -> &str {
    let [landed] = landed else {
        panic!("{landed:?}")
    };
    match answer(landed) {
        Answer::Failed(why) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_an_app_tells_waits_encrypted_for_the_run_that_answers_and_asks_no_model_yet() {
    let mut node = a_round();
    node.told(&told());
    let kept: Vec<Vec<u8>> = node.talks().kept.values().cloned().collect();
    let [kept] = kept.as_slice() else {
        panic!("{} files", kept.len())
    };
    assert!(!String::from_utf8_lossy(kept).contains(SAID));
    assert_eq!(node.times(halo::HTTP_WHILE), 0);
}

#[test]
fn a_talk_is_answered_with_no_app_there_and_lands_as_the_persons_devices_read_it() {
    let mut node = a_round();
    let due = node.due();
    let landed = node.goes_on(&told(), vec![vec![due]]);
    let sent = node.sent();
    assert!(sent.contains(SAID) & !sent.contains("[[sealed"), "{sent}");
    let [landed] = landed.as_slice() else {
        panic!("{landed:?}")
    };
    let body = body(landed);
    assert!(!body.contains("Hello"), "{body}");
    assert!(read(&body).contains("Hello"));
    let [part] = parts(&body).try_into().unwrap();
    let [_, notice] = part.encrypted().unwrap().try_into().unwrap();
    assert!(decrypted("21/7/1/0/notice", notice).ends_with(b"Hello"));
    assert!(node.heard().contains("Hel"), "{}", node.heard());
}

#[test]
fn a_round_after_is_answered_by_what_the_ones_before_said() {
    let mut node = a_round();
    let due = node.due();
    let first = body(&node.goes_on(&told(), vec![vec![due]])[0]);
    let [answered] = parts(&first).try_into().unwrap();

    let mut node = a_round();
    let due = node.due();
    let after = node.due_after(format!("{}{}", token(&said()), answered.token()));
    let landed = node.goes_on(&told(), vec![vec![due], vec![after]]);
    assert_eq!(landed.len(), 2);
    let sent = node.sent();
    assert!(sent.contains(&format!("{SAID}Hello")), "{sent}");
}

#[test]
fn a_computer_asks_at_each_block_what_is_due_and_answers_each_attempt_once() {
    let mut node = a_round();
    let due = node.due();
    let asked = vec![Vec::new(), vec![due.clone()], vec![due], Vec::new()];
    assert_eq!(node.goes_on(&told(), asked).len(), 1);
    let after = NOW_AT + 1;
    let asked_at = [SINCE, after, NOW_AT, after, after, NOW_AT, NOW_AT];
    assert_eq!(node.talks().asked_at, asked_at);
    assert_eq!(node.times(halo::HTTP_WHILE), 1);
}

#[test]
fn a_round_with_words_nobody_told_here_is_given_back_to_be_told_whole() {
    let written_after = Text::new("18/m-2", [4; 32], NUMBER.as_bytes());
    let mut node = a_round();
    let due = node.due_after(token(&said()) + &token(&written_after));
    let landed = node.goes_on(&told(), vec![vec![due.clone()], vec![due]]);
    assert_eq!(landed, []);
    assert_eq!(node.times(halo::HTTP_WHILE), 0);
}

#[test]
fn words_that_open_on_no_device_any_more_are_asked_for_no_further() {
    let mut node = a_round();
    let due = node.due();
    let gone = Told {
        texts: Vec::new(),
        gone: vec![said().check().unwrap()],
    };
    assert_eq!(node.goes_on(&gone, vec![vec![due]]).len(), 1);
    let sent = node.sent();
    assert!(sent.contains("could not be decrypted"), "{sent}");
}

#[test]
fn an_answer_whose_key_was_the_last_one_waits_for_the_next_and_the_model_is_asked_once() {
    let under = |under: Option<Key>, node: &Node| Due {
        under,
        ..node.due()
    };
    let behind = || {
        let mut node = a_round();
        node.told(&told());
        node.refusal = Error::new(KEY_BEHIND, "the room has a newer key");
        node.refuses = Some(0);
        (node, begins())
    };
    let (mut node, event) = behind();
    let first = node.due();
    let being_made = under(Some(key(1, false)), &node);
    let made = under(Some(key(2, true)), &node);
    let landed = node.takes_up(
        &event,
        vec![vec![first.clone()], vec![being_made], vec![made]],
    );
    let [landed, _] = landed.as_slice() else {
        panic!("{landed:?}")
    };
    let [part] = parts(&body(landed)).try_into().unwrap();
    assert_eq!(part.sealed.as_ref().unwrap().version, 2);
    assert!(read(&body(landed)).contains("Hello"));
    assert_eq!(node.times(halo::HTTP_WHILE), 1);

    let (mut node, event) = behind();
    let landed = node.takes_up(&event, vec![vec![first], Vec::new()]);
    assert_eq!(landed, [lets_go(1)]);
}

#[test]
fn an_answer_nobody_can_encrypt_fails_and_the_model_is_asked_nothing() {
    let newer = Key {
        public: Some(Public {
            scheme: "a-newer-one".to_owned(),
            key: Vec::new(),
        }),
        ..key(1, true)
    };
    for under in [None, Some(key(0, false)), Some(newer)] {
        let mut node = a_round();
        let due = Due {
            under,
            ..node.due()
        };
        failed(&node.goes_on(&told(), vec![vec![due]]));
        assert_eq!(node.times(halo::HTTP_WHILE), 0);
    }
}

/// What `rows` say as this computer starts, or as the code it runs is another.
fn seeded(rows: &[(Vec<u8>, Vec<u8>)], after: Seeding) -> Event {
    Event::Seeded {
        id: holding::FOLLOWED,
        since: SINCE,
        height: NOW_AT,
        entries: rows.to_vec(),
        after,
    }
}

/// A computer whose run took the words the talk began with, and that was told more since.
fn took_the_first_of_two() -> Node {
    let mut node = a_round();
    node.told(&told());
    node.talks().kept.clear();
    node.told_upto(&told_since(), Some(1));
    node
}

#[test]
fn words_a_restart_took_with_it_are_let_go_of_before_what_was_to_be_answered_by_them_is_lost() {
    let mut node = took_the_first_of_two();
    let due = || vec![vec![a_round().due()]; 2];
    let has_them = node.takes_up(&seeded(&rows(), Seeding::Cut), due());
    assert_eq!(has_them, [], "the run of the code before goes on");
    assert_eq!(node.talks().kept.len(), 1);

    let landed = node.takes_up(&seeded(&rows(), Seeding::Load), due());
    let [first, lost] = landed.as_slice() else {
        panic!("{landed:?}")
    };
    assert_eq!(*first, lets_go(2));
    assert_eq!(*answer(lost), Answer::Lost(RESTARTED.into()));
    assert!(node.has_nothing_of_it());
}

#[test]
fn words_nobody_took_before_a_restart_are_answered_by_after_it() {
    let mut node = a_round();
    node.told(&told());
    let due = node.due();
    let landed = node.takes_up(&seeded(&rows(), Seeding::Load), vec![vec![due]]);
    assert!(read(&body(&landed[0])).contains("Hello"));
    assert!(node.has_nothing_of_it());
}

#[test]
fn a_file_of_a_talk_that_ended_while_this_computer_was_off_is_removed_as_it_starts() {
    let [_, files] = rows();
    let mut node = took_the_first_of_two();
    let landed = node.takes_up(&seeded(&[files], Seeding::Load), Vec::new());
    assert_eq!(landed, [lets_go(2)]);
    assert!(node.has_nothing_of_it());
}

#[test]
fn what_is_told_while_this_computer_lets_go_is_removed_too() {
    let mut node = a_round();
    node.told(&told());
    node.told_upto(&told_since(), Some(1));
    node.talks().comes_late = node.talks().files.pop();
    let landed = node.takes_up(&begins(), Vec::new());
    assert_eq!(landed, [lets_go(1), lets_go(2)]);
    assert!(node.has_nothing_of_it());
}

#[test]
fn a_talk_whose_run_broke_is_let_go_of_with_why() {
    let mut node = a_round();
    node.told(&told());
    let Event::Changed { writes, .. } = begins() else {
        panic!("a block's writes")
    };
    let broke = Event::Unanswered {
        id: holding::FOLLOWED,
        height: NOW_AT,
        since: SINCE,
        writes,
        why: "out of memory".into(),
    };
    let due = node.due();
    let landed = node.takes_up(&broke, vec![vec![due]]);
    let (first, rest) = landed.split_first().unwrap();
    assert_eq!(*first, lets_go(1));
    assert_eq!(failed(rest), "out of memory");
    assert!(node.has_nothing_of_it());
}

#[test]
fn a_round_the_chain_ended_meanwhile_is_answered_by_nobody() {
    let mut node = a_round();
    node.over_after = Some(1);
    let due = node.due();
    assert_eq!(node.goes_on(&told(), vec![vec![due]]), []);
    assert_eq!(node.times(halo::HTTP_WHILE), 1);
}

#[test]
fn what_a_second_app_tells_goes_again_and_the_round_goes_on() {
    let mut node = a_round();
    node.refuses = Some(0);
    assert_eq!(node.hears(&signed(&brings(&told()))), []);
    assert_eq!(node.talks().kept, BTreeMap::new());

    node.refusal = Error::new(code::UNAUTHORIZED, "this computer may not");
    node.refuses = Some(0);
    let landed = node.hears(&signed(&brings(&told())));
    assert_eq!(failed(&landed), "this computer may not");
    assert_eq!(node.talks().kept, BTreeMap::new());
}

#[test]
fn an_app_that_is_not_the_persons_or_whose_ask_is_not_signed_tells_nothing() {
    let mut not_theirs = a_round();
    not_theirs.talks().is_admitted = false;
    assert_eq!(not_theirs.hears(&signed(&brings(&told()))), []);
    let unsigned = Followed {
        ask: abi::encode(&Talk::CannotTell { at: AT }),
        ..signed(&brings(&told()))
    };
    assert_eq!(a_round().hears(&unsigned), []);
}

#[test]
fn a_round_whose_words_can_not_be_told_fails_on_the_chain() {
    let mut node = a_round();
    let landed = node.hears(&signed(&Talk::CannotTell { at: AT }));
    assert!(failed(&landed).contains("ask again"));

    let mut node = a_round();
    node.grants = Vec::new();
    let landed = node.hears(&signed(&brings(&told())));
    assert!(failed(&landed).contains("Computers screen"));
    assert_eq!(node.talks().kept, BTreeMap::new());

    let mut node = a_round();
    let told = b"no words".to_vec();
    let upto = None;
    failed(&node.hears(&signed(&Talk::Brings { at: AT, told, upto })));
}

fn said_since() -> Text {
    Text::new("18/m-2", [4; 32], b"make it 4")
}

fn told_since() -> Told {
    Told {
        texts: vec![said_since()],
        gone: Vec::new(),
    }
}

#[test]
fn what_the_person_says_while_a_round_is_answered_is_known_to_the_next_with_no_app_there() {
    let mut node = a_round();
    node.told(&told());
    node.told_upto(&told_since(), Some(1));
    assert_eq!(node.talks().kept.len(), 2);
    let due = node.due();
    let after = node.due_after(token(&said()) + &token(&said_since()));
    let landed = node.takes_up(&begins(), vec![vec![due], vec![after]]);
    let [answered, again, let_go] = landed.as_slice() else {
        panic!("{landed:?}")
    };
    assert!(read(&body(answered)).contains("Hello") & read(&body(again)).contains("Hello"));
    assert!(node.sent().contains("make it 4"));
    assert_eq!(*let_go, lets_go(2));
    assert!(node.has_nothing_of_it());
}

#[test]
fn what_could_not_be_told_beside_fails_no_round() {
    let mut node = a_round();
    node.grants = Vec::new();
    let beside = signed(&brings_upto(&told_since(), Some(1)));
    node.talks().asks.push_back(abi::encode(&beside));
    let refused = node.runs(&opened()).unwrap_err();
    assert!(refused.message.contains("Computers screen"), "{refused:?}");
    assert_eq!(node.landed, []);
}

#[test]
fn why_an_answer_broke_off_is_left_out_since_it_may_repeat_what_was_said() {
    let mut node = a_round();
    node.says = None;
    node.opens = Error::new(code::WRONG_STATE, SAID);
    let due = node.due();
    let landed = node.goes_on(&told(), vec![vec![due]]);
    assert!(!failed(&landed).contains(SAID));
    let [
        Op::Report {
            report: Report::Answer(_, evidence),
            ..
        },
    ] = landed.as_slice()
    else {
        panic!("{landed:?}")
    };
    assert_eq!(evidence.outcome, Use::Unconfirmed);
}

#[test]
fn a_computer_with_no_feeds_answers_all_the_same() {
    let mut node = a_round();
    node.told(&told());
    node.has_feeds = false;
    let due = node.due();
    let landed = node.takes_up(&begins(), vec![vec![due]]);
    assert!(read(&body(&landed[0])).contains("Hello"));
}

fn looks_up(input: String, finds: fn(LookupStep) -> Result<LookupSaid, Error>) -> Node {
    let mut node = Node::holding(vec![keyed()]);
    let asks = vec![4, 2];
    owned(&mut node, Some(Lookup { asks, input }));
    node.talks().finds = finds;
    node
}

/// What a look-up is found to say, and what the asking program was asked for it.
fn found(mut node: Node, told: &Told) -> (String, bool, Vec<QueryAsk>) {
    let due = node.due();
    let landed = node.goes_on(told, vec![vec![due]]);
    assert_eq!(node.times(halo::HTTP_WHILE), 0);
    let [
        Op::Report {
            report: Report::Answer(Answer::Output(output), evidence),
            ..
        },
    ] = landed.as_slice()
    else {
        panic!("{landed:?}")
    };
    assert_eq!(*evidence, Evidence::default(), "no account was used");
    let looked_up: LookedUp = abi::decode(output).unwrap();
    assert_eq!(looked_up.at, NOW_AT);
    let queried = std::mem::take(&mut node.talks().queried);
    (read(&looked_up.found), looked_up.failed, queried)
}

fn finds(text: impl Into<String>) -> Result<LookupSaid, Error> {
    Ok(LookupSaid::Found {
        text: text.into(),
        failed: false,
    })
}

#[test]
fn what_is_looked_up_is_asked_in_the_clear_by_this_node_alone_and_goes_the_way_of_an_answer() {
    let node = looks_up(token(&said()), |_| finds(NUMBER));
    let (said, failed, asked) = found(node, &told());
    assert_eq!((said.as_str(), failed), (NUMBER, false));
    let [asked] = asked.as_slice() else {
        panic!("{asked:?}")
    };
    assert_eq!(asked.program, "harness");
    let begins = abi::encode(&(SAID, LookupStep::Begins));
    assert_eq!(asked.query, [vec![4, 2], begins].concat());
}

#[test]
fn why_nothing_was_found_goes_encrypted_since_it_may_repeat_what_was_asked() {
    let node = looks_up(token(&said()), nothing_there);
    let (says, failed, _) = found(node, &told());
    assert!(failed & says.contains(SAID), "{says}");
    let node = looks_up(token(&said()), |_| finds("a".repeat(BLOCK_BYTES / 4 + 1)));
    let (says, failed, _) = found(node, &told());
    assert!(failed & says.contains("ask for less"), "{says}");
}

/// What takes two reads, one of them refused: the look-up goes on with what became of each.
fn in_two_reads(step: LookupStep) -> Result<LookupSaid, Error> {
    match step {
        LookupStep::Begins => Ok(LookupSaid::Reads {
            reads: vec![b"rooms".to_vec(), b"files".to_vec()],
            so_far: b"begun".to_vec(),
        }),
        LookupStep::Reads(read) if read == b"files" => Err(Error::new(code::TRAP, "out of fuel")),
        LookupStep::Reads(read) => Ok(LookupSaid::Read([read, NUMBER.into()].concat())),
        LookupStep::GoesOn { so_far, read } => {
            assert_eq!(so_far, b"begun");
            let read = read.into_iter().map(|read| match read {
                Ok(answer) => String::from_utf8(answer).unwrap(),
                Err(error) => error.message.to_string(),
            });
            finds(read.collect::<Vec<_>>().join(", "))
        }
    }
}

#[test]
fn a_look_up_that_takes_several_reads_is_asked_each_by_itself() {
    let (says, failed, asked) = found(looks_up(token(&said()), in_two_reads), &told());
    assert_eq!(says, format!("rooms{NUMBER}, out of fuel"));
    assert_eq!((failed, asked.len()), (false, 4));
}

#[test]
fn a_look_up_of_words_nobody_told_here_is_given_back_and_one_of_words_that_are_gone_says_so() {
    let nothing = Told {
        texts: Vec::new(),
        gone: Vec::new(),
    };
    let mut node = looks_up(token(&said()), |_| finds(NUMBER));
    let due = node.due();
    assert_eq!(node.goes_on(&nothing, vec![vec![due]]), []);
    assert_eq!(node.talks().queried, []);

    let gone = Told {
        gone: vec![said().check().unwrap()],
        ..nothing
    };
    let (says, failed, asked) = found(looks_up(token(&said()), |_| finds(NUMBER)), &gone);
    assert!(failed & says.contains("ask it anew"), "{says}");
    assert_eq!(asked, []);
}
