//! Two people on one board, or one person on two devices: the later choice stands, words are never
//! written over unseen, and what is already so writes nothing and is counted once.
use super::*;

const ADA: u64 = 1;
const GRACE: u64 = 2;

fn put(id: u64, value: Value) -> Action {
    Action::Put {
        object: id,
        values: vec![value],
    }
}

fn to(id: u64, x: i32, y: i32) -> Action {
    Action::Move {
        object: id,
        to: Point { x, y },
    }
}

fn text(id: u64, since: u64, words: &str) -> Action {
    set(id, since, Value::Text(words.into()))
}

fn delete(id: u64, since: u64) -> Action {
    Action::Delete { object: id, since }
}

fn title(words: &str) -> Action {
    Action::Title {
        title: words.into(),
    }
}

#[track_caller]
fn takes(host: &MockHost, by: u64, name: &str, action: Action) -> Receipt {
    let taken = send(host, by, edit(name, vec![action]));
    taken.unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"))
}

#[track_caller]
fn refuses(host: &MockHost, by: u64, op: Op, code: &str, says: &str) {
    let refusal = send(host, by, op).unwrap_err();
    assert_eq!((&*refusal.code, &*refusal.message), (code, says));
}

fn board(host: &MockHost) -> Board {
    let asked = Query::Board {
        board: 1,
        account: ADA,
    };
    let Reply::Board(Some(head)) = ask(host, asked).unwrap() else {
        panic!("the board stands");
    };
    head.board
}

fn mine(host: &MockHost, account: u64) -> Vec<u64> {
    let page = PageRequest::default();
    let Reply::Boards(boards) = ask(host, Query::Mine { account, page }).unwrap() else {
        panic!("Mine answers Boards");
    };
    boards.items.into_iter().map(|board| board.id).collect()
}

#[test]
fn of_two_choices_made_at_once_the_later_stands_in_either_order() {
    let (red, blue) = (Value::Color(Color::Red), Value::Color(Color::Blue));
    for (first, second) in [(&red, &blue), (&blue, &red)] {
        let h = start();
        takes(&h, ADA, "one", put(1, first.clone()));
        takes(&h, GRACE, "other", put(1, second.clone()));
        assert_eq!(get(&h, 1).value(Field::Color), Some(second));
    }
}

#[test]
fn a_move_and_a_resize_made_at_once_both_stand_in_either_order() {
    let wide = Area {
        origin: Point { x: 1, y: 2 },
        width: 90,
        height: 40,
    };
    let h = start();
    takes(&h, ADA, "widen", put(1, Value::Area(wide)));
    takes(&h, GRACE, "move", to(1, 300, 7));
    let origin = Point { x: 300, y: 7 };
    assert_eq!(get(&h, 1).area(), Some(Area { origin, ..wide }));

    let h = start();
    takes(&h, ADA, "move", to(1, 300, 7));
    takes(&h, GRACE, "color", put(1, Value::Color(Color::Green)));
    assert_eq!(get(&h, 1).area().unwrap().origin, origin);
}

#[test]
fn words_two_people_write_at_once_both_stand_in_the_order_the_board_took_them() {
    let h = start();
    takes(&h, GRACE, "plan", text(1, 1, "launch on Monday"));
    takes(&h, GRACE, "color", put(1, Value::Color(Color::Red)));
    takes(&h, GRACE, "hour", text(1, 2, "launch on Monday at nine"));
    takes(&h, ADA, "how", text(1, 2, "launch early on Monday"));
    assert_eq!(get(&h, 1).text(), "launch early on Monday at nine");
    takes(
        &h,
        GRACE,
        "day",
        text(1, 5, "launch early on Tuesday at nine"),
    );
    takes(
        &h,
        ADA,
        "her day",
        text(1, 5, "launch early on Friday at nine"),
    );
    let both = "launch early on Tuesday Friday at nine";
    assert_eq!(get(&h, 1).text(), both);
    let same = takes(&h, GRACE, "same words", text(1, 5, both));
    assert_eq!(same.change, 0);
    send(&h, ADA, reverse("undo", Reversal::Latest(7))).unwrap();
    assert_eq!(get(&h, 1).text(), "launch early on Tuesday at nine");
    refuses(
        &h,
        ADA,
        edit("unseen", vec![put(1, Value::Text("over".into()))]),
        program::code::INVALID_INPUT,
        "a text goes by set, with the change it was read at, so nobody's words are written over unseen",
    );
}

