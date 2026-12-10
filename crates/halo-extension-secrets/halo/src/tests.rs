//! The vault's own decisions: where a value is kept, when a waiting verdict is judged again, which
//! asks it delivers, and which follow writes it acts on.
use abi::role::halo::{Event, Seeding};
use secrets::{AskRow, AskState, For, To, Verdict};

use crate::{deliverable, file_of, gone, later, written};

#[test]
fn a_value_is_kept_under_a_plain_file_name_of_its_owner_and_name() {
    let kept = file_of(15, "github/token with spaces");
    assert_eq!(kept.len(), 64);
    assert!(kept.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(kept, file_of(15, "github/token with spaces"));
    assert_ne!(kept, file_of(18, "github/token with spaces"));
    assert_ne!(kept, file_of(15, "github"));
}

#[test]
fn only_a_waiting_verdict_behind_the_asker_is_judged_again_at_its_height() {
    let refused = Verdict::Refused { why: "no".into() };
    assert_eq!(later(&Verdict::WaitingOwner, 12, 10), Some(12));
    assert_eq!(later(&Verdict::WaitingValue, 12, 10), Some(12));
    assert_eq!(later(&Verdict::WaitingOwner, 10, 10), None);
    assert_eq!(later(&Verdict::WaitingOwner, 9, 10), None);
    assert_eq!(later(&Verdict::Admitted, 12, 10), None);
    assert_eq!(later(&refused, 12, 10), None);
}

fn ask(to: To, why: For, state: AskState) -> AskRow {
    AskRow {
        owner: 15,
        name: "github".into(),
        to,
        why,
        key: vec![5; 32],
        by: Some(15),
        state,
        at: 1,
        revision: 1,
    }
}

#[test]
fn only_an_admitted_delivery_goes_to_its_device() {
    let phone = To::Device { recipient: [8; 32] };
    let node = To::Node { key: vec![3; 32] };
    let inject = For::Inject {
        at: "egress/request/7".into(),
        account: 17,
        dest: "egress/service/github-api".into(),
        pin: None,
    };
    let admitted = ask(phone.clone(), For::Deliver, AskState::Admitted);
    assert_eq!(deliverable(&admitted), Some([8; 32]));
    let waiting = ask(phone.clone(), For::Deliver, AskState::WaitingOwner);
    assert_eq!(deliverable(&waiting), None);
    let answered = AskState::Answered { sealed: vec![1] };
    assert_eq!(deliverable(&ask(phone, For::Deliver, answered)), None);
    assert_eq!(deliverable(&ask(node, inject, AskState::Admitted)), None);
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
