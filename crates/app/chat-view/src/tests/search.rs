//! Message search a screenful at a time: Show more under the hits reads the page after the
//! cursor the last page answered, on the desktop and on the phone, and goes once none follows.
use super::phone::phone;
use super::*;

// Three hits in two pages: the first answers a cursor, the page after it none.
fn two_pages(cx: &TestAppContext) {
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch {
                text, page: asked, ..
            }) => {
                assert_eq!(text, "hello");
                match asked.after {
                    None => Answer::Talk(conversations::Reply::TextHits(::chat::PageResponse {
                        next: Some(b"two".to_vec()),
                        ..page(vec![row(3, 7, "hello again"), row(2, 8, "hello there")])
                    })),
                    Some(cursor) => {
                        assert_eq!(cursor, b"two", "the cursor the first page answered");
                        Answer::Talk(conversations::Reply::TextHits(page(vec![row(
                            1, 7, "hello",
                        )])))
                    }
                }
            }
            query => chat_reply(query),
        })
    });
}

fn shown(cx: &TestAppContext) -> Vec<u64> {
    (1..=3)
        .rev()
        .filter(|seq| cx.find(&format!("chat-search-hit-general-{seq}")).is_some())
        .collect()
}

#[test]
fn more_results_on_the_desktop_reads_the_next_page_and_goes_at_the_last() {
    let (mut cx, view) = opened();
    two_pages(&cx);
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2]);
    cx.simulate_click("chat-search-more");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2, 1]);
    assert!(cx.find("chat-search-more").is_none(), "the last page");
}

#[test]
fn more_results_say_they_are_coming_and_why_they_did_not() {
    let (mut cx, view) = opened();
    two_pages(&cx);
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_click("chat-search-more");
    cx.run_until_parked();
    assert!(cx.interactivity("chat-search-more").aria.busy);
    cx.host()
        .refuse::<Ask<::conversations::Conversations>>("unavailable", "no node answered");
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2], "what was found stays");
    assert!(cx.find("chat-search-more-refused").is_some());
    assert!(cx.has_text("no node answered"), "{:?}", cx.texts());
    two_pages(&cx);
    cx.simulate_click("chat-search-more-retry");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2, 1]);
}

#[test]
fn a_page_of_no_hits_that_goes_on_is_read_past() {
    for (typed, is_tag) in [("hello", false), ("#hello", true)] {
        let (mut cx, view) = opened();
        answer_both(&cx.host(), move |query| {
            let hits = |after: Option<Vec<u8>>| match after {
                None => ::chat::PageResponse {
                    next: Some(b"two".to_vec()),
                    ..page(Vec::new())
                },
                Some(_) => page(vec![row(1, 7, "hello")]),
            };
            Ok(match query {
                Asked::Talk(conversations::Query::TextSearch { page: asked, .. }) if !is_tag => {
                    Answer::Talk(conversations::Reply::TextHits(hits(asked.after)))
                }
                Asked::Talk(conversations::Query::TagSearch { page: asked, .. }) if is_tag => {
                    Answer::Talk(conversations::Reply::TagHits(hits(asked.after)))
                }
                query => chat_reply(query),
            })
        });
        home(&mut cx, &view);
        cx.simulate_input("chat-sidebar-search", typed);
        cx.simulate_submit("chat-sidebar-search");
        cx.run_until_parked();
        assert_eq!(shown(&cx), [1], "{typed}");
        assert!(cx.find("chat-search-more").is_none(), "{typed}");
    }
}

#[test]
fn more_results_out_when_a_new_search_is_made_land_in_none_of_its_hits() {
    let (mut cx, view) = opened();
    two_pages(&cx);
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2]);
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_click("chat-search-more");
    cx.run_until_parked();
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { page: asked, .. })
                if asked.after.is_some() =>
            {
                Answer::Talk(conversations::Reply::TextHits(page(vec![row(
                    1, 7, "hello",
                )])))
            }
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                Answer::Talk(conversations::Reply::TextHits(page(vec![row(5, 7, "bye")])))
            }
            query => chat_reply(query),
        })
    });
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "bye");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    cx.host().answer_held::<Ask<::chat::Chat>>();
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    let hits = view.read(|chat| {
        let hits = chat.search.hits.ready().expect("the new search landed");
        hits.rows.iter().map(|row| row.seq).collect::<Vec<_>>()
    });
    assert_eq!(hits, [5], "the old search's page stays out");
}

#[test]
fn another_reader_is_shown_their_own_hits() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [1]);
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => Answer::Talk(
                conversations::Reply::TextHits(page(vec![row(3, 7, "hello")])),
            ),
            query => chat_reply(query),
        })
    });
    cx.host().stream::<HostSession>().send(Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    });
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3], "{:?}", cx.texts());
}

fn searched_again(cx: &mut TestAppContext, first: Vec<conversations::MsgRow>) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                Answer::Talk(conversations::Reply::TextHits(::chat::PageResponse {
                    next: (!first.is_empty()).then(|| b"two".to_vec()),
                    ..page(first.clone())
                }))
            }
            query => chat_reply(query),
        })
    });
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_input("chat-sidebar-search", "bye");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
}

