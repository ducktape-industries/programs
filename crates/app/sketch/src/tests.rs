//! Sketch over its public op and query surfaces.
use super::*;
use identity_role::mock::{HostIdentity as _, Roster};
use identity_role::{Kind as Whose, Profile};
use program::{Env, MockHost};

mod two_writers;

fn send(host: &MockHost, by: u64, op: Op) -> Result<Receipt, Error> {
    let env = MockHost::env(PROGRAM).signed(by.to_le_bytes().to_vec(), Some(by));
    host.attempt(|| Sketch::execute(&host.exec(env), op))?;
    Ok(abi::decode(&host.borrow().output).unwrap())
}
fn ask(host: &MockHost, q: Query) -> Result<Reply, Error> {
    Sketch::query(&host.query(MockHost::env(PROGRAM)), q)
}
fn edit(name: &str, actions: Vec<Action>) -> Op {
    Op::Edit {
        request: name.into(),
        edit: Edit {
            board: 1,
            guards: vec![],
            actions,
        },
    }
}
fn set(id: u64, since: u64, value: Value) -> Action {
    Action::Set {
        object: id,
        since,
        values: vec![value],
    }
}
fn area(x: i32) -> Value {
    Value::Area(Area {
        origin: Point { x, y: 2 },
        width: 24,
        height: 16,
    })
}
fn shape(name: &str, x: i32) -> Action {
    Action::Add {
        name: name.into(),
        kind: Kind::Rectangle,
        values: vec![area(x), Value::Text(name.into())],
        points: vec![],
    }
}
fn end(id: u64) -> End {
    End::Bound {
        target: Target::Object(id),
        side: Side::Left,
    }
}
fn reverse(request: &str, action: Reversal) -> Op {
    Op::Reverse {
        board: 1,
        request: request.into(),
        action,
    }
}
fn get(host: &MockHost, id: u64) -> Object {
    let q = Query::Objects {
        board: 1,
        find: Find::Objects(vec![id]),
        guards: vec![],
        ink: false,
        page: PageRequest::default(),
    };
    let Reply::Objects(mut page) = ask(host, q).unwrap() else {
        panic!()
    };
    page.items.pop().unwrap().object
}
fn start() -> MockHost {
    let host = MockHost::default();
    let people = [(1, "Ada"), (2, "Grace")].map(|(number, name)| Profile {
        number,
        name: name.into(),
        kind: Whose::User,
    });
    host.identity(Roster::from(people.to_vec()));
    send(&host, 1, examples::create()).unwrap();
    send(&host, 1, edit("begin", vec![shape("A", 1), shape("B", 51)])).unwrap();
    host
}

#[test]
fn an_object_has_its_words_from_the_change_that_adds_it_though_none_were_given() {
    let host = start();
    let bare = Action::Add {
        name: "C".into(),
        kind: Kind::Rectangle,
        values: vec![area(101)],
        points: vec![],
    };
    let made = send(&host, 1, edit("bare", vec![bare])).unwrap();
    let object = get(&host, made.added[0].1);
    assert_eq!(object.text(), "");
    assert!(object.cell(Field::Text).is_some());
    assert!(object.cells.iter().all(|cell| cell.version == made.change));
}

#[test]
fn a_board_made_is_told_to_the_workspace_with_its_maker_and_nothing_done_on_it_is() {
    const WORKSPACE: &str = "workspace-tree";
    let host = start();
    host.take_emitted();
    let told_by = |op: Op| {
        let env = MockHost::env(PROGRAM).signed(2u64.to_le_bytes().to_vec(), Some(2));
        let roles = MockHost::roles_with(hierarchy_trait::NAME, WORKSPACE);
        let ctx = host.exec(Env { roles, ..env });
        host.attempt(|| Sketch::execute(&ctx, op)).unwrap();
        let emitted = host.take_emitted().into_iter();
        emitted
            .filter(|emitted| emitted.message.target == WORKSPACE)
            .map(|emitted| hierarchy_trait::mock::told(&emitted.message.payload))
            .collect::<Vec<_>>()
    };
    let create = Op::Create {
        request: "a second board".into(),
        title: String::new(),
    };
    let made = hierarchy_trait::Made {
        address: "@ducktape-industries/sketch/2".into(),
        members: Vec::new(),
        under: None,
        by: Some(2),
    };
    assert_eq!(told_by(create), [hierarchy_trait::Op::Made(vec![made])]);
    assert!(told_by(edit("a shape", vec![shape("C", 1)])).is_empty());
}

