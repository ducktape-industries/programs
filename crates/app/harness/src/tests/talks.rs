//! An encrypted conversation of one person and one agent. The person's device and the app that tells the
//! computer their words are stood in for: what they encrypt opens to these tests alone, a request is read
//! as the computer that is told its words reads it, and answered whole, encrypted.
use ::conversations::{EncryptedWords, Kept, Resource, SEALED};
use model_wire::forming::{Forming, Hears};
use model_wire::{Block, Event, Lane, Reply as Wired, Stop as Stopped, Summarized, Usage};
use model_wire::{Class, Failure, SummaryEvent};
use sealed_asks_trait::{LookedUp, Lookup, LookupSaid, LookupStep, Own};
use sealed_talk_trait::{NotAnswered, SealedTalk};
use sealed_words::{File, Holds, Part, Text};
use turn_words as words;

use super::sight::read_by;
use super::under_way::{launch, lay, yard};
use super::*;
use crate::tools::NAMES_ITS_TALK;

const NOTE: &str = "hospital on Friday at 3";
const APART: &str = "is encrypted between one person and their agent";
const CLINICS: &str = "/shared/clinics.md";
const NUMBER: &str = "Dr. Kim: 02-555-0100";
const MINUTE: u64 = 60_000;
/// What a device's encryption adds to a text.
const ADDED: usize = 41;

pub(super) const KEEPS_KEYS: &str = "acme/keys";

/// The program with the keys, by whose word every direct room's is the first one.
pub(super) struct Keys;

impl ::program::Program for Keys {
    const NAME: &'static str = KEEPS_KEYS;
    type Op = encryption_role::Op;
    type Query = encryption_role::Query;
    type Reply = encryption_role::Reply;

    fn execute(_: &::program::ExecCtx, _: encryption_role::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &::program::QueryCtx,
        asked: encryption_role::Query,
    ) -> Result<encryption_role::Reply, Error> {
        Ok(match asked {
            encryption_role::Query::Key { thing } => {
                encryption_role::Reply::Key(Some(encryption_role::Key {
                    version: 1,
                    is_current: true,
                    bound_to: thing.program,
                    public: None,
                }))
            }
            encryption_role::Query::Openers { .. } => encryption_role::Reply::Openers(None),
            other => panic!("only a key and who opens it are asked about: {other:?}"),
        })
    }
}

fn part(holds: Holds, text: &Text) -> String {
    let sealed = encryption_role::Sealed {
        version: 1,
        bytes: [&[0; ADDED], text.bytes.as_slice()].concat(),
    };
    let blank = Part::blank(holds, text, false).expect("it has a salt");
    let sealed = Some(sealed);
    Part { sealed, ..blank }.token()
}

fn encrypted(item: &str, text: &str) -> String {
    part(Holds::Words, &Text::new(item, [7; 32], text.as_bytes()))
}

/// `text` as whoever has the key reads it.
fn open(text: &str) -> String {
    let parts = sealed_words::parts(text);
    let texts = parts.iter().filter_map(|part| {
        let sealed = part.sealed.as_ref()?;
        Some(Text {
            item: part.item.clone(),
            bytes: sealed.bytes[ADDED..].to_vec(),
        })
    });
    let texts: Vec<Text> = texts.collect();
    sealed_words::open(text, &sealed_words::held(&texts))
}

fn shot() -> File {
    File {
        name: "referral.png".into(),
        media: "image/png".into(),
        size: 4,
        key: [5; 32],
        chunks: vec![[11; 32]],
        meta: Default::default(),
    }
}

fn noted(text: &str) -> String {
    json!({ "text": text }).to_string()
}

fn direct_room(world: &World) -> String {
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "private".into(),
    };
    let chain = &world.chain;
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    chat::dm_channel_id(world.ada, world.agent)
}

/// A request as it stands open, for the computer that was told its words.
struct Asked {
    call: Called,
    path: String,
    own: Own,
    request: model_wire::Request,
}

impl Asked {
    fn texts(&self) -> Vec<String> {
        let mut texts = Vec::new();
        words::of_request(&mut self.request.clone(), &mut |text| {
            texts.push(text.to_owned());
            String::new()
        });
        texts
    }

    fn read(&self) -> String {
        let texts = self.texts();
        let texts: Vec<String> = texts.iter().map(|text| open(text)).collect();
        texts.join("\n")
    }

    fn says(&self, text: &str) -> bool {
        self.read().contains(text)
    }

    /// How many times files stand in it for the computer to open.
    fn attaches(&self) -> usize {
        let parts = self.texts();
        let parts = parts.iter().flat_map(|text| sealed_words::parts(text));
        parts.filter(|part| part.holds == Holds::Files).count()
    }

    fn tools(&self) -> Vec<&str> {
        let tools = self.request.tools.iter();
        tools.map(|tool| tool.name.as_str()).collect()
    }

    /// `text` as a part of its answer, the `n`th.
    fn answers(&self, n: usize, text: &str) -> String {
        encrypted(&format!("{}/{n}", self.own.item), text)
    }

    fn writes(&self, n: usize, text: &str) -> Block {
        Block::Text {
            text: self.answers(n, text),
            citations: Vec::new(),
        }
    }

    fn calls(&self, n: usize, [id, tool, input]: [&str; 3]) -> Block {
        Block::ToolUse {
            id: id.into(),
            name: tool.into(),
            input: self.answers(n, input),
        }
    }
}

/// What a look-up came to, a refusal too.
struct Found {
    text: String,
    failed: bool,
}

struct Talk {
    world: World,
    at: Resource,
}

fn talk_in(world: World) -> Talk {
    let at = chat::room(&direct_room(&world));
    Talk { world, at }
}

/// One in a quickchat, whose program keeps a name for it.
fn talk_that_takes_a_name() -> Talk {
    let mut world = world();
    let quickchats = quickchat::PROGRAM;
    world.chain.seat::<quickchat::Quickchat>(quickchats);
    world.chain.give_role(questions_trait::NAME, quickchats);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: quickchats.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    let open = quickchat::Op::GoOn { agent: world.agent };
    let opened = world.chain.submit(signed(ADA), quickchats, &open).unwrap();
    let opened: u64 = abi::decode(&opened).unwrap();
    let at = quickchat::resource(quickchats, opened);
    Talk { world, at }
}

fn talk() -> Talk {
    talk_in(world())
}

/// One on a network that lists its programs' codes, which a booked op is written by and the programs' own
/// tools are read from.
fn listed_talk() -> Talk {
    talk_in(super::schedule::schemed())
}

/// One of an agent whose settings let each of its conversations post in general.
fn talk_beside_an_open_room() -> Talk {
    let world = world();
    super::speaks::opens_general(&world, &md(&scout()));
    talk_in(world)
}

fn light_talk(world: World, tools: &[&str]) -> Talk {
    super::light::starts_light(&world, tools);
    talk_in(world)
}

impl Talk {
    fn chain(&self) -> &MockChain {
        &self.world.chain
    }

    fn at(&self) -> Resource {
        self.at.clone()
    }

    fn next(&self) {
        let env = self.chain().env(harness());
        self.chain().at(env.height + 2, env.time);
    }

    fn says(&self, id: &str, text: &str) {
        self.says_with(id, text, &[]);
    }

    /// Posts `text` with `files`, what opens them encrypted beside it, as the person's device does.
    fn says_with(&self, id: &str, text: &str, files: &[File]) {
        let item = format!("{}/{id}", self.world.ada);
        let mut words = encrypted(&item, text);
        if !files.is_empty() {
            let files = sealed_words::files_text(&format!("{item}/files"), [8; 32], files);
            words.push_str(&part(Holds::Files, &files));
        }
        let post = ::conversations::Op::PostSealed {
            at: ::conversations::Address::of(self.at()),
            message_id: id.into(),
            words,
            files: Vec::new(),
            in_timeline: false,
        };
        let conversations = ::conversations::PROGRAM;
        let posted = self.chain().submit(signed(ADA), conversations, &post);
        posted.unwrap();
    }

