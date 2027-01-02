//! What was drawn or typed is sent or its refusal shown, whatever board or account is shown when
//! the network answers, and an undo the program will not take steps aside for the one before it.
use super::*;
use sketch::{Cursor, Receipt, Reversal};
use std::{cell::RefCell, rc::Rc};
use view::methods::{StoreTurn, refusal};

/// Board 7 as the network holds it; every other board is empty.
#[derive(Default)]
pub(super) struct Node {
    pub(super) packets: Vec<Packet>,
    pub(super) boards: Vec<Board>,
    pub(super) title: Option<String>,
    cursor: Cursor,
}
pub(super) type Held = Rc<RefCell<Node>>;

impl Node {
    pub(super) fn answer(&self, query: Read) -> Reply {
        let here = |board: u64| if board == 7 { &self.packets[..] } else { &[] };
        let boards = |items| {
            Reply::Boards(PageResponse {
                items,
                height: 1,
                next: None,
            })
        };
        match query {
            Read::Board { board, .. } => {
                let last = here(board).len() as u64;
                let title = self.title.clone();
                Reply::Board(Some(Head {
                    board: Board {
                        id: board,
                        title: title.unwrap_or_else(|| format!("Board {board}")),
                        titled: 0,
                        title_origin: 0,
                        last,
                        change: last,
                    },
                    cursor: self.cursor,
                }))
            }
            Read::Objects { board, .. } => Reply::Objects(PageResponse {
                items: here(board).iter().flat_map(|p| p.objects.clone()).collect(),
                height: 1,
                next: None,
            }),
            Read::Changes {
                board,
                since,
                through,
                newest,
                ..
            } => {
                let within = |p: &&Packet| (since + 1..=through).contains(&p.change.number);
                let mut items: Vec<Packet> = here(board).iter().filter(within).cloned().collect();
                if newest {
                    items.reverse();
                }
                Reply::Changes(PageResponse {
                    items,
                    height: 1,
                    next: None,
                })
            }
            Read::Receipt { request, .. } => {
                let made = here(7).iter().find(|p| p.change.request == request);
                Reply::Receipt(made.map(|p| receipt(p.change.number)))
            }
            Read::Mine { .. } => boards(self.boards.clone()),
            Read::Standing { account, but, .. } => {
                let mut stand = vec![];
                let changes = self.packets.iter().map(|p| &p.change);
                for change in changes.filter(|c| c.by == account) {
                    match change.reason {
                        Reason::Edit => stand.push(change.number),
                        Reason::Redo(n) => stand.push(n),
                        Reason::Undo(n) => stand.retain(|other| *other != n),
                    }
                }
                let newest = stand.into_iter().rev().find(|n| !but.contains(n));
                Reply::Standing(newest)
            }
            other => panic!("unexpected query {other:?}"),
        }
    }
}

pub(super) fn receipt(change: u64) -> Receipt {
    Receipt {
        board: 7,
        change,
        added: vec![],
    }
}