#[test]
fn hits_kept_while_a_new_search_reads_are_not_said_to_answer_it() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    searched_again(&mut cx, vec![row(3, 7, "hello again")]);
    assert_eq!(shown(&cx), [3], "the last hits stay on screen");
    assert!(cx.find("chat-search-more").is_none());
    assert!(!cx.has_text("1 result for “bye”"), "{:?}", cx.texts());
    let snapshot = cx.snapshot().unwrap();
    let view = cx.restore::<Chat>(&snapshot).unwrap();
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(chat.search.query, "bye");
        assert!(chat.search.hits.ready().is_none(), "a snapshot keeps none");
    });
}

#[test]
fn a_search_after_one_that_found_nothing_waits_before_it_says_so() {
    let (mut cx, view) = opened();
    home(&mut cx, &view);
    searched_again(&mut cx, Vec::new());
    assert!(cx.find("chat-search-empty").is_none());
    assert!(cx.find("chat-search-waiting").is_some());
}

#[test]
fn more_results_on_the_phone_reads_the_next_page_and_goes_at_the_last() {
    let (mut cx, _) = phone();
    two_pages(&cx);
    cx.simulate_click("Search");
    cx.simulate_input("search", "hello");
    cx.simulate_submit("search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2]);
    assert!(cx.has_text("2 · newest first"));
    cx.simulate_click("chat-search-more");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2, 1]);
    assert!(cx.has_text("3 · newest first"));
    assert!(cx.find("chat-search-more").is_none(), "the last page");
}

#[test]
fn a_restored_search_keeps_its_hits_and_asks_no_search_again() {
    let (mut cx, view) = opened();
    two_pages(&cx);
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2]);
    let (restored, view) = restored(&cx);
    let searched = restored
        .host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter(|query| matches!(query, conversations::Query::TextSearch { .. }))
        .count();
    assert_eq!(searched, 0, "the hits came back with the snapshot");
    let hits = view.read(|chat| chat.search.hits.ready().map(|hits| hits.rows.len()));
    assert_eq!(hits, Some(2), "the restored view shows the hits it held");
}

// Hits at one seq in two pages' conversations and in a room: a row each, under its own place,
// and a hit opens the place it was found in.
#[test]
fn hits_at_one_seq_in_different_places_are_each_a_row_that_opens_its_place() {
    let (mut cx, view) = opened();
    let page_key =
        |id: &str| conversations::Resource::new("ducktape-industries/pages", "page", id).key();
    let (first, second) = (page_key("7"), page_key("8"));
    let hits = vec![
        conversations::MsgRow {
            root_key: first.clone(),
            message_id: "p7-2".into(),
            blocks: vec![conversations::Block::Paragraph(vec![
                conversations::Span {
                    text: "<@10>".into(),
                    marks: vec![conversations::Mark::Mention(Principal::Account(10))],
                },
                conversations::Span {
                    text: " hello".into(),
                    marks: Vec::new(),
                },
            ])],
            ..row(2, 7, "<@10> hello")
        },
        conversations::MsgRow {
            root_key: second.clone(),
            message_id: "p8-2".into(),
            ..row(2, 8, "hello")
        },
        row(2, 7, "hello"),
    ];
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::TextSearch { .. }) => {
                Answer::Talk(conversations::Reply::TextHits(page(hits.clone())))
            }
            query => chat_reply(query),
        })
    });
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    let in_first = format!("chat-search-hit-{}-2", crate::place::of_root_key(&first));
    let in_second = format!("chat-search-hit-{}-2", crate::place::of_root_key(&second));
    for key in [
        in_first.as_str(),
        in_second.as_str(),
        "chat-search-hit-general-2",
    ] {
        assert!(cx.find(key).is_some(), "{key}");
    }
    let texts = cx.texts();
    let says = |words: &str| texts.iter().any(|text| text.contains(words));
    assert!(
        says("Page 7") & says("Page 8"),
        "where each is from: {texts:?}"
    );
    assert!(
        says(" hello") & !says("<@"),
        "who it calls, by name: {texts:?}"
    );
    cx.simulate_click(&in_second);
    cx.run_until_parked();
    let opened = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
    assert_eq!(opened, Some(crate::place::of_root_key(&second)));
}

#[test]
fn a_new_search_keeps_the_hits_shown_under_a_bar_until_its_own_land() {
    let (mut cx, view) = opened();
    two_pages(&cx);
    home(&mut cx, &view);
    cx.simulate_input("chat-sidebar-search", "hello");
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert!(cx.find("chat-search-again").is_none());
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.simulate_submit("chat-sidebar-search");
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2], "the hits stand while the search runs");
    assert!(cx.find("chat-search-again").is_some());
    two_pages(&cx);
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(shown(&cx), [3, 2]);
    assert!(cx.find("chat-search-again").is_none(), "the hits landed");
}
