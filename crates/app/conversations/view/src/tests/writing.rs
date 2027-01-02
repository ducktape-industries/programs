//! A post goes to conversations at the open conversation's address, a reply at its thread's.
use super::*;
use crate::composer::{Send, Target};
use crate::quoting::Quoting;

fn holds(node: &view::wire::Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn reading_order(node: &view::wire::Node, out: &mut Vec<String>) {
    match node {
        view::wire::Node::RichText { text, .. } => out.push(text.clone()),
        view::wire::Node::Text(view::wire::TextNode { content, .. }) => out.push(content.clone()),
        _ => {
            out.extend(node.key().map(str::to_owned));
            for child in node.children() {
                reading_order(child, out);
            }
        }
    }
}

fn comes_before(cx: &TestAppContext, first: &str, then: &str) -> bool {
    let mut order = Vec::new();
    reading_order(cx.root(), &mut order);
    let at = |said: &str| order.iter().position(|seen| seen == said);
    matches!((at(first), at(then)), (Some(first), Some(then)) if first < then)
}

fn post(cx: &mut TestAppContext, view: &Entity<Conversation>, thread: Option<u64>, body: &str) {
    post_at(cx, view, &place(), thread, body);
}

pub(super) fn post_at(
    cx: &mut TestAppContext,
    view: &Entity<Conversation>,
    channel: &str,
    thread: Option<u64>,
    body: &str,
) {
    let send = Send {
        body: body.into(),
        quote: None,
        to_channel: false,
        over: None,
    };
    cx.update(view, |chat, _, cx| {
        let target = Target::Post {
            channel: channel.to_owned(),
            thread,
        };
        chat.drafts.entry(&target.key(), cx);
        cx.notify();
        chat.post_now(target, send, cx);
    });
    cx.run_until_parked();
}

fn every_kind_of_place() -> [Address; 2] {
    [at(), Address::of(chat::room("general"))]
}

fn places_on_each_device() -> Vec<(Address, bool)> {
    let on_each = |at: Address| [(at.clone(), false), (at, true)];
    every_kind_of_place()
        .into_iter()
        .flat_map(on_each)
        .collect()
}

pub(super) fn opened_at(at: &Address) -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = at.root_key();
    }
    let (mut cx, view, talk) = open_on(talk, |_| {});
    let route = conversations::link::path(at, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view, talk)
}

#[test]
fn a_post_lands_at_the_conversation_and_a_reply_in_its_thread() {
    let (mut cx, view, talk) = opened();
    post(&mut cx, &view, None, "to the block");
    post(&mut cx, &view, Some(2), "to the thread");
    let posted = talk.posted.borrow();
    let ats: Vec<Address> = posted
        .iter()
        .filter_map(|op| match op {
            conversations::Op::Post { at, .. } => Some(at.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        ats,
        [at(), crate::place::in_thread(&place(), Some(2))],
        "each post names its place, a reply its root's thread"
    );
}

#[test]
fn a_messages_edit_policy_is_asked_of_conversations_which_keeps_its_id() {
    let (_cx, view, _) = opened();
    let item = view.read(|chat| chat.message_item(crate::Pane::Timeline, 1));
    let program = item.map(|item| item.program);
    assert_eq!(program.as_deref(), Some(conversations::PROGRAM));
}

#[test]
fn retry_and_discard_address_exactly_one_failed_post_not_the_current_draft() {
    for (at, phone) in places_on_each_device() {
        let (mut cx, view, talk) = opened_at(&at);
        cx.simulate_touch(phone);
        let calls = talk.posted.clone();
        cx.host()
            .handle::<Submit<conversations::Conversations>>(move |op| {
                calls.borrow_mut().push(op);
                Err(Error::new(
                    view::methods::refusal::SESSION_LOCKED,
                    "Unlock the key",
                ))
            });
        post_at(&mut cx, &view, &at.place_key(), None, "same");
        post_at(&mut cx, &view, &at.place_key(), None, "same");
        let key = format!("draft-{}/editor", at.place_key());
        cx.simulate_input(&key, "later");
        assert!(cx.has_text("Not sent"));
        let [first, second] = waiting_ids(&view).try_into().expect("two posts wait");
        let header = cx.find(&format!("chat-message-{second}-header"));
        assert!(
            header.is_some_and(|header| holds(header, &format!("delivery-{second}-retry"))),
            "a failed post heads its run and offers its controls beside its time"
        );
        assert!(cx.find(&format!("delivery-{first}-sending")).is_none());
        cx.simulate_click(&format!("delivery-{first}-retry"));
        cx.run_until_parked();
        cx.simulate_click(&format!("delivery-{second}-discard"));
        cx.run_until_parked();
        assert_eq!(cx.field_text(&key).as_deref(), Some("later"));
        assert!(cx.find(&format!("delivery-{second}-retry")).is_none());
        let calls = talk.posted.borrow();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0], calls[2]);
        assert_ne!(calls[1], calls[2]);
    }
}

