//! A round whose words an app of the person's tells: put into the request here and nowhere else, its answer
//! said to the apps that hear it with each text blank, and landed as this computer made it once an app has
//! encrypted those. What an agent looks up in such a talk is asked by this node alone and goes the same way.
use abi::role::halo::http::Response;
use abi::role::halo::{Arrived, QueryAsk, QueryAt, StreamId};
use contract::feed::{self, Hearing};
use contract::talk::{self, Answered, Landed, Own, OwnAsk, Signed, Talk, Telling, Text, Told};
use contract::{Query, Reply};
use encryption_role::{KEY_BEHIND, Resource, Sealed};
use harness_provider_trait::{LookedUp, Lookup, LookupSaid, LookupStep};
use model_wire::{Message, UserBlock};
use program::lane_follow::{self, Followed, LANE_FOLLOW};
use program::view_sign::{VIEW_SIGN, statement};
use sealed_words::feed::{Begun, Frames, Said};
use sealed_words::{Holds, Part, filled, held, open, parts};

use super::*;

const STREAM: StreamId = 9;
const APP: &[u8] = b"an app's key";
const KEY: [u8; 32] = [5; 32];
const SAID: &str = "I see the doctor at 3";
const NUMBER: &str = "Dr. Kim: 02-555-0100";
const AT: Hearing = Hearing {
    call: 1,
    turn: 1,
    since: 4,
};

/// What an app asks over the lane, as the node it reached has it.
pub(super) struct App {
    asks: VecDeque<Vec<u8>>,
    is_admitted: bool,
    /// Another run says the attempt's feed.
    is_late: bool,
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

impl App {
    fn asking(talk: &Talk) -> App {
        let ask = abi::encode(talk);
        let network = MockHost::env(contract::PROGRAM).chain_id;
        let words = lane_follow::statement(&network, &talk::lane(contract::PROGRAM), &NODE, &ask);
        let followed = Followed {
            ask,
            key: APP.to_vec(),
            signature: signs(APP, LANE_FOLLOW.as_bytes(), &words),
        };
        App {
            asks: [abi::encode(&followed)].into(),
            is_admitted: true,
            is_late: false,
            finds: nothing_there,
            queried: Vec::new(),
        }
    }