pub(super) fn handled(held: &Held) -> TestAppContext {
    let cx = TestAppContext::new();
    let _ = cx.host().stream::<FramingGiven>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
    cx.host().handle::<HostMethods>(|_| {
        Ok(Hosted {
            level: view::wire::PRESS_CANCEL_LEVEL,
            kinds: vec![],
        })
    });
    let node = held.clone();
    cx.host()
        .handle::<Asked<sketch::Sketch>>(move |query| Ok(node.borrow().answer(query)));
    cx.host().handle::<Asked<identity_role::Contract>>(|query| {
        let ada = identity_role::Profile {
            number: 2,
            name: "Ada".into(),
            kind: identity_role::Kind::User,
        };
        let answer = identity_role::mock::found(&[ada.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    });
    cx.host().never::<Submit<sketch::Sketch>>();
    cx.host().fills(questions_trait::NAME, Some("talks"));
    cx
}

pub(super) fn seat(cx: &mut TestAppContext, account: u64) {
    cx.host().stream::<HostSession>().send(Identity {
        account: Some(account),
        chain_id: "example#0a1b2c3d".into(),
        ..Default::default()
    });
    cx.run_until_parked();
}

pub(super) fn go(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

pub(super) fn framed(cx: &mut TestAppContext) {
    cx.host().stream::<FramingGiven>().send(Framing {
        given: view::Given::default().to_bytes(),
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

pub(super) fn on_board(held: &Held) -> TestAppContext {
    let mut cx = handled(held);
    cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    cx
}

pub(super) fn draw(cx: &mut TestAppContext) {
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "r");
    cx.simulate_mouse_down(
        "paper",
        MouseDownEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        },
    );
    cx.simulate_mouse_up(
        "paper",
        MouseUpEvent {
            button: MouseButton::Left,
            ..Default::default()
        },
    );
    cx.run_until_parked();
}

/// What was sent, where no edit names an object in two actions: Sketch refuses one that does.
pub(super) fn sent(cx: &TestAppContext) -> Vec<sketch::Op> {
    let ops = cx.host().requests::<Submit<sketch::Sketch>>();
    let edits = ops.iter().filter_map(|op| match op {
        sketch::Op::Edit { edit, .. } => Some(&edit.actions),
        _ => None,
    });
    for actions in edits {
        let objects = actions.iter().filter_map(|action| match action {
            Action::Set { object, .. }
            | Action::Put { object, .. }
            | Action::Move { object, .. }
            | Action::Delete { object, .. } => Some(*object),
            Action::Add { .. } | Action::Rename { .. } | Action::Title { .. } => None,
        });
        let mut named = Selection::new();
        for object in objects {
            assert!(named.insert(object), "{object} twice in {actions:?}");
        }
    }
    ops
}

pub(super) fn request(op: &sketch::Op) -> String {
    match op {
        sketch::Op::Create { request, .. }
        | sketch::Op::Edit { request, .. }
        | sketch::Op::Reverse { request, .. } => request.clone(),
    }
}

fn reversals(cx: &TestAppContext) -> Vec<Reversal> {
    let action = |op| match op {
        sketch::Op::Reverse { action, .. } => Some(action),
        _ => None,
    };
    sent(cx).into_iter().filter_map(action).collect()
}

pub(super) fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

pub(super) fn refuse(cx: &mut TestAppContext, code: &str, why: &str) {
    cx.host().refuse::<Submit<sketch::Sketch>>(code, why);
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
}

#[test]
fn a_shape_refused_after_its_board_was_left_says_so_there_and_waits_on_its_board() {
    let held = Held::default();
    let mut cx = on_board(&held);
    draw(&mut cx);
    assert_eq!(sent(&cx).len(), 1);
    go(&mut cx, "8");
    refuse(&mut cx, "invalid", "the board is full");
    cx.simulate_seconds(15);
    assert!(says(&cx, "“Board 7” has a change that wasn't saved"));
    assert!(says(&cx, "the board is full"));
    go(&mut cx, "7");
    assert!(!says(&cx, "“Board 7” has a change"));
    assert!(says(&cx, "the board is full"), "{:?}", cx.texts());
}

#[test]
fn a_shape_that_met_a_connection_that_gave_way_says_so_in_a_persons_words() {
    let held = Held::default();
    let mut cx = on_board(&held);
    draw(&mut cx);
    let gave_way = "view belongs to a previous network connection";
    refuse(&mut cx, view::methods::refusal::STALE_CONNECTION, gave_way);
    assert!(!says(&cx, gave_way), "{:?}", cx.texts());
    assert!(says(&cx, "The app had just reconnected. Try again."));
}

#[test]
fn what_waits_on_a_shape_still_being_saved_goes_out_after_the_board_was_left() {
    let held = Held::default();
    let mut cx = on_board(&held);
    draw(&mut cx);
    cx.simulate_input("label", "Request comes in");
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "boards");
    let first = sent(&cx);
    assert_eq!(first.len(), 1, "the words wait for the shape: {first:?}");
    held.borrow_mut()
        .packets
        .push(commit(1, &request(&first[0]), 1));
    cx.host()
        .handle::<Submit<sketch::Sketch>>(|_| Ok(view::testing::applied(abi::encode(&receipt(1)))));
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
    let all = sent(&cx);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(format!("{:?}", all[1]).contains("Request comes in"));
}

#[test]
fn a_shape_of_one_account_is_never_sent_as_another() {
    let held = Held::default();
    let mut cx = on_board(&held);
    draw(&mut cx);
    cx.simulate_input("label", "Mine");
    seat(&mut cx, 2);
    let first = request(&sent(&cx)[0]);
    held.borrow_mut().packets.push(commit(1, &first, 1));
    cx.host()
        .handle::<Submit<sketch::Sketch>>(|_| Ok(view::testing::applied(abi::encode(&receipt(1)))));
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
    assert_eq!(sent(&cx).len(), 1, "account 2 is seated");
    seat(&mut cx, 1);
    let all = sent(&cx);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(format!("{:?}", all[1]).contains("Mine"));
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Next {
    Redeployed,
    Launched,
}

pub(super) fn next(
    mut old: TestAppContext,
    held: &Held,
    by: Next,
) -> (TestAppContext, Entity<Sketches>) {
    let kept = old.snapshot().expect("the view is saved");
    let mut cx = handled(held);
    cx.host().share_store(&old.host());
    old.close();
    cx.host().handle::<Submit<sketch::Sketch>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 1,
            refusal: Error::new("already_exists", "read the receipt of this request"),
        })
    });
    let editor = match by {
        Next::Redeployed => cx.restore::<Sketches>(&kept).expect("the view is back"),
        Next::Launched => cx.open::<Sketches>(),
    };
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    (cx, editor)
}