#[test]
fn a_post_being_sent_shows_three_dots_until_its_row_settles() {
    for (at, phone) in places_on_each_device() {
        let (mut cx, view, talk) = opened_at(&at);
        cx.simulate_touch(phone);
        post_at(&mut cx, &view, &at.place_key(), None, "on its way");
        let post = waiting_id(&view);
        let sending = format!("delivery-{post}-sending");
        assert!(cx.find(&sending).is_some());
        assert!(
            comes_before(&cx, &sending, "on its way"),
            "the mark sits beside the post, never under it"
        );
        let mut registered = row(4, 7, "on its way");
        registered.message_id = post;
        registered.root_key = at.root_key();
        talk.rows.borrow_mut().push(registered);
        moved(&mut cx);
        assert!(cx.find(&sending).is_none());
    }
}

#[test]
fn disconnected_or_predicted_does_not_offer_retry_and_only_a_matching_row_settles() {
    for at in every_kind_of_place() {
        an_unconfirmed_post_settles_only_on_its_own_row(&at);
    }
}

fn an_unconfirmed_post_settles_only_on_its_own_row(at: &Address) {
    let (mut cx, view, talk) = opened_at(at);
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| {
            Ok(view::methods::Submitted::Refused {
                frame: [1; 32],
                until: 1,
                refusal: Error::new("denied", "No"),
            })
        });
    post_at(&mut cx, &view, &at.place_key(), None, "unknown");
    let post = waiting_id(&view);
    let [sending, retry] = ["sending", "retry"].map(|part| format!("delivery-{post}-{part}"));
    assert!(cx.find(&sending).is_some());
    let mut offline = session();
    offline.connected = false;
    cx.host().stream::<HostSession>().send(offline);
    cx.run_until_parked();
    assert!(cx.find(&retry).is_none());
    let mut different = session();
    different.signer = "other".into();
    cx.host().stream::<HostSession>().send(different);
    cx.run_until_parked();
    assert!(!cx.has_text("unknown"));
    cx.host().stream::<HostSession>().send(session());
    cx.run_until_parked();
    assert!(cx.find(&sending).is_some());
    let mut registered = row(4, 7, "unknown");
    registered.message_id = post;
    registered.root_key = at.root_key();
    talk.rows.borrow_mut().push(registered);
    moved(&mut cx);
    assert!(cx.find(&sending).is_none());
    assert!(cx.find(&retry).is_none());
}