#[test]
fn rough_is_written_as_dash_and_a_bound_end_turns_with_its_shape() {
    let h = start();
    assert_eq!(
        get(&h, 1).value(Field::Dash),
        Some(&Value::Dash(Dash::Draw))
    );
    assert_eq!(get(&h, 1).value(Field::Rough), None);
    send(&h, 1, edit("plain", vec![set(1, 1, Value::Rough(false))])).unwrap();
    assert_eq!(
        get(&h, 1).value(Field::Dash),
        Some(&Value::Dash(Dash::Solid))
    );
    assert_eq!(get(&h, 1).value(Field::Rough), None);
    let a = Area {
        origin: Point { x: 0, y: 0 },
        width: 20,
        height: 10,
    };
    let right = End::Bound {
        target: Target::Object(1),
        side: Side::Right,
    };
    assert_eq!(
        right.position(|_| Some((a, 0))),
        Some(Point { x: 20, y: 5 })
    );
    assert_eq!(
        right.position(|_| Some((a, 90_000))),
        Some(Point { x: 10, y: 15 })
    );
    assert!(!Kind::Arrow.takes(&Value::Rotation(1)));
}

#[test]
fn moving_and_naming_commute_but_two_names_do_not() {
    let h = start();
    send(&h, 1, edit("move", vec![set(1, 1, area(20))])).unwrap();
    send(
        &h,
        2,
        edit("name", vec![set(1, 1, Value::Text("새 이름".into()))]),
    )
    .unwrap();
    let refused = send(
        &h,
        1,
        edit("late", vec![shape("extra", 80), set(1, 1, area(30))]),
    )
    .unwrap_err();
    assert_eq!(refused.code, program::code::STALE);
    assert_eq!(
        send(&h, 1, reverse("undo", Reversal::Latest(2)))
            .unwrap()
            .change,
        4
    );
    let obj = get(&h, 1);
    assert_eq!(obj.text(), "새 이름");
    assert_eq!(obj.value(Field::Area), Some(&area(1)));
    assert_eq!(
        send(&h, 2, edit("new", vec![shape("C", 99)]))
            .unwrap()
            .added[0]
            .1,
        3
    );
    assert!(send(&h, 1, reverse("undo other", Reversal::Specific(3))).is_err());
}

#[test]
fn a_question_preserves_the_original_connection_at_read_and_commit() {
    let h = start();
    let arrow = Action::Add {
        name: "shaft".into(),
        kind: Kind::Arrow,
        values: vec![Value::Start(end(1)), Value::End(end(2))],
        points: vec![],
    };
    send(&h, 1, edit("arrow", vec![arrow])).unwrap();
    let guard = Guard {
        object: 3,
        since: 2,
        fields: vec![Field::End],
    };
    let q = Query::Objects {
        board: 1,
        find: Find::Objects(vec![3]),
        guards: vec![guard.clone()],
        ink: false,
        page: PageRequest::default(),
    };
    send(&h, 2, edit("unrelated", vec![shape("side", 70)])).unwrap();
    ask(&h, q.clone()).unwrap();
    send(&h, 1, edit("redirect", vec![set(3, 2, Value::End(end(4)))])).unwrap();
    assert_eq!(ask(&h, q).unwrap_err().code, program::code::STALE);
    let stale_edit = Op::Edit {
        request: "split".into(),
        edit: Edit {
            board: 1,
            guards: vec![guard],
            actions: vec![shape("approval", 22)],
        },
    };
    assert_eq!(
        send(&h, 2, stale_edit).unwrap_err().code,
        program::code::STALE
    );
    assert!(send(&h, 2, reverse("rm", Reversal::Specific(3))).is_err());
    assert!(get(&h, 4).alive());
    assert_eq!(get(&h, 4).links(), 1);
}

