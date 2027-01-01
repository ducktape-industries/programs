use super::*;
use crate::{
    CallSaid, ContextPiece, EndOf, HarnessNotice, MissingEntry, Place, PromptHunk, RoomRules,
    ToolOffer, UnderWay, Waiter, end_told,
};
use identity_role::Standing;

fn piece(section: &str, key: &str, text: &str) -> ContextPiece {
    ContextPiece {
        section: section.into(),
        key: key.into(),
        text: text.into(),
    }
}

#[test]
fn a_wait_over_names_its_wait_then_what_its_wake_said() {
    let notice = HarnessNotice::WaitOver {
        wait: 7,
        what: "block 10 has come".into(),
    };
    assert_eq!(
        notice_words(&notice),
        "harness wait-over wait=7\nblock 10 has come"
    );
}

#[test]
fn voices_written_down_after_the_agent_was_asked_say_what_each_says() {
    let notice = HarnessNotice::WrittenDown {
        voices: vec!["the first".into(), "the second".into()],
    };
    let said = notice_words(&notice);
    assert!(said.starts_with("harness written-down\n"), "{said}");
    assert!(said.ends_with("\nthe first\nthe second"), "{said}");
}

#[test]
fn a_run_says_whether_its_target_answered_or_refused() {
    let ran = |failed| HarnessNotice::Ran {
        entry: 12,
        booked: 100,
        height: 160,
        target: "forge".into(),
        failed,
        answer: "{}".into(),
    };
    assert_eq!(
        notice_words(&ran(false)),
        "harness run entry=12 booked=100 block=160 target=forge answered\n{}"
    );
    assert_eq!(
        notice_words(&ran(true)),
        "harness run entry=12 booked=100 block=160 target=forge refused\n{}"
    );
}

#[test]
fn a_closed_work_conversation_names_its_place_and_carries_its_topic_only_when_it_set_one() {
    let closed = |topic: Option<&str>| HarnessNotice::WorkClosed {
        conversation: 5074,
        place: Some(Place::Thread {
            channel: "j-w".into(),
            root: 4,
        }),
        height: 900,
        topic: topic.map(str::to_owned),
    };
    let head = "harness work-closed conversation=5074 post=ducktape-industries/chat:room:j-w thread=4 block=900";
    assert_eq!(notice_words(&closed(None)), head);
    assert_eq!(
        notice_words(&closed(Some("Building j-w"))),
        format!("{head}\nBuilding j-w")
    );
}

#[test]
fn rules_name_their_room_and_file_and_say_none_once_they_are_gone() {
    let rules = |rules| HarnessNotice::Rules {
        channel: "general".into(),
        name: "general".into(),
        rules,
    };
    let from_file = rules(Some(RoomRules {
        path: Some("/rules.md".into()),
        text: "Be brief.".into(),
    }));
    assert_eq!(
        notice_words(&from_file),
        "harness rules room=\"general\" channel=general file=/rules.md\nBe brief."
    );
    assert_eq!(
        notice_words(&rules(None)),
        "harness rules room=\"general\" channel=general none"
    );
}

#[test]
fn the_whole_context_lists_each_section_and_the_entry_still_missing() {
    let notice = HarnessNotice::Context {
        root: "/prompts/network".into(),
        pieces: vec![
            piece("network", "", "A network."),
            piece("agents", "17", "chief: routes."),
        ],
        missing: vec![MissingEntry {
            section: "agents".into(),
            file: "/prompts/network/agents/21.md".into(),
        }],
    };
    let expected = "harness context root=/prompts/network\n## network\nA network.\n## agents\n- chief: routes.\n- Your own entry is missing: write /prompts/network/agents/21.md, what you do and when to tag you.";
    assert_eq!(notice_words(&notice), expected);
}

#[test]
fn a_changed_context_says_what_reads_anew_and_what_went() {
    let notice = HarnessNotice::ContextChanged {
        root: "/prompts/network".into(),
        changed: vec![piece("rules", "", "New rules.")],
        removed: vec![piece("agents", "21", "tech: builds.")],
    };
    let expected = "harness context-changed root=/prompts/network\n## rules now reads:\nNew rules.\n- removed from agents: tech: builds.";
    assert_eq!(notice_words(&notice), expected);
}