    fn asked(&self) -> Asked {
        let came = || frames(self.chain(), self.thread());
        assert!(!self.asks_nothing(), "no model call is open: {:?}", came());
        let (call, head) = open_request(self.chain());
        let own = call.ask.own.0.clone();
        let request: model_wire::Request =
            serde_json::from_value(body(self.chain(), &call)).unwrap();
        Asked {
            path: head.target,
            own: own.expect("an app of the person's tells its words").own,
            request,
            call,
        }
    }

    fn says_and_asks(&self, id: &str, text: &str) -> Asked {
        self.says(id, text);
        self.next();
        self.asked()
    }

    fn begun(&self, id: &str, text: &str) -> Asked {
        self.begun_with(id, text, &[])
    }

    fn begun_with(&self, id: &str, text: &str, files: &[File]) -> Asked {
        self.says_with(id, text, files);
        self.next();
        learn(self.chain(), Some(WINDOW));
        self.next();
        self.asked()
    }

    /// The computer lands `events`, each whole, once the app encrypted what they say.
    fn lands(&self, status: u16, body: String) {
        let response = http::Response {
            status,
            headers: Vec::new(),
            body: body.into_bytes(),
        };
        let said = NodeSaid::Answer {
            id: self.asked().call.id,
            answer: Answer::Output(abi::encode(&response)),
        };
        by_node(self.chain(), said).unwrap();
        self.next();
    }

    fn replied(&self, said: Vec<Block>, stop: Stopped, input: u64) {
        let reply = Wired {
            model: MODEL.into(),
            lane: Lane::default(),
            said,
            stop,
            usage: Usage {
                input,
                ..Usage::default()
            },
            prompt: None,
            context: None,
            stop_details: None,
        };
        self.lands(200, model_wire::sse(&Event::Reply(reply)));
    }

    fn fails(&self, class: Class) {
        let failure = Failure::new(class, words::UNSAID);
        self.lands(200, model_wire::sse(&Event::Failed(failure)));
    }

    /// The provider answers that it does not take the request, however often it is asked.
    fn is_turned_down(&self) {
        let failure = Failure::new(Class::Refused, words::UNSAID);
        self.lands(400, serde_json::to_string(&failure).unwrap());
    }

    fn refuses(&self) {
        let said = vec![self.asked().writes(0, "Here is how to")];
        self.replied(said, Stopped::Refusal, 10);
    }

    fn fails_to_summarize(&self) {
        let failure = Failure::new(Class::Refused, words::UNSAID);
        let failed = model_wire::summary_sse(&SummaryEvent::Failed(failure));
        self.lands(200, failed.unwrap());
    }

    /// An app of the person's told the computer that answers the words of the talk.
    fn is_told(&self) {
        self.is_told_upto(None);
    }

    /// The same of what the person said since the request was asked, `upto` so much of it.
    fn is_told_upto(&self, upto: Option<u64>) {
        let call = self.asked().call;
        let told = model::Op::OwnTold {
            attempt: attempt_at(self.chain(), call.id),
            key: b"sealed to that computer".to_vec(),
            upto,
        };
        let told = self
            .chain()
            .submit(signed(&call.node), model::PROGRAM, &told);
        told.unwrap();
    }

    /// What an app is asked to tell beside the open request, as it reads.
    fn untold(&self) -> Option<String> {
        let page = PageRequest::first(10);
        let person = self.world.ada;
        let asked = model::Query::OwnRounds { person, page };
        let model::Reply::OwnRounds(page) = self.chain().query(model::PROGRAM, &asked).unwrap()
        else {
            panic!("OwnRounds answers OwnRounds")
        };
        let round = page.items.first()?.read().unwrap();
        match round.asks {
            model::talk::Asks::Said { words, .. } => Some(open(&words.concat())),
            _ => None,
        }
    }

    fn is_held(&self) -> bool {
        let asked = sealed_asks_trait::Query::OwnHeld {
            agent: self.world.agent,
            talk: self.thread().to_string(),
        };
        let asked = ::program::within::Sealed::of::<sealed_asks_trait::Op>(&asked);
        match self.chain().query(model::PROGRAM, &asked).unwrap() {
            sealed_asks_trait::Reply::OwnHeld(is_held) => is_held,
            other => panic!("{other:?} says of no computer that it has words"),
        }
    }

    /// The computer that was told the talk `since` started again, and with it went `call`.
    fn loses(&self, since: u64, call: u64) {
        let forgotten = model::Op::OwnForgotten {
            agent: self.world.agent,
            talk: self.thread().to_string(),
            since,
            files: 1,
        };
        let forgotten = (self.chain()).submit(signed(&NODE), model::PROGRAM, &forgotten);
        forgotten.unwrap();
        let answer = Answer::Lost("that computer started again".into());
        by_node(self.chain(), NodeSaid::Answer { id: call, answer }).unwrap();
        self.next();
    }

    fn answered_after(&self, text: &str, input: u64) {
        let said = vec![self.asked().writes(0, text)];
        self.replied(said, Stopped::EndTurn, input);
    }

    fn answered(&self, text: &str) {
        self.answered_after(text, 10);
    }

    fn calls(&self, id: &str, tool: &str, input: &str) {
        let call = self.asked().calls(0, [id, tool, input]);
        self.replied(vec![call], Stopped::ToolUse, 10);
    }

    /// Calls a tool with what it is called with as it is, as the computer leaves the tools it is told.
    fn calls_open(&self, id: &str, tool: &str, input: &Value) {
        let told = self.asked().own.readable;
        assert!(told.iter().any(|open| open == tool), "{tool}: {told:?}");
        let call = Block::ToolUse {
            id: id.into(),
            name: tool.into(),
            input: input.to_string(),
        };
        self.replied(vec![call], Stopped::ToolUse, 10);
        let_call_run(self.chain(), id);
        self.next();
    }

    /// The look-up the talk's computer is asked for, as it stands on the network.
    fn looks_up(&self) -> (u64, Own, Lookup) {
        let open = called(self.chain()).into_iter();
        let mut looks = open.filter_map(|call| {
            let own = call.ask.own.0?;
            Some((call.id, own.own, own.looks_up?))
        });
        looks.next().expect("a look-up is open")
    }

    /// Opens what is asked and asks harness for `step` of it as `node`.
    fn found_by(&self, node: &[u8], step: LookupStep) -> Result<LookupSaid, Error> {
        let (_, _, lookup) = self.looks_up();
        let query = [lookup.asks, abi::encode(&(open(&lookup.input), step))].concat();
        let said = (self.chain()).query_bytes_as(signed(node), &harness(), &query)?;
        Ok(abi::decode(&said).unwrap())
    }

    fn reads(&self, read: Vec<u8>) -> Result<Vec<u8>, Error> {
        match self.found_by(&NODE, LookupStep::Reads(read))? {
            LookupSaid::Read(answer) => Ok(answer),
            other => panic!("{other:?} is no answer to a read"),
        }
    }

    /// What the look-up finds, gone through a read at a time as that computer does.
    fn found(&self) -> Found {
        let mut step = LookupStep::Begins;
        loop {
            step = match self.found_by(&NODE, step).unwrap() {
                LookupSaid::Found { text, failed } => return Found { text, failed },
                LookupSaid::Reads { reads, so_far } => LookupStep::GoesOn {
                    so_far,
                    read: reads.into_iter().map(|read| self.reads(read)).collect(),
                },
                other @ LookupSaid::Read(_) => panic!("{other:?} ends no look-up"),
            };
        }
    }

    /// Answers the look-up as the computer that is asked it does.
    fn finds(&self) -> Found {
        let (id, own, _) = self.looks_up();
        let said = self.found();
        let found = LookedUp {
            found: encrypted(&format!("{}/0", own.item), &said.text),
            failed: said.failed,
            at: self.chain().env(harness()).height,
        };
        let answer = Answer::Output(abi::encode(&found));
        by_node(self.chain(), NodeSaid::Answer { id, answer }).unwrap();
        self.next();
        said
    }

    fn posts_in_general(&self, call: &str) {
        let question = json!({ "at": room_at("general"), "text": "Which day suits you?" });
        self.calls_open(call, "post", &question);
        let (said, refused) = result_of(self.chain(), self.thread(), call);
        assert!(!refused, "{said}");
    }