#[test]
fn a_shape_the_view_went_away_with_is_sent_again_under_its_request_and_drawn_once() {
    for by in [Next::Redeployed, Next::Launched] {
        let held = Held::default();
        let mut old = on_board(&held);
        draw(&mut old);
        let first = request(&sent(&old)[0]);
        held.borrow_mut().packets.push(commit(1, &first, 1));
        let (mut cx, editor) = next(old, &held, by);
        assert_eq!(request(&sent(&cx)[0]), first, "{by:?}");
        cx.update(&editor, |v, _, _| {
            assert!(v.editor.paper.pending.is_empty());
            assert_eq!(v.editor.paper.scene.order, [1]);
        });
        assert_eq!(sent(&cx).len(), 1, "{by:?}");
    }
}

#[test]
fn a_name_being_typed_when_the_view_went_away_is_still_in_its_field() {
    for by in [Next::Redeployed, Next::Launched] {
        let held = Held::default();
        let mut old = on_board(&held);
        picks_from_a_menu(&mut old, OF_THE_BOARD, "rename");
        old.simulate_input("label", "Delivery");
        old.run_until_parked();
        let (cx, _) = next(old, &held, by);
        let typed = cx.field_text("label");
        assert_eq!(typed.as_deref(), Some("Delivery"), "{by:?}");
    }
}

fn put_back(held: &Held, leave: fn(&mut TestAppContext)) -> (TestAppContext, TestAppContext) {
    let mut older = on_board(held);
    let no_turns = "an older view kept no slot";
    (older.host()).refuse::<StoreTurn>(refusal::UNKNOWN_REQUEST, no_turns);
    leave(&mut older);
    let left = older.snapshot().expect("the view is saved");
    let mut once = handled(held);
    once.restore::<Sketches>(&left).expect("the view is back");
    go(&mut once, "7");
    seat(&mut once, 1);
    framed(&mut once);
    (older, once)
}

#[test]
fn what_an_older_view_left_outlives_the_pane_it_was_opened_in_once() {
    let held = Held::default();
    let (older, once) = put_back(&held, draw);
    let drawn = request(&sent(&older)[0]);
    held.borrow_mut().packets.push(commit(1, &drawn, 1));
    let (cx, _) = next(once, &held, Next::Launched);
    assert_eq!(request(&sent(&cx)[0]), drawn);

    let held = Held::default();
    let (_, once) = put_back(&held, |older| {
        picks_from_a_menu(older, OF_THE_BOARD, "rename");
        older.simulate_input("label", "Delivery");
        older.run_until_parked();
    });
    let (cx, _) = next(once, &held, Next::Launched);
    assert_eq!(cx.field_text("label").as_deref(), Some("Delivery"));
}

