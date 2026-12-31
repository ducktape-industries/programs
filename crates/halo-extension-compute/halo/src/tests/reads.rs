//! What the steps of a run read of the network: the command what compute answers as it starts, and
//! nothing begins where compute refuses. A halo from before that runs it as before, and the notes say so.
use super::*;
use halo::Reads;

const REFUSED: &str = "a run of account 7 may read nothing of this network";

fn begins(reads: Result<Option<Reads>, Error>) -> Node {
    let mut node = Node::running(vec![kept()]);
    node.reads = Some(reads);
    node
}

fn notes(node: &Node) -> Vec<String> {
    let events = node.said.iter().filter_map(|op| match op {
        Op::Events(events) => Some(events),
        _ => None,
    });
    events
        .flatten()
        .map(|event| String::from_utf8(event.data.clone()).unwrap())
        .collect()
}

#[test]
fn a_command_reads_what_compute_answers_as_it_starts_and_computes_own_steps_nothing() {
    let these = Reads::These(vec!["acme/shop".into()]);
    let mut node = begins(Ok(Some(these.clone())));
    node.adopts().unwrap();
    let [ProcessAsk::StepsThatRead { steps, reads }] = &node.began[..] else {
        panic!("{:?}", node.began);
    };
    let commands: Vec<bool> = (steps.steps.iter())
        .map(|step| step.argv == ["true"])
        .collect();
    assert_eq!(commands, [false, true, false]);
    assert_eq!(reads, &[Reads::Nothing, these, Reads::Nothing]);
    assert_eq!(node.asked_at, Some(9), "the block it was handed over at");
    assert_eq!(node.landed.len(), 1);
}

#[test]
fn a_run_that_says_more_than_it_may_read_by_now_never_begins() {
    let mut node = begins(Err(Error::new(code::UNAUTHORIZED, REFUSED)));
    node.adopts().unwrap();
    assert!(node.began.is_empty());
    let notes = notes(&node);
    assert!(notes[0].starts_with("event: refused"), "{notes:?}");
    assert!(notes[0].contains(REFUSED), "{notes:?}");
}

#[test]
fn a_run_that_is_over_by_then_never_begins() {
    let mut node = begins(Ok(None));
    node.adopts().unwrap();
    assert!(node.began.is_empty());
    assert!(node.said.is_empty());
}

#[test]
fn a_halo_from_before_steps_were_held_to_what_they_read_runs_them_and_the_notes_say_it() {
    let mut older = begins(Ok(Some(Reads::Nothing)));
    older.knows_reads = false;
    older.adopts().unwrap();
    assert!(matches!(older.began[..], [ProcessAsk::Steps(_)]));
    let said = notes(&older);
    assert!(said[0].contains("can read all of it"), "{said:?}");
    let mut everything = begins(Ok(Some(Reads::Everything)));
    everything.knows_reads = false;
    everything.adopts().unwrap();
    assert!(notes(&everything).is_empty());
}
