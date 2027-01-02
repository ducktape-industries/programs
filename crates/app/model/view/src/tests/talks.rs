//! The notifier with the page closed: what it tells the computer that answers a round whose words stand
//! encrypted, for as long as the chain says that nobody told them. Chat's code on this device decrypts
//! nothing in truth: what it opens is a text beside the name it goes by.
use abi::BlobId;
use encryption_role::device::Call;
use encryption_role::{DAMAGED, NO_KEY, Resource, Sealed};
use model_contract::sign_in::SEALING;
use model_contract::talk::{Asks, At, Own, OwnRound, Talk, Text, Told};
use sealed_words::{Holds, Part};
use view::methods::{
    AskDevice, BlobGet, ChainHeads, DeviceAsk, FollowLane, Head, LaneHeard, decode, encode, refusal,
};
use view::testing::TestNotifier;

use super::*;
use crate::notifier::TellsTalks;

const AGENT: u64 = 21;
const SEED: [u8; 32] = [0x0c; 32];
const BODY: BlobId = BlobId::Sha256([1; 32]);

/// The version of the talk's key that is encrypted under now.
const NEWEST: u32 = 2;

/// What chat's code here has: the versions of the talk's key that open here, whether it reaches no node, and
/// how many texts it opened.
#[derive(Clone)]
struct Keys {
    opens: Vec<u32>,
    is_away: bool,
    opened: usize,
}

struct App {
    notifier: TestNotifier<TellsTalks>,
    rounds: Rc<RefCell<Vec<OwnRound>>>,
    body: Rc<RefCell<String>>,
    keys: Rc<RefCell<Keys>>,
}

fn talk() -> Resource {
    Resource::new("ducktape-industries/chat", "room", "dm-18-21")
}

fn elsewhere() -> Resource {
    Resource::new("ducktape-industries/chat", "room", "dm-18-22")
}

fn round(turn: u64) -> OwnRound {
    OwnRound {
        call: 7,
        own: Own {
            person: EDDY,
            agent: AGENT,
            of: talk(),
            item: "21/12/1".into(),
            talk: "12".into(),
            readable: Vec::new(),
        },
        asks: Asks::Model(vec![BODY]),
        at: Some(At {
            node: node(),
            turn,
            since: 5,
        }),
        is_told: false,
    }
}

fn text(item: &str, said: &str) -> Text {
    Text::new(item, [3; 32], said.as_bytes())
}

fn sealed_in(place: &Resource, text: &Text, version: u32) -> Sealed {
    let named = encryption_role::in_thing(place, &text.item);
    Sealed {
        version,
        bytes: encode(&(named.id, text.bytes.clone())),
    }
}

fn token_in(place: &Resource, text: &Text, version: u32) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let part = Part {
        sealed: Some(sealed_in(place, text, version)),
        ..blank
    };
    part.token()
}

fn token(text: &Text, version: u32) -> String {
    token_in(&talk(), text, version)
}

impl Keys {
    fn answers(&mut self, call: Call) -> Result<Vec<u8>, Error> {
        let refused = |code| Err(Error::new(code, "not opened here"));
        match call {
            _ if self.is_away => refused(refusal::NOT_CONNECTED),
            Call::Encrypt { thing, plain } => {
                assert!(plain.is_empty(), "the computer that answers encrypts");
                let bytes = encode(&(thing.id, plain));
                Ok(encode(&Sealed {
                    version: NEWEST,
                    bytes,
                }))
            }
            Call::Decrypt { sealed, .. } if !self.opens.contains(&sealed.version) => {
                refused(NO_KEY)
            }
            Call::Decrypt { thing, sealed } => {
                let (id, plain): (String, Vec<u8>) = decode(&sealed.bytes).unwrap();
                self.opened += usize::from(!plain.is_empty());
                match id == thing.id {
                    true => Ok(plain),
                    false => refused(DAMAGED),
                }
            }
        }
    }
}

fn asked_of_chat(DeviceAsk { to, body }: DeviceAsk) -> Call {
    assert_eq!(to, talk().program);
    let (by, call): (String, Call) = decode(&body).unwrap();
    assert_eq!(by, encryption_role::TRAIT);
    call
}

