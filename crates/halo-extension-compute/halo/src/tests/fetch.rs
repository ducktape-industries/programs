//! What the computer tells compute when git failed before the command, with and without a load.
use super::*;

const LOG: BlobId = BlobId::Sha256([5; 32]);

fn failed() -> halo::KeptFiles {
    let halo::Waited::KeptFiles(mut files) = kept() else {
        unreachable!()
    };
    files.outcome = RunOutcome::Failed;
    files.exit_code = Some(128);
    files.line = "exit code 128".into();
    files
}

fn unfetched() -> halo::KeptFiles {
    let mut files = failed();
    files.files.push(halo::KeptFile {
        path: "unfetched/source".into(),
        size: 0,
        chunks: Vec::new(),
        exec: false,
    });
    files
}

fn computer_with(files: halo::KeptFiles) -> Node {
    let mut node = Node::running(vec![halo::Waited::KeptFiles(files)]);
    let mut run: compute::Run = abi::decode(&node.assigned.ask).unwrap();
    run.body = json!({
        "command": ["make"],
        "inputs": [{"path": "app", "forge": {"repo": "app", "commit": COMMIT}}]
    })
    .to_string()
    .into_bytes();
    node.assigned.ask = abi::encode(&run);
    node
}

fn writes() -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
    vec![(ASSIGNED.key(&(NODE.to_vec(), 4u64)), Some(Vec::new()))]
}

fn assert_kept(node: &Node, outcome: Outcome) {
    assert!(node.said.is_empty());
    let [Op::KeptFiles { id: 4, kept, .. }] = &node.landed[..] else {
        panic!("{:?}", node.landed);
    };
    assert_eq!(kept.outcome, outcome);
    assert_eq!(kept.exit_code, Some(128));
    assert_eq!(
        kept.files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["/shared/x/log"]
    );
    assert_eq!(node.taken, [LOG]);
}

#[test]
fn a_failed_fetch_of_a_run_still_held_across_a_load_gives_the_run_back_not_an_end() {
    let mut node = computer_with(unfetched());
    node.adopts().unwrap();
    assert!(node.began.is_empty());
    let [Op::Requeue { id: 4, why }] = &node.said[..] else {
        panic!("{:?}", node.said);
    };
    assert!(why.contains("reload") && why.contains("fetch"));
    assert!(node.landed.is_empty());
    assert_eq!(node.taken, [LOG]);
}

#[test]
fn a_fetch_started_here_errors_even_if_the_assignment_was_here_before_the_load() {
    let mut new = computer_with(unfetched());
    new.reads = Some(Ok(Some(halo::Reads::Everything)));
    new.hears(&halo::Event::Changed {
        id: halo_queue::FOLLOWED,
        since: 8,
        height: 9,
        writes: writes(),
    })
    .unwrap();
    assert_eq!(new.began.len(), 1);
    assert_kept(&new, Outcome::Errored);

    let mut unstarted = computer_with(unfetched());
    unstarted.reads = Some(Ok(Some(halo::Reads::Everything)));
    unstarted.adopts().unwrap();
    assert_eq!(unstarted.began.len(), 1);
    assert_kept(&unstarted, Outcome::Errored);
}

#[test]
fn finding_a_held_command_after_a_refusal_is_not_a_load() {
    let mut node = computer_with(unfetched());
    node.hears(&halo::Event::Unanswered {
        id: halo_queue::FOLLOWED,
        since: 8,
        height: 9,
        why: "the handler failed".into(),
        writes: writes(),
    })
    .unwrap();
    assert_kept(&node, Outcome::Errored);
}

#[test]
fn a_failed_command_is_not_a_failed_fetch_even_with_the_same_exit_code() {
    let mut node = computer_with(failed());
    node.adopts().unwrap();
    assert_kept(&node, Outcome::Failed);
    let mut other = unfetched();
    other.files[1].path = "unfetched/other".into();
    let mut node = computer_with(other);
    node.adopts().unwrap();
    assert_kept(&node, Outcome::Failed);
}

#[test]
fn a_command_that_left_output_or_wrote_in_the_private_folder_is_not_run_again() {
    let extra = BlobId::Sha256([6; 32]);
    let mut wrote = unfetched();
    wrote.files[1].size = 1;
    wrote.files[1].chunks.push(extra);
    let mut output = unfetched();
    output.outputs.push(halo::Output {
        path: "out/report".into(),
        blob: extra,
        size: 1,
    });
    for files in [wrote, output] {
        let mut node = computer_with(files);
        node.adopts().unwrap();
        assert!(node.said.is_empty());
        let [Op::KeptFiles { kept, .. }] = &node.landed[..] else {
            panic!("{:?}", node.landed);
        };
        assert_eq!(kept.outcome, Outcome::Failed);
        assert_eq!(kept.files.len(), 1);
        assert_eq!(node.taken, [LOG, extra]);
    }
}

#[test]
fn a_cancelled_assignment_only_releases_the_log_and_a_refused_requeue_releases_it_too() {
    let mut cancelled = computer_with(unfetched());
    cancelled.ends_at_wait = Some(1);
    cancelled.adopts().unwrap();
    assert!(cancelled.said.is_empty());
    assert!(cancelled.landed.is_empty());
    assert_eq!(cancelled.taken, [LOG]);

    let mut refused = computer_with(unfetched());
    refused.refuses = Some("this run is no longer assigned here");
    assert!(refused.adopts().is_err());
    assert!(matches!(refused.said[..], [Op::Requeue { id: 4, .. }]));
    assert!(refused.landed.is_empty());
    assert_eq!(refused.taken, [LOG]);
}
