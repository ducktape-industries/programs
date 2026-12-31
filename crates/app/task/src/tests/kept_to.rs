//! What the program that runs agents learns of a task from its resource, and who can change the
//! words said to every agent as it takes on a task.
use super::*;
use ownership_role::mock::Owns;
use resource_trait::Resources;

fn path(link: &str) -> &str {
    link.strip_prefix("duck://net-725bcad1/").unwrap()
}

fn place(host: &MockHost, task: TaskId) -> Vec<Resource> {
    Task::keeps_to(&host.query(env()), TASK, &task.to_string()).unwrap()
}

#[test]
fn the_place_is_where_the_work_began_not_what_it_links_or_which_part_of_it_spoke() {
    let host = host_numbered_from(1104);
    for (number, parent, at) in [
        (1104, MESSAGE, general()),
        (1105, REPLY, general()),
        (1106, BLOCK, the_page()),
        (1107, BLOCK_TALK, the_page()),
        (1108, OTHER_TASK, general()),
        (1109, &format!("{OTHER_TASK}/4"), general()),
        (
            1110,
            "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/task/task/1105",
            general(),
        ),
        (
            1111,
            "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/task/task/1105/4",
            general(),
        ),
    ] {
        send(&host, ORTHORY, open_under(path(parent))).unwrap();
        assert_eq!(place(&host, number), [at], "under {parent}");
    }
    let only_linked = open_linking(&host, MESSAGE);
    assert!(place(&host, only_linked).is_empty());
    send(&host, ORTHORY, open_under(ASKED_IN)).unwrap();
    assert!(place(&host, only_linked + 1).is_empty());
    <Task as Program>::renamed(&host.exec(env()), &general().program, CHAT_RENAMED).unwrap();
    assert_eq!(place(&host, 1104), [general_renamed()]);
    assert_eq!(place(&host, 1108), [general_renamed()]);
}

fn every(host: &MockHost) -> Rules {
    let Reply::Rules(rules) = ask(host, Query::Rules) else {
        panic!("the common words")
    };
    let rules = rules.read().unwrap();
    let access = <Task as Resources>::access(&host.query(env()), TASK, "1104")
        .unwrap()
        .unwrap();
    let asked = access.rules.unwrap();
    assert!(
        asked.starts_with(&rules.text) && asked.ends_with("the brief wins."),
        "{asked}"
    );
    rules
}

fn owners(host: &MockHost, owns: Owns) {
    let answer: ::program::Sibling = Box::new(move |_, request| owns.answered(request));
    host.borrow_mut()
        .siblings
        .insert(MockHost::role(abi::role::OWNERSHIP), answer);
}

fn write(over: &str, words: Option<&str>) -> Op {
    Op::SetRules {
        rules: words.map(str::to_owned),
        over: over.to_owned(),
    }
}

#[test]
fn only_an_owner_or_the_vote_changes_what_every_task_asks_and_none_restores_its_own_words() {
    let host = host_numbered_from(1104);
    open(&host, "Check the hours").unwrap();
    let before = task(&host, 1104);
    let own = every(&host);
    assert!(
        own.own && own.text.contains("before you begin") && own.text.contains("tagging nobody")
    );
    let theirs = "Say where you will start.";
    let change = write(&own.text, Some(theirs));
    owners(&host, Owns::default());
    assert!(send(&host, ORTHORY, change.clone()).is_err());
    owners(&host, Owns::network_of([ORTHORY]));
    assert!(send(&host, TECH, change.clone()).is_err());
    assert_eq!(every(&host), own);
    send(&host, ORTHORY, change.clone()).unwrap();
    send(&host, ORTHORY, change).unwrap();
    assert_eq!(
        every(&host),
        Rules {
            text: theirs.into(),
            own: false
        }
    );
    send(&host, ORTHORY, write(theirs, Some("  "))).unwrap();
    assert_eq!(
        every(&host),
        Rules {
            text: String::new(),
            own: false
        }
    );
    owners(&host, Owns::default());
    let validators = MockHost::role(abi::role::VALIDATORS);
    let vote = env().from_program(validators, None);
    host.attempt(|| Task::execute(&host.exec(vote), write("", None)))
        .unwrap();
    assert_eq!(every(&host), own);
    assert_eq!(task(&host, 1104), before, "no step of the task");
}

#[test]
fn two_owners_writing_over_the_same_words_keep_both_edits() {
    let host = host_numbered_from(1104);
    open(&host, "Check the hours").unwrap();
    owners(&host, Owns::network_of([ORTHORY, TECH]));
    let began = "Start here.\nSay why.\nEnd here.";
    send(&host, ORTHORY, write(&every(&host).text, Some(began))).unwrap();
    send(
        &host,
        ORTHORY,
        write(began, Some("Start in the task.\nSay why.\nEnd here.")),
    )
    .unwrap();
    send(
        &host,
        TECH,
        write(began, Some("Start here.\nSay why.\nEnd in the room.")),
    )
    .unwrap();
    assert_eq!(
        every(&host).text,
        "Start in the task.\nSay why.\nEnd in the room."
    );
}
