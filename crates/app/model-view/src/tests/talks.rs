//! The notifier with the page closed: what it tells the computer that answers a round whose words stand
//! encrypted, and what it has that one land. The computer says what a test has it say, and chat's code on
//! this device encrypts nothing in truth: what it makes of a text is the text and the name it goes by.
use abi::BlobId;
use encryption_role::device::Call;
use encryption_role::{DAMAGED, NO_KEY, Resource, Sealed};
use model_contract::sign_in::SEALING;
use model_contract::talk::{
    Answered, Asks, At, Landed, Own, OwnRound, Signed, Talk, Text, Told, begun,
};
use sealed_words::feed::{Said, Telling};
use sealed_words::{Holds, Part};
use view::methods::{
    AskDevice, BlobGet, ChainHeads, DeviceAsk, FollowLane, Head, LaneHeard, WaitDevice, decode,
    encode, refusal,
};
use view::testing::TestNotifier;

use super::*;
use crate::notifier::TellsTalks;

const AGENT: u64 = 21;
const SEED: [u8; 32] = [0x0c; 32];
const BODY: BlobId = BlobId::Sha256([1; 32]);

/// What chat's code here has: the newest version of the talk's key, those of them that open here, those
/// the person's devices went on without, whether it reaches no node, and how many texts it opened.
#[derive(Clone)]
struct Keys {
    newest: u32,
    opens: Vec<u32>,
    left: Vec<u32>,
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

fn round(turn: u64) -> OwnRound {
    OwnRound {
        call: 7,
        own: Own {
            person: EDDY,
            agent: AGENT,
            of: talk(),
            item: "21/12".into(),
        },
        asks: Asks::Model(vec![BODY]),
        at: Some(At {
            node: node(),
            turn,
            since: 5,
        }),
    }
}

fn text(item: &str, said: &str) -> Text {
    Text::new(item, [3; 32], said.as_bytes())
}

fn sealed(text: &Text, version: u32) -> Sealed {
    let named = encryption_role::in_thing(&talk(), &text.item);
    Sealed {
        version,
        bytes: encode(&(named.id, text.bytes.clone())),
    }
}

fn token(text: &Text, version: u32) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let part = Part {
        sealed: Some(sealed(text, version)),
        ..blank
    };
    part.token()
}

impl Keys {
    fn answers(&mut self, call: Call) -> Result<Vec<u8>, Error> {
        let refused = |code| Err(Error::new(code, "not opened here"));
        match call {
            _ if self.is_away => refused(refusal::NOT_CONNECTED),
            Call::Comes { .. } => panic!("no ask answered at once waits for a key"),
            Call::Encrypt { thing, plain } => Ok(encode(&Sealed {
                version: self.newest,
                bytes: encode(&(thing.id, plain)),
            })),
            Call::Decrypt { sealed, .. } if !self.opens.contains(&sealed.version) => {
                refused(NO_KEY)
            }
            Call::Decrypt { thing, sealed } => {
                self.opened += 1;
                let (id, plain): (String, Vec<u8>) = decode(&sealed.bytes).unwrap();
                match id == thing.id {
                    true => Ok(plain),
                    false => refused(DAMAGED),
                }
            }
        }
    }

