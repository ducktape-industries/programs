//! A period, its picture and the time each point covers change together.
use super::*;

fn selected(cx: &TestAppContext, id: &str) {
    let aria = &cx.interactivity(id).aria;
    assert_eq!(aria.toggled, Some(view::Toggled::True));
}

#[test]
fn a_period_with_no_readings_stays_one_line_until_the_next_period_lands() {
    for touch in [false, true] {
        let world = World {
            values: vec![None, None],
            ..a_world()
        };
        let mut cx = opened(world, "blocks-a-minute");
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host().never::<Asked<Contract>>();
        press(&mut cx, "metrics-reach-0");
        assert_eq!(lines_asked(&cx).len(), 1);
        says(&cx, say!(nothing_was_read_in_that_time));

        press(&mut cx, "metrics-reach-1");
        assert_eq!(lines_asked(&cx).len(), 2);
        selected(&cx, "metrics-reach-0");
        says(&cx, say!(each_point_is_five_minutes));
        says(&cx, say!(nothing_was_read_in_that_time));
        assert!(cx.find("metrics-line").is_none());

        cx.host()
            .handle::<Asked<Contract>>(|asked| Ok(answer(&a_world(), asked)));
        cx.host().answer_held::<Asked<Contract>>();
        cx.run_until_parked();
        selected(&cx, "metrics-reach-1");
        says(&cx, say!(each_point_is_an_hour));
        assert!(!cx.has_text(say!(nothing_was_read_in_that_time)));
        assert!(cx.find("metrics-line").is_some());
    }
}

#[test]
fn only_the_last_period_pressed_replaces_the_line_that_stood() {
    let mut cx = opened(a_world(), "17/Quay");
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "metrics-reach-1");
    press(&mut cx, "metrics-reach-2");
    press(&mut cx, "metrics-reach-2");
    assert_eq!(lines_asked(&cx).len(), 3);
    selected(&cx, "metrics-reach-0");
    let noon = NOW / HOUR * HOUR;
    let most = design::moment(noon - 2 * DAY + 3 * EVERY, noon);
    says(&cx, &format!("Most 9, {most}"));
    cx.host()
        .handle::<Asked<Contract>>(|asked| Ok(answer(&a_world(), asked)));
    cx.host().answer_held::<Asked<Contract>>();
    cx.run_until_parked();
    selected(&cx, "metrics-reach-2");
    says(&cx, say!(each_point_is_six_hours));
}

#[test]
fn a_refused_period_says_so_instead_of_passing_off_the_previous_line_as_its_own() {
    let mut cx = opened(a_world(), "blocks-a-minute");
    cx.host()
        .handle::<Asked<Contract>>(|_| Err(Error::new("unavailable", "No readings here.")));
    press(&mut cx, "metrics-reach-1");
    selected(&cx, "metrics-reach-1");
    assert!(cx.find("metrics-line").is_none());
    cx.host().never::<Asked<Contract>>();
    press(&mut cx, "metrics-line-unread-retry");
    selected(&cx, "metrics-reach-1");
    says(&cx, say!(reading));
    assert!(cx.find("metrics-line").is_none());
    cx.host()
        .handle::<Asked<Contract>>(|asked| Ok(answer(&a_world(), asked)));
    cx.host().answer_held::<Asked<Contract>>();
    cx.run_until_parked();
    selected(&cx, "metrics-reach-1");
    assert!(cx.find("metrics-line").is_some());
}