#[test]
fn a_restored_held_call_uses_the_original_ordered_blocks_and_only_its_own_outcome() {
    use crate::composer::Upload;
    use crate::delivery::{Control, Stage};
    use view::methods::{Held, HeldEnd, Picked, Submitted};
    let (mut cx, view, talk) = opened();
    let target = Target::Post {
        channel: place(),
        thread: Some(2),
    };
    let key = target.key();
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.entry(&key, cx);
        let file = conversations::message::Attachment {
            path: "/m/proof.pdf".into(),
            snapshot: [8; 32],
            name: "proof.pdf".into(),
            size: 5,
            content_type: "application/pdf".into(),
        };
        draft.attach(
            Picked {
                file: 4,
                name: file.name.clone(),
                size: file.size,
            },
            None,
        );
        draft.attachments[0].upload = Upload::Landed(file);
        draft.message_id = Some("m".into());
        drop(draft);
        chat.post_now(
            target.clone(),
            Send {
                body: "hello <@8>".into(),
                quote: Some(Quoting::Whole("quoted".into())),
                to_channel: true,
                over: None,
            },
            cx,
        );
    });
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.waiting[0].stage = Stage::Direct(None);
        let bytes = serde_json::to_vec(&*draft).unwrap();
        *draft = serde_json::from_slice(&bytes).unwrap();
        draft.adopt_in_flight();
        let post = &draft.waiting[0];
        let call = post.call.clone().unwrap();
        let attempt = post.attempt();
        drop(draft);
        chat.project(cx);
        let mut other = session();
        other.signer = "other".into();
        chat.session_changed(other, cx);
        assert!(chat.waiting_rows(&place()).is_empty());
        chat.deliveries_held(
            Some(&Held::Now {
                holding: vec![call.clone()],
                ended: vec![],
            }),
            cx,
        );
        chat.control_send(&attempt, Control::Retry, cx);
        assert_eq!(chat.drafts.get(&key).unwrap().waiting[0].stage, Stage::Held);
        let end = Held::Ended(HeldEnd {
            call,
            answer: Ok(Submitted::Refused {
                frame: [7; 32],
                until: 8,
                refusal: Error::new("denied", "No"),
            }),
        });
        chat.deliveries_held(Some(&end), cx);
        assert!(matches!(
            chat.drafts.get(&key).unwrap().waiting[0].stage,
            Stage::Failed(_)
        ));
        assert!(chat.waiting_rows(&place()).is_empty());
        chat.session_changed(session(), cx);
        assert_eq!(chat.waiting_rows(&place()).len(), 1);
        chat.control_send(&attempt, Control::Retry, cx);
        chat.control_send(&attempt, Control::Retry, cx);
        chat.deliveries_held(Some(&end), cx);
        chat.control_send(&attempt, Control::Discard, cx);
    });
    cx.run_until_parked();
    let calls = talk.posted.borrow();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], calls[1]);
    assert!(
        matches!(&calls[0],conversations::Op::Post{message_id,blocks,in_timeline:true,..} if message_id=="m" && matches!(blocks.last(),Some(conversations::Block::Attachment(file)) if file.snapshot==[8;32]))
    );
    view.read(|chat| {
        assert_eq!(
            chat.drafts.get(&key).unwrap().waiting[0].stage,
            Stage::Registered
        )
    });
}

#[test]
fn failed_upload_waits_for_the_person_and_does_not_sweep_in_the_new_draft() {
    use crate::composer::Upload;
    let (mut cx, view, talk) = opened();
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    let key = target.key();
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.attach(
            view::methods::Picked {
                file: 12,
                name: "cover.pdf".into(),
                size: 5,
            },
            None,
        );
        drop(draft);
        chat.post_now(
            target.clone(),
            Send {
                body: "first".into(),
                quote: None,
                to_channel: false,
                over: None,
            },
            cx,
        );
    });
    cx.run_until_parked();
    let post = waiting_id(&view);
    let [sending, retry] = ["sending", "retry"].map(|part| format!("delivery-{post}-{part}"));
    assert!(comes_before(&cx, &sending, "first"));
    assert!(cx.find(&sending).is_some());
    cx.simulate_input(&format!("{key}/editor"), "new text");
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        let file = &mut draft.waiting[0].files[0];
        file.open = Some(Upload::Failed("lost".into()));
        file.file = None;
        drop(draft);
        chat.advance(&target, cx);
    });
    cx.run_until_parked();
    assert!(cx.has_text("Attach cover.pdf again"));
    assert!(cx.find(&retry).is_none());
    assert!(talk.posted.borrow().is_empty());
    assert_eq!(
        cx.field_text(&format!("{key}/editor")).as_deref(),
        Some("new text")
    );
}

