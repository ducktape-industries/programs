//! A visit to history while the name under a title is still on its way.
use super::*;

const ROW: &str = "quickchat-row-8";
const TITLE: &str = "Build cache";
const EXCERPT: &str = "Build it";
const AFTERNOON: u64 = 15 * 3_600_000;

type People = Asked<identity_role::Contract>;

fn back_to_history(touch: bool, language: &str) -> TestAppContext {
    let held = two_named();
    held.borrow_mut()[0].agent = 31;
    held.borrow_mut()[1].agent = 42;
    held.borrow_mut()[1].opened.time = AFTERNOON;
    let mut cx = routed_in(TestAppContext::new(), &held, "", &[(31, "River")], |cx| {
        cx.simulate_locale(&[language]);
        cx.host().never::<People>();
        cx.open::<Quickchats>();
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx.simulate_click("quickchat-row-7");
    cx.run_until_parked();
    cx.simulate_click("quickchat-open-back");
    cx.run_until_parked();
    cx
}

fn check_row(cx: &TestAppContext, width: f32, label: &str, rest: &[&str]) -> (f32, f32) {
    let row = laid(cx.node(ROW), cx.styles(), width);
    let words = row.said();
    let mut text = words.iter().skip_while(|word| word.says != TITLE);
    let title = text.next().expect("the title is visible").drawn;
    let after: Vec<_> = text.map(|word| word.says.as_str()).collect();
    assert_eq!(after, rest);
    assert_eq!(cx.interactivity(ROW).aria.label.as_deref(), Some(label));
    (title.left, title.top)
}

#[test]
fn the_name_and_time_share_one_line_and_arrive_together_only_where_they_belong() {
    let english = ("en", "3:00 PM", "with", "account 42");
    let korean = ("ko", "오후 3:00", "상대:", "계정 42");
    for (language, clock, with, missing) in [english, korean] {
        for (touch, width) in [(true, 358.), (false, 740.)] {
            for answer in [Ok(Some("finance-writer-1")), Ok(None), Err(())] {
                let mut cx = back_to_history(touch, language);
                let offered = cx.interactivity("quickchat-row-7").aria.label.as_deref();
                let known = format!("Slow release build, {with} River");
                assert_eq!(offered, Some(known.as_str()));
                let mut pending = Vec::new();
                if !touch {
                    pending.push(clock);
                }
                let before = check_row(&cx, width, TITLE, &pending);
                cx.host().handle::<People>(move |query| match answer {
                    Ok(Some(name)) => {
                        Ok(identity_role::mock::people(|_| name.into(), &query).unwrap())
                    }
                    Ok(None) => Ok(identity_role::mock::found(&[], &query).unwrap()),
                    Err(()) => Err(Error::new("wrong_state", "not now")),
                });
                cx.host().answer_held::<People>();
                cx.run_until_parked();
                let name = answer.ok().flatten().unwrap_or(missing);
                let label = format!("{TITLE}, {with} {name}");
                let line = format!("{name} · {clock}");
                let after = match touch {
                    true => check_row(&cx, width, &label, &[&line]),
                    false => check_row(&cx, width, &label, &[name, clock]),
                };
                assert_eq!(before, after);
            }
        }
    }
}

#[test]
fn the_match_is_visible_even_before_the_agents_name_is_read() {
    for (language, clock, with) in [("ko", "오후 3:00", "상대:"), ("en", "3:00 PM", "with")] {
        for (touch, width) in [(true, 358.), (false, 740.)] {
            let mut cx = back_to_history(touch, language);
            cx.host()
                .handle::<Asked<messaging_trait::Asked>>(|query| match query {
                    messaging_trait::Query::Messages { at, page, .. } => {
                        let mut found = hit(8, 1, EXCERPT);
                        found.time = AFTERNOON;
                        let rows = (at.resource.id == "8")
                            .then_some(found)
                            .into_iter()
                            .collect();
                        Ok(messaging_trait::Reply::Messages(page_of(rows, page)))
                    }
                    other => Ok(said_in_the_clear(&other).unwrap()),
                });
            cx.simulate_input("quickchat-search", "Build");
            cx.run_until_parked();
            let mut rest = vec![EXCERPT];
            if !touch {
                rest.push(clock);
            }
            let before = check_row(&cx, width, TITLE, &rest);
            cx.host().handle::<People>(|query| {
                Ok(identity_role::mock::people(|_| "River".into(), &query).unwrap())
            });
            cx.host().answer_held::<People>();
            cx.run_until_parked();
            if !touch {
                rest.insert(1, "River");
            }
            let label = format!("{TITLE}, {with} River");
            assert_eq!(before, check_row(&cx, width, &label, &rest));
        }
    }
}