    /// None while the key is on its way.
    fn comes(&self, call: Call) -> Option<Result<Vec<u8>, Error>> {
        let Call::Comes { thing, version } = call else {
            panic!("only a key is waited for: {call:?}");
        };
        assert_eq!(thing, talk());
        let is_settled = self.opens.contains(&version) | self.left.contains(&version);
        is_settled.then(|| Ok(encode(&self.opens.contains(&version))))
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
                newest: 2,
                opens: vec![1, 2],
                left: Vec::new(),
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
        let keys = app.keys.clone();
        host.handle_or_hold::<WaitDevice>(move |asked| keys.borrow().comes(asked_of_chat(asked)));
        let mut drawn = 0;
        host.handle::<HostRandom>(move |length| {
            drawn += 1;
            Ok(vec![drawn; length as usize])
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

/// The feed of an answer to what was `told`, cut where only its first `pieces` came.
fn feed(told: &Told, texts: &[Text], pieces: usize) -> Vec<LaneHeard> {
    let answered = Answered {
        signed: signed(),
        texts: texts.to_vec(),
    };
    let begun = begun(&round(1).own, told, [9; 32]);
    let (first, mut telling) = Telling::begin(&told.key, &begun);
    let said = [
        Said::Words(b"the words so far".to_vec()),
        Said::Answer(encode(&answered)),
    ];
    let said = said.iter().map(|said| telling.say(said));
    let bytes: Vec<u8> = std::iter::once(first)
        .chain(said)
        .take(pieces)
        .flatten()
        .collect();
    let bytes = bytes
        .chunks(50)
        .map(|piece| LaneHeard::Bytes(piece.to_vec()));
    std::iter::once(LaneHeard::Opened).chain(bytes).collect()
}

fn whole(told: &Told, texts: &[Text]) -> Vec<LaneHeard> {
    feed(told, texts, 3)
}

fn cut_short(told: &Told) -> Vec<LaneHeard> {
    let said = feed(told, &[], 2).into_iter();
    said.chain([LaneHeard::Finished]).collect()
}

fn signed() -> Signed {
    Signed {
        report: b"the report".to_vec(),
        signature: vec![5; 64],
    }
}

fn became(landed: &Landed) -> Vec<LaneHeard> {
    vec![
        LaneHeard::Opened,
        LaneHeard::Bytes(encode(landed)),
        LaneHeard::Finished,
    ]
}

fn lands(talk: Option<&Talk>) -> Vec<Sealed> {
    match talk {
        Some(Talk::Lands {
            signed: said,
            sealed,
            ..
        }) => {
            assert_eq!(*said, signed());
            sealed.clone()
        }
        other => panic!("{other:?} lands nothing"),
    }
}

#[test]
fn an_agents_round_is_told_its_words_alone_and_its_answer_lands_encrypted() {
    let mine = text("21/m-1", "What does Mina earn?");
    let to_another = text("22/m-1", "said to another agent");
    let body = format!(
        "{{\"a\":\"{} {}\"}}",
        token(&mine, 2),
        token(&to_another, 2)
    );
    let mut app = App::started(vec![round(1)], body);
    let told = app.told();
    assert_eq!(told.texts, [mine]);
    assert_eq!(app.keys.borrow().opened, 1);
    let answer = [
        text("21/12/0", "3,100 a month"),
        text("21/12/0/notice", "3,100"),
    ];
    app.says(whole(&told, &answer));
    let asked = app.asked_of_the_computer();
    assert_eq!(
        lands(asked.last()),
        answer.each_ref().map(|text| sealed(text, 2))
    );
    app.says(became(&Landed::Over));
    assert!(app.waits_for_nothing());
    assert_eq!(app.asked_of_the_computer().len(), 2);
}

#[test]
fn the_next_round_opens_only_what_the_last_one_did_not_say() {
    let first = text("21/m-1", "What does Mina earn?");
    let answer = text("21/12/0", "3,100 a month");
    let mut app = App::started(vec![round(1)], token(&first, 2));
    app.says(whole(&app.told(), std::slice::from_ref(&answer)));
    app.says(became(&Landed::Over));
    let then = text("21/m-2", "And Jun?");
    let body = [&first, &answer, &then].map(|text| token(text, 2)).concat();
    *app.body.borrow_mut() = body;
    app.moves(vec![round(2)]);
    assert_eq!(app.told().texts.len(), 3);
    assert_eq!(app.keys.borrow().opened, 2);
}

#[test]
fn an_answer_to_what_another_app_told_is_heard_and_landed_here_too() {
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    let key = [4; 32];
    let heard = Text {
        item: "21/12/heard".into(),
        bytes: key.to_vec(),
    };
    let theirs = Told {
        key,
        for_devices: sealed(&heard, 2),
        texts: Vec::new(),
    };
    app.says(whole(&theirs, &[text("21/12/0", "Hi")]));
    let asked = app.asked_of_the_computer();
    assert_eq!(lands(asked.last()).len(), 1);
}

#[test]
fn an_answer_that_broke_off_ends_the_round_and_one_another_app_was_given_is_brought_again() {
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    let mut theirs = app.told();
    theirs.for_devices.version = 1;
    app.says(cut_short(&theirs));
    let asked = app.asked_of_the_computer();
    assert!(matches!(
        asked[..],
        [Talk::Brings { .. }, Talk::Brings { .. }]
    ));
    app.says(cut_short(&app.told()));
    let asked = app.asked_of_the_computer();
    assert!(matches!(asked[..], [_, _, Talk::Broke { .. }]));
    app.says([LaneHeard::Opened, LaneHeard::Finished]);
    assert!(app.waits_for_nothing());
    assert_eq!(app.asked_of_the_computer().len(), 3);
}

#[test]
fn an_answer_whose_key_went_on_is_encrypted_again_and_not_asked_again() {
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    let answer = text("21/12/0", "Hi");
    app.says(whole(&app.told(), std::slice::from_ref(&answer)));
    app.says(became(&Landed::KeyBehind));
    app.keys.borrow_mut().newest = 3;
    app.hears_blocks([1, 2]);
    let asked = app.asked_of_the_computer();
    assert_eq!(lands(asked.last()), [sealed(&answer, 3)]);
    assert!(matches!(
        asked[..],
        [Talk::Brings { .. }, Talk::Lands { .. }, Talk::Lands { .. }]
    ));
}

#[test]
fn a_device_that_lacks_a_key_still_on_its_way_tells_nothing_until_it_came() {
    let old = text("21/m-1", "My knee hurts again");
    let new = text("21/m-2", "Hello");
    let mut app = App::on(vec![round(1)], token(&old, 1) + &token(&new, 2));
    app.keys.borrow_mut().opens = vec![2];
    app.starts();
    assert!(app.asked_of_the_computer().is_empty());
    assert!(app.waits_for_nothing());
    app.keys.borrow_mut().opens = vec![1, 2];
    app.notifier.host().answer_held::<WaitDevice>();
    app.notifier.run_until_parked();
    assert_eq!(app.told().texts.len(), 2);
}

#[test]
fn words_whose_key_the_persons_devices_went_on_without_are_left_out() {
    let old = text("21/m-1", "under a key that is lost");
    let new = text("21/m-2", "Hello");
    let mut app = App::on(vec![round(1)], token(&old, 1) + &token(&new, 2));
    let went_on = |keys: &mut Keys| {
        keys.opens = vec![2];
        keys.left = vec![1];
    };
    went_on(&mut app.keys.borrow_mut());
    app.starts();
    assert_eq!(app.told().texts, [new]);
}

#[test]
fn a_connection_that_breaks_off_costs_no_round_and_no_answer() {
    let mut app = App::on(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    app.keys.borrow_mut().is_away = true;
    app.starts();
    assert!(app.asked_of_the_computer().is_empty());
    app.keys.borrow_mut().is_away = false;
    app.hears_blocks([1, 2]);
    let told = app.told();
    assert_eq!(told.texts.len(), 1);

    app.keys.borrow_mut().is_away = true;
    let answer = text("21/12/0", "Hi");
    app.says(whole(&told, std::slice::from_ref(&answer)));
    assert_eq!(app.asked_of_the_computer().len(), 1);
    app.keys.borrow_mut().is_away = false;
    app.hears_blocks([3, 4]);
    let asked = app.asked_of_the_computer();
    assert_eq!(lands(asked.last()), [sealed(&answer, 2)]);
    assert!(matches!(asked[..], [Talk::Brings { .. }, _]));
}

#[test]
fn a_round_this_app_never_can_tell_or_land_is_ended_and_not_left_silent() {
    let mut app = App::on(vec![round(1)], String::new());
    app.notifier.host().handle::<BlobGet>(|_| Ok(None));
    app.starts();
    let asked = app.asked_of_the_computer();
    assert!(matches!(asked[..], [Talk::Broke { .. }]));

    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    app.says(whole(&app.told(), &[text("21/12/0", "Hi")]));
    app.says(became(&Landed::Refused("no such answer".into())));
    let asked = app.asked_of_the_computer();
    assert!(matches!(asked[..], [_, _, Talk::Broke { .. }]));
}

#[test]
fn a_computer_that_went_is_told_again_at_the_next_block() {
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    app.says(feed(&app.told(), &[], 2));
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
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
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
    let told = app.told();
    assert_eq!(told.texts.len(), 1);
    app.says(whole(&told, &[text("21/12/0", "Hi")]));
    app.is_off();
    app.hears_blocks([6, 7]);
    app.says([LaneHeard::Opened]);
    app.says(became(&Landed::Over));
    let asked = app.asked_of_the_computer();
    assert!(matches!(
        asked[..],
        [
            Talk::Brings { .. },
            Talk::Brings { .. },
            Talk::Lands { .. },
            Talk::Lands { .. }
        ]
    ));
    assert!(app.waits_for_nothing());
}

#[test]
fn a_round_the_chain_names_no_more_is_let_go() {
    let mut app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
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

#[test]
fn what_is_drawn_seals_to_a_computer() {
    let app = App::started(vec![round(1)], token(&text("21/m-1", "Hello"), 2));
    let drawn = app.notifier.host().requests::<HostRandom>();
    assert_eq!(drawn, [32, SEALING as u32]);
}
