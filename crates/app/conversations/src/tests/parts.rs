//! A part of a resource is its own timeline under the resource's key: posts and threads there
//! read back at that part alone, its seqs are the resource's, and the resource's access serves it.
use super::*;

fn block(id: &str) -> Part {
    Part::new("block", id)
}

fn at_block(id: &str, thread: Option<u64>) -> Address {
    let mut anchor = vec![block(id)];
    anchor.extend(thread.map(|seq| Part::new(MESSAGE, &seq.to_string())));
    Address::at(room(GENERAL), anchor)
}

fn post(at: Address, id: &str, text: &str) -> Op {
    Op::Post {
        at,
        message_id: id.into(),
        blocks: parse_message(text),
        in_timeline: false,
    }
}

fn roots(talk: &Talk, at: Address) -> Vec<(u64, String)> {
    let reply = talk.ask(Query::Roots {
        at,
        viewer: vec![],
        page: PageRequest::every(),
    });
    let rows = match reply {
        Reply::Roots(page) => page.items,
        Reply::Thread { replies, .. } => replies.items,
        other => panic!("Roots answers a page, not {other:?}"),
    };
    rows.into_iter().map(|row| (row.seq, row.text)).collect()
}

#[test]
fn a_post_at_a_part_reads_back_at_that_part_alone() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(Address::of(room(GENERAL)), "top", "on the room"));
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    talk.ok(&CY, post(at_block("5", None), "five-again", "five again"));

    assert_eq!(
        roots(&talk, Address::of(room(GENERAL))),
        vec![(1, "on the room".into())]
    );
    assert_eq!(
        roots(&talk, at_block("5", None)),
        vec![(4, "five again".into()), (2, "on block five".into())]
    );
    assert_eq!(
        roots(&talk, at_block("6", None)),
        vec![(3, "on block six".into())]
    );
}

#[test]
fn a_resource_s_seq_names_one_message_at_whichever_part_it_sits() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    let react = Op::React {
        resource: room(GENERAL),
        seq: 2,
        emoji: "👍".into(),
        on: true,
    };
    talk.ok(&BO, react);
    let reply = talk.ask(Query::Reactors {
        resource: room(GENERAL),
        seqs: vec![1, 2],
    });
    let Reply::Reactors(reactors) = reply else {
        panic!("Reactors answers who reacted, not {reply:?}");
    };
    let chosen: Vec<(u64, String)> = (reactors.iter())
        .map(|chosen| (chosen.seq, chosen.emoji.clone()))
        .collect();
    assert_eq!(chosen, vec![(2, "👍".to_owned())]);
    talk.refused(
        &BO,
        Op::Delete {
            resource: room(GENERAL),
            seq: 2,
        },
    );
    talk.ok(
        &BO,
        Op::Delete {
            resource: room(GENERAL),
            seq: 1,
        },
    );
    assert_eq!(
        roots(&talk, at_block("6", None)),
        vec![(2, "on block six".into())]
    );
}

#[test]
fn a_reply_under_a_part_s_message_is_that_message_s_thread() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("5", Some(1)), "answer", "an answer"));

    assert_eq!(
        roots(&talk, at_block("5", Some(1))),
        vec![(2, "an answer".into())]
    );
    assert_eq!(
        roots(&talk, at_block("5", None)),
        vec![(1, "on block five".into())]
    );
}

#[test]
fn a_part_s_thread_reads_by_its_resource_and_root_seq() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    talk.ok(&BO, post(at_block("6", Some(2)), "answer", "an answer"));
    let reply = talk.ask(Query::Thread {
        resource: room(GENERAL),
        root_seq: 2,
        viewer: vec![],
        page: PageRequest::every(),
    });
    let Reply::Thread { root, replies } = reply else {
        panic!("Thread answers a thread, not {reply:?}");
    };
    assert_eq!(root.map(|row| row.text), Some("on block six".into()));
    let replies: Vec<(u64, String)> = (replies.items.into_iter())
        .map(|row| (row.seq, row.text))
        .collect();
    assert_eq!(replies, vec![(3, "an answer".into())]);
}

#[test]
fn a_message_inside_a_part_s_anchor_is_refused() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let inside = Address::at(room(GENERAL), vec![Part::new(MESSAGE, "1"), block("5")]);
    talk.refused(&BO, post(inside, "inside", "nowhere"));
}

#[test]
fn a_part_s_key_names_its_resource() {
    let key = at_block("5", Some(3)).root_key();
    assert_eq!(key, format!("{}\0block:5", room(GENERAL).key()));
    assert_eq!(Resource::of_key(&key), Some(room(GENERAL)));
    assert_eq!(at_block("5", Some(3)).thread(), Some(3));
    assert_eq!(Address::of(room(GENERAL)).root_key(), room(GENERAL).key());
}

#[test]
fn a_closed_resource_takes_no_post_at_any_part() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.archive(GENERAL, true);
    talk.refused(&BO, post(at_block("5", None), "late", "too late"));
}

#[test]
fn a_resource_s_listeners_hear_a_post_at_its_part() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(
        &CY,
        Op::Listen {
            resource: room(GENERAL),
            listening: true,
        },
    );
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    let row = crate::state::MESSAGE_IDS
        .get(&talk.reads(), &"five".to_owned())
        .unwrap()
        .unwrap();
    let stored = crate::state::stored(&talk.reads(), &row)
        .unwrap()
        .unwrap()
        .row();
    let listeners = crate::listen::listeners(&talk.reads(), &stored).unwrap();
    assert!(listeners.contains(&3));
}