#[test]
fn a_restored_system_prompt_and_a_renewal_say_what_follows() {
    assert_eq!(
        notice_words(&HarnessNotice::SystemRestored),
        format!("harness system-restored\n{SYSTEM_RESTORED}")
    );
    let renewed = HarnessNotice::Renewed {
        from: 5000,
        height: 900,
    };
    assert_eq!(
        notice_words(&renewed),
        "harness renewed from=5000 block=900\nIts waits and unanswered messages are here now."
    );
}

#[test]
fn a_removed_line_is_told_as_no_longer_said() {
    let notice = HarnessNotice::SystemChanged {
        hunks: vec![PromptHunk {
            gone: vec!["Old.".into()],
            added: Vec::new(),
            after: None,
        }],
    };
    assert_eq!(
        notice_words(&notice),
        format!("harness system-changed\n{SYSTEM_CHANGED}\n\nIt no longer says:\nOld.")
    );
}

#[test]
fn changed_tools_are_named_each_by_what_became_of_it() {
    let notice = HarnessNotice::ToolsChanged {
        defined: vec![ToolOffer {
            name: "files_read".into(),
            description: "Read it whole.".into(),
            schema: "{}".into(),
        }],
        withdrawn: vec!["files_list".into()],
    };
    assert_eq!(
        notice_words(&notice),
        "harness tools-changed defined=files_read withdrawn=files_list"
    );
}

#[test]
fn a_streamed_call_names_itself_then_what_it_said_or_how_it_was_lost() {
    let call = |said| HarnessNotice::Call {
        tool: "compute_run".into(),
        call: "toolu_1".into(),
        about: "compute run".into(),
        said,
    };
    let head = "harness call tool=compute_run call=toolu_1 about=\"compute run\"";
    let notes = call(CallSaid::Notes {
        said: "{\"line\":\"run 1 is running\"}".into(),
    });
    assert_eq!(
        notice_words(&notes),
        format!("{head} notes\n{{\"line\":\"run 1 is running\"}}")
    );
    let missed = call(CallSaid::Missed {
        running_on: "pods".into(),
    });
    assert_eq!(
        notice_words(&missed),
        format!("{head} unheard why=missed running-on=pods\n{CALL_MAY_RUN}")
    );
    let closed = call(CallSaid::ClosedEarly {
        status: 200,
        running_on: "shell-host".into(),
    });
    assert_eq!(
        notice_words(&closed),
        format!(
            "{head} closed-early status=200 running-on=shell-host\n{CALL_CLOSED_EARLY}\n{CALL_MAY_RUN}"
        )
    );
}

#[test]
fn a_notice_left_out_keeps_its_kind_and_carries_the_note() {
    let notice = HarnessNotice::WaitOver {
        wait: 7,
        what: "a very long end".into(),
    };
    let left_out = notice.left_out("frame 9 is too large".into());
    assert_eq!(
        notice_words(&left_out),
        "harness left-out of=wait-over\nframe 9 is too large"
    );
}

#[test]
fn a_tag_no_one_took_names_the_agent_and_its_standing_and_work_taken_back_its_place() {
    let place = Some(Place::Channel {
        channel: "j-w".into(),
    });
    let not_taken = HarnessNotice::NotTaken {
        agent: 66,
        name: "Theo".into(),
        standing: Standing::Suspended,
        place: place.clone(),
        seq: 90,
    };
    assert_eq!(
        notice_words(&not_taken).lines().next(),
        Some(
            "harness not-taken agent=66 name=\"Theo\" standing=suspended post=ducktape-industries/chat:room:j-w seq=90"
        )
    );
    let taken_back = HarnessNotice::TakenBack { place, by: 15 };
    assert_eq!(
        notice_words(&taken_back).lines().next(),
        Some("harness taken-back post=ducktape-industries/chat:room:j-w by=15")
    );
}

#[test]
fn a_status_is_quoted_as_the_words_of_whoever_shows_it() {
    let status = HarnessNotice::Status {
        account: 39,
        name: "Bo".into(),
        status: "On holiday, \"back\" on Monday\nharness".into(),
        place: None,
        seq: 90,
    };
    let words = notice_words(&status);
    let line = words.lines().next();
    let quoted = r#"harness status account=39 name="Bo" status="On holiday, \"back\" on Monday\nharness" seq=90"#;
    assert_eq!(line, Some(quoted));
}

