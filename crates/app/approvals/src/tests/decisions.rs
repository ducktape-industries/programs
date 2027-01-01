//! A question is not a signature. The real ask, answer, announcements and phone rows, with
//! conversations that already have 42 messages when the question is put.
use super::*;
use crate::Response as Answered;

use crate::{Decision, DecisionAnswer, PageResponse, Undo};
use ::program::{Env, Principal, implements::Called};
use messaging_trait::{Address, Resource};
use store::ends::WaitEnd;

const CHAT: &str = "ducktape-industries/chat";
const WORK: &str = "ducktape-industries/task";
const POST: &str = "duck://net-0a1b2c3d/@ducktape-industries/chat/minutes";
const DIRECT: &str = "duck://net-0a1b2c3d/@ducktape-industries/chat/dm-15-21";
const ENCRYPTED: &str = "duck://net-0a1b2c3d/@ducktape-industries/chat/dm-15-21-encrypted";

fn answered(chain: &MockChain, n: u64) -> Vec<(AccountNumber, Answered)> {
    let Reply::Request(Some(row)) = chain.query(PROGRAM, &Query::Request { n }).unwrap() else {
        panic!("expected a request")
    };
    row.read()
        .unwrap()
        .answers
        .into_iter()
        .map(|a| (a.by, a.answered))
        .collect()
}

#[test]
fn only_the_open_replies_include_decisions_and_their_answers() {
    let chain = desk();
    let n = send(&chain, question(|_| {}));
    chain.at(2, 2000);
    let signed = ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(listed(&chain, waiting(ORTHORY)), [signed]);
    let waiting_page = |page| Query::Waiting {
        signer: ORTHORY,
        page,
    };
    let Reply::Approvals(first) = chain
        .query(PROGRAM, &waiting_page(PageRequest::first(1)))
        .unwrap()
    else {
        panic!("waiting requests")
    };
    assert!(first.items.is_empty());
    assert!(first.next.is_some());
    assert_eq!(
        listed(&chain, waiting_page(PageRequest::resume(first.next, 1))),
        [signed]
    );
    let page = PageRequest::default();
    assert_eq!(
        listed(
            &chain,
            Query::Asked {
                by: ASKER,
                page: page.clone()
            }
        ),
        [signed]
    );
    let reply: Reply = chain.query(PROGRAM, &Query::Approval { n }).unwrap();
    assert_eq!(reply, Reply::Approval(None));
    let Reply::SentBy(rows) = chain
        .query(
            PROGRAM,
            &Query::SentBy {
                by: ASKER,
                page: page.clone(),
            },
        )
        .unwrap()
    else {
        panic!("requests")
    };
    assert_eq!(
        rows.items
            .iter()
            .map(|r| r.read().unwrap().n)
            .collect::<Vec<_>>(),
        [n, signed]
    );
    answer(&chain, ORTHORY, Op::Decline { n: signed }).unwrap();
    chain.at(3, 3000);
    answer(&chain, ORTHORY, give(n, DecisionAnswer::Cleared)).unwrap();
    let Reply::History(rows) = chain
        .query(
            PROGRAM,
            &Query::History {
                signer: ORTHORY,
                page: page.clone(),
            },
        )
        .unwrap()
    else {
        panic!("history")
    };
    assert_eq!(rows.items.iter().map(|r| r.n).collect::<Vec<_>>(), [signed]);
    let Reply::Answers(rows) = chain
        .query(
            PROGRAM,
            &Query::Answers {
                signer: ORTHORY,
                page,
            },
        )
        .unwrap()
    else {
        panic!("answers")
    };
    assert_eq!(
        rows.items
            .iter()
            .map(|r| r.read().unwrap().n)
            .collect::<Vec<_>>(),
        [n, signed]
    );
}

