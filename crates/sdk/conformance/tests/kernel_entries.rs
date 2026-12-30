use abi::kernel::*;

fn tagged(tag: u8, fields: &impl borsh::BorshSerialize) -> Vec<u8> {
    [vec![tag], abi::encode(fields)].concat()
}

#[test]
fn every_kernel_ask_is_the_bytes_its_role_interface_carried() {
    let program = "owner/p".to_owned();
    let register = identity::Ask::RegisterProgram {
        program: program.clone(),
    };
    assert_eq!(abi::encode(&register), tagged(0, &(program.clone(),)));
    let renamed = identity::Ask::RenameProgram {
        from: program.clone(),
        to: "owner/q".to_owned(),
    };
    let names = (program.clone(), "owner/q".to_owned());
    assert_eq!(abi::encode(&renamed), tagged(12, &names));
    assert_eq!(
        abi::encode(&identity::Read::Account(vec![7])),
        abi::encode(&identity_contract::Query::OfKey { key: vec![7] })
    );
    assert_eq!(
        abi::encode(&identity::Read::OfProgram(program.clone())),
        abi::encode(&identity_contract::Query::OfProgram {
            program: program.clone()
        })
    );
    assert_eq!(
        abi::encode(&identity::Read::Runs {
            program: program.clone(),
            account: 3
        }),
        abi::encode(&identity_contract::Query::Runs {
            program: program.clone(),
            account: 3
        })
    );
    for height in [0, 9] {
        assert_eq!(
            abi::encode(&programs::Read::At(height)),
            abi::encode(&programs_contract::Query::At(height))
        );
        assert_eq!(
            abi::encode(&programs::Read::Hooks(height)),
            abi::encode(&programs_contract::Query::Hooks(height))
        );
        assert_eq!(
            abi::encode(&programs::Read::Renames(height)),
            abi::encode(&programs_contract::Query::Renames(height))
        );
    }
    assert_eq!(
        abi::encode(&program::roster::Read::Program("o/p".into())),
        abi::encode(&programs_contract::Query::Program("o/p".into()))
    );
    let entry = Some(programs::Entry {
        program: "o/p".into(),
        code: abi::BlobId::Sha256([3; 32]),
        params: vec![7],
    });
    let answered = program::roster::Reply::Program {
        height: 9,
        entry: entry.clone(),
    };
    assert_eq!(
        abi::encode(&answered),
        abi::encode(&programs_contract::Reply::Program { height: 9, entry })
    );
    let sections = || vec![program::schema::SECTION.to_owned()];
    let carried_by = program::roster::Read::CarriedBy {
        program: "o/p".into(),
        sections: sections(),
    };
    assert_eq!(
        abi::encode(&carried_by),
        abi::encode(&programs_contract::Query::CarriedBy {
            program: "o/p".into(),
            sections: sections(),
        })
    );
    let carried = || Some(vec![program::roster::Section::Read(vec![7])]);
    assert_eq!(
        abi::encode(&program::roster::Reply::CarriedBy(carried())),
        abi::encode(&programs_contract::Reply::CarriedBy(carried()))
    );
    use program::closed;
    use valset_contract::{Query, QueryPolicy, Reply};
    assert_eq!(
        [closed::Read::Members, closed::Read::QueryPolicy].map(|read| abi::encode(&read)),
        [Query::Members, Query::QueryPolicy].map(|query| abi::encode(&query))
    );
    let member = || valset_contract::Member {
        key: vec![1; 32],
        address: None,
        halo: "node-1.example.org:9100".to_owned(),
    };
    assert_eq!(
        abi::encode(&closed::Reply::Members(vec![member()])),
        abi::encode(&Reply::Members(vec![member()]))
    );
    assert_eq!(
        abi::encode(&closed::Reply::QueryPolicy(QueryPolicy::Closed)),
        abi::encode(&Reply::QueryPolicy(QueryPolicy::Closed))
    );
    assert_eq!(
        abi::encode(&programs::Read::Roles),
        abi::encode(&programs_contract::Query::Roles)
    );
    assert_eq!(
        abi::encode(&awaits::Ask::Close { frame: 4 }),
        tagged(2, &(4 as awaits_contract::FrameId,))
    );
    let calls = || {
        vec![awaits_contract::Call {
            ticket: 7,
            target: "egress".to_owned(),
        }]
    };
    let park = awaits::Ask::Park {
        frame: 2,
        program: program.clone(),
        calls: calls(),
    };
    let fields = (2 as awaits_contract::FrameId, program.clone(), calls());
    assert_eq!(abi::encode(&park), tagged(0, &fields));
    let refused = abi::Refusal::new("unauthorized", "not yours");
    for answer in [Ok(b"pong".to_vec()), Err(refused)] {
        let resolve = awaits::Ask::Resolve {
            ticket: 7,
            answer: answer.clone(),
        };
        let was = awaits_contract::Op::Resolve { ticket: 7, answer };
        assert_eq!(abi::encode(&resolve), abi::encode(&was));
    }
    let receipt = || abi::Receipt {
        program: "mark".to_owned(),
        outcome: abi::Outcome::Rejected(abi::Refusal::new("unauthorized", "not yours")),
        events: Vec::new(),
        nested: vec![abi::Receipt {
            program: "inner".to_owned(),
            outcome: abi::Outcome::Applied {
                output: b"out".to_vec(),
            },
            events: Vec::new(),
            nested: Vec::new(),
        }],
    };
    let ran = scheduler::Ask::Ran {
        entry: 9,
        receipt: receipt(),
    };
    let fields = (9 as scheduler_contract::EntryId, receipt());
    assert_eq!(abi::encode(&ran), tagged(2, &fields));
    let guard = || ownership_contract::Guard {
        program: program.clone(),
        origin: abi::Origin::Program("owner/q".to_owned()),
        sender: Some(abi::Principal::Account(3)),
        writes: Vec::new(),
    };
    assert_eq!(
        abi::encode(&ownership::Ask::Guard(guard())),
        tagged(0, &guard())
    );
    assert_eq!(
        abi::encode(&awaits::Read::Ticket { ticket: 5 }),
        abi::encode(&awaits_contract::Query::Ticket { ticket: 5 })
    );
    let due = scheduler::Read::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    let was = scheduler_contract::Query::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    assert_eq!(abi::encode(&due), abi::encode(&was));
    assert_eq!(
        abi::encode(&scheduler::Read::Entry { id: 6 }),
        abi::encode(&scheduler_contract::Query::Entry { id: 6 })
    );
    let check = access::Ask::Check {
        program: program.clone(),
        actor: vec![access_contract::Party::Account(3)],
        needs: Vec::new(),
    };
    let fields = (
        program.clone(),
        vec![access_contract::Party::Account(3)],
        Vec::<access_contract::Need>::new(),
    );
    assert_eq!(abi::encode(&check), tagged(0, &fields));
    assert_eq!(
        abi::encode(&validators::Read::Members),
        abi::encode(&valset_contract::Query::Members)
    );
    assert_eq!(
        abi::encode(&validators::Read::Validators),
        abi::encode(&valset_contract::Query::Validators)
    );
}

