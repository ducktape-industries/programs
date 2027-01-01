// The code under a name, changed or handed on by somebody who has a guard: by that guard alone, and a
// change taken back by any key of theirs.

use super::namespaces::{ADA, BEN, TIP, by, founded, hand, run, set, vote};
use super::*;
use crate::{Change, Holder, NOTICE, Op, Step};

const FACE: &[u8] = b"ada's face";

fn by_her_face() -> Env {
    Env {
        origin: Origin::Signed(FACE.to_vec()),
        ..by(ADA)
    }
}

#[test]
#[allow(deprecated)]
fn whoever_has_a_guard_changes_an_apps_code_and_hands_it_on_by_it_alone() {
    let (store, code) = founded(None, &[]);
    run(&store, vote(), hand("lab", Holder::Accounts(vec![ADA]))).unwrap();
    store.guarded_identity(Roster::users([ADA, BEN]), ADA, FACE);

    let change = || Change::Set(entry("lab/game", code));
    let scheduled = || Scheduled {
        height: TIP + 1 + NOTICE,
        change: change(),
    };
    let steps = || {
        vec![Step {
            change: change(),
            expected: None,
            after: Vec::new(),
        }]
    };
    let own = || Op::Own {
        program: "lab/game".into(),
        holder: Holder::Accounts(vec![ADA, BEN]),
    };
    let lets = |may| Op::LetUpdate { account: ADA, may };
    let blocks = NOTICE;
    let counted = [
        set("lab/game", code),
        Op::Schedule {
            blocks,
            changes: steps(),
        },
        Op::ScheduleTogether {
            blocks,
            changes: steps(),
        },
        Op::ScheduleOver {
            scheduled: scheduled(),
            expected: None,
        },
        Op::ScheduleAfter {
            scheduled: scheduled(),
            expected: None,
            after: Vec::new(),
        },
        Op::ScheduleTold {
            blocks,
            change: change(),
            expected: None,
            told: Vec::new(),
        },
        own(),
        hand("lab", Holder::Accounts(vec![BEN])),
        lets(true),
    ];
    for op in counted {
        let named = format!("{op:?}");
        let refused = run(&store, by(ADA), op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{named}");
        assert!(
            refused.message.contains("checked that it's you"),
            "{refused}"
        );
    }

    run(&store, by_her_face(), set("lab/game", code)).unwrap();
    run(&store, by_her_face(), own()).unwrap();
    let back = Op::Cancel {
        height: TIP + 1 + NOTICE,
        program: "lab/game".into(),
    };
    run(&store, by(ADA), back).unwrap();
    assert!(!crate::counts(&lets(false)));
    assert!(!crate::counts(&Op::Fold));
}