impl App {
    /// This person's app on a network where their agent asks `rounds`, with a request that says `body`.
    fn on(rounds: Vec<OwnRound>, body: String) -> App {
        let app = App {
            notifier: TestNotifier::new(),
            rounds: Rc::new(RefCell::new(rounds)),
            body: Rc::new(RefCell::new(body)),
            keys: Rc::new(RefCell::new(Keys {
                opens: vec![1, NEWEST],
                is_away: false,
                opened: 0,
            })),
        };
        let host = app.notifier.host();
        let rounds = app.rounds.clone();
        host.handle::<Query<model::Model>>(move |query| match query {
            model::Query::OwnRounds { person: EDDY, .. } => {
                let rounds = rounds.borrow().iter().map(Open::of).collect();
                Ok(model::Reply::OwnRounds(page(rounds).into()))
            }
            other => panic!("unexpected model query: {other:?}"),
        });
        let body = app.body.clone();
        host.handle::<BlobGet>(move |id| {
            assert_eq!(id, format!("sha256:{}", "01".repeat(32)));
            Ok(Some(body.borrow().clone().into_bytes()))
        });
        let keys = app.keys.clone();
        host.handle::<AskDevice>(move |asked| keys.borrow_mut().answers(asked_of_chat(asked)));
        host.handle::<HostRandom>(|length| {
            assert_eq!(length as usize, SEALING);
            Ok(vec![7; length as usize])
        });
        app
    }

    fn started(rounds: Vec<OwnRound>, body: String) -> App {
        let mut app = App::on(rounds, body);
        app.starts();
        app
    }

    fn starts(&mut self) {
        self.notifier.start();
        self.notifier.host().stream::<HostSession>().send(Session {
            chain_id: "here#1".into(),
            account: Some(EDDY),
            ..Session::default()
        });
        self.notifier.run_until_parked();
    }

    fn asked_on(&self, lane: &str) -> Vec<Vec<u8>> {
        let asked = self.notifier.host().requests::<FollowLane>().into_iter();
        let asked = asked.inspect(|asked| assert_eq!(asked.node, node()));
        let there = asked.filter(|asked| asked.lane == format!("ducktape-industries/model/{lane}"));
        there.map(|asked| asked.ask).collect()
    }

    fn asked_of_the_computer(&self) -> Vec<Talk> {
        let asked = self.asked_on("talk").into_iter();
        asked.map(|ask| decode(&ask).unwrap()).collect()
    }

    /// What was told last, as the computer opens it.
    fn told(&self) -> Told {
        let asked = self.asked_of_the_computer().pop();
        let Some(Talk::Brings { told, .. }) = asked else {
            panic!("{asked:?} brings no words");
        };
        let opened = delivery::open_as_node(&SEED, &told).unwrap();
        let sealed: abi::role::halo::Sealed = abi::decode(&opened).unwrap();
        assert_eq!(sealed.program, RUNS_AS);
        abi::decode(&sealed.value).unwrap()
    }

    fn says(&mut self, said: impl IntoIterator<Item = LaneHeard>) {
        let lane = self.notifier.host().stream::<FollowLane>();
        for said in said {
            lane.send(said);
        }
        self.notifier.run_until_parked();
    }

    fn cuts_the_way(&mut self) {
        self.is_refused(refusal::LANE_BROKEN);
    }

    /// The network's node finds no way to the computer.
    fn is_off(&mut self) {
        self.is_refused(abi::reason::WRONG_STATE);
    }

    fn is_refused(&mut self, code: &str) {
        let lane = self.notifier.host().stream::<FollowLane>();
        lane.end_refused(code, "the computer is away");
        let _ = self.notifier.host().feeds::<FollowLane>();
        self.notifier.run_until_parked();
    }

    fn hears_blocks(&mut self, heights: impl IntoIterator<Item = u64>) {
        let heads = self.notifier.host().stream::<ChainHeads>();
        for height in heights {
            heads.send(Head {
                height,
                time: 0,
                id: [0; 32],
            });
            self.notifier.run_until_parked();
        }
    }

    fn waits_for_nothing(&self) -> bool {
        let host = self.notifier.host();
        !host.stream::<ChainHeads>().subscribed() & !host.stream::<FollowLane>().subscribed()
    }

