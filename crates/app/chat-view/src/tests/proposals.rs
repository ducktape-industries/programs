//! A message that proposes an op: its card reads the op by its program's schema and words, Approve
//! sends it as the reader the message mentions and posts the outcome in its thread, Decline posts
//! Declined, and the thread's outcome lines say who answered.
use super::*;
use conversations::message::{Attachment, Mark};
use view::methods::{
    BlobGet, BlobSection, Description, Field, ProgramDescribe, Sectioned, Submitted, Value,
};

const SNAPSHOT: [u8; 32] = [5; 32];
const OBJECT: [u8; 32] = [6; 32];
const CHUNK: [u8; 32] = [9; 32];
const CODE: [u8; 32] = [41; 32];
const VALSET_CODE: [u8; 32] = [42; 32];
const APPROVE: &str = "chat-message-m3-proposal-approve";
const DECLINE: &str = "chat-message-m3-proposal-decline";
const POST: &str = "chat-message-m3-proposal-post";
const ARCHIVE: &str = r#"{"program":"chat","op":{"set_channel_archived":{"channel_id":"design","archived":true}},"why":"the design room is done"}"#;
const VOTE: &str = r#"{"role":"chat","op":{"set_channel_archived":{"channel_id":"design","archived":true}},"why":"the design room is done"}"#;

fn archive_op() -> Op {
    Op::SetChannelArchived {
        channel_id: "design".into(),
        archived: true,
    }
}

fn roles() -> abi::Roles {
    let filled = [(abi::role::VALIDATORS, "valset"), ("chat", "chat")];
    abi::Roles::declared(filled).unwrap()
}

type Replies = Rc<RefCell<Vec<MsgRow>>>;

fn proposal_row(to: u64, text: &str, replies: u64) -> MsgRow {
    let blocks = vec![
        conversations::Block::Paragraph(vec![
            conversations::Span {
                text: format!("@{to}"),
                marks: vec![Mark::Mention(Principal::Account(to))],
            },
            conversations::Span::plain(" archive #design?"),
        ]),
        conversations::Block::Attachment(Attachment {
            path: "/shared/proposals/8/archive.json".into(),
            snapshot: SNAPSHOT,
            name: "archive.json".into(),
            size: text.len() as u64,
            content_type: crate::proposals::OP_FILE.into(),
        }),
    ];
    MsgRow {
        text: conversations::plain_text(&blocks),
        blocks,
        reply_count: replies,
        ..row(3, 8, "")
    }
}

fn reply(seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        thread: Some(3),
        ..row(seq, author, text)
    }
}

fn serve(cx: &mut TestAppContext, text: &'static str, to: u64, replies: Replies, describes: bool) {
    serve_in(cx, text, to, replies, describes, false);
}