#[test]
fn every_kernel_reply_is_the_bytes_its_role_interface_answered() {
    let program = "owner/p".to_owned();
    assert_eq!(
        abi::encode(&identity::Reply::Account(Some(3))),
        abi::encode(&identity_contract::Reply::Number(Some(3)))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Hooks(vec![program.clone()])),
        abi::encode(&programs_contract::Reply::Hooks(vec![program.clone()]))
    );
    let renames = vec![(program.clone(), "owner/q".to_owned())];
    assert_eq!(
        abi::encode(&programs::Reply::Renames(renames.clone())),
        abi::encode(&programs_contract::Reply::Renames(renames))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Programs(Vec::new())),
        abi::encode(&programs_contract::Reply::Programs(Vec::new()))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Roles(abi::Roles::default())),
        abi::encode(&programs_contract::Reply::Roles(abi::Roles::default()))
    );
    assert_eq!(
        abi::encode(&awaits::Reply::Ticket(None)),
        abi::encode(&awaits_contract::Reply::Ticket(None))
    );
    assert_eq!(
        abi::encode(&scheduler::Reply::Entry(None)),
        abi::encode(&scheduler_contract::Reply::Entry(None))
    );
    let due = scheduler::Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    let was = scheduler_contract::Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    assert_eq!(abi::encode(&due), abi::encode(&was));
    assert_eq!(
        abi::encode(&validators::Reply::Validators(vec![vec![1]])),
        abi::encode(&valset_contract::Reply::Validators(vec![vec![1]]))
    );
    assert_eq!(
        abi::encode(&validators::Reply::Members(Vec::new())),
        abi::encode(&valset_contract::Reply::Members(Vec::new()))
    );
}