#[test]
fn a_post_nothing_can_tell_of_any_more_is_sent_again_under_its_own_id() {
    let (mut cx, view, talk) = opened();
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| Err(Error::new("failed", "cut off")));
    cx.update(&view, |chat, _, _| {
        chat.outbox = crate::delivery::Outbox::Once
    });
    post(&mut cx, &view, None, "lost on the way");
    let row = |view: &Entity<Conversation>| {
        view.read(|chat| {
            chat.drafts.values().find_map(|draft| {
                let post = draft.waiting.first()?;
                Some((post.message_id.clone(), post.stage.clone()))
            })
        })
    };
    let (id, stage) = row(&view).expect("the post stays in the list");
    assert_eq!(stage, crate::delivery::Stage::Lost);
    assert!(cx.has_text(&crate::words::NOT_CONFIRMED));
    let sent = talk.posted.clone();
    cx.host()
        .handle::<Submit<conversations::Conversations>>(move |op| {
            sent.borrow_mut().push(op);
            Ok(view::methods::Submitted::InDoubt {
                frame: [1; 32],
                until: 8,
            })
        });
    cx.simulate_click(&format!("delivery-{}-retry", waiting_id(&view)));
    cx.run_until_parked();
    let again: Vec<Option<String>> = (talk.posted.borrow().iter())
        .map(|op| match op {
            conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(again, [id], "one post, under the id the lost one carried");
}

#[test]
fn a_lost_reply_offers_another_attempt_once_nothing_holds_or_signs_it() {
    for (once, foreign, expected) in [
        (false, false, false),
        (true, true, true),
        (true, false, true),
    ] {
        let (mut cx, view, _) = opened();
        cx.host().handle::<view::methods::ChainStatus>(|()| {
            Ok(view::methods::NodeStatus {
                chain_id: session().chain_id,
                height: 9,
                ..Default::default()
            })
        });
        cx.host().handle::<Ask<Identity>>(move |query| match query {
            identity::Query::Get { number } => {
                let mut owner = person(number, "writer");
                if foreign {
                    owner.control = identity::Control::Foreign {
                        link: 1,
                        account: 7,
                    };
                }
                Ok(identity::Reply::Account(Some(owner)))
            }
            query => in_the_roster(&[person(7, "eddy")], query),
        });
        cx.host()
            .handle::<Submit<conversations::Conversations>>(|_| {
                Ok(view::methods::Submitted::InDoubt {
                    frame: [1; 32],
                    until: 8,
                })
            });
        if once {
            cx.update(&view, |chat, _, _| {
                chat.outbox = crate::delivery::Outbox::Once
            });
        }
        post(&mut cx, &view, None, "a signature");
        let retry = format!("delivery-{}-retry", waiting_id(&view));
        assert_eq!(cx.find(&retry).is_some(), expected);
    }
}

#[test]
fn an_id_refusal_belongs_to_the_files_that_asked_not_an_earlier_commit() {
    use crate::composer::Upload;
    use crate::composer::attachments::Sealing;
    let (mut cx, view, talk) = opened();
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    let key = target.key();
    let pick = |file| view::methods::Picked {
        file,
        name: "cover.pdf".into(),
        size: 5,
    };
    cx.host()
        .refuse::<view::methods::HostRandom>("failed", "No ID");
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.attach(pick(1), None);
        draft.message_id = Some("first".into());
        drop(draft);
        chat.post_now(
            target.clone(),
            Send {
                body: "earlier".into(),
                quote: None,
                to_channel: false,
                over: None,
            },
            cx,
        );
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.waiting[0].files[0].open = Some(Upload::Committing);
        draft.attach(pick(2), None);
        let copy = conversations::SealedFile {
            key: [7; 32],
            chunks: vec![[9; 32]],
            meta: Default::default(),
        };
        let staged = &mut draft.attachments[0];
        staged.upload = Upload::Held(copy.chunks.clone());
        staged.sealing = Sealing::Done(copy.into());
        drop(draft);
        chat.advance(&target, cx);
    });
    cx.run_until_parked();
    view.read(|chat| {
        let draft = &chat.drafts.get(&key).unwrap();
        assert_eq!(draft.waiting[0].files[0].open, Some(Upload::Committing));
        assert!(draft.attachments[0].failed().is_some());
    });
    assert!(talk.posted.borrow().is_empty());
}

