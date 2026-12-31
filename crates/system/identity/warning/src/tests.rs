use describe::{Description, Field, SHOWN, Value};
use identity_contract::{
    AccountNumber, Answering, Change, Computer, Doing, Holder, NamedOp, Op, Opening, Ownership,
    Party, ResourceAddress, Rights, Script,
};

use super::{PACK, warning};

fn script(script: Option<Script>) -> Op {
    Op::SetScript { account: 7, script }
}

fn lines(told: &Field) -> (&str, [String; 2]) {
    let lines = lines_of(told).try_into();
    (&told.label, lines.expect("a head and what follows it"))
}

fn lines_of(told: &Field) -> Vec<String> {
    let Value::List(lines) = &told.value else {
        panic!("{told:?}");
    };
    let shown = |line: &Value| match line {
        Value::List(parts) => (parts.iter())
            .map(|part| match part {
                Value::Text(text) => text.clone(),
                Value::Account(account) => format!("#{account}"),
                Value::Key(key) => format!("key {}", key.len()),
                Value::Program(program) => program.clone(),
                other => panic!("{other:?}"),
            })
            .collect(),
        other => panic!("{other:?}"),
    };
    lines.iter().map(shown).collect()
}

#[test]
fn what_takes_a_key_or_an_agent_away_warns_in_each_language_but_a_name_does_not() {
    let warned = [
        Op::RemoveKey {
            account: 7,
            key: vec![1; 32],
        },
        Op::Revoke { account: 7 },
        Op::RevokeMany {
            accounts: vec![7, 8, 9],
        },
        Op::Suspend { account: 7 },
        script(None),
    ];
    let brought = PACK
        .in_each(|| ())
        .into_iter()
        .map(|(language, ())| language);
    let brought: Vec<&str> = brought.collect();
    for op in warned {
        let warning = warning(&op);
        let said: Vec<_> = warning.fields.iter().map(lines).collect();
        let languages: Vec<&str> = said.iter().map(|(language, _)| *language).collect();
        assert_eq!(languages, brought, "{op:?}");
        for (language, [stops, after]) in said {
            assert!(stops.contains("#7"), "{language}: {stops}");
            assert!(
                !after.is_empty() && !after.contains(super::DRAWN),
                "{language}: {after}"
            );
        }
    }
    let named = Op::SetName {
        account: 7,
        name: "ada".into(),
    };
    assert_eq!(warning(&named), Description::default());
}

#[test]
fn an_op_that_took_the_place_of_others_warns_as_each_of_them_does() {
    let account = 7;
    let running = Script {
        calls: "harness".into(),
        config: "/home/ada/agent.toml".into(),
    };
    let set = |change: Change| Op::SetAccount {
        account,
        changes: vec![change],
    };
    let party = Party::Account(9);
    let place = ResourceAddress {
        program: "ducktape-industries/pages".into(),
        kind: "page".into(),
        id: "1200".into(),
    };
    let key = vec![1; 32];
    let (until, proof) = (1_801_393_200_000, vec![1; 64]);
    let opens = |rights| Opening {
        place: place.clone(),
        rights,
        until,
        proof: proof.clone(),
    };
    let added = |rights| Op::AddEphemeralKey {
        key: key.clone(),
        place: place.clone(),
        rights,
        until,
        proof: proof.clone(),
    };
    let link = |opens| Op::SetEphemeralKey {
        key: key.clone(),
        opens,
    };
    let one = |answered| {
        let party = party.clone();
        Change::Answers(Answering::One { party, answered })
    };
    let answers = |answered| Op::AnswerParty {
        account,
        party: party.clone(),
        answered,
    };
    let alike = [
        (
            set(Change::Name("ada".into())),
            Op::SetName {
                account,
                name: "ada".into(),
            },
        ),
        (set(Change::Script(None)), script(None)),
        (
            set(Change::Script(Some(running.clone()))),
            script(Some(running.clone())),
        ),
        (
            set(Change::Answers(Answering::Whole(Ownership::Anyone))),
            Op::SetOwnership {
                account,
                ownership: Ownership::Anyone,
            },
        ),
        (set(one(true)), answers(true)),
        (set(one(false)), answers(false)),
        (
            Op::Pause {
                account,
                paused: true,
            },
            Op::Suspend { account },
        ),
        (
            Op::Pause {
                account,
                paused: false,
            },
            Op::Resume { account },
        ),
        (link(Some(opens(Rights::Read))), added(Rights::Read)),
        (link(Some(opens(Rights::Other(1)))), added(Rights::Other(1))),
        (link(None), Op::RemoveEphemeralKey { key: key.clone() }),
        (
            Op::SetComputer {
                key: key.clone(),
                to: Computer::Stopped,
            },
            Op::NodeAccount {
                key: key.clone(),
                active: false,
            },
        ),
        (
            Op::MakeAgent {
                name: "scout".into(),
                manager: Some(9),
                changes: vec![],
            },
            Op::CreateAgent {
                name: "scout".into(),
            },
        ),
    ];
    for (now, before) in alike {
        assert_eq!(warning(&now), warning(&before), "{now:?}");
    }
    let several = |changes| Op::SetAccount { account, changes };
    let (stops, runs) = (Change::Script(None), Change::Script(Some(running)));
    let stops_last = several(vec![runs.clone(), stops.clone(), one(true)]);
    for line in card(&stops_last) {
        assert!(line.contains("#9"));
        assert!(line.contains("#7"));
    }
    let runs_last = several(vec![stops, runs]);
    assert!(card(&runs_last).iter().all(|line| line.contains("harness")));
}