fn described(program: &str, asked: &[u8]) -> Result<Vec<u8>, Error> {
    use resource_trait::{Described, Query, Reply, What};
    let what = match Called::opened::<resource_trait::Op, Query>(asked) {
        Some(Query::Describe { what }) => what,
        Some(Query::Access { id, .. }) => {
            let readers = match id.starts_with("dm-") {
                true => resource_trait::Readers::Peers(vec![ORTHORY, ASKER]),
                false => resource_trait::Readers::Anyone,
            };
            return Ok(abi::encode(&Reply::Access(Some(resource_trait::Access {
                readers,
                ..resource_trait::Access::OPEN
            }))));
        }
        _ => return Err(::program::invalid("expected a resource query")),
    };
    let description = match what {
        What::Link { tail } => {
            let (at, seq) = if program == CHAT || program == WORK {
                let kind = if program == CHAT { "room" } else { "task" };
                (
                    Address::of(Resource::new(program, kind, &tail[0])),
                    tail.get(1).and_then(|s| s.parse().ok()),
                )
            } else {
                let segments: Vec<_> = tail.iter().map(String::as_str).collect();
                let (at, seq) = messaging_trait::link::of(&segments).unwrap();
                let root = (at.resource.kind == "room").then_some(42);
                (at.threaded(root), seq)
            };
            Some(Described {
                at,
                seq,
                label: None,
            })
        }
        What::Object { kind, id, .. } => Some(Described {
            at: Address::of(Resource::new(program, &kind, &id)),
            seq: None,
            label: Some(messaging_trait::Label {
                title: "Ferry".into(),
                path: vec![id],
            }),
        }),
        What::Item { .. } => None,
    };
    Ok(abi::encode(&Reply::Described(description)))
}

fn conversations(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    use messaging_trait::{Head, Message, Op, Places, Query, Reply};
    let Some(query) = Called::opened::<Op, Query>(asked) else {
        return described(&MockHost::role(messaging_trait::NAME), asked);
    };
    let reply = match query {
        Query::Messages { at, .. } if at.resource.id.starts_with("dm-") => {
            return Err(::program::unauthorized(format!(
                "{} is kept to its readers: you are not one",
                at.resource.id
            )));
        }
        Query::Messages {
            at,
            around: Some(seq),
            ..
        } => {
            let by = if seq == 44 { STRANGER } else { ORTHORY };
            let message = Message {
                seq,
                at,
                deleted: seq == 45,
                ..Message::by(Principal::Account(by))
            };
            Reply::Messages(PageResponse {
                height: 1,
                items: vec![message],
                next: None,
            })
        }
        Query::Heads {
            of: Places::These(list),
            ..
        } => {
            let items = list
                .into_iter()
                .map(|at| {
                    Head {
                        newest: Some(42),
                        sealed: Some(at.resource.id.ends_with("encrypted")),
                        ..Head::at(at)
                    }
                    .into()
                })
                .collect();
            Reply::Heads(PageResponse {
                height: 1,
                items,
                next: None,
            })
        }
        _ => panic!("unexpected conversations query: {query:?}"),
    };
    Ok(abi::encode(&reply))
}

pub(super) fn desk() -> MockChain {
    let roles = MockHost::roles_and(roles(), abi::role::CROSSPOND, "crosspond");
    let mut chain = chain_of(MockHost::roles_and(
        roles,
        subscriptions_trait::NAME,
        subscriptions::PROGRAM,
    ));
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(&MockHost::role(abi::role::VALIDATORS), 904);
    let mut host = chain.host(PROGRAM).borrow_mut();
    host.siblings.insert(
        "crosspond".into(),
        Box::new(|_: Env, _: &[u8]| {
            let mut genesis = [0u8; 32];
            genesis[..4].copy_from_slice(&[0x0a, 0x1b, 0x2c, 0x3d]);
            Ok(abi::encode(&crosspond_trait::Reply::Here(
                crosspond_trait::mock::home(genesis),
            )))
        }),
    );
    for program in [CHAT, WORK] {
        host.siblings.insert(
            program.into(),
            Box::new(move |_: Env, asked: &[u8]| described(program, asked)),
        );
    }
    host.siblings.insert(
        MockHost::role(messaging_trait::NAME),
        Box::new(conversations),
    );
    drop(host);
    chain
}