#[test]
fn replacement_needs_its_own_file_object_even_when_the_path_exists() {
    use crate::composer::Upload;
    use view::methods::{FilePick, Picked, Submitted};
    let (mut cx, view, talk) = opened();
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    let key = target.key();
    let pick = || Picked {
        file: 1,
        name: "cover.pdf".into(),
        size: 0,
    };
    cx.host().handle::<FilePick>(move |_| Ok(vec![pick()]));
    cx.host().handle::<Submit<files_trait::Asked>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [4; 32],
            until: 8,
        })
    });
    cx.host().handle::<Ask<files_trait::Asked>>(|query| {
        Ok(match query {
            files_trait::Query::Stat { path, .. } => {
                files_trait::Reply::Stood(files_trait::Stood {
                    snapshot: Some(files_trait::Snapshot::named(files_trait::BlobId::Sha256(
                        [5; 32],
                    ))),
                    entry: Some(files_trait::EntryInfo {
                        path,
                        node: files_trait::Node::File {
                            file: files_trait::BlobId::Sha256([6; 32]),
                            size: 3,
                            exec: false,
                        },
                        meta: Default::default(),
                    }),
                })
            }
            files_trait::Query::Held { .. } => files_trait::Reply::Held(Some(files_trait::Held {
                size: 3,
                meta: Default::default(),
                sealed: false,
                pieces: Vec::new(),
            })),
            query => panic!("unexpected files query: {query:?}"),
        })
    });
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.attach(pick(), None);
        draft.message_id = Some("first".into());
        draft.attachments[0].upload = Upload::Failed("lost".into());
        draft.attachments[0].file = None;
        drop(draft);
        chat.post_now(
            target.clone(),
            Send {
                body: "earlier".into(),
                quote: None,
                to_channel: false,
                over: None,
            },
            cx,
        );
    });
    cx.run_until_parked();
    for press in ["delivery-first-attach", "delivery-first-retry"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
    let asked = cx.host().requests::<Ask<files_trait::Asked>>();
    let compared = |query: &&files_trait::Query| matches!(query, files_trait::Query::Held { .. });
    assert_eq!(asked.iter().filter(compared).count(), 1);
    view.read(|chat| {
        let delivery = &chat.drafts.get(&key).unwrap().waiting[0];
        assert_ne!(delivery.files[0].id, 1);
        assert!(delivery.files[0].landed().is_none());
    });
    assert!(cx.find("delivery-first-retry").is_none());
    assert!(talk.posted.borrow().is_empty());
}

#[test]
fn a_failed_upload_keeps_how_far_it_got() {
    use crate::composer::Upload;
    let (mut cx, view, _) = opened();
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    let key = target.key();
    cx.update(&view, |chat, _, cx| {
        let mut draft = chat.drafts.get_mut(&key).unwrap();
        draft.attach(
            view::methods::Picked {
                file: 12,
                name: "photo.png".into(),
                size: 50,
            },
            None,
        );
        let file = &mut draft.attachments[0];
        file.upload = Upload::Putting { sent: 31 };
        let far = file.progress();
        file.fail("the node went away".into());
        assert_eq!(file.failed(), Some("the node went away"));
        assert_eq!(file.progress(), far, "the bar stops where it was");
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("the node went away"), "{:?}", cx.texts());
}

#[test]
fn a_post_that_told_no_one_says_so_in_the_room() {
    let (mut cx, view, talk) = opened();
    talk.refused.borrow_mut().push(conversations::Refused {
        program: "ducktape-industries/attribution".into(),
        files: Vec::new(),
        why: "it takes no notice".into(),
    });
    post(&mut cx, &view, None, "hi <@8>");
    let mut registered = row(4, 7, "hi <@8>");
    registered.message_id = waiting_id(&view);
    talk.rows.borrow_mut().push(registered);
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("No one was told of this message: it takes no notice"));
}

#[test]
fn a_deleted_messages_files_are_left_to_conversations_and_one_still_there_is_named() {
    let (mut cx, view, talk) = opened();
    cx.host().never::<Submit<files_trait::Asked>>();
    talk.refused.borrow_mut().push(conversations::Refused {
        program: files::PROGRAM.into(),
        files: vec!["/chat/at/m1/cover.pdf".into()],
        why: "the folder keeps a write list".into(),
    });
    cx.update(&view, |chat, window, cx| {
        chat.open_menu(
            crate::Pane::Timeline,
            1,
            crate::Mode::Delete,
            crate::Spot::Keys,
            window,
            cx,
        );
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_slide_to(crate::CONFIRM_DELETE);
    cx.run_until_parked();
    let deleted = conversations::Op::Delete {
        resource: at().resource,
        seq: 1,
    };
    assert_eq!(*talk.posted.borrow(), [deleted]);
    assert!(cx.has_text("cover.pdf is still in Files: the folder keeps a write list"));
}
