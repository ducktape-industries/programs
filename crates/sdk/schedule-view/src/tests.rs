use super::*;

#[test]
fn a_code_id_reads_back_as_the_code_it_names() {
    let code = abi::BlobId::Sha256([7; 32]);
    let id = code_id(&code);
    assert_eq!(id, format!("sha256:{}", "07".repeat(32)));
    assert_eq!(code_of(&id), Some(code));
    let sha1 = abi::BlobId::Sha1([3; 20]);
    assert_eq!(code_of(&code_id(&sha1)), Some(sha1));
    assert_eq!(code_of("md5:00"), None);
    assert_eq!(code_of("sha256:07"), None);
}

fn offered(id: &str, roles: &[&str], view: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        view,
        code: format!("sha256:{}", "07".repeat(32)),
        params: vec![1, 2],
        ..Offered::default()
    }
}

#[test]
fn a_role_app_is_published_a_view_set_as_a_view_and_the_rest_set() {
    let code = abi::BlobId::Sha256([7; 32]);
    let role = adds(&offered("sessions", &["sessions"], false), &[]).unwrap();
    let Change::Publish { entry, roles } = role else {
        panic!("{role:?}");
    };
    assert_eq!(
        (entry.code, entry.params, roles),
        (code, vec![1, 2], vec!["sessions".to_owned()])
    );
    let view = programs_role::View {
        name: "explorer".into(),
        view: code,
    };
    assert_eq!(
        adds(&offered("explorer", &[], true), &[]),
        Some(Change::SetView(view))
    );
    let set = adds(&offered("ducktape-industries/tour", &[], false), &[]).unwrap();
    assert!(matches!(set, Change::Set(entry) if entry.program == "ducktape-industries/tour"));
    let mut unnamed = offered("town", &[], false);
    unnamed.code = "md5:00".into();
    assert_eq!(adds(&unnamed, &[]), None);
}

#[test]
fn a_role_a_network_fills_with_its_own_program_is_never_taken_and_meets_the_need() {
    let rooms = offered("x/rooms", &["sessions", "rooms"], false);
    let filled = |role: &str| (role.to_owned(), "their/own".to_owned());
    let (one, both) = ([filled("sessions")], [filled("sessions"), filled("rooms")]);
    let Some(Change::Publish { roles, .. }) = adds(&rooms, &one) else {
        panic!("{:?}", adds(&rooms, &one));
    };
    assert_eq!(roles, ["rooms"]);
    assert!(matches!(adds(&rooms, &both), Some(Change::Set(_))));
    assert!(lacks(&rooms, false, &one));
    assert!(!lacks(&rooms, false, &both));
    assert!(!lacks(&rooms, true, &[]));
    let town = offered("x/town", &[], false);
    assert!(lacks(&town, false, &both));
}

fn tip(height: u64) -> BlockClock {
    BlockClock {
        height,
        ..BlockClock::default()
    }
}

fn settings(start: Option<Start>) -> Settings {
    Settings {
        start,
        ..validators_role::mock::Network::of([]).settings
    }
}

fn took_three(height: u64) -> Rules {
    let previous = Activation {
        version: 2,
        from: 0,
    };
    let next = Activation {
        version: 3,
        from: 129,
    };
    let founding = Founding {
        genesis: [0; 32],
        epoch_length: 64,
        version: 2,
    };
    Rules {
        clock: tip(height),
        settings: settings(Some(Start::Created(founding))),
        begins: vec![next, previous],
    }
}

#[test]
fn the_rules_in_force_are_the_last_that_began_by_the_tip() {
    let (before, since) = (took_three(128), took_three(129));
    assert_eq!(
        (before.in_force(), since.in_force()),
        (InForce(2), InForce(3))
    );
    assert_eq!((before.next_begin(), since.next_begin()), (Some(129), None));
    assert_eq!((before.by(128), before.by(129)), (ByThen(2), ByThen(3)));
    let decided = before.decided().map(|decided| decided.version);
    assert_eq!((decided, since.decided()), (Some(3), before.decided()));
}

#[test]
fn a_network_that_recorded_no_rules_runs_the_first() {
    let unrecorded = Rules {
        clock: tip(500),
        settings: settings(None),
        begins: Vec::new(),
    };
    assert_eq!(unrecorded.in_force(), InForce(abi::began::FIRST));
    assert_eq!(
        (unrecorded.decided(), unrecorded.next_begin()),
        (None, None)
    );
}