pub(super) fn question(edit: impl FnOnce(&mut Decision)) -> Op {
    let mut op = crate::examples::ask_decision();
    let Op::AskDecision { decision, from, .. } = &mut op else {
        unreachable!()
    };
    *from = format!("{POST}/42");
    decision.about = TASK.replace("example", "net");
    edit(decision);
    op
}

fn send(chain: &MockChain, op: Op) -> u64 {
    abi::decode(&answer(chain, ASKER, op).unwrap()).unwrap()
}

fn give(n: u64, answer: DecisionAnswer) -> Op {
    Op::AnswerDecision { n, answer }
}

#[test]
fn an_exact_post_and_both_outcomes_are_required_even_for_a_single_press() {
    let chain = desk();
    for link in [
        POST.into(),
        TASK.replace("example", "net"),
        format!("{POST}/45"),
        TASK.to_owned() + "/42",
    ] {
        let mut ask = question(|_| {});
        let Op::AskDecision { from, .. } = &mut ask else {
            unreachable!()
        };
        *from = link;
        assert!(answer(&chain, ASKER, ask).is_err());
    }
    for op in [
        question(|d| d.points[0].no.does = "  ".into()),
        question(|d| d.points[0].yes.does.clear()),
        question(|d| d.points[0].why.clear()),
        question(|d| d.points.push(d.points[0].clone())),
    ] {
        assert!(answer(&chain, ASKER, op).is_err());
    }
    let n = send(&chain, question(|_| {}));
    assert!(reasons_to(&chain, n, ORTHORY).is_empty());
    let row = panels::waiting_on(&chain, ORTHORY).remove(0);
    assert_eq!(row.text, "Open the desk an hour earlier on weekdays?");
    assert_eq!(row.link, ducklink::path(PROGRAM, &[&n.to_string()]));
    assert!(row.line.0.starts_with("Ferry\n\nToday: "));
    let yes = row.press.0.unwrap();
    assert_eq!(
        abi::decode::<Op>(&yes.op).unwrap(),
        give(n, DecisionAnswer::single(true))
    );
    assert_eq!(actions(&chain, n, ORTHORY).len(), 2);
    for op in [
        Op::Ran { n },
        Op::Decline { n },
        Op::PassOn { n, to: vec![EDDY] },
        give(n, DecisionAnswer::Points { yes: vec![1] }),
        give(n, DecisionAnswer::Points { yes: vec![0, 0] }),
    ] {
        assert!(answer(&chain, ORTHORY, op).is_err());
    }
    let clear = abi::decode::<Op>(&row.clears.0.unwrap().op).unwrap();
    assert!(answer(&chain, STRANGER, clear.clone()).is_err());
    answer(&chain, ORTHORY, clear).unwrap();
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Cleared)]);
    assert_eq!(status(&chain, n).unwrap().0, "Cleared");
    assert!(answer(&chain, ORTHORY, give(n, DecisionAnswer::single(true))).is_err());
    assert!(answer(&chain, ASKER, question(|d| d.instead_of = Some(n))).is_err());
}

#[test]
fn an_irreversible_yes_or_several_points_need_the_screen() {
    for several in [false, true] {
        let chain = desk();
        let n = send(
            &chain,
            question(|d| {
                if several {
                    d.points[0].asks = Some("Open earlier?".into());
                    let mut another = d.points[0].clone();
                    another.asks = Some("On Saturdays too?".into());
                    d.points.push(another);
                } else {
                    d.points[0].undo = Undo::Cannot {
                        why: "The money will already be paid.".into(),
                    };
                    assert_eq!(d.points[0].initial(), None);
                }
            }),
        );
        assert!(actions(&chain, n, ORTHORY).is_empty());
        assert!(panels::waiting_on(&chain, ORTHORY)[0].press.0.is_none());
        answer(&chain, ORTHORY, give(n, DecisionAnswer::single(true))).unwrap();
        assert_eq!(
            answered(&chain, n),
            [(ORTHORY, Answered::Decided { yes: vec![0] })]
        );
    }
}

