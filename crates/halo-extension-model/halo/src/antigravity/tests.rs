use super::*;

const PLAN: &str = r#"{"groups":[
  {"display_name":"Gemini Models","buckets":[
    {"display_name":"Weekly Limit","window":"weekly","remaining_fraction":0.75,"reset_time":"1970-01-01T00:01:40Z"},
    {"display_name":"Five Hour Limit","window":"5h","remaining_fraction":0,"reset_time":"1970-01-01T00:00:50Z"}]},
  {"display_name":"Other Models","buckets":[
    {"display_name":"Weekly Limit","window":"weekly","remaining_fraction":0.1,"reset_time":"1970-01-01T00:01:40Z"}]}]}"#;

fn ended(stdout: &str, stderr: &str) -> Ended {
    Ended {
        exit_code: Some(0),
        signal: None,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    }
}

fn done(error: &str, limits: &str) -> Told {
    Told::Done(Ran {
        answer: "Fixed".to_owned(),
        error: error.to_owned(),
        limits: limits.to_owned(),
        ..Ran::default()
    })
}

#[test]
fn the_gemini_limits_alone_are_read_and_named_by_their_period() {
    let read = windows(PLAN).expect("two limits");
    let window = |name: &str, used: u64, reset: u64| UsageWindow {
        name: name.to_owned(),
        used,
        reset,
    };
    assert_eq!(
        read,
        [
            window("seven_day", 250_000, 100_000),
            window("five_hour", 1_000_000, 50_000)
        ]
    );
}

#[test]
fn limits_in_another_shape_are_quoted_as_they_came() {
    for said in ["Quota: plenty", r#"{"groups":[]}"#] {
        let why = windows(said).expect_err("no limit");
        assert!(why.contains(said), "{why}");
    }
}

#[test]
fn what_a_run_ends_with_is_its_last_line_and_a_broken_one_says_what_it_said() {
    let failed = ended("noise\n{\"failed\":\"The code was refused\"}\n", "");
    assert_eq!(
        told(&failed),
        Told::Failed("The code was refused".to_owned())
    );
    assert_eq!(told(&ended("{\"ready\":null}\n", "")), Told::Ready(()));
    let broke = told(&ended("", "Traceback\nKeyError: 'x'\n"));
    assert!(matches!(broke, Told::Failed(why) if why.ends_with("KeyError: 'x'")));
}

#[test]
fn a_run_cut_short_is_limited_only_where_the_limits_say_one_is_spent() {
    let limited = reported(done("quota", PLAN), 1_000);
    assert!(
        matches!(&limited, Report::LimitedBy { until: Some(50_000), limit, .. } if limit.said == "quota"),
        "{limited:?}"
    );
    let after = reported(done("quota", PLAN), 60_000);
    assert!(
        matches!(&after, Report::Answer(Answer::Failed(why), _) if why == "quota"),
        "{after:?}"
    );
    let answered = reported(done("", PLAN), 1_000);
    let Report::Answer(Answer::Output(output), evidence) = answered else {
        panic!("{answered:?}");
    };
    let done: Done = abi::decode(&output).expect("what was done");
    assert_eq!(done.answer, "Fixed");
    assert_eq!(evidence.outcome, Use::Completed);
    assert_eq!(evidence.windows.len(), 2);
}

#[test]
fn a_sign_in_google_ended_is_refused_and_not_failed_work() {
    let report = reported(Told::SignedOut("signed out".to_owned()), 1);
    assert!(matches!(report, Report::Refused { why } if why == "signed out"));
}

#[test]
fn a_seat_is_only_a_name_a_node_drew() {
    assert!(drawn_here(&"0a".repeat(32)).is_ok());
    for seat in [
        "",
        "../x",
        &"0A".repeat(32),
        &"0a".repeat(31),
        &"/.".repeat(32),
    ] {
        assert!(drawn_here(seat).is_err(), "{seat}");
    }
}

#[test]
fn work_is_over_once_its_row_is_gone() {
    let row = |call: u64| model::WORKS.key(&call);
    let changed = |id: u32| Event::Changed {
        id,
        since: 1,
        height: 2,
        writes: vec![(row(7), None), (row(8), Some(vec![1]))],
    };
    assert_eq!(rows(&changed(FOLLOWED), false).unwrap(), [7]);
    assert_eq!(rows(&changed(FOLLOWED), true).unwrap(), [8]);
    assert!(rows(&changed(FOLLOWED + 1), false).unwrap().is_empty());
}

#[test]
fn handed_code_brings_nothing_that_runs_or_leads_out_of_its_folder() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/antigravity/agy_test.py");
    let folder = std::env::temp_dir().join(format!("agy-test-{}", std::process::id()));
    std::fs::create_dir(&folder).expect("a folder to work in");
    let ran = std::process::Command::new("python3")
        .args([script.as_ref(), folder.as_os_str()])
        .output()
        .expect("python3 runs");
    std::fs::remove_dir_all(&folder).expect("the folder goes");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
}