fn own(n: u64, reason: Reason) -> Packet {
    let mut packet = commit(1, &format!("own:{n}"), n);
    packet.change.reason = reason;
    packet
}

#[test]
fn an_undo_overlapped_by_later_work_says_so_and_the_next_press_undoes_the_one_before() {
    let held = Held::default();
    {
        let mut node = held.borrow_mut();
        node.packets = vec![
            own(1, Reason::Edit),
            own(2, Reason::Edit),
            own(3, Reason::Undo(2)),
            own(4, Reason::Edit),
            commit(2, "theirs", 5),
        ];
        node.cursor.undo = Some(4);
    }
    let mut cx = on_board(&held);
    cx.simulate_click("Undo (Ctrl Z)");
    cx.run_until_parked();
    refuse(&mut cx, "stale", "action 4 overlaps later work on object 4");
    assert!(
        cx.has_text(say!(this_change_cant_be_undone)),
        "{:?}",
        cx.texts()
    );
    cx.host().never::<Submit<sketch::Sketch>>();
    cx.simulate_click("Undo (Ctrl Z)");
    cx.run_until_parked();
    assert_eq!(
        reversals(&cx),
        [Reversal::Latest(4), Reversal::Specific(1)],
        "change 2 is undone already"
    );
    let asked = cx.host().requests::<Asked<sketch::Sketch>>();
    let history = |query: &&Read| matches!(query, Read::Changes { newest: true, .. });
    assert_eq!(asked.iter().filter(history).count(), 0);
}

#[test]
fn an_undo_whose_history_moved_goes_again_at_the_newest() {
    let held = Held::default();
    held.borrow_mut().packets = vec![own(1, Reason::Edit)];
    held.borrow_mut().cursor.undo = Some(1);
    let mut cx = on_board(&held);
    cx.simulate_click("Undo (Ctrl Z)");
    cx.run_until_parked();
    held.borrow_mut().packets.push(own(2, Reason::Edit));
    held.borrow_mut().cursor.undo = Some(2);
    cx.host().handle::<Submit<sketch::Sketch>>({
        let tries = std::cell::Cell::new(0);
        move |_| {
            tries.set(tries.get() + 1);
            match tries.get() {
                1 => Err(Error::new("stale", "history moved")),
                _ => Ok(Submitted::InDoubt {
                    frame: [0; 32],
                    until: 9,
                }),
            }
        }
    });
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
    assert_eq!(reversals(&cx), [Reversal::Latest(1), Reversal::Latest(2)]);
    assert!(!cx.has_text(say!(this_change_cant_be_undone)));
}

#[test]
fn a_second_undo_waits_for_the_first_and_then_takes_the_newest() {
    let held = Held::default();
    held.borrow_mut().packets = vec![own(1, Reason::Edit), own(2, Reason::Edit)];
    held.borrow_mut().cursor.undo = Some(2);
    let mut cx = on_board(&held);
    for _ in 0..2 {
        cx.simulate_click("Undo (Ctrl Z)");
        cx.run_until_parked();
    }
    draw(&mut cx);
    let first = sent(&cx);
    assert_eq!(reversals(&cx), [Reversal::Latest(2)]);
    assert_eq!(first.len(), 1, "the shape waits behind both undos");
    {
        let mut node = held.borrow_mut();
        let mut undone = commit(1, &request(&first[0]), 3);
        undone.change.reason = Reason::Undo(2);
        node.packets.push(undone);
        node.cursor.undo = Some(1);
    }
    cx.host().handle::<Submit<sketch::Sketch>>({
        let tries = std::cell::Cell::new(0);
        move |_| {
            tries.set(tries.get() + 1);
            match tries.get() {
                1 => Ok(view::testing::applied(abi::encode(&receipt(3)))),
                _ => Ok(Submitted::InDoubt {
                    frame: [0; 32],
                    until: 9,
                }),
            }
        }
    });
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
    assert_eq!(reversals(&cx), [Reversal::Latest(2), Reversal::Latest(1)]);
}
