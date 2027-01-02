//! An act an agent had sent as its person names both, wherever the change names who did it, on both
//! designs.
use super::phone_tests::change;
use super::*;
use identity_role::{DoneFor, NamedOp, Ran, SentAt};

const AGENT: u64 = 9;
const ASKED_TO_MERGE: u64 = 7_000;
const CLOSED_AT: u64 = 8_000;

fn ran_at(ops: &[Ran]) -> impl Iterator<Item = &SentAt> {
    ops.iter().filter_map(|ran| match ran {
        Ran::At(at) => Some(at),
        Ran::Now(_) => None,
    })
}

/// The change as `state` leaves it, by Tal, with every op of `ops` sent by the agent in each block
/// the view asks about.
fn sent_by_the_agent(cx: &mut TestAppContext, state: ChangeState, ops: &'static [&'static str]) {
    cx.host().handle::<Ask>(move |query| {
        match query {
            Query::MergeAskedAt { .. } => return Ok(Reply::MergeAskedAt(Some(ASKED_TO_MERGE))),
            Query::ClosedAt { .. } => return Ok(Reply::ClosedAt(Some(CLOSED_AT))),
            _ => {}
        }
        let mut answered = answer(&query, "reviewed");
        if let Reply::Change {
            change, reviews, ..
        } = &mut answered
        {
            let tal = Some(forge::Principal::Account(4));
            change.state = state;
            match state {
                ChangeState::Merged => {
                    change.merge_oid = Some("4e".repeat(20));
                    change.merged_by = tal;
                }
                _ => change.closed_by = tal,
            }
            reviews.next = None;
        }
        Ok(answered)
    });
    cx.host().handle::<ProgramQuery<Identity>>(move |query| {
        let identity_role::Query::DoneBy { ops: asked } = &query else {
            return Ok(known(&query));
        };
        let sent = ran_at(asked).flat_map(|at| {
            ops.iter().map(|op| DoneFor {
                account: at.account,
                by: AGENT,
                op: NamedOp {
                    program: at.program.clone(),
                    op: (*op).to_owned(),
                },
                time: 1,
                height: at.height,
            })
        });
        Ok(identity_role::Reply::Sent(sent.map(Into::into).collect()))
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

fn names(cx: &TestAppContext, who: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(who))
}

fn both_designs() -> [TestAppContext; 2] {
    let desktop = change_screen("reviewed", ChangeTab::Conversation).0;
    [desktop, change("reviewed")]
}

#[test]
fn each_act_the_agent_had_sent_names_it_with_its_person() {
    for mut cx in both_designs() {
        let merged = &["change_open", "review_submit", "merge_ask"];
        sent_by_the_agent(&mut cx, ChangeState::Merged, merged);
        for who in ["Ada via Wren", "Rae via Wren", "Tal via Wren"] {
            assert!(names(&cx, who), "{who}: {:?}", cx.texts());
        }
        assert!(
            is_asked_of(&cx, ASKED_TO_MERGE),
            "the merge was asked in it"
        );

        sent_by_the_agent(&mut cx, ChangeState::Closed, &["change_close"]);
        assert!(names(&cx, "Tal via Wren"), "{:?}", cx.texts());
        assert!(is_asked_of(&cx, CLOSED_AT), "the change was closed in it");
    }
}

/// Whether the view asked who had an act of the block `height` sent.
fn is_asked_of(cx: &TestAppContext, height: u64) -> bool {
    let asked = cx.host().requests::<ProgramQuery<Identity>>();
    asked.iter().any(|query| match query {
        identity_role::Query::DoneBy { ops } => ran_at(ops).any(|at| at.height == height),
        _ => false,
    })
}

#[test]
fn an_act_the_person_sent_themselves_names_them_alone() {
    for mut cx in both_designs() {
        sent_by_the_agent(&mut cx, ChangeState::Merged, &["push", "change_edit"]);
        assert!(names(&cx, "Tal"), "{:?}", cx.texts());
        assert!(!names(&cx, "via"), "{:?}", cx.texts());
    }
}