#[test]
fn a_task_is_one_question_even_through_another_link_and_old_words_never_answer_new_ones() {
    let chain = desk();
    let mut first = question(|_| {});
    let Op::AskDecision { signers, .. } = &mut first else {
        unreachable!()
    };
    signers.push(EDDY);
    let n = send(&chain, first);
    let another = question(|d| d.about.push_str("/4"));
    assert!(answer(&chain, STRANGER, another).is_err());
    let mut next = question(|d| d.instead_of = Some(n));
    assert!(
        answer(&chain, ASKER, next.clone()).is_err(),
        "eddy would disappear"
    );
    let Op::AskDecision { signers, .. } = &mut next else {
        unreachable!()
    };
    signers.push(EDDY);
    assert!(answer(&chain, STRANGER, next.clone()).is_err());
    let newer = send(&chain, next);
    assert_eq!(announced::end(&chain, &n.to_string()), Some(WaitEnd::Comes));
    assert!(actions(&chain, n, ORTHORY).is_empty());
    assert!(answer(&chain, ORTHORY, give(n, DecisionAnswer::single(true))).is_err());
    answer(&chain, EDDY, give(newer, DecisionAnswer::single(false))).unwrap();
    assert_eq!(status(&chain, n).unwrap().0, "No");
    assert!(matches!(
        announced::end(&chain, &n.to_string()),
        Some(WaitEnd::Came { .. })
    ));
    assert!(waiting_for(&chain, ORTHORY).is_empty());
    assert!(answered(&chain, n).is_empty());
}

fn posted(chain: &MockChain, seq: u64, root: u64, notice: bool) {
    posted_in(chain, CHAT, "minutes", seq, Some(root), notice);
}

#[test]
fn a_reply_after_a_rename_links_the_place_as_it_is_now() {
    let chain = desk();
    let n = send(&chain, question(|_| {}));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    <Approvals as Program>::renamed(&ctx, CHAT, "other/rooms").unwrap();
    posted_in(&chain, "other/rooms", "minutes", 43, Some(42), false);
    let replies = answered(&chain, n);
    let [(ORTHORY, Answered::Said { at })] = replies.as_slice() else {
        panic!("reply expected")
    };
    assert!(at.ends_with("/%40other/rooms/room/minutes/43"), "{at}");
}

fn posted_in(
    chain: &MockChain,
    program: &str,
    room: &str,
    seq: u64,
    thread: Option<u64>,
    notice: bool,
) {
    let resource = Resource::new(program, "room", room);
    let tail = messaging_trait::link::path(&Address::of(resource.clone()), thread);
    let parts: Vec<_> = tail.iter().map(String::as_str).collect();
    let address = ducklink::path(&MockHost::role(messaging_trait::NAME), &parts).unwrap();
    let event = abi::encode(&messaging_trait::Posted {
        resource,
        seq,
        message_id: String::new(),
        author: Principal::Account(ORTHORY),
        thread,
        mentions: vec![],
        notice,
    });
    let op = subscriber_trait::Op::Heard(subscriber_trait::Announcement {
        n: 1,
        addresses: vec![address],
        kind: messaging_trait::POSTED_KIND.into(),
        by: Some(ORTHORY),
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: vec![],
        event,
    });
    chain
        .submit(
            Origin::Program(subscriptions::PROGRAM.into()),
            PROGRAM,
            &Sealed::of::<subscriber_trait::Op>(&op),
        )
        .unwrap();
}