    /// What the person says in public in the thread of what the agent posted in general, which it owes
    /// an answer.
    fn said_back(&self, id: &str, text: &str) {
        let general = ::conversations::Address::of(chat::room("general"));
        let asked = ::conversations::Query::Roots {
            at: general,
            viewer: Vec::new(),
            page: PageRequest::every(),
        };
        let answered = self.chain().query(::conversations::PROGRAM, &asked);
        let ::conversations::Reply::Roots(roots) = answered.unwrap() else {
            panic!("conversations answers what was posted")
        };
        let agent = Principal::Account(self.world.agent);
        let mut its = roots.items.iter().filter(|row| row.author == agent);
        let root = its.next().expect("the agent posted there").seq;
        let op = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
            message_id: id.into(),
            blocks: ::conversations::parse_message(text),
            in_timeline: false,
        };
        (self.chain())
            .submit(signed(ADA), ::conversations::PROGRAM, &op)
            .unwrap();
    }

    fn wakes_at_nine(&self) {
        let nine = json!({ "time": "1970-01-01T00:09:00+00:00" });
        self.calls_open("call-1", "wake_me", &nine);
        let (said, refused) = result_of(self.chain(), self.thread(), "call-1");
        assert!(!refused, "{said}");
    }

    fn at_nine(&self) {
        let height = self.chain().env(harness()).height;
        self.chain().at(height + 1, 9 * MINUTE);
        self.chain().at(height + 3, 9 * MINUTE);
    }

    /// The notices of harness's own that stand for the talk's person, in their words.
    fn noticed(&self) -> Vec<String> {
        let ask = |asked: attribution::Query| {
            let seat = attribution::PROGRAM;
            self.chain().query_as(signed(ADA), seat, &asked).unwrap()
        };
        let live = ask(attribution::Query::LiveNotices {
            recipient: self.world.ada,
            page: PageRequest::every(),
        });
        let attribution::Reply::Notices(live) = live else {
            panic!("attribution answers what stands")
        };
        let live = live.items.into_iter().map(|notice| notice.change);
        let live = live.filter(|change| change.source.program == harness());
        live.map(|change| {
            let told = ask(attribution::Query::Told { seq: change.seq });
            let attribution::Reply::Told(Some(told)) = told else {
                panic!("attribution answers a notice")
            };
            let words = told.read().unwrap().words.expect("harness words it");
            words.read().unwrap().body
        })
        .collect()
    }

    fn words(&self) -> EncryptedWords {
        let asked = ::conversations::Query::EncryptedWords {
            resource: self.at(),
            after: 0,
            limit: 100,
        };
        let answered = (self.chain()).query_as(signed(ADA), ::conversations::PROGRAM, &asked);
        let ::conversations::Reply::EncryptedWords(words) = answered.unwrap() else {
            panic!("conversations answers a talk's words")
        };
        words.and_then(|words| words.read()).unwrap()
    }

    /// What stands in the room, as the person's device reads it.
    fn said(&self) -> Vec<String> {
        let said = self.words().said.into_iter().map(|word| word.words);
        said.filter_map(|words| match words {
            Kept::Sealed(text) => Some(open(&text)),
            Kept::Clear(text) => Some(text),
            Kept::Deleted => None,
        })
        .collect()
    }

    fn last_said(&self) -> String {
        self.said().pop().expect("something was said")
    }

    fn stands_to(&self, reader: &[u8]) -> Option<SealedTalk> {
        self.stands_at(Some(self.at()), reader)
    }

    /// As a view asks it, which names no program.
    fn stands_at(&self, resource: Option<Resource>, reader: &[u8]) -> Option<SealedTalk> {
        let asked = sealed_talk_trait::Query::SealedTalk {
            agent: self.world.agent,
            resource,
        };
        let asked = ::program::within::Sealed::of::<sealed_talk_trait::Op>(&asked);
        let answered = self.chain().query_as(signed(reader), &harness(), &asked);
        let sealed_talk_trait::Reply::SealedTalk(stands) = answered.unwrap();
        stands.and_then(|stands| stands.read())
    }

    fn stands(&self) -> SealedTalk {
        self.stands_to(ADA).expect("its person reads it")
    }

    fn stopped(&self) -> Option<NotAnswered> {
        self.stands().stopped
    }

    fn failed(&self) -> String {
        match self.stopped() {
            Some(NotAnswered::Failed(why)) => why,
            other => panic!("{other:?} is no failure"),
        }
    }

    fn thread(&self) -> u64 {
        let asked = Query::BoundHere {
            at: ::conversations::Address::of(self.at()),
            page: PageRequest::every(),
        };
        let answered = self.chain().query_as(signed(ADA), &harness(), &asked);
        let Reply::BoundHere(here) = answered.unwrap() else {
            panic!("harness answers what is bound at a place")
        };
        let mut agents = here.items.into_iter();
        let its = agents.find(|row| row.agent == self.world.agent);
        its.expect("something encrypted was said").conversation
    }

    /// The agent's other conversations.
    fn others(&self) -> Vec<u64> {
        let threads = self.world.threads().into_iter().map(|row| row.id);
        threads.filter(|id| *id != self.thread()).collect()
    }

    fn notes(&self) -> Option<String> {
        let notes = open(&self.stands().notes?);
        let input: Value = serde_json::from_str(&notes).unwrap();
        input["text"].as_str().map(str::to_owned)
    }

    fn asks_nothing(&self) -> bool {
        called(self.chain()).is_empty()
    }

    /// The name the program of a quickchat keeps for it, as it stands there.
    fn kept_name(&self) -> Option<String> {
        let asked = quickchat::Query::Names {
            quickchats: vec![self.at.id.parse().unwrap()],
            page: quickchat::PageRequest::first(1),
        };
        let answered = self
            .chain()
            .query_as(signed(ADA), quickchat::PROGRAM, &asked);
        let quickchat::Reply::Names(names) = answered.unwrap() else {
            panic!("quickchat answers what each is called")
        };
        names.items.into_iter().find_map(|(_, name)| name)
    }
}

#[test]
fn what_a_person_says_is_told_by_their_app_and_answered_encrypted() {
    let talk = talk();
    let asked = talk.begun("m-1", "I see the doctor at 3");
    let whose = (asked.own.person, asked.own.agent, &asked.own.of);
    let at = talk.at();
    assert_eq!(whose, (talk.world.ada, talk.world.agent, &at));
    assert!(asked.own.is_told(&asked.own.item), "{}", asked.own.item);
    assert!(matches!(asked.call.delivery, model::Delivery::Named { .. }));
    assert_eq!(asked.path, model_wire::TURN);
    assert!(asked.says("I see the doctor at 3"));
    let tools = asked.tools();
    for here in ["keep_notes", "network_query", "post", "wake_me"] {
        assert!(tools.contains(&here), "{here}: {tools:?}");
    }
    let nowhere = ["gather", "thread_read", "thread_topic", "image_view"];
    for nowhere in nowhere.into_iter().chain([NAMES_ITS_TALK]) {
        assert!(!tools.contains(&nowhere), "{nowhere}");
    }
    let forming = Forming::of(&asked.call.ask.head.headers);
    let its_two = Hears::Accounts(vec![talk.world.ada, talk.world.agent]);
    assert_eq!(forming.hears, its_two);
    let on_the_network = body(talk.chain(), &asked.call).to_string();
    assert!(!on_the_network.contains("doctor"), "{on_the_network}");

    talk.answered("noted");
    assert_eq!(talk.said(), ["I see the doctor at 3", "noted"]);
    assert!(talk.asks_nothing());
    assert_eq!(talk.stopped(), None);
    assert!(talk.noticed().is_empty(), "they wrote just now");

    let asked = talk.says_and_asks("m-2", "make it 4");
    for said in ["I see the doctor at 3", "noted", "make it 4"] {
        assert!(asked.says(said), "{said}");
    }
}