#[test]
fn words_taken_out_leave_what_someone_put_in_since_and_a_field_beside_them_is_still_guarded() {
    let h = start();
    let both = vec![text(1, 1, "launch"), text(2, 1, "rest")];
    send(&h, GRACE, edit("first", both)).unwrap();
    let more = vec![
        text(1, 2, "launch on Monday"),
        text(2, 2, "rest\non Sunday"),
    ];
    send(&h, GRACE, edit("more", more)).unwrap();
    takes(&h, ADA, "clear", text(2, 2, ""));
    assert_eq!(get(&h, 2).text(), "on Sunday");
    takes(&h, GRACE, "move", to(1, 300, 7));
    let values = vec![Value::Text("launch late".into()), area(9)];
    let set = Action::Set {
        object: 1,
        since: 3,
        values,
    };
    let refusal = send(&h, ADA, edit("late", vec![set])).unwrap_err();
    assert_eq!(refusal.code, program::code::STALE);
    assert_eq!(get(&h, 1).text(), "launch on Monday");
}

#[test]
fn words_typed_as_a_shape_went_and_came_back_are_kept() {
    let h = start();
    takes(&h, GRACE, "delete", delete(1, 1));
    send(&h, GRACE, reverse("undo", Reversal::Latest(2))).unwrap();
    takes(&h, ADA, "words", text(1, 1, "still here"));
    assert_eq!(get(&h, 1).text(), "still here");
}

#[test]
fn of_two_titles_given_at_once_the_later_stands_and_an_older_app_reads_who_renamed_it() {
    let h = start();
    takes(&h, GRACE, "first", title("Release plan"));
    takes(&h, ADA, "second", title("Launch"));
    assert_eq!(board(&h).title, "Launch");
    let rename = |title: &str| Action::Rename {
        title: title.into(),
        since: 1,
    };
    refuses(
        &h,
        GRACE,
        edit("older app", vec![rename("Roadmap")]),
        program::code::STALE,
        "Ada renamed the board “Launch” at change 3",
    );
    assert_eq!(takes(&h, GRACE, "same", rename("Launch")).change, 0);
    assert_eq!(takes(&h, GRACE, "again", title("Launch")).change, 0);
    assert_eq!(board(&h).change, 3);
}

#[test]
fn an_edit_of_a_shape_someone_deleted_is_refused_naming_them_and_brings_nothing_back() {
    let h = start();
    takes(&h, GRACE, "delete", delete(1, 1));
    let gone = "Grace deleted object 1 at change 2";
    for action in [
        put(1, Value::Color(Color::Red)),
        to(1, 9, 9),
        text(1, 1, "words"),
        arrow("arrow", 1, 2),
    ] {
        let late = edit("late", vec![action]);
        refuses(&h, ADA, late, program::code::STALE, gone);
    }
    assert!(!get(&h, 1).alive());
    assert_eq!(board(&h).change, 2);
}

#[test]
fn a_shape_two_people_delete_is_deleted_once() {
    let h = start();
    let first = takes(&h, GRACE, "first", delete(1, 1));
    assert_eq!(first.change, 2);
    let request = "second".to_owned();
    let second = takes(&h, 3, &request, delete(1, 1));
    assert_eq!(second.change, 0);
    assert_eq!(board(&h).change, 2);
    assert!(mine(&h, 3).is_empty(), "nothing of theirs is on the board");
    let kept = Query::Receipt {
        account: 3,
        request,
    };
    assert_eq!(ask(&h, kept).unwrap(), Reply::Receipt(Some(second)));
    refuses(
        &h,
        3,
        edit("second", vec![delete(1, 1)]),
        program::code::ALREADY_EXISTS,
        "you sent a request named \"second\" before, so nothing was done now: Receipt answers what that one did, and a new action takes a new name",
    );
}

