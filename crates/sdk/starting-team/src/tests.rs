use std::cell::Cell;
use std::task::Poll;

use abi::BlobId;
use abi::bulk;
use metrics_contract::Counted;
use program::Interface;
use triggers_contract::{Is, Than};

use super::*;
use crate::sentences::PACK;

const CHIEF: u64 = 20;
const TEAM: u64 = 7;
const FOUNDER: u64 = 4;
const PICTURES: u8 = 100;
const WORDS: &str = "Hi, I'm chief.";

fn planned() -> Plan {
    let model = Model {
        provider: "anthropic".into(),
        id: "claude-opus-5-5".into(),
        thinking: None,
    };
    let ground = Ground {
        rooms: every_room(Filed::InTheFolderMadeForThem),
        watched: Some(watched()),
    };
    ground.plan(&model)
}

fn watched() -> Watched {
    Watched {
        harness: harness_contract::PROGRAM.to_owned(),
        triggers: triggers_contract::PROGRAM.to_owned(),
        pace: Some(1_000),
    }
}

fn every_room(filed: Filed) -> Unopened {
    Unopened {
        rooms: rooms().collect(),
        filed,
    }
}

fn opened_all(filed: Filed) -> Vec<Step> {
    every_room(filed).steps().unwrap()
}

fn steps(plan: &Plan) -> Vec<Step> {
    let ids = |many: usize, from: u8| {
        let ids = (0..many).map(|nth| BlobId::Sha256([from + nth as u8; 32]));
        ids.collect()
    };
    let pictures = ids(pictures().len(), PICTURES);
    let chunks = ids(chunks(&plan.files).len(), 0);
    plan.steps(chunks, pictures, WORDS).unwrap()
}