    fn moves(&mut self, rounds: Vec<OwnRound>) {
        *self.rounds.borrow_mut() = rounds;
        self.notifier.host().stand::<model::Model>().moved();
        self.notifier.run_until_parked();
    }
}

/// The computer took what it was told, and says no more than that.
fn took() -> [LaneHeard; 2] {
    [LaneHeard::Opened, LaneHeard::Finished]
}

/// The computer has what the round asks, and lacks what the person said since.
fn lacks(said: &Text, upto: u64) -> OwnRound {
    let words = vec![token(said, 2)];
    OwnRound {
        asks: Asks::Said { words, upto },
        ..round(1)
    }
}

fn is_told(turn: u64) -> OwnRound {
    OwnRound {
        is_told: true,
        ..round(turn)
    }
}

#[test]
fn a_computer_is_told_the_words_of_an_agents_round_alone_until_the_chain_says_it_has_them() {
    let mine = text("18/m-1", "What does Mina earn?");
    let of_another = text("22/m-1", "said by another agent");
    let to_another = text("18/m-2", "said to another agent");
    let body = format!(
        "{{\"a\":\"{} {} {}\"}}",
        token(&mine, 2),
        token(&of_another, 2),
        token_in(&elsewhere(), &to_another, 2)
    );
    let mut app = App::started(vec![round(1)], body);
    let Told { texts, gone } = app.told();
    let is_under_no_key_of_this_talk = to_another.check().unwrap();
    assert_eq!(
        (texts, gone),
        (vec![mine], vec![is_under_no_key_of_this_talk])
    );
    assert_eq!(app.keys.borrow().opened, 2);
    app.says(took());
    assert_eq!(app.asked_of_the_computer().len(), 1);
    app.hears_blocks([1, 2]);
    assert_eq!(app.asked_of_the_computer().len(), 2, "no block says so yet");
    app.says(took());
    app.moves(vec![is_told(1)]);
    assert_eq!(app.asked_of_the_computer().len(), 2);
    assert!(app.waits_for_nothing());
}

#[test]
fn a_round_the_computer_has_the_words_of_already_is_told_by_no_app() {
    let hello = token(&text("18/m-1", "Hello"), 2);
    let app = App::started(vec![is_told(1)], hello);
    assert!(app.asked_of_the_computer().is_empty());
    assert_eq!(app.keys.borrow().opened, 0);
}

#[test]
fn a_talk_that_is_told_anew_opens_only_what_came_to_it_since() {
    let first = text("18/m-1", "What does Mina earn?");
    let mut app = App::started(vec![round(1)], token(&first, 2));
    app.says(took());
    let answer = text("21/12/1/0", "3,100 a month");
    let then = text("18/m-2", "And Jun?");
    let body = [&first, &answer, &then].map(|text| token(text, 2)).concat();
    *app.body.borrow_mut() = body;
    app.moves(vec![round(2)]);
    assert_eq!(app.told().texts.len(), 3);
    assert_eq!(app.keys.borrow().opened, 3);
}

#[test]
fn a_device_the_keys_are_still_on_their_way_to_tells_nothing_until_they_came() {
    let old = text("18/m-1", "My knee hurts again");
    let new = text("18/m-2", "Hello");
    let mut app = App::on(vec![round(1)], token(&old, 1) + &token(&new, NEWEST));
    app.keys.borrow_mut().opens.clear();
    app.starts();
    app.hears_blocks([1, 2]);
    assert!(app.asked_of_the_computer().is_empty());
    app.keys.borrow_mut().opens = vec![1, NEWEST];
    app.hears_blocks([3]);
    let Told { texts, gone } = app.told();
    assert_eq!((texts.len(), gone), (2, Vec::new()));
}

#[test]
fn words_whose_key_the_persons_devices_went_on_without_are_told_to_be_gone() {
    let old = text("18/m-1", "under a key that is lost");
    let new = text("18/m-2", "Hello");
    let mut app = App::on(vec![round(1)], token(&old, 1) + &token(&new, NEWEST));
    app.keys.borrow_mut().opens = vec![NEWEST];
    app.starts();
    let Told { texts, gone } = app.told();
    assert_eq!((texts, gone), (vec![new], vec![old.check().unwrap()]));
}