#[test]
fn a_deletion_that_says_what_it_saw_is_done_once_its_shape_is_gone_and_the_others_go() {
    let h = start();
    takes(&h, ADA, "move", to(1, 5, 5));
    let seen = Guard {
        object: 1,
        fields: vec![Field::Text],
        since: 1,
    };
    let deletes = |request: &str| Op::Edit {
        request: request.into(),
        edit: Edit {
            board: 1,
            guards: vec![seen.clone()],
            actions: vec![delete(1, 2), delete(2, 1)],
        },
    };
    takes(&h, GRACE, "words", text(1, 2, "keep this"));
    let wrote = "Grace changed the text of object 1 at change 3";
    let unread = deletes("unread");
    refuses(&h, ADA, unread, program::code::STALE, wrote);
    takes(&h, GRACE, "first", delete(1, 3));
    let second = send(&h, ADA, deletes("second")).unwrap();
    assert_eq!(second.change, 5);
    assert!(!get(&h, 2).alive());
    let colored = Op::Edit {
        request: "color".into(),
        edit: Edit {
            board: 1,
            guards: vec![seen],
            actions: vec![put(2, Value::Color(Color::Red))],
        },
    };
    let gone = "Grace deleted object 1 at change 4";
    refuses(&h, ADA, colored, program::code::STALE, gone);
}

#[test]
fn deleting_a_shape_someone_wrote_in_is_refused_and_their_words_stay() {
    let h = start();
    takes(&h, GRACE, "words", text(1, 1, "keep this"));
    refuses(
        &h,
        ADA,
        edit("delete", vec![delete(1, 1)]),
        program::code::STALE,
        "Grace changed the text of object 1 at change 2",
    );
    takes(&h, GRACE, "attach", arrow("arrow", 1, 2));
    refuses(
        &h,
        ADA,
        edit("again", vec![delete(1, 2)]),
        program::code::STALE,
        "Grace changed the connections of object 1 at change 3",
    );
    assert_eq!(get(&h, 1).text(), "keep this");
}

#[test]
fn undo_pressed_on_two_devices_takes_one_change_back_and_redo_brings_one_back() {
    let h = start();
    takes(&h, ADA, "move", to(1, 40, 2));
    takes(&h, ADA, "color", put(1, Value::Color(Color::Red)));
    let undo = |name: &str| send(&h, ADA, reverse(name, Reversal::Latest(3))).unwrap();
    assert_eq!(undo("laptop").change, 4);
    assert_eq!(undo("phone").change, 0);
    assert_eq!(get(&h, 1).area().unwrap().origin.x, 40);
    let redo = |name: &str| send(&h, ADA, reverse(name, Reversal::Redo(3))).unwrap();
    assert_eq!(redo("laptop again").change, 5);
    assert_eq!(redo("phone again").change, 0);
    assert_eq!(board(&h).change, 5);
    assert_eq!(
        get(&h, 1).value(Field::Color),
        Some(&Value::Color(Color::Red))
    );
}

#[test]
fn undo_behind_an_edit_made_on_another_device_says_which_comes_first() {
    let h = start();
    takes(&h, ADA, "laptop", to(1, 40, 2));
    refuses(
        &h,
        ADA,
        reverse("phone", Reversal::Latest(1)),
        program::code::STALE,
        "change 1 is not the next of yours to be undone: change 2 is",
    );
    send(&h, ADA, reverse("undo", Reversal::Latest(2))).unwrap();
    takes(&h, ADA, "after", to(1, 80, 2));
    refuses(
        &h,
        ADA,
        reverse("redo", Reversal::Redo(2)),
        program::code::STALE,
        "an edit of yours since change 2 leaves nothing to be redone",
    );
}

#[test]
fn a_line_is_placed_by_its_ends() {
    let h = start();
    takes(&h, ADA, "arrow", arrow("arrow", 1, 2));
    refuses(
        &h,
        ADA,
        edit("move", vec![to(3, 5, 5)]),
        program::code::INVALID_INPUT,
        "object 3 is a line or an arrow, placed by its ends: put its start and end",
    );
    let free = End::Free(Point { x: 5, y: 5 });
    takes(&h, GRACE, "end", put(3, Value::Start(free.clone())));
    assert_eq!(get(&h, 3).ends().next(), Some(&free));
}