    /// What the node answers of an app's ask. None where it answers as of any other call.
    pub(super) fn answered(
        &mut self,
        (call, attempt): (&Call, &Attempt),
        asked: &Called,
    ) -> Option<Result<Vec<u8>, Error>> {
        match asked.target.as_str() {
            halo::SECRETS => match abi::decode(&asked.payload).unwrap() {
                SecretAsk::Open { sealed } => Some(Ok(abi::encode(&sealed))),
                SecretAsk::Random { len } => Some(Ok(abi::encode(&vec![9u8; usize::from(len)]))),
                SecretAsk::Sign { purpose, message } => {
                    let signed = statement(contract::PROGRAM, &purpose, &message);
                    let signature = signs(&NODE, VIEW_SIGN.as_bytes(), &signed);
                    Some(Ok(abi::encode(&signature)))
                }
                _ => None,
            },
            halo::QUERY_AT => {
                let asked: QueryAt = abi::decode(&asked.payload).unwrap();
                let may_tell = Query::MayTell {
                    call: AT.call,
                    turn: AT.turn,
                    node: NODE.to_vec(),
                    key: APP.to_vec(),
                };
                assert_eq!(asked.height, AT.since);
                assert_eq!(abi::decode::<Query>(&asked.query).unwrap(), may_tell);
                let telling = self.is_admitted.then(|| Telling {
                    scheme: Scheme::Ed25519,
                    call: call.clone(),
                    attempt: attempt.clone(),
                });
                Some(Ok(abi::encode(&Reply::MayTell(telling))))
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
                LaneAsk::Say { .. } if self.is_late => {
                    let why = "another run says this feed";
                    Some(Err(Error::new(code::WRONG_STATE, why)))
                }
                _ => None,
            },
            _ => None,
        }
    }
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

fn own() -> Own {
    Own {
        person: 18,
        agent: 21,
        of: Resource {
            program: "ducktape-industries/chat".into(),
            kind: "room".into(),
            id: "dm-18-21".into(),
        },
        item: "21/7".into(),
    }
}

fn said() -> Text {
    Text::new("21/m-1", [3; 32], SAID.as_bytes())
}

fn sealed(byte: u8) -> Sealed {
    Sealed {
        version: 1,
        bytes: vec![byte; 50],
    }
}

/// `text` as it stands on the network.
fn token(text: &Text) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let sealed = Some(sealed(0));
    Part { sealed, ..blank }.token()
}

fn told() -> Told {
    Told {
        key: KEY,
        for_devices: sealed(1),
        texts: vec![said()],
    }
}

fn brings(told: &Told) -> Talk {
    let told = abi::encode(told);
    Talk::Brings { at: AT, told }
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

/// A turn that asks what the person said, encrypted, and is answered "Hello".
fn a_round() -> Node {
    let ends = forming::completed(&[forming::message("Hello")]);
    let says = [forming::words(), vec![ends]].concat();
    let text = token(&said());
    let blocks = vec![UserBlock::Text { text }];
    let mut node = Node::streaming(&says, vec![Message::User { blocks }]);
    owned(&mut node, None);
    node
}

impl Node {
    fn hears(&mut self, app: App) {
        self.lane.clear();
        self.landed.clear();
        self.app = Some(app);
        self.runs(&opened()).unwrap();
    }

    fn told(&mut self) {
        self.hears(App::asking(&brings(&told())));
    }

    /// What the feed this node said holds for whoever has its key, and that its stream was given to it.
    fn heard(&self) -> Vec<Said> {
        let named = feed::named(AT.call, AT.turn);
        let Some((LaneAsk::Hear { feed, stream }, says)) = self.lane.split_first() else {
            panic!("{:?}", self.lane)
        };
        assert_eq!((feed, *stream), (&named, STREAM));
        let mut frames = Frames::default();
        let mut whole = Vec::new();
        for say in says {
            let LaneAsk::Say { feed, bytes } = say else {
                panic!("{say:?}")
            };
            assert_eq!(*feed, named);
            whole.extend(frames.read(bytes));
        }
        let begun = Begun::read(&whole.remove(0)).unwrap();
        assert_eq!(
            (begun.item.as_str(), &begun.key),
            ("21/7/heard", &sealed(1))
        );
        let mut hearing = begun.hears(&KEY);
        let said = whole.iter().map(|frame| hearing.read(frame).unwrap());
        said.collect()
    }

    fn whole(&self) -> Answered {
        match self.heard().pop() {
            Some(Said::Answer(answer)) => abi::decode(&answer).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn becomes(&mut self, signed: &Signed, sealed: Vec<Sealed>) -> Landed {
        self.becomes_of(App::asking(&Talk::Lands {
            at: AT,
            signed: signed.clone(),
            sealed,
        }))
    }

    fn becomes_of(&mut self, app: App) -> Landed {
        self.hears(app);
        let [
            LaneAsk::Write {
                stream: STREAM,
                bytes,
            },
            LaneAsk::Finish { stream: STREAM },
        ] = self.lane.as_slice()
        else {
            panic!("{:?}", self.lane)
        };
        abi::decode(bytes).unwrap()
    }

    /// What the one answer that landed failed with, its stream ended.
    fn failed(&mut self) -> String {
        assert_eq!(self.lane.last(), Some(&LaneAsk::Finish { stream: STREAM }));
        let landed = std::mem::take(&mut self.landed);
        let [
            Op::Report {
                report: Report::Answer(Answer::Failed(why), _),
                ..
            },
        ] = landed.as_slice()
        else {
            panic!("{landed:?}")
        };
        why.clone()
    }
}

fn body(report: &[u8]) -> String {
    let Report::Answer(Answer::Output(output), _) = abi::decode(report).unwrap() else {
        panic!("an answer lands whole")
    };
    let response: Response = abi::decode(&output).unwrap();
    assert_eq!(response.status, 200);
    String::from_utf8(response.body).unwrap()
}

#[test]
fn what_an_app_tells_is_put_in_here_and_the_answer_is_said_blank_and_lands_nowhere_yet() {
    let mut node = a_round();
    node.told();
    let sent = String::from_utf8_lossy(&node.sent).into_owned();
    assert!(sent.contains(SAID) & !sent.contains("[[sealed"), "{sent}");
    assert_eq!(node.landed, []);

    let heard = node.heard();
    let words = heard.iter().filter_map(|said| match said {
        Said::Words(words) => Some(String::from_utf8_lossy(words).into_owned()),
        Said::Answer(_) => None,
    });
    let words: String = words.collect();
    assert!(words.contains("Hel"), "{words}");

    let Answered { signed, texts } = node.whole();
    let blank = body(&signed.report);
    assert!(!blank.contains("Hello"), "{blank}");
    let [part] = parts(&blank).try_into().unwrap();
    assert_eq!((part.item.as_str(), part.sealed), ("21/7/0", None));
    let items: Vec<&str> = texts.iter().map(|text| text.item.as_str()).collect();
    assert_eq!(items, ["21/7/0", "21/7/0/notice"]);
    let filled = filled(&blank, &mut || Some(sealed(2))).unwrap();
    assert!(open(&filled, &held(&texts)).contains("Hello"));
}

#[test]
fn an_answer_lands_as_this_computer_made_it_with_what_an_app_encrypted() {
    let mut node = a_round();
    node.told();
    let Answered { signed, .. } = node.whole();
    let made = vec![sealed(2), sealed(3)];
    assert_eq!(node.becomes(&signed, made.clone()), Landed::Over);
    let [Op::Report { attempt, report }] = node.landed.as_slice() else {
        panic!("{:?}", node.landed)
    };
    assert_eq!(*attempt, node.attempt);
    let [part] = parts(&body(&abi::encode(report))).try_into().unwrap();
    assert_eq!(part.encrypted(), Some(vec![&made[0], &made[1]]));
}

#[test]
fn what_this_computer_did_not_make_or_no_app_encrypted_whole_lands_nothing() {
    let mut node = a_round();
    node.told();
    let Answered { signed, .. } = node.whole();
    let two = vec![sealed(2), sealed(3)];
    let another = Answer::Output(abi::encode(&"another answer"));
    let forged = Signed {
        report: abi::encode(&Report::Answer(another, Evidence::default())),
        ..signed.clone()
    };
    let three = [two.clone(), vec![sealed(4)]].concat();
    let cases = [
        (&forged, two.clone()),
        (&signed, vec![sealed(2)]),
        (&signed, three),
    ];
    for (signed, sealed) in cases {
        let count = sealed.len();
        let landed = node.becomes(signed, sealed);
        assert!(matches!(landed, Landed::Refused(_)), "{count}: {landed:?}");
        assert_eq!(node.landed, []);
    }
    node.attempt.turn = 2;
    let landed = node.becomes(&signed, two);
    assert!(
        matches!(landed, Landed::Refused(_)),
        "of an earlier attempt"
    );
}

#[test]
fn an_app_whose_key_was_the_last_one_is_told_to_encrypt_anew() {
    let mut node = a_round();
    node.told();
    let Answered { signed, .. } = node.whole();
    node.refusal = Error::new(KEY_BEHIND, "the room has a newer key");
    node.refuses = Some(0);
    let made = vec![sealed(2), sealed(3)];
    assert_eq!(node.becomes(&signed, made.clone()), Landed::KeyBehind);
    assert_eq!(node.becomes(&signed, made), Landed::Over);
}

#[test]
fn a_round_the_chain_ended_meanwhile_is_answered_by_nobody() {
    let mut node = a_round();
    node.over_after = Some(1);
    node.told();
    assert!(node.asked.iter().any(|asked| asked == halo::HTTP_WHILE));
    assert_eq!(node.landed, []);
    let is_whole = |said: &Said| matches!(said, Said::Answer(_));
    assert!(!node.heard().iter().any(is_whole));
}

#[test]
fn a_second_app_hears_the_one_answer_there_is_and_the_model_is_asked_once() {
    let mut node = a_round();
    let late = App {
        is_late: true,
        ..App::asking(&brings(&told()))
    };
    node.hears(late);
    let hears = LaneAsk::Hear {
        feed: feed::named(AT.call, AT.turn),
        stream: STREAM,
    };
    assert_eq!(node.lane, [hears]);
    assert_eq!(node.landed, []);
    assert!(!node.asked.iter().any(|asked| asked == halo::HTTP_OPEN));
}

#[test]
fn an_app_that_is_not_the_persons_or_whose_ask_is_not_signed_hears_nothing() {
    let not_theirs = App {
        is_admitted: false,
        ..App::asking(&brings(&told()))
    };
    let mut unsigned = App::asking(&brings(&told()));
    let mut followed: Followed = abi::decode(&unsigned.asks[0]).unwrap();
    followed.ask = abi::encode(&Talk::Broke { at: AT });
    unsigned.asks = [abi::encode(&followed)].into();
    for app in [not_theirs, unsigned] {
        let mut node = a_round();
        node.hears(app);
        assert_eq!(node.lane, [LaneAsk::Finish { stream: STREAM }]);
        assert_eq!(node.landed, []);
    }
}

#[test]
fn an_app_that_gives_up_ends_no_answer_another_apps_words_are_given() {
    let mut node = a_round();
    node.hears(App {
        is_late: true,
        ..App::asking(&Talk::Broke { at: AT })
    });
    assert_eq!(node.landed, []);
    assert_eq!(node.lane, [LaneAsk::Finish { stream: STREAM }]);
}

#[test]
fn a_round_that_can_not_be_answered_fails_on_the_chain_and_leaves_no_app_waiting() {
    let mut node = a_round();
    node.hears(App::asking(&Talk::Broke { at: AT }));
    node.failed();

    let mut node = a_round();
    node.grants = Vec::new();
    node.told();
    let why = node.failed();
    assert!(why.contains("Nodes screen"), "{why}");

    let mut node = a_round();
    let told = b"no words".to_vec();
    node.hears(App::asking(&Talk::Brings { at: AT, told }));
    node.failed();
}

#[test]
fn why_an_answer_broke_off_is_left_out_since_it_may_repeat_what_was_said() {
    let mut node = a_round();
    node.says = None;
    node.opens = Error::new(code::WRONG_STATE, SAID);
    node.told();
    let [
        Op::Report {
            report: Report::Answer(Answer::Failed(why), evidence),
            ..
        },
    ] = node.landed.as_slice()
    else {
        panic!("{:?}", node.landed)
    };
    assert!(!why.contains(SAID), "{why}");
    assert_eq!(evidence.outcome, Use::Unconfirmed);
}

fn looks_up(finds: fn(LookupStep) -> Result<LookupSaid, Error>) -> (Node, App) {
    let mut node = Node::holding(vec![keyed()]);
    let lookup = Lookup {
        asks: vec![4, 2],
        input: token(&said()),
    };
    owned(&mut node, Some(lookup));
    let app = App {
        finds,
        ..App::asking(&brings(&told()))
    };
    (node, app)
}

/// What a look-up is found to say, and how often the asking program was asked for it.
fn found((mut node, app): (Node, App)) -> (String, bool, Vec<QueryAsk>) {
    node.hears(app);
    assert_eq!(node.landed, []);
    assert!(!node.asked.iter().any(|asked| asked == halo::HTTP_OPEN));
    let Answered { signed, texts } = node.whole();
    let Report::Answer(Answer::Output(output), evidence) = abi::decode(&signed.report).unwrap()
    else {
        panic!("what was looked up is answered")
    };
    assert_eq!(evidence, Evidence::default(), "no account was used");
    let looked_up: LookedUp = abi::decode(&output).unwrap();
    assert_eq!(looked_up.at, 10);
    let blank = parts(&looked_up.found);
    let found = filled(&looked_up.found, &mut || Some(sealed(2))).unwrap();
    assert_eq!((blank.len(), &blank[0].sealed), (1, &None));
    let asked = node.app.take().unwrap().queried;
    assert_eq!(node.becomes(&signed, vec![sealed(2)]), Landed::Over);
    (open(&found, &held(&texts)), looked_up.failed, asked)
}

fn finds(text: impl Into<String>) -> Result<LookupSaid, Error> {
    Ok(LookupSaid::Found {
        text: text.into(),
        failed: false,
    })
}

#[test]
fn what_is_looked_up_is_asked_in_the_clear_by_this_node_alone_and_goes_the_way_of_an_answer() {
    let (said, failed, asked) = found(looks_up(|_| finds(NUMBER)));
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
    let (said, failed, _) = found(looks_up(nothing_there));
    assert!(failed & said.contains(SAID), "{said}");
    let (said, failed, _) = found(looks_up(|_| finds("a".repeat(BLOCK_BYTES / 4 + 1))));
    assert!(failed & said.contains("ask for less"), "{said}");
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
    let (said, failed, asked) = found(looks_up(in_two_reads));
    assert_eq!(said, format!("rooms{NUMBER}, out of fuel"));
    assert_eq!((failed, asked.len()), (false, 4));
}

#[test]
fn a_look_up_whose_words_were_not_told_asks_nobody_and_says_so() {
    let (node, app) = looks_up(|_| finds(NUMBER));
    let nothing = Told {
        texts: Vec::new(),
        ..told()
    };
    let asks = App::asking(&brings(&nothing)).asks;
    let (said, failed, asked) = found((node, App { asks, ..app }));
    assert!(failed & said.contains("ask it anew"), "{said}");
    assert_eq!(asked, []);
}
