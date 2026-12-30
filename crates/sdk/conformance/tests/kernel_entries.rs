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
        abi::encode(&::identity::Query::OfKey { key: vec![7] })
    );
    assert_eq!(
        abi::encode(&identity::Read::OfProgram(program.clone())),
        abi::encode(&::identity::Query::OfProgram {
            program: program.clone()
        })
    );
    assert_eq!(
        abi::encode(&identity::Read::Runs {
            program: program.clone(),
            account: 3
        }),
        abi::encode(&::identity::Query::Runs {
            program: program.clone(),
            account: 3
        })
    );
    for height in [0, 9] {
        assert_eq!(
            abi::encode(&programs::Read::At(height)),
            abi::encode(&::programs::Query::At(height))
        );
        assert_eq!(
            abi::encode(&programs::Read::Hooks(height)),
            abi::encode(&::programs::Query::Hooks(height))
        );
        assert_eq!(
            abi::encode(&programs::Read::Renames(height)),
            abi::encode(&::programs::Query::Renames(height))
        );
    }
    assert_eq!(
        abi::encode(&programs::Read::Roles),
        abi::encode(&::programs::Query::Roles)
    );
    assert_eq!(
        abi::encode(&awaits::Ask::Close { frame: 4 }),
        tagged(2, &(4 as ::awaits::FrameId,))
    );
    let calls = || {
        vec![::awaits::Call {
            ticket: 7,
            target: "egress".to_owned(),
        }]
    };
    let park = awaits::Ask::Park {
        frame: 2,
        program: program.clone(),
        calls: calls(),
    };
    let fields = (2 as ::awaits::FrameId, program.clone(), calls());
    assert_eq!(abi::encode(&park), tagged(0, &fields));
    let refused = abi::Refusal::new("unauthorized", "not yours");
    for answer in [Ok(b"pong".to_vec()), Err(refused)] {
        let resolve = awaits::Ask::Resolve {
            ticket: 7,
            answer: answer.clone(),
        };
        let was = ::awaits::Op::Resolve { ticket: 7, answer };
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
    let fields = (9 as ::scheduler::EntryId, receipt());
    assert_eq!(abi::encode(&ran), tagged(2, &fields));
    let guard = || ::ownership::Guard {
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
        abi::encode(&::awaits::Query::Ticket { ticket: 5 })
    );
    let due = scheduler::Read::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    let was = ::scheduler::Query::Due {
        height: 1,
        after: Some(2),
        limit: Some(3),
    };
    assert_eq!(abi::encode(&due), abi::encode(&was));
    assert_eq!(
        abi::encode(&scheduler::Read::Entry { id: 6 }),
        abi::encode(&::scheduler::Query::Entry { id: 6 })
    );
    let check = access::Ask::Check {
        program: program.clone(),
        actor: vec![::access::Party::Account(3)],
        needs: Vec::new(),
    };
    let fields = (
        program.clone(),
        vec![::access::Party::Account(3)],
        Vec::<::access::Need>::new(),
    );
    assert_eq!(abi::encode(&check), tagged(0, &fields));
    assert_eq!(
        abi::encode(&validators::Read::Members),
        abi::encode(&::valset::Query::Members)
    );
    assert_eq!(
        abi::encode(&validators::Read::Validators),
        abi::encode(&::valset::Query::Validators)
    );
}

#[test]
fn every_kernel_reply_is_the_bytes_its_role_interface_answered() {
    let program = "owner/p".to_owned();
    assert_eq!(
        abi::encode(&identity::Reply::Account(Some(3))),
        abi::encode(&::identity::Reply::Number(Some(3)))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Hooks(vec![program.clone()])),
        abi::encode(&::programs::Reply::Hooks(vec![program.clone()]))
    );
    let renames = vec![(program.clone(), "owner/q".to_owned())];
    assert_eq!(
        abi::encode(&programs::Reply::Renames(renames.clone())),
        abi::encode(&::programs::Reply::Renames(renames))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Programs(Vec::new())),
        abi::encode(&::programs::Reply::Programs(Vec::new()))
    );
    assert_eq!(
        abi::encode(&programs::Reply::Roles(abi::Roles::default())),
        abi::encode(&::programs::Reply::Roles(abi::Roles::default()))
    );
    assert_eq!(
        abi::encode(&awaits::Reply::Ticket(None)),
        abi::encode(&::awaits::Reply::Ticket(None))
    );
    assert_eq!(
        abi::encode(&scheduler::Reply::Entry(None)),
        abi::encode(&::scheduler::Reply::Entry(None))
    );
    let due = scheduler::Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    let was = ::scheduler::Reply::Due {
        entries: Vec::new(),
        next: Some(4),
    };
    assert_eq!(abi::encode(&due), abi::encode(&was));
    assert_eq!(
        abi::encode(&validators::Reply::Validators(vec![vec![1]])),
        abi::encode(&::valset::Reply::Validators(vec![vec![1]]))
    );
    assert_eq!(
        abi::encode(&validators::Reply::Members(Vec::new())),
        abi::encode(&::valset::Reply::Members(Vec::new()))
    );
}

/// A role answers no more than its crate says, so the SDK asks it nothing else.
#[test]
fn what_the_sdk_asks_a_role_is_a_question_of_that_role() {
    assert_eq!(
        abi::encode(&program::roster::Read::Program("o/p".into())),
        abi::encode(&programs_role::Query::Program("o/p".into()))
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
        abi::encode(&programs_role::Reply::Program { height: 9, entry })
    );
    let programs = || vec!["o/p".to_owned()];
    let sections = || vec![program::schema::SECTION.to_owned()];
    let carries = program::roster::Read::Carries {
        programs: programs(),
        sections: sections(),
        page: program::roster::Page {
            after: Some(vec![5]),
            limit: Some(1),
        },
    };
    assert_eq!(
        abi::encode(&carries),
        abi::encode(&programs_role::Query::Carries {
            programs: programs(),
            sections: sections(),
            page: programs_role::PageRequest::resume(Some(vec![5]), 1),
        })
    );
    let held = || vec![program::roster::Section::Read(vec![7])];
    let carried = program::roster::Reply::Carries {
        items: vec![program::roster::Carried {
            program: "o/p".into(),
            sections: held(),
        }],
        next: Some(vec![9]),
    };
    assert_eq!(
        abi::encode(&carried),
        abi::encode(&programs_role::Reply::Carries(programs_role::PageRows {
            items: vec![programs_role::CarriedSections {
                program: "o/p".into(),
                sections: held(),
            }],
            next: Some(vec![9]),
        }))
    );
    use program::closed;
    use validators_role::{Query, QueryPolicy, Reply};
    for at_height in [None, Some(9)] {
        assert_eq!(
            abi::encode(&closed::Read::Settings { at_height }),
            abi::encode(&Query::Settings { at_height })
        );
    }
    let mut says = validators_role::mock::Network::of([vec![1; 32]]).settings;
    says.queries = QueryPolicy::Closed;
    let answered = abi::encode(&Reply::Settings(abi::open::Open::of(&says)));
    let closed::Reply::Settings(read) = abi::decode(&answered).unwrap();
    assert_eq!(read.read().unwrap().queries, QueryPolicy::Closed);
}