fn serve_in(
    cx: &mut TestAppContext,
    text: &'static str,
    to: u64,
    replies: Replies,
    describes: bool,
    in_a_thread: bool,
) {
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host().handle::<Ask<programs::Programs>>(|query| {
        let name = match query {
            programs::Query::Program(name) => name,
            programs::Query::Roles => return Ok(programs::Reply::Roles(roles())),
            _ => panic!("program lookup"),
        };
        let code = match name.as_str() {
            "valset" => VALSET_CODE,
            _ => CODE,
        };
        Ok(programs::Reply::Program {
            height: 1,
            entry: Some(programs::Entry {
                code: abi::BlobId::Sha256(code),
                program: name,
                params: vec![],
            }),
        })
    });
    let schema = borsh::to_vec(&::program::schema::interface::<::chat::Chat>()).unwrap();
    let valset = borsh::to_vec(&::program::schema::interface::<::valset::Valset>()).unwrap();
    let named = |digest: [u8; 32]| format!("sha256:{}", abi::hex(&digest[..]));
    let (object_id, chunk_id, valset_id) = (named(OBJECT), named(CHUNK), named(VALSET_CODE));
    cx.host().handle::<BlobGet>(move |id| {
        let object = files::FileObj {
            size: text.len() as u64,
            chunks: vec![files::BlobId::Sha256(CHUNK)],
            meta: Default::default(),
        };
        Ok(match id {
            id if id == object_id => Some(abi::encode(&object)),
            id if id == chunk_id => Some(text.as_bytes().to_vec()),
            _ => None,
        })
    });
    cx.host().handle::<BlobSection>(move |ask| {
        let section = match ask.id == valset_id {
            true => valset.clone(),
            false => schema.clone(),
        };
        Ok(Some(Sectioned {
            section: Some(section),
        }))
    });
    let archive = abi::encode(&archive_op());
    cx.host()
        .handle::<ProgramDescribe>(move |(program, bytes)| {
            let known = describes && program == "chat" && bytes == archive;
            Ok(known.then(|| Description {
                title: format!("Archive #design on {program}"),
                fields: vec![Field {
                    label: "Archived by".into(),
                    value: Value::Account(7),
                }],
            }))
        });
    let rest = rooms_alone(move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::Roots { .. }) => {
                let answered = replies.borrow().len() as u64;
                let roots = match in_a_thread {
                    true => vec![MsgRow {
                        reply_count: answered + 1,
                        ..row(1, 7, "hello")
                    }],
                    false => vec![row(1, 7, "hello"), proposal_row(to, text, answered)],
                };
                Answer::Talk(conversations::Reply::Roots(page(roots)))
            }
            Asked::Talk(conversations::Query::Thread { .. }) => {
                let proposal = MsgRow {
                    thread: Some(1),
                    ..proposal_row(to, text, 0)
                };
                let proposed = in_a_thread.then_some(proposal);
                let replies: Vec<MsgRow> = proposed
                    .into_iter()
                    .chain(replies.borrow().clone())
                    .collect();
                Answer::Talk(conversations::Reply::Thread {
                    root: None,
                    replies: page(replies),
                })
            }
            Asked::Talk(conversations::Query::Attached { .. }) => Answer::Talk(
                conversations::Reply::Attached(Some(files::BlobId::Sha256(OBJECT))),
            ),
            query => chat_reply(query),
        })
    });
    answer_both(&cx.host(), rest);
    landed(cx);
}

fn landed(cx: &mut TestAppContext) {
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
}

fn proposed(text: &'static str, to: u64, touch: bool) -> TestAppContext {
    let (mut cx, _view) = opened();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    }
    serve(&mut cx, text, to, Rc::default(), true);
    cx
}