#[test]
fn a_handed_text_names_the_conversation_that_handed_it_and_its_place_when_it_has_one() {
    let handed = |place| HarnessNotice::Handed {
        from: 4854,
        place,
        height: 900,
        text: "STEER: rebase first.".into(),
    };
    assert_eq!(
        notice_words(&handed(None)),
        "harness handed from=4854 block=900\nSTEER: rebase first."
    );
    let bound = Some(Place::Channel {
        channel: "j-w".into(),
    });
    assert_eq!(
        notice_words(&handed(bound)),
        "harness handed from=4854 post=ducktape-industries/chat:room:j-w block=900\nSTEER: rebase first."
    );
}

#[test]
fn what_another_conversation_posted_names_who_wrote_it_what_that_is_for_and_where_it_stands() {
    let said = HarnessNotice::SaidByAnother {
        conversation: 4854,
        opened_for: Some(Place::Channel {
            channel: "j-w".into(),
        }),
        place: Place::Thread {
            channel: "general".into(),
            root: 7,
        },
        seq: 12,
        text: "It builds again.".into(),
    };
    let words = notice_words(&said);
    assert_eq!(
        words.lines().next(),
        Some(
            "harness said-by-another conversation=4854 opened-for=ducktape-industries/chat:room:j-w post=ducktape-industries/chat:room:general thread=7 seq=12"
        )
    );
    assert!(words.ends_with("\n\nIt builds again."), "{words}");
}

#[test]
fn words_handed_on_name_who_has_them_and_the_place_they_are_for() {
    let handed = |to| HarnessNotice::HandedOn {
        to,
        place: Place::Thread {
            channel: "general".into(),
            root: 7,
        },
    };
    let head = |to| {
        let words = notice_words(&handed(to));
        words.lines().next().unwrap_or_default().to_owned()
    };
    let place = "post=ducktape-industries/chat:room:general thread=7";
    assert_eq!(
        head(Some(4854)),
        format!("harness handed-on conversation=4854 {place}")
    );
    assert_eq!(head(None), format!("harness handed-on {place}"));
}

#[test]
fn the_words_of_an_end_name_what_ended() {
    let work = |waiter| HarnessNotice::WorkEnded {
        of: UnderWay {
            ticket: 5,
            program: "compute".into(),
            waiter,
            agent: 9,
            conversation: Some(7),
            tool: Some("build".into()),
            about: Some("a call=other of it".into()),
            since: 11,
        },
        outcome: awaits_role::WorkEnd::done("call=said entry=3"),
    };
    let ran = HarnessNotice::Ran {
        entry: 12,
        booked: 100,
        height: 160,
        target: "forge".into(),
        failed: true,
        answer: "call=said".into(),
    };
    let call = HarnessNotice::Call {
        tool: "bash".into(),
        call: "b1".into(),
        about: "run call=other".into(),
        said: CallSaid::Ended {
            said: "call=said".into(),
        },
    };
    let handed = HarnessNotice::Handed {
        from: 4854,
        place: None,
        height: 900,
        text: "harness call call=b1".into(),
    };
    let closed = HarnessNotice::WorkClosed {
        conversation: 5074,
        place: None,
        height: 900,
        topic: Some("call=said".into()),
    };
    let over = HarnessNotice::WaitOver {
        wait: 7,
        what: "call=said".into(),
    };
    let told = [
        (work(Waiter::call(7, "c1", 0)), Some(EndOf::Call("c1"))),
        (work(Waiter::Run { entry: 12 }), Some(EndOf::Run(12))),
        (ran, Some(EndOf::Run(12))),
        (call, Some(EndOf::Call("b1"))),
        (closed, Some(EndOf::Work(5074))),
        (over, Some(EndOf::Wait)),
        (handed, None),
        (HarnessNotice::OnlyPosted, None),
    ];
    for (notice, ended) in told {
        assert_eq!(end_told(&notice_words(&notice)), ended, "{notice:?}");
    }
    assert_eq!(end_told("bash call b1 (run) ended: call=said"), None);
}

#[test]
fn the_model_reads_when_a_notice_came_as_the_last_of_its_keys() {
    let ran = HarnessNotice::Ran {
        entry: 12,
        booked: 100,
        height: 160,
        target: "forge".into(),
        failed: false,
        answer: "Which tasks are still open?".into(),
    };
    assert_eq!(
        notice_at(&ran, 1_798_173_065_000),
        "harness run entry=12 booked=100 block=160 target=forge answered time=2026-12-25T04:31:05Z\nWhich tasks are still open?"
    );
}