#[test]
fn a_key_for_whoever_has_a_link_warns_in_each_language_that_nobody_sees_who_reads() {
    let place = ResourceAddress {
        program: "ducktape-industries/pages".into(),
        kind: "page".into(),
        id: "1200".into(),
    };
    let opens = |rights| Op::AddEphemeralKey {
        key: vec![1; 32],
        place: place.clone(),
        rights,
        until: 1_801_393_200_000,
        proof: vec![1; 64],
    };
    let warned = warning(&opens(Rights::Read));
    assert_eq!(warned.fields.len(), PACK.in_each(|| ()).len());
    for (language, said) in warned.fields.iter().map(lines) {
        assert!(said.iter().all(|line| !line.is_empty()), "{language}");
    }
    let [reads, passed_on] = lines(&warned.fields[0]).1;
    assert_eq!(reads, "Whoever gets the link reads this, with no account");
    let [does_more, _] = lines(&warning(&opens(Rights::Other(1))).fields[0]).1;
    assert!(does_more.contains("may do more with it"), "{does_more}");
    assert!(
        passed_on.contains("nobody here sees who reads it"),
        "{passed_on}"
    );
}

#[test]
fn an_account_and_a_key_stand_where_the_sentence_has_them() {
    let first = |op: &Op| lines(&warning(op).fields[0]).1;
    let [stops, signs] = first(&Op::RemoveKey {
        account: 7,
        key: vec![1; 32],
    });
    assert_eq!(stops, "A key of #7 stops signing for it");
    assert_eq!(signs, "key 32 can no longer sign as this account.");
    let [stops, _] = first(&Op::RevokeMany {
        accounts: vec![7, 8, 9],
    });
    assert_eq!(stops, "3 accounts stop for good: #7, #8, #9");
    let one = Op::RevokeMany { accounts: vec![7] };
    assert_eq!(warning(&one), warning(&Op::Revoke { account: 7 }));
}

#[test]
fn who_lets_someone_act_as_them_reads_who_can_and_who_decides_for_an_agent() {
    let named = |program: &str, op: &str| NamedOp {
        program: program.into(),
        op: op.into(),
    };
    let merges = named("ducktape-industries/forge", "squash_merge");
    let entrust = |to: Holder, managed_by: Option<AccountNumber>, ops: &[NamedOp]| {
        let told = warning(&Op::Entrust {
            to,
            managed_by,
            ops: ops.to_vec(),
        });
        let english = told.fields.iter().find(|field| field.label == "en");
        lines_of(english.expect("English is one of the languages"))
    };
    let agent = entrust(Holder::Account(21), Some(15), std::slice::from_ref(&merges));
    let [head, covers, decides, ends, exactly] = agent.as_slice() else {
        panic!("who can, what it covers, who decides, how it ends, which programs exactly");
    };
    assert!(
        head.starts_with("From now on #21 can do this as you"),
        "{head}"
    );
    assert_eq!(
        covers,
        "This covers squash merge in Forge, and nothing else."
    );
    assert!(decides.starts_with("#15 manages that account"), "{decides}");
    assert!(ends.contains("take it back in your settings"), "{ends}");
    assert_eq!(exactly, "Exact names: ducktape-industries/forge.");

    let own_manager = entrust(Holder::Account(21), Some(21), std::slice::from_ref(&merges));
    assert!(
        own_manager[2].starts_with("Nobody else manages that account"),
        "{own_manager:?}"
    );

    let person = entrust(Holder::Account(18), None, std::slice::from_ref(&merges));
    assert_eq!(
        person.len(),
        4,
        "a person decides for themselves: {person:?}"
    );
    let votes = [merges, named("valset", "vote")];
    let everything = entrust(Holder::Owners, None, &votes);
    assert_eq!(everything.len(), 6, "{everything:?}");
    assert!(everything[0].contains("whoever owns this network"));
    assert!(everything[1].contains("squash merge in Forge, vote in Valset,"));
    assert!(everything[2].contains("the whole network"));
    assert_eq!(
        everything[5],
        "Exact names: ducktape-industries/forge, valset."
    );
    let elsewhere = [named("harbor/council", "vote")];
    let everything = entrust(Holder::Owners, None, &elsewhere);
    assert!(
        everything[2].contains("the whole network"),
        "{everything:?}"
    );
}

