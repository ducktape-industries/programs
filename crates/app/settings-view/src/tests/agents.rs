//! My agents while a press is on its way: that press alone turns, what was chosen shows as chosen,
//! and an agent just made is the next one shown.
use super::*;
use view::methods::refusal;
use view::testing::laid::{Place, laid};
use view::{Ended, design};

const ANYONE: &str = "settings/agents/12/answers/anyone";
const REMOVE_BOB: &str = "settings/agents/12/answers/8/remove";
const REMOVE_EVE: &str = "settings/agents/12/answers/9/remove";
const ADD: &str = "settings/agents/12/answers/add";
const NAME: &str = "settings/agents/12/answers/name";

fn on_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.simulate_click("settings/agents/12");
    cx.simulate_click("settings/agents/12/answers/open");
}

/// Bob and Eve are who Scout answers, on a desk and on a phone.
fn answering_two() -> [TestAppContext; 2] {
    let (desk, _) = answering(listed(&[8, 9]));
    let (mut phone, _) = answering(listed(&[8, 9]));
    on_phone(&mut phone);
    [desk, phone]
}

fn is_busy(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.busy
}

fn takes_a_press(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).on_click.is_some()
}

fn says_saving(cx: &TestAppContext) -> bool {
    cx.texts().iter().any(|text| text.contains("Saving"))
}