#[test]
fn no_two_requests_answer_under_one_name() {
    let talk = listed_talk();
    let mut named = vec![talk.begun("m-1", "remember the doctor").own.item];
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    named.push(talk.asked().own.item);
    talk.calls(
        "call-2",
        "files_read",
        &json!({ "path": CLINICS }).to_string(),
    );
    let (_, own, _) = talk.looks_up();
    named.push(own.item);
    talk.finds();
    named.push(talk.asked().own.item);
    talk.answered("noted");
    named.push(talk.says_and_asks("m-2", "and now?").own.item);
    let different: std::collections::BTreeSet<_> = named.iter().collect();
    assert_eq!(different.len(), named.len(), "{named:?}");
}

#[test]
fn what_is_said_during_a_turn_is_answered_after_it() {
    let talk = talk();
    let first = talk.begun("m-1", "I see the doctor at 3");
    let still = talk.says_and_asks("m-2", "make it 4");
    assert_eq!(still.call.id, first.call.id, "the turn goes on");
    talk.answered("noted");
    let next = talk.asked();
    assert!(next.says("noted") & next.says("make it 4"));
    talk.answered("moved to 4");
    let said = ["I see the doctor at 3", "make it 4", "noted", "moved to 4"];
    assert_eq!(talk.said(), said);
    assert!(talk.asks_nothing());
}

#[test]
fn what_is_said_during_a_turn_is_told_at_once_so_its_answer_waits_for_no_app() {
    let talk = talk();
    talk.begun("m-1", "I see the doctor at 3");
    talk.is_told();
    assert_eq!(talk.untold(), None);
    talk.says_and_asks("m-2", "make it 4");
    assert_eq!(talk.untold().as_deref(), Some("make it 4"));
    talk.is_told_upto(Some(1));
    talk.answered("noted");
    assert!(talk.asked().says("make it 4") & talk.is_held());
    assert_eq!(talk.untold(), None);
}

#[test]
fn only_the_text_a_turn_ends_on_is_its_answer() {
    let talk = talk();
    let asked = talk.begun("m-1", "remember the doctor, Friday at 3");
    let keeps = asked.calls(1, ["call-1", "keep_notes", &noted(NOTE)]);
    let said = vec![asked.writes(0, "I'll write it down."), keeps];
    talk.replied(said, Stopped::ToolUse, 10);
    assert_eq!(talk.said().len(), 1, "the turn goes on");
    talk.answered("It's in my notes.");
    let answered = ["remember the doctor, Friday at 3", "It's in my notes."];
    assert_eq!(talk.said(), answered);
}

#[test]
fn the_model_is_asked_again_once_every_result_of_its_turn_is_in_so_it_answers_once() {
    let talk = listed_talk();
    commit(talk.chain(), ADA, CLINICS, NUMBER);
    let asked = talk.begun("m-1", "what is my clinic's number?");
    let path = json!({ "path": CLINICS }).to_string();
    let reads = |n, id| asked.calls(n, [id, "files_read", &path]);
    let both = vec![reads(0, "call-1"), reads(1, "call-2")];
    talk.replied(both, Stopped::ToolUse, 10);
    talk.finds();
    let mut open = called(talk.chain()).into_iter();
    let looks_up = open.all(|call| call.ask.own.0.is_some_and(|own| own.looks_up.is_some()));
    assert!(looks_up, "the other look-up alone is open");
    talk.finds();
    assert!(talk.asked().says(NUMBER));
    talk.answered("It is 02-555-0100.");
    assert!(talk.asks_nothing());
    let said = ["what is my clinic's number?", "It is 02-555-0100."];
    assert_eq!(talk.said(), said);
}

#[test]
fn an_encrypted_answer_cut_at_the_limit_is_not_sent_in_pieces() {
    let talk = talk();
    let asked = talk.begun("m-1", "Which train?");
    talk.replied(vec![asked.writes(0, "The ex")], Stopped::MaxTokens, 10);
    assert_eq!(talk.said(), ["Which train?"]);
    assert!(talk.asked().says("max_tokens"));
    talk.answered("The express.");
    assert!(talk.asks_nothing());
    assert_eq!(talk.said(), ["Which train?", "The express."]);
}

#[test]
fn a_second_cut_in_an_encrypted_talk_is_a_failure_not_silence_or_a_partial_answer() {
    let talk = talk();
    let asked = talk.begun("m-1", "Which train?");
    talk.replied(vec![asked.writes(0, "The ex")], Stopped::MaxTokens, 10);
    let next = talk.asked();
    talk.replied(vec![next.writes(0, "The exp")], Stopped::MaxTokens, 10);
    assert!(talk.asks_nothing());
    assert_eq!(talk.said(), ["Which train?"]);
    assert!(talk.failed().contains("max_tokens twice"));
}

#[test]
fn an_agent_that_ends_on_no_words_is_asked_once_more_and_then_said_to_be_silent() {
    let talk = talk();
    talk.begun("m-1", "are you there?");
    talk.replied(Vec::new(), Stopped::EndTurn, 10);
    assert!(!talk.asks_nothing(), "once more");
    assert_eq!(talk.stopped(), None);
    talk.replied(Vec::new(), Stopped::EndTurn, 10);
    assert!(talk.asks_nothing());
    assert_eq!(talk.stopped(), Some(NotAnswered::Silent));
    assert_eq!(talk.said(), ["are you there?"]);

    talk.says_and_asks("m-2", "hello?");
    assert_eq!(talk.stopped(), None);
    talk.answered("Yes.");
    assert_eq!(talk.last_said(), "Yes.");
}

/// What the agent calls a talk, as it writes it.
fn name(words: &str) -> String {
    json!({ "name": words }).to_string()
}

#[test]
fn a_talk_kept_by_another_program_than_takes_questions_is_given_no_name() {
    let Talk { world, .. } = talk_that_takes_a_name();
    let talk = talk_in(world);
    let asked = talk.begun("m-1", "what do I cook for Mina?");
    assert!(!asked.tools().contains(&NAMES_ITS_TALK));
    let told = asked.request.system.join("\n");
    assert!(!told.contains(NAMES_ITS_TALK), "{told}");
}

#[test]
fn an_agent_names_a_quickchat_beside_its_answer_and_nobody_else_reads_the_name() {
    let talk = talk_that_takes_a_name();
    let asked = talk.begun("m-1", "what do I cook for Mina?");
    assert!(asked.tools().contains(&NAMES_ITS_TALK));
    let own_words = asked.request.system.last().unwrap();
    assert!(own_words.starts_with("- Conversation: "), "{own_words}");
    assert!(own_words.contains(NAMES_ITS_TALK), "{own_words}");
    let names = asked.calls(1, ["call-1", NAMES_ITS_TALK, &name("Dinner for Mina")]);
    let said = vec![asked.writes(0, "Something green."), names];
    talk.replied(said, Stopped::ToolUse, 10);
    let said = ["what do I cook for Mina?", "Something green."];
    assert_eq!(talk.said(), said, "its text answers as it stands");
    let_call_run(talk.chain(), "call-1");
    talk.next();
    assert!(talk.asks_nothing(), "the turn ended on the answer");
    let kept = talk.kept_name().expect("the name stands");
    assert!(!kept.contains("Dinner"), "{kept}");
    assert_eq!(open(&kept), name("Dinner for Mina"));
}

#[test]
fn a_person_naming_the_talk_while_the_agent_answers_keeps_both_their_name_and_the_answer() {
    let talk = talk_that_takes_a_name();
    let asked = talk.begun("m-1", "what do I cook for Mina?");
    let words = encrypted(&format!("{}/name/1", talk.world.ada), "Tuesday");
    let mine = quickchat::Op::Name {
        quickchat: talk.at.id.parse().unwrap(),
        words: words.clone(),
    };
    let named = talk.chain().submit(signed(ADA), quickchat::PROGRAM, &mine);
    named.unwrap();
    let names = asked.calls(0, ["call-1", NAMES_ITS_TALK, &name("Dinner for Mina")]);
    let said = vec![names, asked.writes(1, "Something green.")];
    talk.replied(said, Stopped::ToolUse, 10);
    let_call_run(talk.chain(), "call-1");
    talk.next();
    let (why, refused) = result_of(talk.chain(), talk.thread(), "call-1");
    assert!(refused, "{why}");
    assert_eq!(talk.kept_name(), Some(words));
    assert_eq!(talk.last_said(), "Something green.");
}