#[test]
fn every_op_somebody_entrusts_stays_on_the_card_however_many_there_are() {
    let program = "ducktape-industries/forge";
    let ops = (0..40).map(|nth| NamedOp {
        program: program.into(),
        op: format!("squash_merge_{nth}"),
    });
    let told = warning(&Op::Entrust {
        to: Holder::Account(21),
        managed_by: None,
        ops: ops.collect(),
    });
    for language in &told.fields {
        let said = lines_of(language);
        if language.label == "ko" {
            assert!(said[1].starts_with("다음 작업만 허용합니다:"));
        }
        for nth in 0..40 {
            let op = format!("squash merge {nth}");
            assert!(said[1].contains(&op), "{op}: {}", said[1]);
        }
        let Value::List(lines) = &language.value else {
            panic!("{language:?}");
        };
        let parts = lines.iter().flat_map(|line| match line {
            Value::List(parts) => parts.as_slice(),
            other => panic!("{other:?}"),
        });
        for part in parts {
            let Value::Text(text) = part else { continue };
            assert!(text.chars().count() <= SHOWN, "{text}");
        }
    }
}

#[test]
fn who_turns_guards_on_or_off_reads_how_many_keys_then_which() {
    let (mine, words) = (vec![1; 32], vec![2; 32]);
    let one = vec![mine.clone()];
    let both = vec![mine, words];
    for guards in [true, false] {
        for (keys, english) in [(&one, "This key can"), (&both, "These 2 keys can")] {
            let keys = keys.clone();
            let told = warning(&Op::SetGuards {
                keys: keys.clone(),
                guards,
            });
            assert!(told.fields.len() > 1);
            for field in &told.fields {
                let named = vec!["key 32"; keys.len()].join(", ");
                let lines = lines_of(field);
                assert!(lines[0].ends_with(&format!(": {named}")), "{}", lines[0]);
                assert!(
                    field.label != "en" || lines[0].starts_with(english),
                    "{}",
                    lines[0]
                );
            }
        }
    }
}

#[test]
fn who_turns_on_auto_approvals_reads_whose_requests_and_how_far_it_goes() {
    let read = |op: Op| {
        let told = warning(&op);
        let english = told.fields.iter().find(|field| field.label == "en");
        lines_of(english.expect("English is one of the languages"))
    };
    let others = vec![17, 18];
    let lines = read(Op::AgreeAhead { others });
    let [whose, reach, risk, others, ends] = lines.as_slice() else {
        panic!("whose requests, how far, the risk, whose not, how it ends: {lines:?}");
    };
    assert!(whose.contains("every request from #17, #18 is"), "{whose}");
    assert!(reach.contains("run commands on your computers"), "{reach}");
    assert!(risk.contains("can't be undone"), "{risk}");
    assert!(
        others.contains("Any other agent, theirs or yours"),
        "{others}"
    );
    assert!(ends.contains("Your keys"), "{ends}");
    assert!(ends.contains("in Settings, under Approvals"), "{ends}");

    let one_more = read(Op::AgreeAheadTo { by: 17 });
    assert!(one_more[0].contains("every request from #17 is"));
    assert!(one_more[3].contains("This adds nobody else"));
    for same in [1, 2, 4] {
        assert_eq!(one_more[same], lines[same]);
    }
}

fn card(op: &Op) -> Vec<String> {
    let told = warning(op);
    let languages = PACK.in_each(|| ());
    assert_eq!(told.fields.len(), languages.len(), "{op:?}");
    told.fields
        .iter()
        .zip(languages)
        .map(|(field, (language, ()))| {
            assert_eq!(field.label, language);
            let lines = lines_of(field);
            assert!(
                lines.len() >= 2
                    && lines
                        .iter()
                        .all(|line| !line.is_empty() && !line.contains(super::DRAWN)),
                "{op:?}: {lines:?}"
            );
            lines.join(" ")
        })
        .collect()
}

#[test]
fn a_view_giving_a_reader_key_is_asked_even_though_the_phones_own_key_needs_no_guard() {
    for account in [7, 12] {
        let op = Op::AddReaderKey {
            account,
            scheme: program::Scheme::Ed25519,
            key: vec![3; 32],
            label: Some("push server".into()),
        };
        assert!(!identity_contract::counts(&op));
        for text in card(&op) {
            assert!(text.contains(&format!("#{account}")) && text.contains("key 32"));
            assert!(!text.contains("push server"));
        }
    }
}