#[test]
fn a_choice_on_its_way_shows_as_picked_and_goes_back_where_it_is_refused() {
    for mut cx in answering_two() {
        cx.host().never::<Submit<Identity>>();
        cx.simulate_click(ANYONE);
        cx.run_until_parked();
        assert_eq!(picked(&cx), ["anyone"]);
        assert!(cx.has_text(WARNING), "{:?}", cx.texts());
        assert!(cx.find("settings/agents/12/answers/people").is_none());
        cx.host()
            .refuse::<Submit<Identity>>("unauthorized", "account 7 does not manage account 12");
        cx.host().answer_held::<Submit<Identity>>();
        cx.run_until_parked();
        assert_eq!(picked(&cx), ["specific"]);
        assert!(!cx.has_text(WARNING), "{:?}", cx.texts());
        assert!(cx.find(REMOVE_BOB).is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn a_choice_that_landed_stays_picked_while_the_agent_is_read_again() {
    for mut cx in answering_two() {
        cx.host().never::<Query<Identity>>();
        cx.simulate_click(ANYONE);
        cx.run_until_parked();
        assert_eq!(answers_sent(&cx).len(), 1);
        assert_eq!(picked(&cx), ["anyone"]);
        assert!(cx.has_text(WARNING), "{:?}", cx.texts());
    }
}

#[test]
fn a_removal_turns_alone_and_the_presses_beside_it_wait() {
    for mut cx in answering_two() {
        cx.host().never::<Submit<Identity>>();
        cx.simulate_click(REMOVE_BOB);
        cx.run_until_parked();
        assert!(is_busy(&cx, REMOVE_BOB));
        for beside in [REMOVE_EVE, ADD] {
            assert!(!is_busy(&cx, beside), "{beside}");
            assert!(!takes_a_press(&cx, beside), "{beside}");
        }
        assert!(!says(&cx, ADD, "Adding"), "{:?}", cx.texts());
        assert!(!says_saving(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn an_agent_that_answers_itself_is_said_to_be_this_one() {
    let (desk, _) = answering(listed(&[8, 12]));
    let (mut phone, _) = answering(listed(&[8, 12]));
    on_phone(&mut phone);
    for cx in [desk, phone] {
        for who in ["account 8", "account 12, this agent"] {
            assert!(cx.has_text(who), "{who}: {:?}", cx.texts());
        }
    }
}

#[test]
fn clearing_a_name_drops_its_problem_or_pending_lookup() {
    for mut cx in answering_two() {
        cx.simulate_click(ADD);
        cx.simulate_input(NAME, "Sam");
        cx.run_until_parked();
        cx.simulate_click(ADD);
        cx.run_until_parked();
        let ambiguous = "More than one account has that name. Add it by its number.";
        assert!(cx.has_text(ambiguous));
        cx.simulate_input(NAME, "");
        cx.run_until_parked();
        assert!(!cx.has_text(ambiguous));

        cx.host().never::<Query<Identity>>();
        cx.simulate_input(NAME, "#10");
        cx.run_until_parked();
        assert!(!takes_a_press(&cx, ADD));
        cx.simulate_input(NAME, "");
        cx.run_until_parked();
        assert!(takes_a_press(&cx, ADD));
        assert!(answers_sent(&cx).is_empty());
    }
}

#[test]
fn only_a_press_after_the_last_name_is_found_can_give_it_the_agent() {
    for mut cx in answering_two() {
        cx.simulate_click(ADD);
        cx.host().never::<Query<Identity>>();
        cx.simulate_input(NAME, "#10");
        cx.run_until_parked();
        assert!(!takes_a_press(&cx, ADD));
        cx.simulate_input(NAME, "#11");
        cx.run_until_parked();
        assert!(!takes_a_press(&cx, ADD));
        standing(&cx, vec![person(10, "Sam"), person(11, "Sam")]);
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        assert!(answers_sent(&cx).is_empty());
        assert!(takes_a_press(&cx, ADD));
        cx.host().never::<Query<Identity>>();
        cx.host().never::<Query<programs_role::Contract>>();
        cx.simulate_click(ADD);
        cx.run_until_parked();
        assert_eq!(answers_sent(&cx), [scout_answers_to(11, true)]);
    }
}

#[test]
fn an_addition_turns_alone_and_the_presses_beside_it_wait() {
    for mut cx in answering_two() {
        cx.simulate_click(ADD);
        cx.simulate_input(NAME, "#10");
        cx.run_until_parked();
        cx.host().never::<Submit<Identity>>();
        cx.simulate_click(ADD);
        cx.run_until_parked();
        assert!(is_busy(&cx, ADD));
        assert!(says(&cx, ADD, "Adding"), "{:?}", cx.texts());
        assert!(!is_busy(&cx, REMOVE_BOB) & !takes_a_press(&cx, REMOVE_BOB));
        assert!(!says_saving(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_removal_leaves_the_name_typed_to_be_added() {
    let (mut cx, _) = answering(listed(&[8, 9]));
    cx.simulate_click(ADD);
    cx.simulate_input(NAME, "Sam");
    cx.simulate_click(REMOVE_BOB);
    cx.run_until_parked();
    assert!(cx.find(REMOVE_BOB).is_none(), "{:?}", cx.texts());
    assert_eq!(typed(&cx), "Sam");
}

#[test]
fn a_persons_own_no_is_not_told_to_them_as_a_failure() {
    let (mut cx, _) = answering(identity::Ownership::Owner);
    cx.host()
        .refuse::<Submit<Identity>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    let before = cx.texts();
    cx.simulate_click("settings/agents/12/suspend");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    assert_eq!(cx.texts(), before);
}

#[test]
fn a_press_the_app_could_not_ask_about_is_told() {
    let (mut cx, _) = answering(identity::Ownership::Owner);
    cx.host()
        .refuse::<Submit<Identity>>(refusal::NOT_ASKED, "another confirmation waits");
    cx.simulate_click("settings/agents/12/suspend");
    cx.run_until_parked();
    let unasked = view::host::Error::new(refusal::NOT_ASKED, "");
    let told = design::ended(&Ended::Unsent(unasked)).unwrap();
    assert!(cx.has_text(&told), "{:?}", cx.texts());
}

#[test]
fn an_agent_just_made_is_shown_next_and_no_other_before_it() {
    let (mut cx, _) = answering(identity::Ownership::Owner);
    cx.simulate_click("settings/agents/connect-row");
    cx.simulate_input("settings/agents/create/name", "Pager");
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(view::methods::encode(&31u64))));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("settings/agents/create/submit");
    cx.run_until_parked();
    assert!(
        cx.find("settings/agents/12/card").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("settings/agents/create/name").is_some());
    lists_pager(&cx);
    identity_moves(&mut cx);
    assert!(
        cx.find("settings/agents/31/card").is_some(),
        "{:?}",
        cx.texts()
    );
}

fn overlaps(one: Place, other: Place) -> bool {
    let beside = one.right <= other.left || other.right <= one.left;
    let apart = one.bottom <= other.top || other.bottom <= one.top;
    !(beside | apart)
}

#[test]
fn an_agents_badges_and_its_presses_never_lie_over_each_other() {
    let (cx, _) = answering(identity::Ownership::Owner);
    let card = cx.find("settings/agents/12/card").expect("the agent");
    for width in (300..=720).step_by(4) {
        let laid = laid(card, cx.styles(), width as f32);
        let place = |part: &str| {
            let place = laid.place(&format!("settings/agents/12/{part}"));
            place.unwrap_or_else(|| panic!("{part} is drawn"))
        };
        for badge in ["standing", "runs"] {
            for beside in ["actions", "rename", "label"] {
                let over = overlaps(place(badge), place(beside));
                assert!(!over, "{badge} lies over {beside} at {width}");
            }
        }
    }
}