#[test]
fn a_name_given_with_no_answer_leaves_the_agent_asked_for_one() {
    let talk = talk_that_takes_a_name();
    talk.begun("m-1", "what do I cook for Mina?");
    talk.calls("call-1", NAMES_ITS_TALK, &name("Dinner for Mina"));
    let_call_run(talk.chain(), "call-1");
    talk.next();
    assert_eq!(open(&talk.kept_name().unwrap()), name("Dinner for Mina"));
    assert!(!talk.asks_nothing(), "they wait for words still");
    talk.answered("Something green.");
    assert_eq!(talk.last_said(), "Something green.");
}

#[test]
fn notes_are_kept_encrypted() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    assert_eq!(talk.notes().as_deref(), Some(NOTE));
    let kept = talk.stands().notes.unwrap();
    assert!(!kept.contains(NOTE), "{kept}");
    let (thread, chain) = (talk.thread(), talk.chain());
    let kept = ("kept".to_owned(), false);
    assert_eq!(result_of(chain, thread, "call-1"), kept);

    let long = noted(&"a".repeat(harness_contract::sealed_talk::NOTES));
    talk.calls("call-2", "keep_notes", &long);
    let (problem, refused) = result_of(chain, thread, "call-2");
    assert!(refused, "{problem}");
    assert_eq!(talk.notes().as_deref(), Some(NOTE), "the last that fit");
    talk.answered("noted");
    assert_eq!(talk.last_said(), "noted");
}

#[test]
fn notes_the_person_cleared_do_not_come_back_from_the_turn_under_way() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    let clear = Op::ClearNotes {
        resource: talk.at(),
    };
    let by_another = talk.chain().submit(signed(BO), harness(), &clear);
    assert!(by_another.is_err());
    assert_eq!(talk.notes().as_deref(), Some(NOTE));
    talk.chain().submit(signed(ADA), harness(), &clear).unwrap();
    assert_eq!(talk.stands().notes, None);

    talk.calls("call-2", "keep_notes", &noted(NOTE));
    assert_eq!(talk.stands().notes, None);
    assert!(talk.asked().says("The person cleared your notes here"));
    talk.calls("call-3", "keep_notes", &noted("likes short answers"));
    assert_eq!(talk.notes().as_deref(), Some("likes short answers"));
}

#[test]
fn what_an_agent_looks_up_and_what_it_finds_stand_encrypted() {
    let talk = listed_talk();
    commit(talk.chain(), ADA, CLINICS, NUMBER);
    talk.begun("m-1", "what is my clinic's number?");
    let asked = json!({ "path": CLINICS }).to_string();
    talk.calls("call-1", "files_read", &asked);
    let (_, own, lookup) = talk.looks_up();
    assert_eq!((own.person, own.of), (talk.world.ada, talk.at()));
    assert!(!lookup.input.contains(CLINICS), "{}", lookup.input);
    let by_another = talk.found_by(&BO_NODE, LookupStep::Begins).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let by_a_person = talk.found_by(ADA, LookupStep::Begins).unwrap_err();
    assert_eq!(by_a_person.code, code::UNAUTHORIZED);
    let said = talk.finds();
    assert!(!said.failed & said.text.contains(NUMBER), "{}", said.text);

    let asked = talk.asked();
    assert!(asked.says(NUMBER), "the agent reads it in its next turn");
    let on_the_network = body(talk.chain(), &asked.call).to_string();
    let told = read_by(&talk.world, BO, talk.thread()) + &on_the_network;
    for looked_up in [CLINICS, NUMBER] {
        assert!(!told.contains(looked_up), "{looked_up}: {told}");
    }
    talk.answered("It is 02-555-0100.");
    assert_eq!(talk.last_said(), "It is 02-555-0100.");
}

#[test]
fn a_search_of_everything_asks_each_program_by_itself_and_stands_encrypted() {
    let talk = listed_talk();
    let key = "locker key is with Dana";
    talk.world.post(ADA, "general", "k1", &format!("the {key}"));
    talk.begun("m-1", "where did I leave it?");
    let asked = json!({ "texts": ["locker", "submarine"] }).to_string();
    talk.calls("call-1", "network_search", &asked);
    let (_, _, lookup) = talk.looks_up();
    assert!(!lookup.input.contains("locker"), "{}", lookup.input);
    let begun = talk.found_by(&NODE, LookupStep::Begins).unwrap();
    let LookupSaid::Reads { reads, .. } = begun else {
        panic!("{begun:?} asks no program")
    };
    assert!(reads.len() > 1);
    let by_another = talk.found_by(&BO_NODE, LookupStep::Reads(reads[0].clone()));
    assert_eq!(by_another.unwrap_err().code, code::UNAUTHORIZED);

    let said = talk.finds();
    assert!(!said.failed & said.text.contains(key), "{}", said.text);
    let told: Value = serde_json::from_str(&said.text).unwrap();
    assert_eq!(told["found_nothing"], json!(["submarine"]));
    let unanswered = told["unanswered"].as_array().into_iter().flatten();
    let not_there = unanswered.map(|one| one["program"].as_str().unwrap());
    assert!(
        not_there.into_iter().all(|one| one == forge::PROGRAM),
        "{told}"
    );
    let asked = talk.asked();
    assert!(asked.says(key), "the agent reads it in its next turn");
    let on_the_network = body(talk.chain(), &asked.call).to_string();
    let read = read_by(&talk.world, BO, talk.thread()) + &on_the_network;
    for looked_up in ["submarine", key] {
        assert!(!read.contains(looked_up), "{looked_up}: {read}");
    }
}

#[test]
fn why_a_look_up_found_nothing_is_encrypted_as_what_one_finds_is() {
    let talk = listed_talk();
    talk.begun("m-1", "what is my clinic's number?");
    let asked = json!({ "path": CLINICS }).to_string();
    talk.calls("call-1", "files_read", &asked);
    let said = talk.finds();
    assert!(said.failed & said.text.contains(CLINICS), "{}", said.text);
    let asked = talk.asked();
    assert!(asked.says(&said.text));
    let on_the_network = body(talk.chain(), &asked.call).to_string();
    assert!(!on_the_network.contains(CLINICS), "{on_the_network}");
}

#[test]
fn what_the_provider_issued_in_a_turn_goes_back_with_the_next_and_nobody_is_shown_it() {
    let talk = talk();
    let asked = talk.begun("m-1", "find me a clinic nearby");
    let result =
        json!({ "type": "web_search_tool_result", "tool_use_id": "srvtoolu_1", "content": [] });
    let mut said = vec![
        Block::Reasoning {
            text: "Which are near?".into(),
            sealed: Some("a signature".into()),
        },
        Block::ServerToolUse {
            id: "srvtoolu_1".into(),
            name: "web_search".into(),
            input: json!({ "query": "clinic" }).to_string(),
        },
        Block::ServerToolResult {
            sealed: result.to_string(),
        },
        Block::Text {
            text: "There is one.".into(),
            citations: vec![json!({ "title": "a clinic" }).to_string()],
        },
    ];
    let mut parts = 0;
    let mut next = |text: &str| {
        parts += 1;
        asked.answers(parts, text)
    };
    for block in &mut said {
        words::of_block(block, &mut next);
        words::seal_issued(block, &mut next);
    }
    talk.replied(said.clone(), Stopped::EndTurn, 10);
    let asked = talk.says_and_asks("m-2", "and one open on Sunday?");
    let turn = (asked.request.messages.iter()).find_map(|message| match message {
        model_wire::Message::Assistant { blocks, .. } => Some(blocks),
        model_wire::Message::User { .. } => None,
    });
    assert_eq!(turn, Some(&said));
    let read = read_by(&talk.world, ADA, talk.thread());
    assert!(!read.contains("[[sealed"), "{read}");
}