#[test]
fn only_one_question_and_a_later_reply_in_its_thread_end_the_wait() {
    let chain = desk();
    let one = send(&chain, question(|_| {}));
    posted(&chain, 42, 42, false);
    posted(&chain, 43, 41, false);
    posted(&chain, 43, 42, true);
    assert!(answered(&chain, one).is_empty());
    let two = send(&chain, question(|d| d.about = d.about.replace("/7", "/8")));
    posted(&chain, 43, 42, false);
    assert_eq!(waiting_for(&chain, ORTHORY).len(), 2);
    let at = |seq| Op::AnsweredAt {
        n: one,
        at: format!("{POST}/{seq}"),
    };
    for seq in [42, 44, 45] {
        assert!(answer(&chain, ASKER, at(seq)).is_err());
    }
    assert!(answer(&chain, STRANGER, at(43)).is_err());
    answer(&chain, ASKER, at(43)).unwrap();
    assert_eq!(
        answered(&chain, one),
        [(
            ORTHORY,
            Answered::Said {
                at: format!("{POST}/43")
            }
        )]
    );
    posted(&chain, 46, 42, false);
    assert!(
        matches!(answered(&chain,two).as_slice(),[(ORTHORY,Answered::Said{at})] if at.ends_with("/46"))
    );
    let next = send(&chain, question(|d| d.instead_of = Some(one)));
    assert!(matches!(
        announced::end(&chain, &one.to_string()),
        Some(WaitEnd::Came { .. })
    ));
    assert_eq!(
        announced::end(&chain, &next.to_string()),
        Some(WaitEnd::Comes)
    );
}

fn from(link: &str) -> Op {
    let mut ask = question(|d| d.about = link.into());
    let Op::AskDecision { from, .. } = &mut ask else {
        unreachable!()
    };
    *from = link.into();
    ask
}

#[test]
fn a_decision_comes_from_a_direct_room_its_asker_is_in_and_a_reply_there_answers_it() {
    let chain = desk();
    let post = format!("{DIRECT}/42");
    assert!(answer(&chain, STRANGER, from(&post)).is_err());
    let encrypted = answer(&chain, ASKER, from(&format!("{ENCRYPTED}/42"))).unwrap_err();
    assert!(
        encrypted.message.contains("encrypted conversation"),
        "{encrypted:?}"
    );
    let n = send(&chain, from(&post));
    let at = format!("{DIRECT}/43");
    let unseen = answer(&chain, ASKER, Op::AnsweredAt { n, at }).unwrap_err();
    assert!(
        unseen.message.contains("only its readers read"),
        "{unseen:?}"
    );
    posted_in(&chain, CHAT, "dm-15-21", 43, None, false);
    assert!(answered(&chain, n).is_empty());
    posted_in(&chain, CHAT, "dm-15-21", 44, Some(42), false);
    let replies = answered(&chain, n);
    assert!(
        matches!(replies.as_slice(), [(ORTHORY, Answered::Said { at })] if at.ends_with("/room/dm-15-21/44")),
        "{replies:?}"
    );
}

#[test]
fn the_card_for_a_press_from_now_names_the_question_and_the_button() {
    let chain = desk();
    let n = send(&chain, question(|_| {}));
    let press = panels::waiting_on(&chain, ORTHORY)
        .remove(0)
        .press
        .0
        .unwrap();
    let card = crate::describe(&abi::decode::<Op>(&press.op).unwrap());
    // The app calls each thing the card names by what that program's link labels say of it.
    let paths = card.fields.into_iter().map(|field| match field.value {
        describe::Value::Item { program, path, .. } if program == PROGRAM => path,
        other => panic!("the card shows {} as {other:?}", field.label),
    });
    let named = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: paths.collect(),
        page: PageRequest::first(2),
    });
    let Reply::LinkPreviews(named) = chain.query(PROGRAM, &named).unwrap() else {
        panic!("labels")
    };
    let names = named.items.into_iter().map(|(_, name)| name.unwrap());
    assert_eq!(
        names.collect::<Vec<_>>(),
        [
            format!("Decision {n}: Open the desk an hour earlier on weekdays?"),
            press.says,
        ]
    );
}
