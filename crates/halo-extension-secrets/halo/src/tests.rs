//! The vault's own decisions: where a value is kept, which asks it delivers, and which follow
//! writes it acts on.
use abi::role::halo::{Event, Seeding};
use secrets::{AskRow, AskState, For, To};

use crate::{deliverable, file_of, gone, written};

#[test]
fn a_value_is_kept_under_a_plain_file_name_of_its_owner_and_name() {
    let kept = file_of(15, "github/token with spaces");
    assert_eq!(kept.len(), 64);
    assert!(kept.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(kept, file_of(15, "github/token with spaces"));
    assert_ne!(kept, file_of(18, "github/token with spaces"));
    assert_ne!(kept, file_of(15, "github"));
}

fn ask(state: AskState) -> AskRow {
    AskRow {
        owner: 15,
        name: "github".into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
        key: vec![5; 32],
        by: Some(15),
        state,
        at: 1,
        revision: 1,
    }
}

#[test]
fn only_an_admitted_delivery_goes_to_its_device() {
    assert_eq!(deliverable(&ask(AskState::Admitted)), Some([8; 32]));
    assert_eq!(deliverable(&ask(AskState::WaitingOwner)), None);
    assert_eq!(deliverable(&ask(AskState::WaitingValue)), None);
    assert_eq!(deliverable(&ask(AskState::Declined)), None);
    let answered = AskState::Answered { sealed: vec![1] };
    assert_eq!(deliverable(&ask(answered)), None);
}

#[test]
fn a_follow_event_names_the_rows_it_wrote_and_the_rows_it_removed() {
    let changed = Event::Changed {
        id: 3,
        since: 1,
        height: 2,
        writes: vec![(b"kept".to_vec(), Some(vec![])), (b"gone".to_vec(), None)],
    };
    assert_eq!(written(&changed, 3), vec![b"kept".to_vec()]);
    assert_eq!(gone(&changed, 3), vec![b"gone".to_vec()]);
    let unanswered = Event::Unanswered {
        id: 3,
        since: 1,
        height: 2,
        why: "refused".into(),
        writes: vec![(b"kept".to_vec(), Some(vec![])), (b"gone".to_vec(), None)],
    };
    assert_eq!(written(&unanswered, 3), written(&changed, 3));
    assert_eq!(gone(&unanswered, 3), gone(&changed, 3));
    assert!(written(&changed, 1).is_empty());
    assert!(gone(&changed, 1).is_empty());
    let seeded = Event::Seeded {
        id: 1,
        since: 0,
        height: 2,
        entries: vec![(b"row".to_vec(), vec![])],
        after: Seeding::Load,
    };
    assert_eq!(written(&seeded, 1), vec![b"row".to_vec()]);
    assert!(gone(&seeded, 1).is_empty());
}
