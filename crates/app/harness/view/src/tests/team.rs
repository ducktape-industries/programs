//! Setting up the first team from the buttons a person presses, on a desktop and on a phone.
use std::cell::Cell;

use super::*;
use halo_contract::Contract as Halo;
use identity_contract::Contract as Accounts;
use ownership_contract::Contract as Ownership;
use view::methods::{LinkPlace, OpBulk};

const CHIEF: u64 = 40;

fn without_agents() -> Net {
    Net {
        accounts: vec![person(EDDY, "Eddy")],
        setups: Vec::new(),
        threads: Vec::new(),
        ..Net::default()
    }
}

fn offers_another_try(cx: &TestAppContext) -> bool {
    cx.interactivity("team-set-up").aria.label.as_deref() == Some("Try again")
}

fn takes(cx: &TestAppContext) {
    let next = Cell::new(CHIEF);
    cx.host().handle::<Submit<Accounts>>(move |op| {
        Ok(applied(match op {
            identity_contract::Op::CreateAgent { .. } => {
                view::methods::encode(&next.replace(next.get() + 1))
            }
            _ => Vec::new(),
        }))
    });
    cx.host()
        .handle::<Submit<files_contract::Contract>>(|_| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<chat_contract::Contract>>(|_| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<Halo>>(|_| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<Ownership>>(|_| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<harness_contract::Contract>>(|_| Ok(applied(Vec::new())));
}

fn put(cx: &TestAppContext) -> String {
    let puts = cx.host().requests::<OpPut>().into_iter();
    let blobs = puts.flat_map(|put| put.blobs);
    let blobs = blobs.filter(|blob| blob.kind == files_trait::BLOB_KIND);
    let texts = blobs.map(|blob| match blob.body {
        BlobBody::Bytes(bytes) => String::from_utf8(bytes).unwrap(),
        other => panic!("the team's files go up as bytes: {other:?}"),
    });
    texts.collect()
}

fn spoken(cx: &TestAppContext) -> Vec<(u64, String)> {
    cx.host()
        .requests::<Submit<harness_contract::Contract>>()
        .into_iter()
        .filter_map(|op| match op {
            harness_contract::Op::SpeakFor { agent, text, .. } => Some((agent, text)),
            _ => None,
        })
        .collect()
}

fn made(cx: &TestAppContext) {
    let created: Vec<String> = cx
        .host()
        .requests::<Submit<Accounts>>()
        .into_iter()
        .filter_map(|op| match op {
            identity_contract::Op::CreateAgent { name } => Some(name),
            _ => None,
        })
        .collect();
    let members = starting_team::ONBOARDING.members.iter();
    let members: Vec<&str> = members.map(|member| member.name).collect();
    assert_eq!(created, members);
    let sent = cx.host().requests::<OpBulk>();
    let [steps] = sent.as_slice() else {
        panic!("one confirm")
    };
    let mut for_agents = steps
        .iter()
        .filter(|step| step.target == harness_contract::PROGRAM);
    let speaks = for_agents.any(|step| {
        matches!(
            abi::decode(&step.body),
            Ok(harness_contract::Op::SpeakFor { .. })
        )
    });
    assert!(speaks, "the first words are part of the same bulk");
    let on_computers = cx.host().requests::<Submit<Halo>>();
    assert!(on_computers.is_empty(), "each member asks for itself");
    assert!(put(cx).contains("claude-listed"));
    let words = starting_team::first_words(EDDY, None, false);
    assert_eq!(spoken(cx), [(CHIEF, words)]);
    assert!(cx.find("team-set-up").is_none(), "back at the list");
}

#[test]
fn an_empty_network_sets_up_the_team_as_one_bulk_in_which_chief_speaks() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    let asks_first = "They work for anyone who writes to them. Before one of them runs commands on a computer of yours, it asks you, once for each computer.";
    assert!(
        cx.has_text(asks_first),
        "said before the press: {:?}",
        cx.texts()
    );
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    made(&cx);
}

#[test]
fn the_press_sends_what_the_page_has_read_and_reads_nothing_first() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    cx.host().never::<Query<programs_role::Contract>>();
    cx.host().never::<Query<chat_contract::Contract>>();
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    made(&cx);
}

#[test]
fn the_button_takes_no_press_before_what_the_team_rests_on_is_read() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.host().never::<Query<chat_contract::Contract>>();
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert_eq!(cx.interactivity("team-set-up").aria.disabled, Some(true));
}

#[test]
fn what_could_not_be_read_for_the_team_is_said_and_read_again_at_a_press() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    let refused = || view::host::Error::new(program::code::INVALID_INPUT, "no rooms are told here");
    cx.host()
        .handle::<Query<chat_contract::Contract>>(move |_| Err(refused()));
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert!(cx.find("team-problem").is_some(), "{:?}", cx.texts());
    assert!(offers_another_try(&cx), "{:?}", cx.texts());
    cx.host()
        .handle::<Query<chat_contract::Contract>>(move |asked| match asked {
            chat_contract::Query::Channel { .. } => Ok(chat_contract::Reply::Channel(None)),
            _ => Err(refused()),
        });
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    assert!(cx.find("team-problem").is_none(), "{:?}", cx.texts());
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    made(&cx);
}