fn heads(talk: &Talk) -> Vec<(Vec<Part>, u64, u64)> {
    let reply = talk.ask(Query::Parts {
        resource: room(GENERAL),
        page: PageRequest::every(),
    });
    let Reply::Parts(page) = reply else {
        panic!("Parts answers a page, not {reply:?}");
    };
    (page.items.into_iter())
        .map(|part| (part.anchor, part.count, part.head))
        .collect()
}

#[test]
fn parts_answer_each_part_s_timeline_count_and_newest_seq() {
    let mut talk = Talk::with_room(Posting::Anyone);
    assert_eq!(heads(&talk), vec![]);
    talk.ok(&BO, post(Address::of(room(GENERAL)), "top", "on the room"));
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    talk.ok(&CY, post(at_block("5", Some(2)), "answer", "an answer"));
    talk.ok(&BO, post(at_block("5", None), "five-again", "five again"));

    assert_eq!(
        heads(&talk),
        vec![(vec![block("5")], 2, 5), (vec![block("6")], 1, 3)]
    );
}

fn around(talk: &Talk, at: Address, seq: u64, limit: u64) -> Vec<u64> {
    let reply = talk.ask(Query::MessagesAroundAt {
        at,
        seq,
        viewer: vec![],
        page: PageRequest {
            after: None,
            limit: Some(limit),
        },
    });
    let Reply::Messages(rows) = reply else {
        panic!("MessagesAround answers messages, not {reply:?}");
    };
    rows.into_iter().map(|row| row.seq).collect()
}

fn in_timeline(talk: &Talk, at: Address, seqs: Vec<u64>) -> Vec<u64> {
    let reply = talk.ask(Query::InTimelineAt { at, seqs });
    let Reply::InTimeline(shown) = reply else {
        panic!("InTimeline answers seqs, not {reply:?}");
    };
    shown
}

#[test]
fn a_places_reads_answer_its_own_rows_among_the_other_places_seqs() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(Address::of(room(GENERAL)), "top", "on the room"));
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    talk.ok(&CY, post(at_block("5", None), "five-again", "five again"));
    talk.ok(
        &BO,
        post(Address::of(room(GENERAL)), "top-again", "the room again"),
    );
    talk.ok(&CY, post(at_block("5", Some(2)), "answer", "an answer"));
    let shown_too = Op::Post {
        at: at_block("5", Some(2)),
        message_id: "also".into(),
        blocks: parse_message("also in the timeline"),
        in_timeline: true,
    };
    talk.ok(&BO, shown_too);

    assert_eq!(around(&talk, at_block("5", None), 4, 1), vec![4]);
    assert_eq!(around(&talk, at_block("5", None), 5, 1), vec![6]);
    assert!(around(&talk, at_block("5", None), 8, 1).is_empty());
    assert_eq!(around(&talk, at_block("5", None), 4, 2), vec![2, 4]);
    assert_eq!(around(&talk, at_block("5", None), 4, 10), vec![2, 4, 6, 7]);
    assert_eq!(around(&talk, at_block("6", None), 1, 4), vec![3]);
    assert_eq!(around(&talk, Address::of(room(GENERAL)), 3, 10), vec![1, 5]);

    let asked = vec![1, 2, 3, 6, 7];
    assert_eq!(
        in_timeline(&talk, at_block("5", None), asked.clone()),
        vec![2, 7]
    );
    assert_eq!(
        in_timeline(&talk, at_block("6", None), asked.clone()),
        vec![3]
    );
    assert_eq!(
        in_timeline(&talk, Address::of(room(GENERAL)), asked),
        vec![1]
    );
}

#[test]
fn a_part_id_holding_a_separator_is_refused() {
    let mut talk = Talk::with_room(Posting::Anyone);
    for id in ["a/b", "a\u{1f}b"] {
        talk.refused(&BO, post(at_block(id, None), "bad", "refused"));
    }
}

#[test]
fn part_heads_read_the_parts_a_block_wrote_alone() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(&BO, post(at_block("5", None), "five", "on block five"));
    talk.ok(&CY, post(at_block("6", None), "six", "on block six"));
    let head_key = |resource: Resource, part: &str| {
        let anchor = crate::address::anchor_key(&[block(part)]);
        crate::state::PART_HEADS.key(&(resource.key(), anchor))
    };
    let written = vec![head_key(room(GENERAL), "6"), head_key(room("random"), "5")];
    assert_eq!(
        crate::view::parts_written(&written, &room(GENERAL), &crate::view::Stored::default()),
        vec![vec![block("6")]],
        "a part of another resource is not this one's"
    );
    let asked = vec![vec![block("6")], vec![block("7")], vec![block("5")]];
    let reply = talk.ask(Query::PartHeads {
        resource: room(GENERAL),
        parts: asked,
        page: PageRequest::every(),
    });
    let Reply::Parts(page) = reply else {
        panic!("PartHeads answers a page, not {reply:?}");
    };
    let heads: Vec<_> = (page.items.into_iter())
        .map(|part| (part.anchor, part.count, part.head))
        .collect();
    assert_eq!(
        heads,
        vec![(vec![block("6")], 1, 2), (vec![block("5")], 1, 1)],
        "in the order asked; a part with no message is left out"
    );
}