#[test]
fn a_connection_that_breaks_off_costs_no_round() {
    let mut app = App::on(vec![round(1)], token(&text("18/m-1", "Hello"), 2));
    app.keys.borrow_mut().is_away = true;
    app.starts();
    assert!(app.asked_of_the_computer().is_empty());
    app.keys.borrow_mut().is_away = false;
    app.hears_blocks([1, 2]);
    assert_eq!(app.told().texts.len(), 1);
}

#[test]
fn what_the_person_says_during_a_round_is_told_beside_it_at_once() {
    let first = text("18/m-1", "I see the doctor at 3");
    let mut app = App::started(vec![round(1)], token(&first, 2));
    app.says(took());
    let upto = |app: &App| match app.asked_of_the_computer().pop() {
        Some(Talk::Brings { upto, .. }) => upto,
        other => panic!("{other:?}"),
    };
    assert_eq!(upto(&app), None);
    for (upto_now, said) in [(1, "make it 4"), (2, "and call Mina")] {
        let said = text(&format!("18/m-{}", upto_now + 1), said);
        app.moves(vec![lacks(&said, upto_now)]);
        assert_eq!((app.told().texts, upto(&app)), (vec![said], Some(upto_now)));
        app.says(took());
    }
    app.moves(vec![is_told(1)]);
    assert!(app.waits_for_nothing());
}

#[test]
fn what_was_said_during_a_round_and_never_can_be_told_ends_no_round() {
    let mut app = App::on(vec![lacks(&text("18/m-2", "make it 4"), 1)], String::new());
    app.notifier
        .host()
        .handle::<AskDevice>(|_| Err(Error::new(encryption_role::NOT_ALLOWED, "not yours")));
    app.starts();
    assert!(app.asked_of_the_computer().is_empty());
}

#[test]
fn a_round_this_app_never_can_tell_is_ended_and_not_left_silent() {
    let mut app = App::on(vec![round(1)], String::new());
    app.notifier.host().handle::<BlobGet>(|_| Ok(None));
    app.starts();
    let asked = app.asked_of_the_computer();
    assert!(matches!(asked[..], [Talk::CannotTell { .. }]));
    app.says(took());
    app.moves(Vec::new());
    assert!(app.waits_for_nothing());
}

#[test]
fn a_computer_whose_way_broke_is_told_again_at_the_next_block() {
    let mut app = App::started(vec![round(1)], token(&text("18/m-1", "Hello"), 2));
    app.says([LaneHeard::Opened]);
    app.cuts_the_way();
    assert_eq!(app.asked_of_the_computer().len(), 1);
    app.hears_blocks([1, 2]);
    let asked = app.asked_of_the_computer();
    assert!(matches!(
        asked[..],
        [Talk::Brings { .. }, Talk::Brings { .. }]
    ));
}

#[test]
fn a_round_waits_for_a_computer_that_is_off_and_is_told_whole_once_it_is_on() {
    let mut app = App::started(vec![round(1)], token(&text("18/m-1", "Hello"), 2));
    app.is_off();
    for heights in [vec![1, 2], vec![3], vec![4]] {
        app.hears_blocks(heights);
        app.is_off();
    }
    let feed = encode(&round(1).attempt().unwrap());
    assert_eq!(app.asked_on("live-model-feed"), vec![feed; 3]);
    let asked = app.asked_of_the_computer();
    assert_eq!(asked.len(), 1, "its words go to it once it is there");

    app.hears_blocks([5]);
    app.says([LaneHeard::Opened]);
    assert_eq!(app.asked_of_the_computer().len(), 2);
    assert_eq!(app.told().texts.len(), 1);
    app.says(took());
    app.moves(vec![is_told(1)]);
    assert!(app.waits_for_nothing());
}

#[test]
fn a_round_the_chain_names_no_more_is_let_go() {
    let mut app = App::started(vec![round(1)], token(&text("18/m-1", "Hello"), 2));
    let lane = app.notifier.host().stream::<FollowLane>();
    assert!(lane.subscribed());
    app.moves(Vec::new());
    assert!(!lane.subscribed());
}

#[test]
fn an_app_that_can_ask_no_other_programs_code_asks_nothing() {
    let mut app = App::on(vec![round(1)], String::new());
    app.notifier.host().is_older_than::<AskDevice>();
    app.starts();
    let host = app.notifier.host();
    assert!(host.requests::<Query<model::Model>>().is_empty());
}