fn shows(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

fn outcomes_in(cx: &TestAppContext, root: u64) -> Vec<Vec<conversations::Block>> {
    let posted = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let thread = crate::place::in_thread("general", Some(root));
    posted
        .iter()
        .filter_map(|op| match op {
            conversations::Op::Post { at, blocks, .. } if *at == thread => Some(blocks.clone()),
            _ => None,
        })
        .collect()
}

fn said(blocks: &[conversations::Block]) -> String {
    crate::proposals::first_said(blocks).unwrap_or_default()
}

fn quotes_and_tags(blocks: &[conversations::Block]) -> (Vec<String>, Vec<u64>) {
    let mut quoted = Vec::new();
    let mut tagged = Vec::new();
    for block in blocks {
        let is_quote = matches!(block, conversations::Block::Quote(_));
        for span in block.spans() {
            for mark in &span.marks {
                match mark {
                    Mark::Link(link) if is_quote => quoted.push(link.clone()),
                    Mark::Mention(Principal::Account(account)) => tagged.push(*account),
                    _ => {}
                }
            }
        }
    }
    (quoted, tagged)
}

fn in_thread(cx: &TestAppContext) -> Vec<String> {
    outcomes_in(cx, 3)
        .iter()
        .map(|blocks| said(blocks))
        .collect()
}

fn archived(cx: &TestAppContext) -> usize {
    let sent = cx.host().requests::<Submit<::chat::Chat>>();
    sent.iter()
        .filter(|op| {
            matches!(op, Op::SetChannelArchived { channel_id, archived: true } if channel_id == "design")
        })
        .count()
}

#[test]
fn the_reader_it_mentions_reads_the_op_in_its_programs_words_with_who_signs_and_who_asked() {
    for touch in [false, true] {
        let cx = proposed(ARCHIVE, 7, touch);
        assert!(shows(&cx, "Archive #design on chat"), "{:?}", cx.texts());
        assert!(shows(&cx, "Archived by"), "{:?}", cx.texts());
        assert!(shows(&cx, "Signed as you"), "{:?}", cx.texts());
        assert!(shows(&cx, "the design room is done"), "{:?}", cx.texts());
        assert!(cx.find(APPROVE).is_some(), "touch {touch}");
        assert!(cx.find(DECLINE).is_some(), "touch {touch}");
    }
}

#[test]
fn the_card_stands_for_its_file_and_the_file_is_not_drawn_beside_it() {
    for touch in [false, true] {
        let cx = proposed(ARCHIVE, 7, touch);
        assert!(shows(&cx, "Archive #design on chat"), "{:?}", cx.texts());
        assert!(
            !shows(&cx, "archive.json"),
            "touch {touch}: {:?}",
            cx.texts()
        );
        assert!(
            !shows(&cx, "set_channel_archived"),
            "touch {touch}: {:?}",
            cx.texts()
        );
    }
}

#[test]
fn a_value_longer_than_the_card_may_shrink_to_it_and_wrap() {
    for touch in [false, true] {
        let cx = proposed(ARCHIVE, 7, touch);
        let mut shrinks = div().min_w(px(0.));
        assert_eq!(
            cx.style("chat-message-m3-proposal-field-0-value")
                .min_size
                .width,
            shrinks.style().min_size.width,
            "touch {touch}: a value as long as a node key widens the card past the column"
        );
    }
}

#[test]
fn approve_sends_the_op_as_the_reader_and_posts_what_it_did_in_the_thread() {
    for touch in [false, true] {
        let mut cx = proposed(ARCHIVE, 7, touch);
        cx.simulate_click(APPROVE);
        cx.run_until_parked();
        assert_eq!(archived(&cx), 1, "touch {touch}");
        let posted = in_thread(&cx);
        assert_eq!(posted.len(), 1, "{posted:?}");
        assert!(posted[0].starts_with("Approved: applied"), "{posted:?}");
        assert!(cx.find(APPROVE).is_none(), "the proposal is answered");
        assert!(cx.find(DECLINE).is_none(), "the proposal is answered");
    }
}

#[test]
fn a_proposal_naming_a_role_is_approved_as_the_validators_vote_carrying_its_op() {
    let mut cx = proposed(VOTE, 7, false);
    assert!(shows(&cx, "Archive #design on chat"), "{:?}", cx.texts());
    assert!(shows(&cx, "vote for the chat role"), "{:?}", cx.texts());
    (cx.host()).handle::<Submit<::valset::Valset>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click(APPROVE);
    cx.run_until_parked();
    let vote = ::valset::Op::Vote(::valset::Motion::Role {
        role: "chat".into(),
        op: abi::encode(&archive_op()),
    });
    let voted = cx.host().requests::<Submit<::valset::Valset>>();
    assert_eq!(voted, vec![vote]);
    assert_eq!(archived(&cx), 0);
    let posted = in_thread(&cx);
    assert!(posted[0].starts_with("Approved: applied"), "{posted:?}");
}

#[test]
fn a_role_proposal_whose_op_its_program_does_not_read_offers_no_approve() {
    let cx = proposed(
        r#"{"program":"chat","op":{"no_such_op":{}},"role":"chat","why":"x"}"#,
        7,
        false,
    );
    assert!(cx.find(APPROVE).is_none());
    assert!(cx.find(DECLINE).is_some());
}

#[test]
fn a_role_proposal_naming_another_program_than_fills_it_says_so_and_offers_no_approve() {
    let cx = proposed(
        r#"{"program":"halo","role":"chat","op":{"set_channel_archived":{"channel_id":"design","archived":true}},"why":"x"}"#,
        7,
        false,
    );
    assert!(cx.find(APPROVE).is_none());
    assert!(
        shows(&cx, "The chat role is filled by chat"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_role_no_program_fills_says_so_and_offers_no_approve() {
    let cx = proposed(r#"{"role":"nobody","op":{"x":{}},"why":"x"}"#, 7, false);
    assert!(cx.find(APPROVE).is_none());
    assert!(
        shows(&cx, "No program fills the nobody role"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_op_its_program_refuses_is_posted_with_the_programs_reason() {
    let mut cx = proposed(ARCHIVE, 7, false);
    cx.host().handle::<Submit<::chat::Chat>>(|op| {
        Ok(match op {
            Op::SetChannelArchived { .. } => Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: view::host::Error::new("not_owner", "only the room's owner archives it"),
            },
            _ => view::testing::applied(Vec::new()),
        })
    });
    cx.simulate_click(APPROVE);
    cx.run_until_parked();
    let posted = in_thread(&cx);
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert!(posted[0].starts_with("Approved: refused:"), "{posted:?}");
    assert!(posted[0].contains("owner archives it"), "{posted:?}");
}

#[test]
fn a_confirm_the_reader_cancels_sends_nothing_answers_nothing_and_says_why() {
    let mut cx = proposed(ARCHIVE, 7, false);
    cx.host().handle::<Submit<::chat::Chat>>(|op| match op {
        Op::SetChannelArchived { .. } => Err(view::host::Error::new(
            "consent_refused",
            "You did not approve it",
        )),
        _ => Ok(view::testing::applied(Vec::new())),
    });
    cx.simulate_click(APPROVE);
    cx.run_until_parked();
    assert!(in_thread(&cx).is_empty());
    assert!(shows(&cx, "You did not approve it"), "{:?}", cx.texts());
    assert!(cx.find(APPROVE).is_some(), "it can be approved again");
}

#[test]
fn decline_posts_declined_in_the_thread_and_sends_no_op() {
    for touch in [false, true] {
        let mut cx = proposed(ARCHIVE, 7, touch);
        cx.simulate_click(DECLINE);
        cx.run_until_parked();
        assert_eq!(in_thread(&cx), ["Declined"], "touch {touch}");
        assert_eq!(archived(&cx), 0);
        assert!(cx.find(APPROVE).is_none(), "the proposal is answered");
    }
}

#[test]
fn an_outcome_quotes_the_proposal_it_answers_and_tags_who_asked() {
    let mut cx = proposed(ARCHIVE, 7, false);
    cx.simulate_click(DECLINE);
    cx.run_until_parked();
    let posted = outcomes_in(&cx, 3);
    assert_eq!(posted.len(), 1, "{posted:?}");
    let (quoted, tagged) = quotes_and_tags(&posted[0]);
    let names_it = matches!(quoted.as_slice(), [link] if link.ends_with("/general/3"));
    assert!(names_it, "{quoted:?}");
    assert_eq!(tagged, [8]);
}

#[test]
fn a_proposal_in_a_thread_is_its_card_there_and_answers_in_that_thread() {
    for touch in [false, true] {
        let (mut cx, _view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        serve_in(&mut cx, ARCHIVE, 7, Rc::default(), true, true);
        cx.simulate_click("chat-message-m1-replies");
        cx.run_until_parked();
        assert!(
            shows(&cx, "Archive #design on chat"),
            "touch {touch}: {:?}",
            cx.texts()
        );
        assert!(
            !shows(&cx, "archive.json"),
            "touch {touch}: {:?}",
            cx.texts()
        );
        cx.simulate_click(APPROVE);
        cx.run_until_parked();
        assert_eq!(archived(&cx), 1, "touch {touch}");
        let posted = outcomes_in(&cx, 1);
        assert_eq!(posted.len(), 1, "touch {touch}: {posted:?}");
        assert!(
            said(&posted[0]).starts_with("Approved: applied"),
            "{posted:?}"
        );
        let (quoted, tagged) = quotes_and_tags(&posted[0]);
        let names_it = matches!(quoted.as_slice(), [link] if link.ends_with("/general/3"));
        assert!(names_it, "{quoted:?}");
        assert_eq!(tagged, [8]);
        assert!(outcomes_in(&cx, 3).is_empty(), "touch {touch}");
    }
}

#[test]
fn an_op_its_program_does_not_read_says_why_and_offers_no_approve() {
    let cx = proposed(
        r#"{"program":"chat","op":{"no_such_op":{}},"why":"x"}"#,
        7,
        false,
    );
    assert!(cx.find(APPROVE).is_none());
    assert!(cx.find(DECLINE).is_some());
    assert!(!shows(&cx, "Signed as you"), "{:?}", cx.texts());
}

#[test]
fn a_file_that_is_no_proposal_says_so_and_offers_no_approve() {
    let cx = proposed(r#"{"op":"#, 7, false);
    assert!(cx.find(APPROVE).is_none());
    assert!(shows(&cx, "The proposal is not"), "{:?}", cx.texts());
}

#[test]
fn a_reader_it_does_not_mention_sees_the_op_and_no_verbs() {
    let cx = proposed(ARCHIVE, 9, false);
    assert!(shows(&cx, "Archive #design on chat"), "{:?}", cx.texts());
    assert!(cx.find(APPROVE).is_none());
    assert!(cx.find(DECLINE).is_none());
}

#[test]
fn an_answered_proposal_shows_what_its_answer_said_and_offers_nothing() {
    let (mut cx, _view) = opened();
    let answered = reply(4, 7, "Approved: applied (frame 00)");
    serve(
        &mut cx,
        ARCHIVE,
        7,
        Rc::new(RefCell::new(vec![answered])),
        true,
    );
    assert!(cx.find(APPROVE).is_none());
    assert!(cx.find(DECLINE).is_none());
    assert!(
        shows(&cx, "Approved: applied (frame 00)"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_question_in_the_thread_leaves_the_proposal_open() {
    let (mut cx, _view) = opened();
    let asked = reply(4, 7, "what does archiving keep?");
    serve(
        &mut cx,
        ARCHIVE,
        7,
        Rc::new(RefCell::new(vec![asked])),
        true,
    );
    assert!(cx.find(APPROVE).is_some(), "{:?}", cx.texts());
    assert!(cx.find(DECLINE).is_some());
}

#[test]
fn an_outcome_that_lands_in_the_thread_answers_the_card() {
    let (mut cx, _view) = opened();
    let replies: Replies = Rc::default();
    serve(&mut cx, ARCHIVE, 7, replies.clone(), true);
    assert!(cx.find(APPROVE).is_some());
    (replies.borrow_mut()).push(reply(4, 7, "Declined"));
    landed(&mut cx);
    assert!(cx.find(APPROVE).is_none(), "{:?}", cx.texts());
    assert!(cx.find(DECLINE).is_none());
}

#[test]
fn an_op_its_program_does_not_describe_shows_its_arguments_as_its_schema_reads_them() {
    let (mut cx, _view) = opened();
    serve(&mut cx, ARCHIVE, 7, Rc::default(), false);
    assert!(
        shows(&cx, "set_channel_archived on chat"),
        "{:?}",
        cx.texts()
    );
    assert!(shows(&cx, "channel_id"), "{:?}", cx.texts());
    assert!(shows(&cx, "design"), "{:?}", cx.texts());
    assert!(cx.find(APPROVE).is_some());
}

#[test]
fn an_applied_op_whose_outcome_post_fails_holds_its_outcome_on_the_card_alone() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        serve(&mut cx, ARCHIVE, 7, Rc::default(), true);
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(|op| match op {
                conversations::Op::Post { .. } => Err(view::host::Error::new(
                    "unavailable",
                    "the node did not take the post",
                )),
                _ => Ok(view::testing::applied(Vec::new())),
            });
        cx.simulate_click(APPROVE);
        cx.run_until_parked();
        assert!(cx.find(APPROVE).is_none(), "{:?}", cx.texts());
        assert!(cx.find(DECLINE).is_none());
        assert!(shows(&cx, "Approved: applied"), "{:?}", cx.texts());
        assert!(cx.find(POST).is_some(), "{:?}", cx.texts());
        let thread_draft = crate::composer::Target::Post {
            channel: "general".into(),
            thread: Some(3),
        }
        .key();
        view.read(|chat| {
            let failed =
                (chat.drafts.get(&thread_draft)).and_then(|draft| draft.failed_send.as_ref());
            assert!(failed.is_none(), "the thread's composer holds no outcome");
        });
        cx.host()
            .handle::<Submit<::conversations::Conversations>>(|_| {
                Ok(view::testing::applied(Vec::new()))
            });
        cx.simulate_click(POST);
        cx.run_until_parked();
        assert_eq!(archived(&cx), 1, "touch {touch}");
        let posted = in_thread(&cx);
        assert_eq!(posted.len(), 2, "{posted:?}");
        let outcomes = (posted.iter()).all(|said| said.starts_with("Approved: applied"));
        assert!(outcomes, "{posted:?}");
        assert!(cx.find(POST).is_none(), "posted once more, never again");
        assert!(cx.find(APPROVE).is_none());
    }
}
