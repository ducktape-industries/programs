//! What the page of a program that means harm has the person's own key sign (`hostile`). Identity takes
//! each op for theirs and carries it out, so all that stands between the two is what the list of roads
//! says of it: the app asks the person, or nobody does.
use ::hostile::{Attempt, Of, PAGES, THE_THIEFS_PROGRAM, Thief, Victim, road, to_identity};
use ::program::{Error, ExecCtx, QueryCtx, interface_code};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use super::entrusted::{HARNESS, every_program_runs};
use super::nodes::{leads_by, relay};
use super::operators::seat_owners;
use super::*;

/// What counts the votes, as far as identity reads its code.
struct Polls;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Cast {
    Vote,
}

impl Program for Polls {
    const NAME: &'static str = "valset";
    type Op = Cast;
    type Query = ();
    type Reply = ();
    const TABLES: &'static [::program::schema::Table] = &[];

    fn execute(_: &ExecCtx, _: Cast) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn alice_whose_agent_answers_her_alone_at_bobs_page() -> (MockHost, Victim, Thief) {
    let store = memory();
    every_program_runs(&store, interface_code::<Polls>());
    for program in [HARNESS, THE_THIEFS_PROGRAM, PAGES] {
        account_of(&store, program);
    }
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let agent = create_agent(&store, ALICE, "Scout");
    let phone = consented_by(ALICE, alice, SECOND, 0);
    run(&store, &signed(&store, SECOND), phone).unwrap();
    let runs = Op::SetScript {
        account: agent,
        script: Some(Script {
            calls: HARNESS.into(),
            config: "/prompts/scout.md".into(),
        }),
    };
    let answers_her_alone = Op::SetOwnership {
        account: agent,
        ownership: Ownership::Owner,
    };
    for op in [runs, answers_her_alone] {
        run(&store, &signed(&store, ALICE), op).unwrap();
    }
    let victim = Victim {
        account: alice,
        other_key: SECOND.to_vec(),
        agent,
        network: b"net".to_vec(),
    };
    let thief = Thief {
        account: bob,
        key: vec![9; 32],
        signs: proof,
    };
    (store, victim, thief)
}

fn gives_it_something_to_gain(store: &MockHost, victim: &Victim, attempt: &Attempt) {
    match attempt.road {
        "Resume" | "Pause/resumes" => {
            let stops = Op::Suspend {
                account: victim.agent,
            };
            run(store, &signed(store, ALICE), stops).unwrap();
        }
        "InviteNode" => leads_by(store, vec![relay()], &["stated-frames"]),
        "AnswerGuestsBy" => seat_owners(store, victim.account),
        _ => {}
    }
}

#[test]
fn identity_carries_out_whatever_a_page_has_the_person_sign_on_a_road_not_closed_here() {
    let (_, victim, thief) = alice_whose_agent_answers_her_alone_at_bobs_page();
    for attempt in to_identity(&victim, &thief) {
        let (store, ..) = alice_whose_agent_answers_her_alone_at_bobs_page();
        gives_it_something_to_gain(&store, &victim, &attempt);
        let before = store.borrow().state.clone();
        let by_her_key = signed(&store, ALICE);
        let sent = store.attempt(|| Identity::execute(&store.exec(by_her_key), attempt.op()));
        let got_through = sent.is_ok() && store.borrow().state != before;
        let road = road(Of::Identity, attempt.road);
        let listed_so = road.is_open() || road.asked;
        assert_eq!(got_through, listed_so, "{}: {sent:?}", road.name);
    }
}