#[test]
fn specific_undo_keeps_an_intervening_edit_and_redo_follows_undo_order() {
    let h = start();
    send(&h, 2, edit("approval", vec![shape("approval", 33)])).unwrap();
    send(&h, 2, edit("elsewhere", vec![set(1, 2, area(18))])).unwrap();
    send(&h, 2, reverse("undo first", Reversal::Specific(2))).unwrap();
    assert!(!get(&h, 3).alive());
    assert_eq!(get(&h, 1).value(Field::Area), Some(&area(18)));
    send(&h, 2, reverse("undo next", Reversal::Latest(3))).unwrap();
    assert!(send(&h, 2, reverse("wrong", Reversal::Redo(2))).is_err());
    send(&h, 2, reverse("redo", Reversal::Redo(3))).unwrap();
    send(&h, 2, reverse("redo first", Reversal::Redo(2))).unwrap();
    assert!(get(&h, 3).alive());
    assert_eq!(get(&h, 1).value(Field::Area), Some(&area(18)));
}

#[test]
fn the_edit_to_take_back_past_overlapped_ones_is_the_accounts_newest_that_stands() {
    let h = start();
    for (by, name) in [
        (2, "one"),
        (1, "theirs"),
        (2, "two"),
        (2, "three"),
        (1, "more"),
    ] {
        send(&h, by, edit(name, vec![shape(name, 90)])).unwrap();
    }
    let standing = |but: &[u64]| {
        let asked = Query::Standing {
            board: 1,
            account: 2,
            but: but.to_vec(),
        };
        let Reply::Standing(found) = ask(&h, asked).unwrap() else {
            panic!()
        };
        found
    };
    assert_eq!(standing(&[]), Some(5));
    assert_eq!(standing(&[5]), Some(4));
    assert_eq!(
        standing(&[4]),
        Some(5),
        "a newer one that stands comes first"
    );
    send(&h, 2, reverse("undo", Reversal::Specific(4))).unwrap();
    assert_eq!(standing(&[5]), Some(2));
    assert_eq!(standing(&[5, 2]), None);
}

#[test]
fn an_action_crossing_a_cursor_keeps_its_number() {
    let h = start();
    let changes = |page| Query::Changes {
        board: 1,
        since: 0,
        through: 1,
        newest: false,
        details: true,
        page,
    };
    let Reply::Changes(one) = ask(&h, changes(PageRequest::first(1))).unwrap() else {
        panic!()
    };
    assert_eq!(one.items[0].change.objects, 2);
    assert_eq!(one.items[0].first, 0);
    assert!(one.next.is_some());
    send(&h, 2, edit("later", vec![shape("C", 90)])).unwrap();
    let Reply::Changes(two) = ask(&h, changes(PageRequest::resume(one.next, 1))).unwrap() else {
        panic!()
    };
    assert_eq!(two.items[0].first, 1);
    assert_eq!(two.items[0].change.number, 1);
    assert!(two.next.is_none());
}

fn arrow(name: &str, left: u64, right: u64) -> Action {
    Action::Add {
        name: name.into(),
        kind: Kind::Arrow,
        values: vec![Value::End(end(right)), Value::Start(end(left))],
        points: vec![],
    }
}

#[test]
fn deleting_and_rebinding_preserves_the_chosen_endpoint() {
    let h = start();
    send(&h, 2, edit("edge", vec![arrow("edge", 1, 2)])).unwrap();
    assert_eq!(get(&h, 3).ends().next(), Some(&end(1)));
    send(
        &h,
        1,
        edit(
            "remove",
            vec![Action::Delete {
                object: 1,
                since: 2,
            }],
        ),
    )
    .unwrap();
    let q = Query::Objects {
        board: 1,
        find: Find::Attached(1),
        guards: vec![],
        ink: false,
        page: PageRequest::default(),
    };
    let Reply::Objects(edges) = ask(&h, q).unwrap() else {
        panic!()
    };
    assert_eq!(
        edges.items[0].detached,
        vec![(1, get(&h, 1).area().unwrap())]
    );
    let point = End::Free(Point { x: 50, y: 30 });
    send(
        &h,
        2,
        edit("redirect", vec![set(3, 3, Value::Start(point.clone()))]),
    )
    .unwrap();
    send(&h, 1, reverse("back", Reversal::Latest(3))).unwrap();
    assert_eq!(get(&h, 3).ends().next(), Some(&point));
    assert_eq!(get(&h, 1).links(), 0);
    assert!(send(&h, 1, reverse("again", Reversal::Redo(3))).is_err());
}