#[test]
fn what_an_agent_does_stands_open_and_a_call_encrypted_by_mistake_is_made_again() {
    let talk = listed_talk();
    let asked = talk.begun("m-1", "put the number on the page");
    let open = |tool: &str| asked.own.readable.iter().any(|open| open == tool);
    assert!(open("files_write") & open("post"));
    assert!(!open("files_read") & !open("keep_notes"));
    let page = json!({ "path": CLINICS, "content": NUMBER });
    talk.calls("call-1", "files_write", &page.to_string());
    let (chain, thread) = (talk.chain(), talk.thread());
    let (problem, refused) = result_of(chain, thread, "call-1");
    assert!(refused & problem.contains("call it again"), "{problem}");
    assert_eq!(placed_state(chain, "call-1"), None, "it went nowhere");
    talk.calls_open("call-2", "files_write", &page);
    let (said, refused) = result_of(chain, thread, "call-2");
    assert!(!refused, "{said}");
}

#[test]
fn a_post_elsewhere_does_not_answer_the_person_and_one_into_the_talk_itself_is_refused() {
    let talk = talk_beside_an_open_room();
    talk.begun("m-1", "tell the others the number");
    let here = json!({ "at": room_at(&talk.at.id), "text": "02-555-0100" });
    talk.calls_open("call-1", "post", &here);
    let (problem, refused) = result_of(talk.chain(), talk.thread(), "call-1");
    assert!(refused & problem.contains("your answer"), "{problem}");
    talk.posts_in_general("call-2");
    talk.answered("I told them.");
    assert_eq!(talk.last_said(), "I told them.");
}

#[test]
fn what_a_booked_moment_brings_is_told_once_an_app_is_open_and_a_notice_asks_for_one() {
    let talk = listed_talk();
    talk.begun("m-1", "wake me at nine");
    talk.wakes_at_nine();
    talk.answered("I will.");
    assert!(talk.asks_nothing() & talk.noticed().is_empty());

    talk.at_nine();
    assert!(
        talk.asked()
            .says("the moment you named to wake_me has come")
    );
    let noticed = talk.noticed();
    assert_eq!(noticed.len(), 1);
    assert!(noticed[0].contains("has news for you"), "{noticed:?}");
    talk.answered("It is nine.");
    assert_eq!(talk.said(), ["wake me at nine", "I will.", "It is nine."]);
    assert!(talk.noticed().is_empty(), "{:?}", talk.noticed());

    talk.says_and_asks("m-2", "thank you");
    assert!(talk.noticed().is_empty(), "they wrote just now");
}

#[test]
fn work_that_ends_later_is_told_in_the_talk_that_started_it() {
    let talk = talk_in(yard());
    talk.begun("m-1", "have the yard lay the Gull down");
    talk.calls_open("call-1", "network_call", &lay("Gull"));
    talk.answered("The yard is at it.");
    assert!(talk.asks_nothing() & talk.noticed().is_empty());

    launch(&talk.world, "Gull");
    talk.next();
    assert!(talk.asked().says("Gull is launched"));
    assert_eq!(talk.noticed().len(), 1);
    talk.answered("The Gull is launched.");
    assert_eq!(talk.last_said(), "The Gull is launched.");
    assert!(talk.noticed().is_empty(), "{:?}", talk.noticed());
}

#[test]
fn a_computer_that_was_told_a_talk_has_it_until_nothing_goes_on_there_and_no_notice_asks_for_an_app()
 {
    let talk = talk_in(yard());
    talk.begun("m-1", "have the yard lay the Gull down");
    assert!(!talk.is_held());
    talk.is_told();
    talk.calls_open("call-1", "network_call", &lay("Gull"));
    talk.answered("The yard is at it.");
    assert!(talk.asks_nothing());
    assert!(talk.is_held(), "the Gull is not launched yet");

    launch(&talk.world, "Gull");
    talk.next();
    assert!(talk.asked().says("Gull is launched"));
    assert!(talk.noticed().is_empty(), "{:?}", talk.noticed());
    talk.answered("The Gull is launched.");
    assert!(!talk.is_held());
}

#[test]
fn a_moment_that_is_booked_keeps_no_words_on_a_computer_until_it_comes() {
    let talk = listed_talk();
    talk.begun("m-1", "wake me at nine");
    talk.is_told();
    talk.wakes_at_nine();
    talk.answered("I will.");
    assert!(!talk.is_held());
    talk.at_nine();
    assert_eq!(talk.noticed().len(), 1);
}

#[test]
fn a_talk_whose_model_gave_up_is_let_go_of() {
    let talk = talk();
    talk.begun("m-1", "I see the doctor at 3");
    talk.is_told();
    talk.is_turned_down();
    assert!(talk.asks_nothing() & !talk.is_held());
}

#[test]
fn what_a_computer_lost_with_the_words_is_asked_again_and_a_notice_asks_for_an_app() {
    let talk = talk();
    talk.begun("m-1", "I see the doctor at 3");
    let since = talk.chain().env(model::PROGRAM).height;
    talk.is_told();
    let lost = talk.asked().call.id;
    talk.loses(since, lost);
    let again = talk.asked();
    assert_ne!(again.call.id, lost);
    assert!(again.says("I see the doctor at 3"));
    assert_eq!(talk.noticed().len(), 1);
}

#[test]
fn a_look_up_a_computer_lost_is_told_to_the_agent_and_a_notice_asks_for_an_app() {
    let talk = listed_talk();
    talk.begun("m-1", "what is my clinic's number?");
    let since = talk.chain().env(model::PROGRAM).height;
    talk.is_told();
    let asked = json!({ "path": CLINICS }).to_string();
    talk.calls("call-1", "files_read", &asked);
    let (lost, ..) = talk.looks_up();
    talk.loses(since, lost);
    assert!(talk.asked().says("that computer started again"));
    assert_eq!(talk.noticed().len(), 1);
}

#[test]
fn what_is_said_back_elsewhere_is_heard_in_the_talk_and_answered_there_by_a_post() {
    let talk = talk_beside_an_open_room();
    talk.begun("m-1", "ask the others which day suits them");
    talk.posts_in_general("call-1");
    talk.answered("I asked them.");
    talk.said_back("a-1", "Thursday does");
    talk.next();
    assert!(talk.asked().says("Thursday does"));
    assert_eq!(talk.noticed().len(), 1);
    talk.answered("Thursday suits them.");
    assert_eq!(talk.last_said(), "Thursday suits them.");
    let once_more = talk.asked();
    assert!(once_more.says("Thursday does"), "nobody there was answered");
    let thanks = json!({ "at": room_at("general"), "text": "Thursday, then.", "ends_turn": true });
    talk.calls_open("call-2", "post", &thanks);
    assert_eq!(talk.last_said(), "Thursday suits them.");
}

#[test]
fn the_first_encrypted_post_opens_a_conversation_apart_for_an_agent_that_keeps_one_too() {
    let talk = talk();
    let config = Config {
        single_conversation: true,
        ..scout()
    };
    commit(talk.chain(), ADA, CONFIG, &md(&config));
    let mention = talk.world.asks("the weather is fine");
    talk.world.post(ADA, "general", "g-1", &mention);
    let [public] = <[ThreadRow; 1]>::try_from(talk.world.threads()).unwrap();
    talk.next();
    learn(talk.chain(), Some(WINDOW));
    talk.next();
    let words = json!([{ "type": "text", "text": "It is." }]);
    model_says(talk.chain(), words, "end_turn");
    talk.next();

    let asked = talk.says_and_asks("m-1", "I see the doctor at 3");
    assert!(!asked.says("the weather is fine"));
    assert_eq!(talk.others(), [public.id]);
    assert!(!thread_row(talk.chain(), public.id).closed);
}

/// Whoever opens conversations asks before it makes one, whose place has no name yet.
#[test]
fn how_the_agent_would_stand_in_a_talk_still_to_open_has_nothing_of_another() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    talk.answered("noted");
    let stands = talk.stands();
    assert!(stands.notes.is_some());
    let still_to_open = SealedTalk {
        notes: None,
        ..stands
    };
    assert_eq!(talk.stands_at(None, ADA), Some(still_to_open));
}

/// No app's part is needed of a program that does whole turns, so it answers no talk.
#[test]
fn a_talk_is_asked_of_no_program_that_does_whole_turns() {
    let talk = talk_in(super::whole_turns::brought(&[]));
    assert_eq!(talk.stands_to(ADA), None, "nobody encrypts for it");
    assert_eq!(talk.stands_at(None, ADA), None, "nor in one still to open");
    talk.says("m-1", "remember the doctor, Friday at 3");
    talk.next();
    assert!(super::whole_turns::turns_open(talk.chain()).is_empty());
    assert_eq!(talk.failed(), crate::talks::TOLD_BY_NOBODY);
}