fn run(steps: &[Step]) -> Vec<(String, Vec<u8>)> {
    let mut outputs: Vec<Vec<u8>> = Vec::new();
    let mut ran = Vec::new();
    for step in steps {
        let payload = bulk::payload(step, &outputs).unwrap();
        let created = outputs.len() as u64;
        let output = match step.target.as_str() {
            identity::PROGRAM => match abi::decode(&payload).unwrap() {
                identity::Op::CreateAgent { .. } => abi::encode(&(CHIEF + created)),
                _ => Vec::new(),
            },
            ownership::PROGRAM => match abi::decode(&payload).unwrap() {
                ownership::Op::Create { .. } => abi::encode(&TEAM),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        outputs.push(output);
        ran.push((step.target.clone(), payload));
    }
    ran
}

fn ops<O: borsh::BorshDeserialize>(ran: &[(String, Vec<u8>)], program: &str) -> Vec<O> {
    ran.iter()
        .filter(|(target, _)| target == program)
        .map(|(_, payload)| abi::decode(payload).unwrap())
        .collect()
}

#[test]
fn chief_manages_every_member_and_itself_with_the_numbers_the_bulk_answers() {
    let ran = run(&steps(&planned()));
    let handed: Vec<(u64, u64)> = ops(&ran, identity::PROGRAM)
        .into_iter()
        .filter_map(|op| match op {
            identity::Op::SetManager { account, manager } => Some((account, manager)),
            _ => None,
        })
        .collect();
    // Itself last: an agent handed to it by somebody who doesn't manage it is not wanted yet (identity).
    assert_eq!(
        handed,
        [(CHIEF + 2, CHIEF), (CHIEF + 1, CHIEF), (CHIEF, CHIEF)]
    );
}

#[test]
fn every_member_starts_in_a_face_of_its_own_with_a_picture_for_each_look() {
    use identity::Look::{Asking, Asleep, Glad, Stuck, Working, WorkingOn};
    let mut put = pictures();
    let mut worn = Vec::new();
    for op in ops(&run(&steps(&planned())), identity::PROGRAM) {
        match op {
            identity::Op::SetAvatar { account, avatar } => worn.push((account, None, avatar)),
            identity::Op::SetLook {
                account,
                look,
                picture,
            } => worn.push((account, Some(look), picture)),
            _ => {}
        }
    }
    let looks = [None]
        .into_iter()
        .chain([Asleep, Working, WorkingOn, Asking, Glad, Stuck].map(Some));
    let of_each = [CHIEF, CHIEF + 1, CHIEF + 2]
        .into_iter()
        .flat_map(|account| looks.clone().map(move |look| (account, look)));
    let wanted = (PICTURES..).zip(of_each).map(|(nth, (account, look))| {
        let picture = BlobId::Sha256([nth; 32]);
        (account, look, Some(picture))
    });
    assert_eq!(worn, wanted.collect::<Vec<_>>());
    assert_eq!(put.len(), worn.len());
    put.sort();
    put.dedup();
    assert_eq!(put.len(), worn.len(), "no two pictures are alike");
}

#[test]
fn every_file_of_the_team_is_chiefs_to_write() {
    let plan = planned();
    let ran = run(&steps(&plan));
    let owned: Vec<ownership::Op> = ops(&ran, ownership::PROGRAM);
    let written = Writers::Listed(vec![Party::Account(CHIEF)]);
    assert!(matches!(&owned[0], ownership::Op::Create { write, .. } if *write == written));
    let linked: Vec<_> = owned[1..]
        .iter()
        .map(|op| match op {
            ownership::Op::Relink { key, policy, .. } => (key.clone(), *policy),
            other => panic!("only relinks follow the policy: {other:?}"),
        })
        .collect();
    let guarded = plan.files.iter().map(|(path, _)| files::guard_key(path));
    assert_eq!(linked, guarded.map(|key| (key, TEAM)).collect::<Vec<_>>());
}

#[test]
fn the_first_rooms_reach_chief_and_nobody_else_listens() {
    let plan = planned();
    let listens = |name: &str| {
        let path = configuration_path(name);
        let (_, bytes) = plan.files.iter().find(|(at, _)| *at == path).unwrap();
        let Ok(config) = Config::parse(bytes) else {
            panic!("{path} reads as an agent's configuration");
        };
        config.listen
    };
    assert_eq!(listens("chief"), rooms().collect::<Vec<_>>());
    assert!(listens("tech").is_empty());
    assert!(listens("reviewer").is_empty());
}

#[test]
fn a_room_is_filed_in_the_teams_folder_right_after_it_opens_and_only_where_a_workspace_runs() {
    let targets = |filed: Filed| -> Vec<String> {
        let steps = opened_all(filed).into_iter();
        steps.map(|step| step.target).collect()
    };
    let (chat, tree) = (chat_contract::PROGRAM, hierarchy_contract::PROGRAM);
    let made = targets(Filed::InTheFolderMadeForThem);
    let each = rooms().count();
    assert_eq!(made, [vec![tree], [chat, tree].repeat(each)].concat());
    assert_eq!(targets(Filed::InTheFolder), [chat, tree].repeat(each));
    assert_eq!(targets(Filed::Nowhere), [chat].repeat(each));
    let none_to_open = Unopened {
        rooms: Vec::new(),
        filed: Filed::InTheFolderMadeForThem,
    };
    let steps = none_to_open.steps().unwrap();
    assert!(steps.is_empty(), "no folder is made for no room");
}

#[test]
fn the_teams_folder_says_what_it_is_for_and_each_room_goes_into_it() {
    let sent = opened_all(Filed::InTheFolderMadeForThem).into_iter();
    let sent: Vec<(String, Vec<u8>)> = sent.map(|step| (step.target, step.payload)).collect();
    let filed: Vec<hierarchy_contract::Op> = ops(&sent, hierarchy_contract::PROGRAM);
    let Op::CreateFolder {
        name, description, ..
    } = &filed[0]
    else {
        panic!("the folder is made before what goes in it: {filed:?}");
    };
    assert_eq!(name, ONBOARDING.folder);
    let mut rooms = rooms();
    assert!(rooms.all(|room| description.contains(&format!("#{room}"))));
    for op in &filed[1..] {
        let is_in_it =
            matches!(op, Op::FileByPath { folders, .. } if folders == &[ONBOARDING.folder]);
        assert!(is_in_it, "{op:?}");
    }
}

#[test]
fn each_member_starts_with_the_providers_own_web_tools() {
    let plan = planned();
    for member in ONBOARDING.members {
        let path = configuration_path(member.name);
        let (_, bytes) = plan.files.iter().find(|(at, _)| *at == path).unwrap();
        let config = Config::parse(bytes).unwrap_or_else(|_| panic!("{path} reads"));
        assert_eq!(config.server_tools, ServerTool::ALL, "{}", member.name);
    }
}

#[test]
fn every_step_of_a_tool_over_the_folder_names_the_node_the_folder_is_on() {
    let node = [3; 32];
    let there = step_on(&node);
    assert!(there.contains(&abi::hex(&node)), "{there}");
    let tools: Vec<(String, Vec<u8>)> = working_tools("/home/tech-21", &node).collect();
    assert_eq!(tools.len(), ONBOARDING.tools.len());
    for (path, bytes) in tools {
        assert!(path.starts_with("/home/tech-21/tools/"), "{path}");
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains(&there), "{path}");
        assert_eq!(
            text.matches(STEP).count(),
            text.matches(&there).count(),
            "{path}"
        );
    }
}

#[test]
fn the_bulk_that_makes_the_team_writes_in_no_home_since_no_member_has_a_number_yet() {
    let planned = planned().files;
    assert!(!planned.iter().any(|(path, _)| path.starts_with("/home/")));
}

#[test]
fn a_file_first_written_on_a_resume_is_chiefs_to_write_too() {
    let files: Vec<(String, Vec<u8>)> = working_tools("/home/chief", &[3; 32]).collect();
    let ids = (0..chunks(&files).len()).map(|nth| BlobId::Sha256([nth as u8; 32]));
    let unguarded = vec!["/home/chief/tools/bash.toml".to_owned()];
    let steps = rewriting(&files, ids.collect(), None, &unguarded, TEAM).unwrap();
    let sent: Vec<(String, Vec<u8>)> = (steps.into_iter())
        .map(|step| (step.target, step.payload))
        .collect();
    let guards: Vec<files::Op> = ops(&sent, files::PROGRAM);
    assert!(matches!(&guards[1..], [files::Op::Guard { path }] if *path == unguarded[0]));
    let linked: Vec<ownership::Op> = ops(&sent, ownership::PROGRAM);
    assert_eq!(linked, [relinked(&unguarded[0], TEAM)]);
}

const LIST: &str = "duck://studio-0f3a5c7e/@ducktape-industries/pages/1";

fn says(languages: &[&str], list: Option<&str>, builds: bool) -> String {
    let languages: Vec<String> = languages.iter().map(|tag| (*tag).to_owned()).collect();
    let words = || first_words(FOUNDER, list.map(str::to_owned), builds);
    PACK.speech(&languages).saying(words)
}

#[test]
fn chief_says_its_first_words_before_it_manages_itself() {
    let ran = run(&steps(&planned()));
    let said: Vec<harness_contract::Op> = ops(&ran, harness_contract::PROGRAM);
    let [harness_contract::Op::SpeakFor { agent, text, .. }] = said.as_slice() else {
        panic!("chief is had to speak once: {said:?}");
    };
    assert_eq!((*agent, text.as_str()), (CHIEF, WORDS));
    let speaks = ran
        .iter()
        .position(|(program, _)| program == harness_contract::PROGRAM);
    let after = &ran[speaks.unwrap() + 1..];
    let handed: Vec<identity::Op> = ops(after, identity::PROGRAM);
    assert_eq!((after.len(), handed.len()), (3, 3));
    assert!(matches!(
        handed.last(),
        Some(identity::Op::SetManager { account, manager }) if account == manager
    ));
}

#[test]
fn chief_opens_with_the_same_script_in_every_language() {
    let english = says(&[], Some(LIST), true);
    assert!(english.starts_with("Hi <@4>, I'm chief"), "{english}");
    assert!(
        english.ends_with("If you'd like to bring your work over, I can help with that too."),
        "{english}"
    );
    assert_eq!(says(&["ja", "en"], Some(LIST), true), english);
    assert_eq!(says(&["ko-KR", "en"], Some(LIST), true), english);
}

#[test]
fn chiefs_first_words_give_the_list_and_an_app_to_make_only_where_there_is_one() {
    let whole = says(&[], Some(LIST), true);
    assert_eq!(whole.lines().filter(|line| *line == LIST).count(), 1);
    assert!(whole.contains("\n2. a small app of your own"), "{whole}");
    let bare = says(&[], None, false);
    assert!(!bare.contains("a short list"), "{bare}");
    assert!(!bare.contains("app"), "{bare}");
    assert!(bare.contains("\n2. a channel for a friend"), "{bare}");
}

#[test]
fn chiefs_first_words_name_the_whole_team_and_call_its_founder_alone() {
    let text = says(&[], None, true);
    for member in ONBOARDING.members {
        assert!(text.contains(member.name), "{}", member.name);
    }
    assert_eq!(text.matches('@').count(), 1, "{text}");
}

fn set_in(languages: &[String], plan: &Plan) -> Vec<triggers_contract::Terms> {
    let ran = PACK.speech(languages).saying(|| run(&steps(plan)));
    let set = ops(&ran, triggers_contract::PROGRAM).into_iter();
    set.map(|op| match op {
        triggers_contract::Op::SetFor { terms, .. } => terms,
        other => panic!("the team sets triggers and nothing else: {other:?}"),
    })
    .collect()
}

#[test]
fn tech_is_woken_for_what_goes_wrong_in_words_its_founder_reads() {
    let plan = planned();
    let english = set_in(&[], &plan);
    let korean = set_in(&["ko-KR".to_owned()], &plan);
    assert_eq!(english.len(), watched().each().len());
    for (one, other) in english.iter().zip(&korean) {
        assert_eq!(one.wake, [CHIEF + 1], "{}", one.words);
        assert_eq!(one.when, other.when);
        assert_ne!((&one.words, &one.why), (&other.words, &other.why));
    }
}

#[test]
fn a_network_that_reads_no_figures_gets_a_team_and_no_triggers() {
    let mut unwatched = planned();
    unwatched.ground.watched = None;
    assert_eq!(set_in(&[], &unwatched), []);
}

#[test]
fn memory_is_watched_by_what_is_left_beside_what_is_used() {
    let set = set_in(&[], &planned());
    let mut parts = set.iter().flat_map(|terms| &terms.when);
    let memory = parts.find(|part| part.figure == Counted::MemoryLeft.name());
    let half_of_what_is_used = Than::ShareOf {
        figure: Counted::MemoryUsed.name().to_owned(),
        millionths: 500_000,
    };
    let under_it = Is::Under(half_of_what_is_used);
    assert_eq!(memory.map(|part| &part.is), Some(&under_it));
}

#[test]
fn nothing_is_watched_that_a_laptop_does_each_time_it_wakes() {
    let set = set_in(&[], &planned());
    let figures: Vec<&str> = set
        .iter()
        .flat_map(|terms| terms.figures())
        .map(String::as_str)
        .collect();
    let as_it_wakes = [
        Counted::HaloBehind,
        Counted::HaloStarted,
        Counted::HeadsBegun,
        Counted::LinksBroken,
    ];
    for figure in as_it_wakes {
        assert!(!figures.contains(&figure.name()), "{}", figure.name());
    }
}

/// A network on which harness runs under another name, and where a block comes and is to come this often.
struct Renamed {
    now: Option<u64>,
    next: Option<u64>,
}

const HARNESS: &str = "acme/agents";

impl Reader for Renamed {
    type Refused = String;

    async fn asked<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, String> {
        let query: <A::Program as Interface>::Query = ask.into();
        let query = abi::encode(&query);
        let reply = match <A::Program as Interface>::NAME {
            programs_contract::PROGRAM => match abi::decode(&query).unwrap() {
                programs_contract::Query::Program(program) => {
                    let program = match program.as_str() {
                        harness_contract::PROGRAM => HARNESS.to_owned(),
                        _ => program,
                    };
                    abi::encode(&programs_contract::Reply::Program {
                        height: 1,
                        entry: Some(programs_contract::Entry {
                            program,
                            code: BlobId::Sha256([1; 32]),
                            params: Vec::new(),
                        }),
                    })
                }
                other => panic!("which programs run is all this asks: {other:?}"),
            },
            valset_contract::PROGRAM => abi::encode(&valset_contract::Reply::BlockTime {
                now: self.now,
                next: (self.next).map(|millis| valset_contract::NextBlockTime { millis, from: 64 }),
            }),
            other => panic!("nothing is read of {other}"),
        };
        Ok(A::answer(abi::decode(&reply).unwrap()).unwrap())
    }
}

/// Each figure that is watched there, with its limit.
fn limits(now: Option<u64>, next: Option<u64>) -> Vec<(String, u64)> {
    let network = Renamed { now, next };
    let watched = futures::executor::block_on(watched::on(&network)).unwrap();
    let watched = watched.unwrap();
    let each = PACK.speech(&[]).saying(|| watched.each());
    let limit = |is: &Is| match is {
        Is::Over(Than::Number(number)) | Is::Under(Than::Number(number)) => Some(*number),
        Is::Over(Than::ShareOf { .. }) | Is::Under(Than::ShareOf { .. }) => None,
        other => panic!("nothing is held against a week before: {other:?}"),
    };
    let parts = each.iter().flat_map(|watch| &watch.terms.when);
    parts
        .filter_map(|part| Some((part.figure.clone(), limit(&part.is)?)))
        .collect()
}

#[test]
fn a_figure_is_named_by_the_name_its_program_runs_under() {
    let watched = limits(Some(1_000), None);
    let unanswered = metrics_contract::own_figure(HARNESS, "unanswered");
    let unjudged = metrics_contract::own_figure(triggers_contract::PROGRAM, "unjudged-for");
    for figure in [unanswered, unjudged] {
        let is_watched = watched.iter().any(|(named, _)| *named == figure);
        assert!(is_watched, "{figure}: {watched:?}");
    }
}

#[test]
fn what_is_slow_is_told_by_the_pace_the_network_set_for_its_blocks() {
    let slow = |now, next| {
        let limits: BTreeMap<String, u64> = limits(now, next).into_iter().collect();
        let of = |figure: Counted| limits.get(figure.name()).copied();
        [Counted::BlockPace, Counted::OpTime, Counted::WriteTime].map(of)
    };
    let by_the_second = [Some(30), Some(500_000), Some(5_000_000)];
    let by_five_seconds = [Some(6), Some(2_500_000), Some(25_000_000)];
    assert_eq!(slow(Some(1_000), None), by_the_second);
    assert_eq!(slow(Some(5_000), None), by_five_seconds);
    assert_eq!(slow(Some(1_000), Some(5_000)), by_five_seconds);
    let by_the_minute = [None, Some(30_000_000), Some(300_000_000)];
    assert_eq!(slow(Some(60_000), None), by_the_minute);
    assert_eq!(slow(None, None), [None; 3], "no pace is guessed");
}

/// A network that runs none of what the team would use, asked as a founding asks it.
#[derive(Default)]
struct OneLine {
    is_taken: Cell<bool>,
}

impl Reader for OneLine {
    type Refused = String;

    async fn asked<A: Ask + 'static>(&self, _: A) -> Result<A::Reply, String> {
        assert!(!self.is_taken.replace(true), "a question over another's");
        let mut is_sent = false;
        let answered = std::future::poll_fn(|cx| match std::mem::replace(&mut is_sent, true) {
            true => Poll::Ready(()),
            false => {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        });
        answered.await;
        self.is_taken.set(false);
        let reply = match <A::Program as Interface>::NAME {
            programs_contract::PROGRAM => abi::encode(&programs_contract::Reply::Program {
                height: 1,
                entry: None,
            }),
            chat_contract::PROGRAM => abi::encode(&chat_contract::Reply::Channel(None)),
            other => panic!("{other} doesn't run"),
        };
        Ok(A::answer(abi::decode(&reply).unwrap()).unwrap())
    }
}

#[test]
fn what_a_team_rests_on_is_asked_one_question_at_a_time() {
    let read = futures::executor::block_on(ground(&OneLine::default())).unwrap();
    let rests_on = Ground {
        rooms: every_room(Filed::Nowhere),
        watched: None,
    };
    assert_eq!(read, rests_on);
}
