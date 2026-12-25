//! A selected arrow joins objects 1 and 2. The question saw board 7 at change 4.
use crate::*;

pub fn create() -> Op {
    Op::Create {
        title: "Dispatch".into(),
        request: "dispatch-board".into(),
    }
}

fn guards() -> Vec<Guard> {
    vec![
        Guard {
            object: 3,
            fields: vec![Field::Start, Field::End],
            since: 4,
        },
        Guard {
            object: 1,
            fields: vec![Field::Area],
            since: 4,
        },
        Guard {
            object: 2,
            fields: vec![Field::Area],
            since: 4,
        },
    ]
}

pub fn edit() -> Op {
    let approval = Target::New("approval".into());
    let actions = vec![
        Action::Add {
            name: "approval".into(),
            kind: Kind::Rectangle,
            values: vec![
                Value::Area(Area {
                    origin: Point { x: 200, y: 80 },
                    width: 120,
                    height: 64,
                }),
                Value::Text("Approve".into()),
            ],
            points: vec![],
        },
        Action::Set {
            object: 3,
            since: 4,
            values: vec![Value::End(End::Bound {
                target: approval.clone(),
                side: Side::Left,
            })],
        },
        Action::Add {
            name: "then".into(),
            kind: Kind::Arrow,
            values: vec![
                Value::Start(End::Bound {
                    target: approval,
                    side: Side::Right,
                }),
                Value::End(End::Bound {
                    target: Target::Object(2),
                    side: Side::Left,
                }),
            ],
            points: vec![],
        },
    ];
    Op::Edit {
        request: "dispatch-approval".into(),
        edit: Edit {
            board: 7,
            guards: guards(),
            actions,
        },
    }
}

pub fn reverse() -> Op {
    Op::Reverse {
        request: "retract-approval".into(),
        board: 7,
        action: Reversal::Specific(5),
    }
}

pub fn board() -> Query {
    Query::Board {
        board: 7,
        account: 21,
    }
}

pub fn mine() -> Query {
    Query::Mine {
        account: 21,
        page: PageRequest::default(),
    }
}

pub fn boards() -> Query {
    Query::Boards {
        page: PageRequest::default(),
    }
}

pub fn objects() -> Query {
    Query::Objects {
        board: 7,
        find: Find::Objects(vec![1, 2, 3]),
        guards: guards(),
        ink: false,
        page: PageRequest::default(),
    }
}

pub fn points() -> Query {
    Query::Points {
        board: 7,
        object: 4,
        page: PageRequest::default(),
    }
}

pub fn changes() -> Query {
    Query::Changes {
        board: 7,
        since: 4,
        through: 5,
        newest: false,
        details: true,
        page: PageRequest::default(),
    }
}

pub fn receipt() -> Query {
    Query::Receipt {
        account: 21,
        request: "dispatch-approval".into(),
    }
}

pub fn labels() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: vec![vec!["7".into()]],
        page: PageRequest::default(),
    })
}

pub fn standing() -> Query {
    Query::Standing {
        board: 7,
        account: 21,
        but: vec![5],
    }
}