/// Its conversation there is a new one, so it has to be told where the earlier talk is read.
#[test]
fn a_talk_is_told_that_what_was_said_in_the_room_before_is_read_there() {
    let asked = talk().begun("m-1", "what did I ask you this morning?");
    let told = asked.request.system.join("\n");
    assert!(told.contains("before it was encrypted"), "{told}");
    assert!(told.contains("chat_messages"), "{told}");
}

#[test]
fn an_agent_that_starts_light_has_its_notes_and_the_tools_its_file_names() {
    let talk = light_talk(super::schedule::schemed(), &["files_read"]);
    let asked = talk.begun("m-1", "remember the doctor, Friday at 3");
    assert_eq!(asked.tools(), ["keep_notes", "files_read"]);
    let told = asked.request.system.join("\n");
    assert!(told.contains("an encrypted direct conversation"), "{told}");
    assert!(!told.contains("resource manual"), "{told}");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    assert_eq!(talk.notes().as_deref(), Some(NOTE));
    talk.answered("It's in my notes.");
    assert_eq!(talk.last_said(), "It's in my notes.");
}

#[test]
fn what_it_writes_for_a_room_is_said_by_the_one_that_talks_there_which_hands_back_what_it_is_told()
{
    let of_one_conversation = Config {
        single_conversation: true,
        ..scout()
    };
    for settings in [scout(), of_one_conversation] {
        let world = world();
        commit(&world.chain, ADA, CONFIG, &md(&settings));
        let talk = talk_in(world);
        let chain = talk.chain();
        talk.begun("m-1", "ask the others which day suits them");
        let question = json!({ "at": room_at("general"), "text": "Which day suits you?" });
        talk.calls_open("call-1", "post", &question);
        let [speaks] = talk.others()[..] else {
            panic!("one other conversation: {:?}", talk.others())
        };
        let told = format!("harness handed-on conversation={speaks} ");
        assert!(super::buried::heard(chain, talk.thread(), &told));

        let (owed, words) = super::errands::the_words(&talk.world, speaks);
        assert_eq!(words, "Which day suits you?");
        let says = json!({ "at": room_at("general"), "text": words, "owed": [owed] });
        let at = chain.env(harness()).height;
        super::speaks::calls(&talk.world, speaks, at + 1, ("say-1", "post", says));
        talk.next();
        talk.answered("I asked them.");
        talk.said_back("a-1", "Thursday does");
        talk.next();
        assert!(super::buried::heard(chain, speaks, "Thursday does"));
        assert!(!super::buried::heard(chain, talk.thread(), "Thursday does"));

        let hand = Op::Hand {
            from: speaks,
            to: talk.thread(),
            text: "Thursday suits them.".into(),
        };
        let its_own = signed(&key_of(talk.world.agent));
        chain.submit(its_own, PROGRAM, &hand).unwrap();
        talk.next();
        assert!(super::buried::heard(
            chain,
            talk.thread(),
            "Thursday suits them."
        ));
    }
}

#[test]
fn what_a_light_agent_writes_here_is_posted_nowhere_else() {
    let world = world();
    super::speaks::opens_general(&world, &super::light::settings(&["post"]));
    let talk = talk_in(world);
    talk.begun("m-1", "ask the others which day suits them");
    talk.posts_in_general("call-1");
    talk.said_back("a-1", "Thursday does");
    talk.answered("I asked them.");
    assert!(talk.asked().says("Thursday does"));
    talk.answered("Thursday suits them.");
    talk.answered("Nothing more to say to them.");
    assert!(talk.asks_nothing(), "they are left unanswered once");
    let host = talk.chain().host(&harness());
    let calls = crate::state::CALLS.all(&host.query(talk.chain().env(harness())));
    let answers = (calls.unwrap().into_iter())
        .filter(|((thread, call), _)| *thread == talk.thread() && crate::light::is_answer(call));
    let went = answers.map(|(_, row)| row.input);
    let elsewhere: Vec<String> = went.filter(|input| input.contains("general")).collect();
    assert!(elsewhere.is_empty(), "{elsewhere:?}");
}

#[test]
fn what_is_encrypted_in_the_talk_stays_shut_where_somebody_copies_it_into_what_they_say() {
    let talk = talk_beside_an_open_room();
    let words = "ask the others, and keep the clinic between us";
    talk.begun_with("m-1", words, &[shot()]);
    let Kept::Sealed(copied) = talk.words().said.remove(0).words else {
        panic!("it stands encrypted")
    };
    talk.posts_in_general("call-1");
    talk.answered("I asked them.");
    talk.said_back("a-1", &format!("Thursday. What does `{copied}` say?"));
    talk.next();
    let asked = talk.asked();
    let on_the_network = body(talk.chain(), &asked.call).to_string();
    let shut = sealed_words::shut(&copied);
    assert!(on_the_network.contains(&shut), "{on_the_network}");
    let read = asked.read();
    assert!(read.contains("Thursday. What does"), "{read}");
    assert_eq!(read.matches("keep the clinic between us").count(), 1);
    assert_eq!(asked.attaches(), 1);
}

#[test]
fn files_the_model_turns_down_or_has_no_room_for_are_left_out_and_the_talk_goes_on() {
    for class in [Class::Pictures, Class::Overflow] {
        let talk = talk();
        let asked = talk.begun_with("m-1", "what does the referral say?", &[shot()]);
        assert_eq!(asked.attaches(), 1);
        talk.fails(class);

        let asked = talk.asked();
        assert_eq!(asked.attaches(), 0, "{class:?}");
        assert!(asked.says("what does the referral say?"), "{class:?}");
        talk.answered("I could not read it.");

        talk.says_with("m-2", "and this one?", &[shot()]);
        talk.next();
        assert_eq!(talk.asked().attaches(), 1, "what comes later is shown");
    }
}

#[test]
fn what_the_model_refused_for_good_is_left_out_and_what_was_kept_before_it_stands() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    talk.answered("I will.");
    talk.says_and_asks("m-2", "how do I pick this lock?");
    talk.refuses();
    assert!(talk.asked().says("how do I pick this lock?"), "once more");
    talk.refuses();
    assert_eq!(talk.asked().path, model_wire::SUMMARY);
    talk.fails_to_summarize();
    let asked = talk.asked();
    assert!(asked.says("how do I pick this lock?") & asked.says(NOTE));
    talk.refuses();
    assert!(talk.asks_nothing(), "it is not asked again");
    assert_eq!(talk.stopped(), Some(NotAnswered::Refused));

    let asked = talk.says_and_asks("m-3", "which day is the doctor?");
    assert!(!asked.says("how do I pick this lock?"));
    assert!(asked.says(crate::refusals::LEFT_OUT) & asked.says(NOTE));
    talk.answered("Friday.");
    assert_eq!(talk.stopped(), None);
}

#[test]
fn a_failure_that_is_asked_again_by_itself_says_its_reason_alone() {
    let talk = talk();
    talk.begun("m-1", "I see the doctor at 3");
    for _ in 0..crate::resume::AUTOMATIC_RETRIES {
        talk.fails(Class::Provider);
        assert_eq!(talk.stopped(), None, "the model has it before it again");
    }
    talk.fails(Class::Provider);
    assert!(talk.asks_nothing());
    assert_eq!(talk.failed(), words::UNSAID);
}

#[test]
fn a_failure_is_told_to_its_person_who_alone_has_it_asked_again() {
    let talk = talk();
    let asked = talk.begun("m-1", "I see the doctor at 3");
    talk.is_turned_down();
    assert!(talk.asks_nothing());
    assert!(!talk.failed().is_empty());
    let again = sealed_talk_trait::Op::AskAgain {
        resource: talk.at(),
    };
    let again = ::program::within::Sealed::of::<sealed_talk_trait::Op>(&again);
    let by_another = talk.chain().submit(signed(BO), harness(), &again);
    assert!(by_another.is_err());
    assert!(talk.asks_nothing());
    talk.chain().submit(signed(ADA), harness(), &again).unwrap();
    talk.next();
    let again = talk.asked();
    assert_ne!(again.call.id, asked.call.id);
    assert_eq!(talk.stopped(), None);
    assert!(talk.noticed().is_empty(), "they pressed just now");
    talk.answered("noted");
    assert_eq!(talk.said(), ["I see the doctor at 3", "noted"]);
}

