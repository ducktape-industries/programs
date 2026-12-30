//! One agent's prompt edited by two at once: what each wrote stands, nobody is asked to choose, and no
//! save goes over a file its form was not opened from.
use std::cell::Cell;

use super::*;
use view::methods::{BlobGet, Haptic, HostHaptic};
use view::testing::refused;

const PATH: &str = "/home/Eddy/agents/scout.md";
const BEGAN: &str = "You are Scout.\nBe brief.\nSay what you checked.";

fn told(system: &str) -> Config {
    Config {
        system: system.into(),
        ..config_of("Scout")
    }
}

/// Eddy's form over Scout's prompt, open since before anyone else changed the file.
fn editing() -> (TestAppContext, Shared) {
    let (mut cx, net) = seated(scout_told(BEGAN), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    editing_scout(&mut cx);
    assert_eq!(cx.field_text("create-system").as_deref(), Some(BEGAN));
    (cx, net)
}

fn stands(net: &Shared, config: &Config) {
    let file = (PATH.to_owned(), config.write(&provided()));
    net.borrow_mut().files = vec![file];
}

fn save(cx: &mut TestAppContext, prompt: &str) {
    cx.simulate_input("create-system", prompt);
    cx.simulate_click("create-next");
    cx.run_until_parked();
}

fn failures(cx: &TestAppContext) -> usize {
    let felt = cx.host().requests::<HostHaptic>();
    felt.iter()
        .filter(|haptic| matches!(haptic, Haptic::Failed))
        .count()
}

fn configured(config: &Config) -> files_trait::Op {
    let message = "Configure agent Scout (account 12)".into();
    edit_of(PATH, config, Some(SNAPSHOT), message)
}

#[test]
fn what_someone_else_changed_of_the_file_stands_after_a_save() {
    let (mut cx, net) = editing();
    let theirs = Config {
        max_tokens: 9000,
        ..told("You are Scout.\nBe brief.\nSay what you checked.\nAnswer in Korean.")
    };
    stands(&net, &theirs);
    save(
        &mut cx,
        "You are Scout, on call.\nBe brief.\nSay what you checked.",
    );
    let both = Config {
        max_tokens: 9000,
        ..told("You are Scout, on call.\nBe brief.\nSay what you checked.\nAnswer in Korean.")
    };
    assert_eq!(commits(&cx), [configured(&both)]);
}

#[test]
fn words_both_changed_stand_as_each_wrote_them_and_the_save_is_over() {
    let (mut cx, net) = editing();
    stands(
        &net,
        &told("You are Scout.\nBe exact.\nSay what you checked."),
    );
    save(&mut cx, "You are Scout.\nBe kind.\nSay what you checked.");
    let both = "You are Scout.\nBe exact. kind.\nSay what you checked.";
    assert_eq!(commits(&cx), [configured(&told(both))]);
    assert!(cx.find("create-system").is_none(), "{:?}", cx.texts());
    assert_eq!(failures(&cx), 0, "a save that landed is not felt as failed");
}

#[test]
fn a_form_left_while_it_saves_still_puts_both_changes_in() {
    let (mut cx, net) = editing();
    let theirs = told("You are Scout.\nBe brief.\nSay what you checked.\nAnswer in Korean.");
    stands(&net, &theirs);
    cx.host().never::<BlobGet>();
    save(
        &mut cx,
        "You are Scout, on call.\nBe brief.\nSay what you checked.",
    );
    cx.simulate_click("create-cancel");
    cx.run_until_parked();
    let text = theirs.write(&provided()).into_bytes();
    cx.host().handle::<BlobGet>(move |_| Ok(Some(text.clone())));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    let both = "You are Scout, on call.\nBe brief.\nSay what you checked.\nAnswer in Korean.";
    assert_eq!(commits(&cx), [configured(&told(both))]);
}

#[test]
fn a_prompt_kept_from_an_earlier_run_goes_over_what_it_was_written_over() {
    let (mut cx, net) = editing();
    cx.simulate_input(
        "create-system",
        "You are Scout, on call.\nBe brief.\nSay what you checked.",
    );
    cx.run_until_parked();
    let theirs = "You are Scout.\nBe brief.\nSay what you checked.\nAnswer in Korean.";
    stands(&net, &told(theirs));

    let mut next = seated_after(&cx, scout_told(theirs), EDDY);
    identity_takes(&next);
    files_take(&next);
    editing_scout(&mut next);
    next.simulate_click("create-next");
    next.run_until_parked();
    let both = "You are Scout, on call.\nBe brief.\nSay what you checked.\nAnswer in Korean.";
    assert_eq!(commits(&next), [configured(&told(both))]);
}

#[test]
fn a_file_changed_while_a_save_is_on_its_way_is_read_again_and_both_changes_stand() {
    let (mut cx, net) = editing();
    let theirs = told("You are Scout.\nBe brief.\nSay what you checked.\nAnswer in Korean.");
    let is_first = Cell::new(true);
    cx.host().handle::<Submit<files_trait::Asked>>(move |_| {
        if !is_first.replace(false) {
            return Ok(applied(Vec::new()));
        }
        stands(&net, &theirs);
        Ok(refused("stale", "the path moved"))
    });
    let mine = "You are Scout, on call.\nBe brief.\nSay what you checked.";
    save(&mut cx, mine);
    let both = "You are Scout, on call.\nBe brief.\nSay what you checked.\nAnswer in Korean.";
    let sent = [configured(&told(mine)), configured(&told(both))];
    assert_eq!(commits(&cx), sent);
    assert_eq!(failures(&cx), 0, "a save that landed is not felt as failed");
}

#[test]
fn a_save_refused_as_stale_over_a_file_nobody_changed_is_sent_once_and_said() {
    let (mut cx, _) = editing();
    cx.host()
        .handle::<Submit<files_trait::Asked>>(|_| Ok(refused("stale", "the path moved")));
    let mine = "You are Scout, on call.";
    save(&mut cx, mine);
    assert_eq!(commits(&cx), [configured(&told(mine))]);
    assert_eq!(cx.field_text("create-system").as_deref(), Some(mine));
    assert_eq!(failures(&cx), 1);
}

#[test]
fn a_save_that_changes_only_who_it_answers_writes_no_file() {
    let (mut cx, net) = editing();
    stands(&net, &told("You are Scout, asleep."));
    cx.simulate_click("create-answers-1");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx), []);
    let sent = cx.host().requests::<Submit<Identity>>();
    let answers = answering(identity_role::Ownership::Anyone);
    assert_eq!(sent, [set(SCOUT, vec![answers])]);
}

#[test]
fn a_new_agent_is_not_written_over_a_file_someone_else_made() {
    let theirs = config_of("Rover").write(&provided());
    let net = Net {
        files: vec![("/shared/agents/rover/agent.md".into(), theirs)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx), []);
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    let said = "Another file is at /shared/agents/rover/agent.md already. Pick another path.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn an_agent_without_a_script_is_not_set_up_over_a_file_someone_else_made() {
    let path = "/shared/agents/pager/agent.md";
    let net = Net {
        files: vec![(path.into(), config_of("Rover").write(&provided()))],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.host()
        .stream::<HostRoute>()
        .send(format!("create/{PAGER}"));
    cx.run_until_parked();
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx), []);
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    let said = format!("Another file is at {path} already. Pick another path.");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}

#[test]
fn a_configuration_is_not_moved_over_a_file_someone_else_made() {
    let (mut cx, net) = editing();
    let path = "/home/Eddy/scout.md";
    let theirs = config_of("Rover").write(&provided());
    net.borrow_mut().files = vec![(path.into(), theirs)];
    cx.simulate_input("create-path", path);
    save(&mut cx, "You are Scout, on call.");
    assert_eq!(commits(&cx), []);
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    let said = format!("Another file is at {path} already. Pick another path.");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}