#[test]
fn replacing_one_attachment_with_another_is_not_a_safe_delete() {
    let h = start();
    send(&h, 2, edit("edge", vec![arrow("edge", 1, 2)])).unwrap();
    send(
        &h,
        1,
        edit(
            "remove",
            vec![Action::Delete {
                object: 1,
                since: 2,
            }],
        ),
    )
    .unwrap();
    send(&h, 1, reverse("back", Reversal::Latest(3))).unwrap();
    send(
        &h,
        2,
        edit(
            "swap",
            vec![
                Action::Delete {
                    object: 3,
                    since: 4,
                },
                arrow("new", 1, 2),
            ],
        ),
    )
    .unwrap();
    assert!(send(&h, 1, reverse("unsafe", Reversal::Redo(3))).is_err());
    send(&h, 2, reverse("undo swap", Reversal::Latest(5))).unwrap();
    send(&h, 1, reverse("safe", Reversal::Redo(3))).unwrap();
    assert!(!get(&h, 1).alive());
}

#[test]
fn an_opener_during_a_deletion_gets_the_stroke_when_it_returns() {
    let h = start();
    let points = vec![Point::default(), Point { x: 24, y: 16 }];
    send(
        &h,
        1,
        edit(
            "pen",
            vec![Action::Add {
                name: "p".into(),
                kind: Kind::Stroke,
                values: vec![area(33)],
                points: points.clone(),
            }],
        ),
    )
    .unwrap();
    send(
        &h,
        1,
        edit(
            "erase",
            vec![Action::Delete {
                object: 3,
                since: 2,
            }],
        ),
    )
    .unwrap();
    send(&h, 1, reverse("restore", Reversal::Latest(3))).unwrap();
    let Reply::Changes(page) = ask(
        &h,
        Query::Changes {
            board: 1,
            since: 3,
            through: 4,
            newest: false,
            details: true,
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(page.items[0].objects[0].ink, points);
}

#[test]
fn a_link_is_named_by_the_board_and_what_of_it_the_link_holds() {
    let host = start();
    let Reply::Board(Some(head)) = ask(
        &host,
        Query::Board {
            board: 1,
            account: 1,
        },
    )
    .unwrap() else {
        panic!()
    };
    let title = head.board.title;
    let named = |path: &str| {
        let path: Vec<String> = path.split('/').map(str::to_owned).collect();
        let asked = store::labels::LinkPreviews {
            paths: vec![path],
            page: PageRequest::first(1),
        };
        let Reply::LinkPreviews(labels) = ask(&host, Query::LinkPreviews(asked)).unwrap() else {
            panic!()
        };
        labels.items[0].1.clone()
    };
    assert_eq!(named("1"), Some(title.clone()));
    assert_eq!(named("1/change/1"), Some(format!("{title} · 1")));
    assert_eq!(
        named("1/change/1/objects/2"),
        Some(format!("{title} · 1 object"))
    );
    assert_eq!(
        named("1/change/1/objects/1/2"),
        Some(format!("{title} · 2 objects"))
    );
    for unmade in [
        "1/change/0",
        "1/change/9",
        "1/change/1/objects",
        "1/on",
        "9",
    ] {
        assert_eq!(named(unmade), None, "{unmade}");
    }
}

#[test]
fn inserting_approval_and_reversing_it_keeps_the_other_note_and_arrow_label() {
    let h = start();
    send(&h, 1, edit("line", vec![arrow("connect", 1, 2)])).unwrap();
    send(
        &h,
        1,
        edit("label", vec![set(3, 2, Value::Text("dispatch".into()))]),
    )
    .unwrap();
    send(
        &h,
        1,
        edit("color", vec![set(3, 3, Value::Color(Color::Purple))]),
    )
    .unwrap();
    let Query::Objects {
        find,
        guards,
        ink,
        page,
        ..
    } = examples::objects()
    else {
        panic!()
    };
    ask(
        &h,
        Query::Objects {
            board: 1,
            find,
            guards,
            ink,
            page,
        },
    )
    .unwrap();
    send(&h, 3, edit("unrelated", vec![shape("note", 400)])).unwrap();
    let Op::Edit { request, mut edit } = examples::edit() else {
        panic!()
    };
    edit.board = 1;
    let receipt = send(
        &h,
        2,
        Op::Edit {
            request: request.clone(),
            edit,
        },
    )
    .unwrap();
    assert_eq!(receipt.change, 6);
    assert_eq!(
        ask(
            &h,
            Query::Receipt {
                account: 2,
                request
            }
        )
        .unwrap(),
        Reply::Receipt(Some(receipt.clone()))
    );
    let edge = get(&h, 3);
    assert_eq!(edge.text(), "dispatch");
    assert_eq!(edge.value(Field::Color), Some(&Value::Color(Color::Purple)));
    assert_eq!(edge.ends().last().and_then(End::bound), Some(5));
    assert_eq!(
        get(&h, 6).ends().filter_map(End::bound).collect::<Vec<_>>(),
        [5, 2]
    );
    assert_eq!(get(&h, 5).links(), 2);
    send(
        &h,
        2,
        reverse("undo split", Reversal::Specific(receipt.change)),
    )
    .unwrap();
    assert_eq!(get(&h, 3).ends().last().and_then(End::bound), Some(2));
    assert!(!get(&h, 5).alive());
    assert!(!get(&h, 6).alive());
    assert!(get(&h, 4).alive());
    send(&h, 2, reverse("redo split", Reversal::Redo(receipt.change))).unwrap();
    assert_eq!(get(&h, 5).links(), 2);
    assert!(get(&h, 6).alive());
}

#[test]
fn every_board_is_listed_newest_made_first_whoever_made_it() {
    let h = start();
    for (by, title) in [(2, "Second"), (1, "Third")] {
        let op = Op::Create {
            request: title.into(),
            title: title.into(),
        };
        send(&h, by, op).unwrap();
    }
    send(&h, 1, edit("later", vec![shape("C", 1)])).unwrap();
    let page = |after| match ask(
        &h,
        Query::Boards {
            page: PageRequest::resume(after, 2),
        },
    )
    .unwrap()
    {
        Reply::Boards(page) => page,
        other => panic!("{other:?}"),
    };
    let ids = |page: &PageResponse<Board>| page.items.iter().map(|b| b.id).collect::<Vec<_>>();
    let first = page(None);
    assert_eq!(ids(&first), [3, 2]);
    let last = page(first.next);
    assert_eq!(ids(&last), [1]);
    assert_eq!(last.next, None);
}

#[test]
fn a_refusal_names_what_stood_in_the_way_and_what_to_do_next() {
    let h = start();
    send(&h, 1, edit("move", vec![set(1, 1, area(9))])).unwrap();
    let nowhere = Action::Add {
        name: "to".into(),
        kind: Kind::Arrow,
        values: vec![
            Value::Start(end(1)),
            Value::End(End::Bound {
                target: Target::New("C".into()),
                side: Side::Left,
            }),
        ],
        points: vec![],
    };
    let bare = Action::Add {
        name: "bare".into(),
        kind: Kind::Rectangle,
        values: vec![Value::Text("no place".into())],
        points: vec![],
    };
    let twice = vec![
        set(1, 2, Value::Color(Color::Red)),
        set(1, 2, Value::Text("Till".into())),
    ];
    let missing = Op::Edit {
        request: "elsewhere".into(),
        edit: Edit {
            board: 9,
            guards: vec![],
            actions: vec![shape("A", 1)],
        },
    };
    for (op, said) in [
        (
            edit("move", vec![set(1, 2, area(1))]),
            "a new action takes a new name",
        ),
        (
            edit("ahead", vec![set(1, 5, area(1))]),
            "since 5 is past sketch 1's last change, 2",
        ),
        (
            edit("none", vec![set(8, 2, area(1))]),
            "sketch 1 has no object 8",
        ),
        (
            edit("named", vec![nowhere]),
            "no Add of this edit is named \"C\"",
        ),
        (
            edit("bare", vec![bare]),
            "Rectangle needs an Area among its values",
        ),
        (
            edit("kind", vec![set(1, 2, Value::Start(end(2)))]),
            "Rectangle takes no Start",
        ),
        (
            edit("size", vec![set(1, 2, Value::Size(0))]),
            "Size is a multiplier of at least 1",
        ),
        (edit("twice", twice), "put all its changes in one"),
        (missing, "Boards lists the ones there are"),
    ] {
        let refusal = send(&h, 1, op.clone()).unwrap_err();
        assert!(refusal.message.contains(said), "{op:?}: {refusal:?}");
    }
    let others = send(&h, 2, reverse("theirs", Reversal::Specific(2))).unwrap_err();
    assert!(
        others.message.contains("not an edit of your own"),
        "{others:?}"
    );
}