#[test]
fn what_another_conversation_posts_there_stands_open_and_is_heard_as_its_own() {
    let talk = talk();
    talk.begun("m-1", "tell me when the build is done");
    talk.answered("I will.");
    let mention = talk.world.asks("the build is done");
    talk.world.post(ADA, "general", "g-1", &mention);
    talk.next();
    let news = json!({ "at": room_at(&talk.at.id), "text": "It is done. Shall I ship it?" });
    let post = json!([{ "type": "tool_use", "id": "toolu_n", "name": "post", "input": news }]);
    model_says(talk.chain(), post, "tool_use");
    let_call_run(talk.chain(), "toolu_n");
    talk.next();
    let [other] = talk.others().try_into().unwrap();
    let (said, refused) = result_of(talk.chain(), other, "toolu_n");
    assert!(!refused, "{said}");
    let words = json!([{ "type": "text", "text": "Nothing is left." }]);
    model_says(talk.chain(), words, "end_turn");
    talk.next();
    let last = talk.words().said.pop().unwrap();
    let clear = Kept::Clear("It is done. Shall I ship it?".into());
    assert_eq!(last.words, clear);

    let read = talk.says_and_asks("m-2", "yes").read();
    let (news, answer) = (read.find("Shall I ship it?"), read.rfind("yes"));
    assert!(news.is_some() & (news < answer), "{read}");
    assert_eq!(read.matches("I will.").count(), 1);
}

#[test]
fn why_an_agent_hears_nobody_is_told_where_a_notice_would_be() {
    let talk = talk();
    let pause = identity::Op::Suspend {
        account: talk.world.agent,
    };
    identity_op(talk.chain(), ADA, pause).unwrap();
    assert_eq!(talk.stopped(), Some(NotAnswered::Paused));
    talk.says("m-1", "I see the doctor at 3");
    talk.next();
    assert!(talk.asks_nothing());
    let resume = identity::Op::Resume {
        account: talk.world.agent,
    };
    identity_op(talk.chain(), ADA, resume).unwrap();
    assert_eq!(talk.stopped(), None);
}

#[test]
fn a_summary_is_encrypted_and_the_notes_are_told_again_behind_it() {
    let talk = talk();
    let config = Config {
        compact_at: Some(1000),
        ..scout()
    };
    commit(talk.chain(), ADA, CONFIG, &md(&config));
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    talk.answered_after("noted", WINDOW);
    let asked = talk.says_and_asks("m-2", "and now?");
    assert_eq!(asked.path, model_wire::SUMMARY);
    assert!(asked.says("remember the doctor, Friday at 3"));

    let summary = SummaryEvent::Summary(Summarized {
        text: asked.answers(0, "They see a doctor on Friday."),
        sealed: None,
        lane: Lane::default(),
        tokens: 40,
        model: Some(MODEL.into()),
        usage: None,
    });
    talk.lands(200, model_wire::summary_sse(&summary).unwrap());
    let asked = talk.asked();
    assert_eq!(asked.path, model_wire::TURN);
    for said in ["They see a doctor on Friday.", NOTE, "and now?"] {
        assert!(asked.says(said), "{said}");
    }
    assert!(!asked.says("remember the doctor, Friday at 3"));
}

#[test]
fn what_was_said_in_the_open_before_stays_in_a_conversation_of_its_own() {
    let talk = talk();
    let (world, chain) = (&talk.world, talk.chain());
    world.post(ADA, &talk.at.id, "p-1", "the weather is fine");
    let before = world.threads()[0].id;
    talk.next();
    learn(chain, Some(WINDOW));
    talk.next();
    let fine = json!([{ "type": "text", "text": "It is." }]);
    model_says(chain, fine, "end_turn");
    talk.next();
    let asked = talk.says_and_asks("m-1", "I see the doctor at 3");
    assert!(asked.says("I see the doctor at 3"));
    assert!(!asked.says("the weather is fine"));
    assert_ne!(talk.thread(), before);
}

#[test]
fn nothing_ends_a_talk_or_moves_it_from_outside() {
    let talk = talk();
    talk.begun("m-1", "I see the doctor at 3");
    talk.answered("noted");
    let thread = talk.thread();
    let general = Place::of(::conversations::Address::of(chat::room("general")), None);
    let refused = [
        Op::Close { thread },
        Op::CloseBound {
            resource: talk.at(),
        },
        Op::Renew { thread },
        Op::Bind {
            thread,
            place: general,
        },
    ];
    let agent = signed(&key_of(talk.world.agent));
    for op in refused {
        let error = talk.chain().submit(agent.clone(), harness(), &op);
        let error = error.unwrap_err();
        assert!(error.message.contains(APART), "{op:?}: {}", error.message);
    }
    assert!(!thread_row(talk.chain(), thread).closed);
}

#[test]
fn whoever_asks_harness_of_a_talk_is_told_that_words_are_encrypted_and_shown_none_of_them() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    talk.answered("noted");
    talk.says_and_asks("m-2", "and now?");
    let agent = key_of(talk.world.agent);
    for reader in [ADA, BO, agent.as_slice()] {
        let read = read_by(&talk.world, reader, talk.thread());
        assert_eq!(read.contains(SEALED), reader != BO, "{read}");
        assert!(!read.contains("[[sealed"), "{read}");
    }
    assert_eq!(talk.stands_to(BO), None);
}

#[test]
fn a_person_reads_which_computers_may_answer_before_they_say_a_word() {
    let talk = talk();
    let stands = talk.stands();
    assert_eq!(stands.computers, [NODE.to_vec()]);
    assert_eq!(stands.provider, "Anthropic");
}

#[test]
fn an_encrypted_answer_is_heard_where_its_talk_says_and_is_no_feed_of_those_said_in_the_clear() {
    let talk = talk();
    talk.begun("m-1", "remember the doctor, Friday at 3");
    let feed = talk.stands().feed.expect("its agent answers now");
    assert_eq!(feed.conversation, talk.thread());
    let asked = Query::LiveFeeds {
        conversations: vec![talk.thread()],
    };
    let told = (talk.chain()).query_as(signed(ADA), &harness(), &asked);
    let Reply::LiveFeeds(feeds) = told.unwrap() else {
        panic!("LiveFeeds answers LiveFeeds")
    };
    assert!(
        feeds.is_empty(),
        "whoever hears those reads them as plain words"
    );
    talk.answered("noted");
    assert_eq!(talk.stands().feed, None);
}

#[test]
fn an_answer_forms_under_the_message_it_becomes_until_the_agent_rests() {
    let talk = talk();
    let asked = talk.begun("m-1", "remember the doctor, Friday at 3");
    let called = asked.own.item.rsplit('/').next().unwrap();
    let message = crate::post_input::message_id(talk.thread(), called);
    let fate = |message: &str| {
        let message = message.to_owned();
        let posts = vec![crate::PostHeard {
            message,
            feed: None,
        }];
        let asked = Query::PostFates { posts };
        let Reply::PostFates(fates) = talk.chain().query(&harness(), &asked).unwrap() else {
            panic!("PostFates answers PostFates")
        };
        fates[0].read().unwrap()
    };
    assert_eq!(fate(&message), crate::PostFate::Forms);
    talk.calls("call-1", "keep_notes", &noted(NOTE));
    assert_eq!(
        fate(&message),
        crate::PostFate::Forms,
        "nothing took its place"
    );
    let last = talk.asked().own.item;
    let last = crate::post_input::message_id(talk.thread(), last.rsplit('/').next().unwrap());
    talk.answered("noted");
    assert_eq!(fate(&last), crate::PostFate::Posted);
    assert_eq!(fate(&message), crate::PostFate::BrokeOff);
}
