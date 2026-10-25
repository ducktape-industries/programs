use super::*;

fn status(store: &MockHost, account: u64) -> Option<crate::Status> {
    let Reply::Status(status) = query(store, Query::Status { account }) else {
        panic!("status reply")
    };
    status
}

#[test]
fn custom_status_is_separate_from_profile_and_records_the_actual_setter() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "Bot");
    add_agent_key(&store, ALICE, bot, BOT).unwrap();
    let profile = get(&store, bot);
    assert_eq!(status(&store, bot), None);
    let set = |text: &str| Op::SetStatus {
        account: bot,
        text: Some(text.into()),
    };
    run(&store, &signed(&store, BOT), set(" Investigating 🔎 ")).unwrap();
    assert_eq!(
        status(&store, bot),
        Some(crate::Status {
            text: "Investigating 🔎".into(),
            set_by: vec![Party::Account(bot)]
        })
    );
    run(&store, &signed(&store, ALICE), set("Manager's update")).unwrap();
    assert_eq!(
        status(&store, bot).unwrap().set_by,
        vec![Party::Account(alice)]
    );
    assert_eq!(get(&store, bot), profile);
    run(&store, &signed(&store, ALICE), set("  ")).unwrap();
    assert_eq!(status(&store, bot), None);
    run(&store, &signed(&store, ALICE), set("Again")).unwrap();
    run(
        &store,
        &signed(&store, BOT),
        Op::SetStatus {
            account: bot,
            text: None,
        },
    )
    .unwrap();
    assert_eq!(status(&store, bot), None);
}

#[test]
fn status_uses_existing_profile_authority_and_revoked_accounts_remain_unchanged() {
    let store = memory();
    create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let bot = create_agent(&store, ALICE, "Bot");
    let op = || Op::SetStatus {
        account: bot,
        text: Some("Intent".into()),
    };
    assert_eq!(
        needs(&store, &op()),
        needs(
            &store,
            &Op::SetProfile {
                account: bot,
                avatar: None,
                bio: None
            }
        )
    );
    assert_eq!(
        refused(&store, &signed(&store, BOB), op()).code,
        code::UNAUTHORIZED
    );
    assert_eq!(status(&store, bot), None);
    run(&store, &signed(&store, ALICE), Op::Revoke { account: bot }).unwrap();
    assert_eq!(
        refused(&store, &signed(&store, ALICE), op()).code,
        code::WRONG_STATE
    );
}