#[test]
fn the_korean_team_page_posts_chiefs_opening_in_english() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.simulate_locale(&["ko-KR", "en-US"]);
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert!(cx.has_text("팀 꾸리기"), "{:?}", cx.texts());
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    made(&cx);
    assert!(spoken(&cx)[0].1.starts_with("Hi <@"));
}

#[test]
fn a_network_that_runs_no_bulk_yet_says_so_and_makes_no_part_of_the_team() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    let why = cx.host().runs_no_bulk();
    for press in ["agents-empty-team", "team-set-up"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(&why)), "{texts:?}");
    assert!(cx.host().requests::<Submit<Accounts>>().is_empty());
    assert!(offers_another_try(&cx), "{texts:?}");
}

#[test]
fn a_phone_sets_up_the_team_from_the_same_buttons() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert!(cx.has_text("Set up the team"), "{:?}", cx.texts());
    cx.simulate_click("team-set-up");
    cx.run_until_parked();
    made(&cx);
}

#[test]
fn the_work_look_also_offers_the_team_on_a_phone() {
    let by_work = |agents: &mut Agents| agents.wear(Look::Work);
    let (mut cx, _) = seated_wearing(without_agents(), EDDY, by_work);
    takes(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.find("agents-tab-work").is_none());
    for press in ["agents-empty-team", "team-set-up"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    made(&cx);
}

fn answered_by_two() -> Net {
    Net {
        serving: vec![(ANTHROPIC.into(), 1), ("openai".into(), 1)],
        models: vec![ANTHROPIC.into(), "openai".into()],
        listed: vec![
            (ANTHROPIC, "claude-listed", "Claude Listed"),
            ("openai", "gpt-listed", "GPT Listed"),
            ("openai", "gpt-listed-small", "GPT Listed Small"),
        ],
        ..without_agents()
    }
}

#[test]
fn the_sheet_opens_on_the_provider_and_model_a_founding_takes() {
    let listed = [("google", "gemini-listed"), ("openai", "gpt-listed")];
    let net = Net {
        serving: listed.map(|(provider, _)| (provider.into(), 1)).to_vec(),
        models: listed.map(|(provider, _)| provider.into()).to_vec(),
        listed: listed.map(|(provider, id)| (provider, id, id)).to_vec(),
        ..without_agents()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert!(cx.find("team-model-gemini-listed").is_some());
    assert!(cx.find("team-model-gpt-listed").is_none());
}

#[test]
fn a_team_names_its_provider_by_the_word_where_nobody_says_its_adapter() {
    let net = Net {
        serving: vec![(UNADAPTED.into(), 1)],
        models: vec![UNADAPTED.into()],
        listed: vec![(UNADAPTED, "gemini-listed", "Gemini Listed")],
        ..without_agents()
    };
    let (mut cx, _) = seated(net, EDDY);
    takes(&cx);
    for press in ["agents-empty-team", "team-set-up"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    each_member_is_told(&cx, &["provider = \"google\"\n"]);
}

fn picks_another_provider(cx: &mut TestAppContext) {
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    assert!(cx.has_text("OpenAI"), "{:?}", cx.texts());
    assert!(cx.find("team-model-claude-listed").is_some());
    cx.simulate_click("team-provider-openai");
    cx.run_until_parked();
    assert!(cx.find("team-model-claude-listed").is_none());
    for press in [
        "team-model-gpt-listed-small",
        "team-thinking-4",
        "team-set-up",
    ] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    each_member_is_told(
        cx,
        &[
            "model = \"gpt-listed-small\"\n",
            "provider = \"ducktape-industries/model-adapter-openai\"\n",
            "thinking = \"high\"\n",
        ],
    );
}

fn each_member_is_told(cx: &TestAppContext, lines: &[&str]) {
    let written = put(cx);
    let members = starting_team::ONBOARDING.members.len();
    for line in lines {
        let told = written.matches(line).count();
        assert_eq!(told, members, "{line} in {written}");
    }
}

#[test]
fn the_team_answers_with_the_provider_model_and_thinking_picked_for_it() {
    let (mut cx, _) = seated(answered_by_two(), EDDY);
    takes(&cx);
    picks_another_provider(&mut cx);
}

#[test]
fn a_phone_picks_what_the_team_answers_with() {
    let (mut cx, _) = seated(answered_by_two(), EDDY);
    takes(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    picks_another_provider(&mut cx);
}

#[test]
fn a_model_is_named_once_and_by_its_id_too_where_two_read_the_same() {
    let net = Net {
        listed: vec![
            (ANTHROPIC, "claude-haiku-4-5", "Claude Haiku 4.5"),
            (ANTHROPIC, "claude-opus-4", "Claude Opus 4"),
            (ANTHROPIC, "claude-opus-4-20250514", "Claude Opus 4"),
        ],
        ..without_agents()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agents-empty-team");
    cx.run_until_parked();
    let shown = cx.texts();
    let times = |text: &str| shown.iter().filter(|shown| *shown == text).count();
    assert_eq!(times("Haiku 4.5"), 1, "{shown:?}");
    assert_eq!(times("claude-haiku-4-5"), 0, "{shown:?}");
    assert_eq!(times("Opus 4"), 2, "{shown:?}");
    assert_eq!(times("claude-opus-4"), 1, "{shown:?}");
    assert_eq!(times("claude-opus-4-20250514"), 1, "{shown:?}");
}

#[test]
fn a_network_without_a_ready_model_account_is_sent_to_models_first() {
    let net = Net {
        models: Vec::new(),
        serving: Vec::new(),
        ..without_agents()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(cx.find("agents-empty-team").is_none(), "{:?}", cx.texts());
    cx.simulate_click("agents-empty-models");
    assert_eq!(cx.host().visited(LinkPlace::Here), [MODELS]);
}

#[test]
fn beside_the_accounts_tab_an_empty_team_offers_no_press_that_opens_it() {
    let net = Net {
        models: Vec::new(),
        serving: Vec::new(),
        ..without_agents()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(cx.find("agents-empty-models").is_some());
    cx.simulate_turn("home-tab-accounts");
    assert!(cx.find("agents-empty-models").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agents-empty-create").is_some());
}

#[test]
fn a_refused_team_says_why_and_may_be_tried_again() {
    let (mut cx, _) = seated(without_agents(), EDDY);
    takes(&cx);
    cx.host().handle::<Submit<files_contract::Contract>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: view::host::Error::new(
                program::code::INVALID_INPUT,
                "only account 12 may write there",
            ),
        })
    });
    for press in ["agents-empty-team", "team-set-up"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    assert!(cx.find("team-problem").is_some(), "{:?}", cx.texts());
    assert!(offers_another_try(&cx), "{:?}", cx.texts());
    assert!(spoken(&cx).is_empty());
}