#[test]
fn every_way_of_inviting_a_person_or_computer_asks() {
    let key = vec![3; 32];
    for op in [
        Op::Invite { key: key.clone() },
        Op::InviteFor {
            key: key.clone(),
            minutes: 15,
        },
        Op::InviteNode {
            key: Some(key),
            owner: None,
        },
        Op::InviteNode {
            key: None,
            owner: Some(9),
        },
    ] {
        for text in card(&op) {
            if matches!(op, Op::InviteNode { owner: Some(9), .. }) {
                assert!(text.contains("#9"));
            }
        }
    }
}

#[test]
fn a_new_manager_and_the_agent_are_both_on_the_card() {
    for manager in [7, 9] {
        for text in card(&Op::SetManager {
            account: 7,
            manager,
        }) {
            assert!(text.contains("#7") && text.contains(&format!("#{manager}")));
        }
    }
}

#[test]
fn a_key_that_signs_or_opens_a_recovery_copy_asks() {
    let consent = identity_contract::Consent {
        account: 7,
        key: vec![8; 32],
        expires_at: u64::MAX,
        proof: vec![1; 64],
    };
    for op in [
        Op::AddKey {
            scheme: program::Scheme::Ed25519,
            label: None,
            consent: consent.clone(),
        },
        Op::AddKeyInvited {
            scheme: program::Scheme::Ed25519,
            label: None,
            consent,
            invite: vec![3; 32],
            proof: vec![4; 64],
        },
    ] {
        for text in card(&op) {
            assert!(text.contains("#7"));
        }
    }
    for text in card(&Op::PublishRecoveryKey {
        scheme: "words".into(),
        sealing_key: vec![2; 32],
    }) {
        assert!(text.contains("key 32"));
    }
}

#[test]
fn a_program_that_can_act_or_a_party_the_agent_will_answer_is_named() {
    let running = Script {
        calls: "harness".into(),
        config: "/home/ada/agent.toml".into(),
    };
    let party = Party::Account(9);
    let answers = Change::Answers(Answering::One {
        party: party.clone(),
        answered: true,
    });
    let changes = vec![
        Change::Bio(None),
        answers,
        Change::Script(Some(running.clone())),
    ];
    let account = 7;
    for op in [
        script(Some(running)),
        Op::MakeAgent {
            name: "scout".into(),
            manager: None,
            changes: changes.clone(),
        },
        Op::SetAccount { account, changes },
        Op::Resume { account },
        Op::Pause {
            account,
            paused: false,
        },
        Op::NarrowTo {
            account,
            party: party.clone(),
        },
        Op::SetOwnership {
            account,
            ownership: Ownership::Anyone,
        },
        Op::AnswerParty {
            account,
            party,
            answered: true,
        },
        Op::AnswerGuestsBy {
            agent: Some(account),
        },
        Op::AnswerGuestsBy { agent: None },
    ] {
        for text in card(&op) {
            if matches!(op, Op::SetAccount { .. } | Op::MakeAgent { .. }) {
                assert!(text.contains("harness") && text.contains("#9"));
            }
        }
    }
    for op in [
        Op::AnswerParty {
            account,
            party: Party::Account(9),
            answered: false,
        },
        Op::SetAccount {
            account,
            changes: vec![Change::Bio(None)],
        },
        Op::CreateAgent { name: "ada".into() },
        Op::SetStandIns { faces: vec![] },
    ] {
        assert_eq!(warning(&op), Description::default());
    }
}

#[test]
fn the_sender_and_every_target_of_a_carried_request_are_on_the_card() {
    let one = identity_contract::WholeOp {
        program: "orders".into(),
        op: vec![1],
    };
    let two = identity_contract::WholeOp {
        program: "stock".into(),
        op: vec![2],
    };
    let ops = vec![one.clone(), two];
    for op in [
        Op::ActAs {
            account: 7,
            by: None,
            what: Doing::Ops(ops.clone()),
        },
        Op::DoAgreed {
            account: 7,
            by: 9,
            ops,
        },
        Op::ActFor {
            account: 7,
            program: one.program,
            op: one.op,
        },
    ] {
        for text in card(&op) {
            assert!(text.contains("#7") && text.contains("orders"));
            if !matches!(op, Op::ActFor { .. }) {
                assert!(text.contains("stock"));
            }
        }
    }
}

#[test]
fn what_the_list_of_roads_says_the_person_is_asked_about_warns_whoevers_page_sent_it() {
    for attempt in hostile::to_identity_between_strangers() {
        let road = hostile::road(hostile::Of::Identity, attempt.road);
        let is_asked = warning(&attempt.op()) != Description::default();
        assert_eq!(
            is_asked, road.asked,
            "{}: crates/sdk/hostile/roads.toml is to say what this warning does",
            road.name
        );
    }
}
